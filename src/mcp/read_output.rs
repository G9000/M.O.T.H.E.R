//! MCP read presentation. Canonical values and mutation receipts are not rewritten.
use rmcp::model::CallToolResult;
use serde_json::{Value, json};
#[path = "budgeted_page.rs"]
mod budgeted_page;

const PREVIEW_BYTES: usize = 12 * 1024;
const READ_REPLY_BYTES: usize = 48 * 1024;
const OWNER_OVERVIEW_BYTES: usize = 768;
const SHORT_EXCERPT_BYTES: usize = 160;
const PIN_PREFIX_BYTES: usize = 8;

fn fits(value: &impl serde::Serialize, budget: usize) -> bool {
    serde_json::to_vec(value).is_ok_and(|bytes| bytes.len() <= budget)
}

fn size_error() -> CallToolResult {
    CallToolResult::structured_error(json!({"error":{
        "code":"READ_RESULT_TOO_LARGE",
        "message":"Read exceeds the MCP response budget. Narrow the query or shorten the previews. When advertised, use maxResponseBytes for context or search, or mother_read_original to page through a current record or persona. Otherwise use local owner inspection. No memory was changed.",
        "restartRequired":false
    }}))
}

fn increment(value: &mut Value, key: &str) -> Option<()> {
    let next = value.get(key)?.as_u64()?.checked_add(1)?;
    value[key] = json!(next);
    Some(())
}

fn removal_index(value: &Value, collection: &str) -> Option<usize> {
    let items = value[collection].as_array()?;
    if collection == "records" && value["selection"]["order"] == "balanced" {
        let seats = [
            "checkpoint",
            "task",
            "decision",
            "memory",
            "action",
            "artifact",
        ];
        let (kind, _) = seats
            .iter()
            .enumerate()
            .map(|(seat, kind)| {
                let count = items.iter().filter(|item| item["kind"] == *kind).count();
                (*kind, (count, seat))
            })
            .filter(|(_, (count, _))| *count > 0)
            .max_by_key(|(_, score)| *score)?;
        items.iter().rposition(|item| item["kind"] == kind)
    } else {
        items.len().checked_sub(1)
    }
}

fn compact_pins(value: &mut Value, min_bytes: usize) -> Option<()> {
    if value.get("responseBudget").is_none() {
        value["responseBudget"] = json!({"omittedItems":0,"reason":"byte_budget"});
    }
    value["responseBudget"]["maxBytes"] = json!(PREVIEW_BYTES);
    value["responseBudget"]["pinnedContentTruncated"] = json!(true);
    value["responseBudget"]["pinnedContentNote"] = json!(
        "Pinned content excerpts shortened to fit. Use mother_get_record with each pin's id for complete records."
    );
    while !fits(value, PREVIEW_BYTES) {
        let pins = value["pinned"].as_array_mut()?;
        let pin = pins
            .iter_mut()
            .filter(|pin| pin["content"].as_str().is_some_and(|s| s.len() > min_bytes))
            .max_by_key(|pin| serde_json::to_vec(&pin["content"]).map_or(0, |s| s.len()))?;
        let content = pin["content"].as_str()?;
        let end = content.floor_char_boundary((content.len() / 2).max(min_bytes));
        pin["content"] = json!(&content[..end]);
        pin["truncated"] = json!(true);
    }
    Some(())
}

/// Prefer at least this many readable records on a crowded context page.
const RECORD_FLOOR: usize = 3;

/// Bookkeeping for one record removed from `collection` to fit the byte budget.
fn note_removed(value: &mut Value, collection: &str, item: &Value) -> Option<()> {
    let shown = value[collection].as_array()?.len();
    if collection == "revisions" {
        value["returnedRevisions"] = json!(shown);
        return increment(value, "omittedRevisions");
    }
    increment(value, "omitted")?;
    if let Some(selection) = value.get_mut("selection") {
        selection["returnedRecords"] = json!(shown);
        increment(selection, "omittedRecords")?;
        let kind = item.get("kind")?.as_str()?;
        let remaining = selection["returnedByKind"][kind].as_u64()?.checked_sub(1)?;
        selection["returnedByKind"][kind] = json!(remaining);
        increment(&mut selection["omittedByKind"], kind)?;
        let matching = selection["matchingRecords"].as_u64()?;
        let total = value["inventory"]["recallableRecords"].as_u64()?;
        if value.get("summary").is_some() {
            value["summary"] = json!(format!(
                "Shared context has {total} recallable records. This request matches {matching} records and returns {shown} previews within the response byte budget."
            ));
        }
    }
    Some(())
}

/// Revision lists: drop whole items, never the record's identity.
fn bound_revisions(mut value: Value) -> Option<Value> {
    let mut removed = 0;
    while !fits(&value, PREVIEW_BYTES) {
        let index = value["revisions"].as_array()?.len().checked_sub(1)?;
        let item = value["revisions"].as_array_mut()?.remove(index);
        removed += 1;
        note_removed(&mut value, "revisions", &item)?;
        value["responseBudget"] =
            json!({"maxBytes":PREVIEW_BYTES,"omittedItems":removed,"reason":"byte_budget"});
    }
    Some(value)
}

fn visit_previews(record: &mut Value, mut visit: impl FnMut(&mut Value)) {
    for key in ["match", "passage"] {
        if let Some(part) = record.get_mut(key) {
            visit(part);
        }
    }
    if let Some(parts) = record.get_mut("passages").and_then(Value::as_array_mut) {
        parts.iter_mut().for_each(visit);
    }
}

/// A record preview reduced to navigation metadata. The full record is one get away.
fn compact_record(record: &mut Value) {
    if record["compact"] == true {
        return;
    }
    record["excerpt"] = json!("");
    record["truncated"] = json!(true);
    record["compact"] = json!(true);
    visit_previews(record, |preview| {
        if let Some(m) = preview.as_object_mut() {
            m.remove("text");
            m.insert("truncated".into(), json!(true));
        }
    });
}

#[test]
fn compact_work_records_keep_field_coordinates_without_the_step_text() {
    let mut record = json!({"excerpt":"summary","passage":{"text":"a long handoff","source":"completed","completedIndex":1,"endByte":14}});
    compact_record(&mut record);
    assert!(record["passage"].get("text").is_none());
    assert_eq!(record["passage"]["completedIndex"], 1);
    assert_eq!(record["passage"]["truncated"], true);
}

#[test]
fn compact_records_keep_both_coordinates_without_the_quoted_text() {
    let mut record = json!({"excerpt":"Intro","passages":[
        {"questionPart":1,"startByte":820,"endByte":850,"text":"First answer."},
        {"questionPart":2,"startByte":450,"endByte":473,"text":"Second answer."}
    ]});
    compact_record(&mut record);
    for (i, start) in [820, 450].into_iter().enumerate() {
        let quote = &record["passages"][i];
        assert!(quote.get("text").is_none());
        assert_eq!(quote["truncated"], true);
        assert_eq!(quote["startByte"], start);
        assert_eq!(quote["questionPart"], i + 1);
    }
}

/// Fit as many page records as possible: keep every record by compacting from the tail
/// first, then drop trailing records. Returns kept, compacted and dropped counts, or None
/// when even an empty record list does not fit.
fn pack(value: &mut Value) -> Option<(usize, usize, usize)> {
    let total = value["records"].as_array()?.len();
    let mut compacted = 0;
    let mut index = total;
    while !fits(value, PREVIEW_BYTES) && index > 0 {
        index -= 1;
        compact_record(&mut value["records"][index]);
        compacted += 1;
    }
    let mut dropped = 0;
    while !fits(value, PREVIEW_BYTES) {
        let index = removal_index(value, "records")?;
        let item = value["records"].as_array_mut()?.remove(index);
        if item["compact"] == true {
            compacted -= 1;
        }
        dropped += 1;
        note_removed(value, "records", &item)?;
    }
    Some((total - dropped, compacted, dropped))
}

/// Drop fixed explanatory prose (documented in the tool description and docs) so data,
/// the persona and pinned context keep the space. Reported in `responseBudget`.
fn compact_notes(value: &mut Value) {
    let mut removed = Vec::new();
    if let Some(object) = value.as_object_mut() {
        for key in ["note", "summary"] {
            if object.remove(key).is_some() {
                removed.push(key);
            }
        }
    }
    // Scope fields describe authorization boundaries and always stay.
    if let Some(object) = value.get_mut("pagination").and_then(Value::as_object_mut)
        && object.remove("note").is_some()
    {
        removed.push("pagination.note");
    }
    if !removed.is_empty() {
        value["responseBudget"]["notesOmitted"] = json!(true);
    }
}

/// The owner can designate one short paragraph. Never generate, infer or cut it.
fn owner_overview(persona: &Value) -> Option<&str> {
    let mut lines = persona["content"].as_str()?.lines();
    if lines.next()? != "## Context overview" {
        return None;
    }
    let text = lines.find(|line| !line.trim().is_empty())?;
    (fits(&text, OWNER_OVERVIEW_BYTES) && lines.next().is_none_or(|line| line.trim().is_empty()))
        .then_some(text)
}

fn omit_persona(value: &mut Value, include_overview: bool) -> bool {
    let Some(persona) = value
        .get("persona")
        .filter(|p| p.is_object() && p["omitted"] != true)
    else {
        return false;
    };
    let bytes = serde_json::to_vec(persona).map_or(0, |b| b.len());
    let hash = persona.get("hash").cloned().unwrap_or(Value::Null);
    let mut marker = json!({"omitted":true,"reason":"response_budget","bytes":bytes,"hash":hash,
        "retrieve":"Use mother_read_original with {\"source\":\"persona\"} and follow nextCursor for the full original."});
    if include_overview && let Some(text) = owner_overview(persona) {
        marker["overview"] = json!(text);
    }
    value["persona"] = marker;
    if value.get("contextSections").is_some() {
        value["contextSections"]["persona"] = json!("omitted_budget");
    }
    true
}

/// Skip full serialization while the previews, persona and pins alone exceed
/// the ceiling. Check the actual page once its changing counts and cursor matter.
fn trim_context_page(page: &mut Value, reserve: usize) -> Option<()> {
    let body = (&page["records"], &page["persona"], &page["pinned"]);
    let mut bytes = serde_json::to_vec(&body).ok()?.len();
    for _ in reserve..page["records"].as_array()?.len() {
        if bytes <= PREVIEW_BYTES && fits(page, PREVIEW_BYTES) {
            break;
        }
        let index = removal_index(page, "records")?;
        let item = page["records"].as_array_mut()?.remove(index);
        bytes = bytes.saturating_sub(serde_json::to_vec(&item).ok()?.len() + 1);
        note_removed(page, "records", &item)?;
        increment(&mut page["responseBudget"], "omittedItems")?;
        repaginate(page, 1)?;
    }
    Some(())
}

/// Keep room for usable previews from each represented category on balanced pages.
/// Pageable results retain their order and always drop from the tail.
fn readable_context(source: &Value, floor: usize) -> Option<Value> {
    let records = source["records"].as_array()?;
    if !records
        .iter()
        .any(|r| r["excerpt"].as_str().is_some_and(|s| !s.is_empty()))
    {
        return None;
    }
    let mut reserve = floor;
    if source["selection"]["order"] == "balanced" {
        let kinds: std::collections::HashSet<_> =
            records.iter().filter_map(|r| r["kind"].as_str()).collect();
        reserve = reserve.max(kinds.len());
    }
    let pins = source["pinned"].as_array().is_some_and(|p| !p.is_empty());
    let persona = source["persona"].is_object();
    let mut attempts = vec![(reserve, false)];
    if persona {
        attempts.push((reserve, true));
    }
    if reserve > floor {
        attempts.push((floor, persona));
    }
    for (target, omit) in attempts {
        let mut page = source.clone();
        if omit && !omit_persona(&mut page, true) {
            continue;
        }
        page["responseBudget"] = json!({
            "maxBytes": PREVIEW_BYTES, "reason":"byte_budget", "omittedItems":0,
            "compactedRecords":0,"recordFloor":floor,"personaOmitted":omit
        });
        if pins || persona {
            page["responseBudget"]["repeatOptions"] =
                json!({"includePersona":false,"includePinned":false});
        }
        trim_context_page(&mut page, target)?;
        if fits(&page, PREVIEW_BYTES) {
            return Some(page);
        }
        compact_notes(&mut page);
        for short in [false, true] {
            if short {
                let mut shortened = 0;
                for record in page["records"].as_array_mut()? {
                    if budgeted_page::clip(record, "excerpt", SHORT_EXCERPT_BYTES) {
                        record["truncated"] = json!(true);
                        shortened += 1;
                    }
                }
                if shortened == 0 {
                    continue;
                }
                page["responseBudget"]["shortenedExcerpts"] = json!(shortened);
            }
            if fits(&page, PREVIEW_BYTES) {
                return Some(page);
            }
            if pins {
                let mut candidate = page.clone();
                if compact_pins(&mut candidate, PIN_PREFIX_BYTES).is_some() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

/// Context uses readable previews first. Metadata-only requests, search and the
/// tightest budgets still have a compact navigation fallback.
fn bound_records(value: Value, context: bool) -> Option<Value> {
    if fits(&value, PREVIEW_BYTES) {
        return Some(value);
    }
    let requested = value["records"].as_array()?.len();
    let floor = requested.min(RECORD_FLOOR);
    if context && let Some(page) = readable_context(&value, floor) {
        return Some(page);
    }
    let has_pins = context
        && value["pinned"]
            .as_array()
            .is_some_and(|pins| !pins.is_empty());
    let mut best: Option<(Value, usize)> = None;
    for (pins, persona, need) in [
        (false, false, floor),
        (true, false, floor),
        (true, false, floor.min(1)),
        (false, true, floor),
        (true, true, floor),
    ] {
        if pins && !has_pins {
            continue;
        }
        let mut candidate = value.clone();
        if pins || persona || need < floor {
            compact_notes(&mut candidate);
        }
        if persona && !omit_persona(&mut candidate, false) {
            continue;
        }
        if pins {
            let mut probe = candidate.clone();
            let records = probe["records"].as_array_mut()?;
            records.truncate(need);
            records.iter_mut().for_each(compact_record);
            probe["_reserve"] = json!("x".repeat(384));
            if compact_pins(&mut probe, 0).is_none() {
                continue;
            }
            candidate["pinned"] = probe["pinned"].take();
            candidate["responseBudget"] = probe["responseBudget"].take();
        }
        let Some((mut kept, mut compacted, mut dropped)) = pack(&mut candidate) else {
            continue;
        };
        let pinned_budget = candidate
            .get_mut("responseBudget")
            .filter(|b| b.is_object())
            .map(Value::take)
            .unwrap_or_else(|| json!({}));
        let finished = loop {
            if kept == 0 && requested > 0 {
                break None;
            }
            let mut done = candidate.clone();
            let mut budget = pinned_budget.clone();
            budget["maxBytes"] = json!(PREVIEW_BYTES);
            budget["reason"] = json!("byte_budget");
            budget["omittedItems"] = json!(dropped);
            budget["compactedRecords"] = json!(compacted);
            budget["recordFloor"] = json!(floor);
            budget["personaOmitted"] = json!(persona);
            if compacted > 0 {
                budget["compactedRecordsNote"] = json!(
                    "Records marked compact have no excerpt here. Use mother_get_record with their id, or lower limit, previewMaxChars, includePersona or includePinned."
                );
            }
            done["responseBudget"] = budget;
            if dropped > 0 {
                repaginate(&mut done, dropped)?;
            }
            if fits(&done, PREVIEW_BYTES) {
                break Some(done);
            }
            let Some(index) = removal_index(&candidate, "records") else {
                break None;
            };
            let item = candidate["records"].as_array_mut()?.remove(index);
            if item["compact"] == true {
                compacted -= 1;
            }
            note_removed(&mut candidate, "records", &item)?;
            dropped += 1;
            kept -= 1;
        };
        let Some(candidate) = finished else {
            continue;
        };
        if kept >= need {
            return Some(candidate);
        }
        if best.as_ref().is_none_or(|(_, k)| kept > *k) {
            best = Some((candidate, kept));
        }
    }
    best.map(|(value, _)| value)
}

/// Keep cursors truthful when records were dropped after the domain chose the page.
fn repaginate(value: &mut Value, dropped: usize) -> Option<()> {
    if value["memoryStatus"]["coverage"]["details"] == "complete_for_query" {
        value["memoryStatus"]["coverage"]["details"] = json!("partial");
    }
    if value["search"]["answerEvidence"].is_object() {
        value["search"]["answerEvidence"] =
            mother::search::page_evidence(value["records"].as_array()?);
    }
    let Some(pagination) = value.get_mut("pagination").filter(|p| p.is_object()) else {
        return Some(());
    };
    let shown = pagination["returnedRecords"].as_u64()? as usize - dropped;
    pagination["returnedRecords"] = json!(shown);
    pagination["remainingAfterPage"] =
        json!(pagination["remainingAfterPage"].as_u64()? as usize + dropped);
    pagination["hasMore"] = json!(true);
    let next = pagination["nextCursor"].as_str().map(str::to_owned);
    if let Some(next) = next {
        let last = value["records"].as_array()?.last().cloned();
        let cursor = if value["pagination"]["order"] == "ranked" {
            mother::pagination::Cursor::rewind(&next, dropped)
        } else {
            mother::pagination::Cursor::reposition(&next, last.as_ref())
        };
        value["pagination"]["nextCursor"] = json!(cursor?);
    }
    Some(())
}

pub(super) fn is_read(name: &str) -> bool {
    matches!(
        name,
        "mother_list_tags"
            | "mother_gardening_scan"
            | "mother_list_archived_memories"
            | "mother_search_tags"
            | "mother_find_moment"
            | "mother_recall_memories"
            | "mother_reflect"
            | "mother_extract_memories"
            | "mother_prepare_relationship"
            | "mother_project_resume"
            | "mother_get_context"
            | "mother_search_context"
            | "mother_query"
            | "mother_get_record"
            | "mother_get_record_history"
            | "mother_get_receipt"
            | "mother_get_proposal"
            | "mother_get_capabilities"
            | "mother_garden_get"
            | "mother_garden_query"
            | "mother_garden_get_proposal"
            | "mother_garden_get_receipt"
            | "mother_garden_changes"
            | "mother_garden_media_list"
    )
}

fn project_reply(mut value: Value) -> CallToolResult {
    loop {
        let reply = CallToolResult::structured(value.clone());
        if fits(&reply, PREVIEW_BYTES) {
            return reply;
        }
        let Some(changes) = value["changes"].as_array_mut() else {
            return size_error();
        };
        if changes.len() > 1 {
            changes.pop();
            if increment(&mut value, "remaining").is_none() {
                return size_error();
            }
            continue;
        }
        if value["compact"] == true {
            return size_error();
        }
        value["compact"] = json!(true);
        fn compact(card: &mut Value) {
            if let Some(obj) = card.as_object_mut() {
                obj.remove("nextStep");
                obj.remove("excerpt");
                obj.insert("truncated".into(), json!(true));
                if let Some(title) = obj["title"].as_str() {
                    obj.insert(
                        "title".into(),
                        json!(title.chars().take(64).collect::<String>()),
                    );
                }
            }
        }
        for key in ["confirmedDecision", "checkpoint", "openTask"] {
            compact(&mut value[key]);
        }
        if let Some(change) = value["changes"].as_array_mut().and_then(|a| a.first_mut()) {
            compact(&mut change["current"]);
            compact(&mut change["before"]);
        }
    }
}

pub(super) fn result_with_budget(
    name: &str,
    value: Value,
    budget: Option<usize>,
) -> CallToolResult {
    if let Some(bytes) = budget
        && matches!(name, "mother_get_context" | "mother_search_context")
    {
        return budgeted_page::reply(value, bytes).unwrap_or_else(size_error);
    }
    result(name, value)
}

pub(crate) fn context_preview(value: Value) -> mother::error::Result<Value> {
    let reply = result_with_budget("mother_get_context", value, None);
    let value = reply.structured_content.ok_or_else(|| {
        mother::error::Error::domain(
            "STORE_UNAVAILABLE",
            "Context preview produced no structured response.",
        )
    })?;
    if reply.is_error == Some(true) {
        return Err(mother::error::Error::domain(
            "READ_RESULT_TOO_LARGE",
            value["error"]["message"]
                .as_str()
                .unwrap_or("Context preview exceeds the response budget."),
        ));
    }
    Ok(value)
}

pub(super) fn result(name: &str, mut value: Value) -> CallToolResult {
    if name == "mother_find_moment" {
        loop {
            let reply = CallToolResult::structured(value.clone());
            if fits(&reply, PREVIEW_BYTES) {
                return reply;
            }
            let Some(records) = value["records"].as_array_mut() else {
                return size_error();
            };
            if records.len() <= 1 {
                return size_error();
            }
            records.pop();
            if increment(&mut value, "otherMatches").is_none() {
                return size_error();
            }
        }
    }
    if name == "mother_project_resume" {
        return project_reply(value);
    }
    if name == "mother_garden_media_get" {
        let (Some(data), Some(kind)) = (
            value
                .as_object_mut()
                .and_then(|object| object.remove("data"))
                .and_then(|data| data.as_str().map(str::to_owned)),
            value["mediaType"].as_str().map(str::to_owned),
        ) else {
            return size_error();
        };
        let block = if kind.starts_with("audio/") {
            rmcp::model::ContentBlock::audio(data, kind)
        } else {
            rmcp::model::ContentBlock::image(data, kind)
        };
        let mut reply = CallToolResult::success(vec![
            block,
            rmcp::model::ContentBlock::text(value.to_string()),
        ]);
        reply.structured_content = Some(value);
        return reply;
    }
    let collection = match name {
        "mother_get_context"
        | "mother_search_context"
        | "mother_query"
        | "mother_list_archived_memories" => Some("records"),
        "mother_get_record_history" if value["revisions"].is_array() => Some("revisions"),
        _ => None,
    };
    let value = match collection {
        Some("revisions") => match bound_revisions(value) {
            Some(value) => value,
            None => return size_error(),
        },
        Some(_) => match bound_records(value, name == "mother_get_context") {
            Some(value) => value,
            None => return size_error(),
        },
        None => value,
    };
    let reply = CallToolResult::structured(value);
    if is_read(name) && !fits(&reply, READ_REPLY_BYTES) {
        return size_error();
    }
    reply
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn large_project_reply_keeps_a_resolvable_change_and_counts_deferred_items() {
        let card = json!({"id":"synthetic","revision":2,"title":"桜".repeat(240),"excerpt":"桜".repeat(200),"nextStep":"桜".repeat(200)});
        let change = json!({"current":card,"before":card,"seen":{"id":"synthetic","revision":2}});
        let value = json!({"changes":[change,change,change],"remaining":9,"confirmedDecision":card,"checkpoint":card,"openTask":card});
        let reply = result("mother_project_resume", value);
        assert!(fits(&reply, PREVIEW_BYTES));
        let v = reply.structured_content.unwrap();
        let shown = v["changes"].as_array().unwrap().len();
        assert!(shown > 0);
        assert_eq!(shown as u64 + v["remaining"].as_u64().unwrap(), 12);
        assert_eq!(v["changes"][0]["seen"]["revision"], 2);
    }

    const BUDGET: usize = 12 * 1024;

    #[test]
    fn explicit_budget_counts_both_copies_and_keeps_real_excerpts() {
        let mut source = context();
        source["records"] = json!([{"id":"sample","actor":"writer","kind":"memory","basis":"source","title":"A museum visit","excerpt":"記憶\n\"\\".repeat(500),"revision":1,"updatedAt":"2026-01-02T00:00:00Z"}]);
        source["pinned"] = json!([{"id":"p","pinnedBy":"owner","content":"雪\\\"".repeat(1500)}]);
        source["pinnedSummary"] = json!({"total":1,"shown":1});
        source["persona"] = json!({"hash":"digest","content":"庭".repeat(4000)});
        source["pagination"] = json!({"order":"recent","returnedRecords":1,"remainingAfterPage":0,"matchingRecords":1,"hasMore":false,"nextCursor":null});
        for bytes in [4096, 6144, 12288] {
            let reply = result_with_budget("mother_get_context", source.clone(), Some(bytes));
            assert!(fits(&reply, bytes));
            let body = data(&reply);
            assert_eq!(body["responseBudget"]["maxBytes"], bytes);
            let first = &body["records"][0];
            assert_eq!(first["id"], "sample");
            assert_eq!(first["basis"], "source");
            assert_eq!(first["actor"], "writer");
            assert!(!first["excerpt"].as_str().unwrap().is_empty());
            assert_eq!(first["truncated"], true);
            let wire = serde_json::to_value(reply).unwrap();
            let text_body: Value =
                serde_json::from_str(wire["content"][0]["text"].as_str().unwrap()).unwrap();
            assert_eq!(text_body, body);
        }
    }

    #[test]
    fn smallest_page_reports_how_to_recover_omitted_revision_notices() {
        let mut source = context();
        source["records"] = json!([{"id":"last","actor":"writer","title":"Current decision","excerpt":"Use the signed plan."}]);
        let changes=(0..32).map(|revision|json!({"id":uuid::Uuid::new_v4().to_string(),"revision":revision,"title":"Earlier decision"})).collect::<Vec<_>>();
        source["pagination"] = json!({"order":"recent","returnedRecords":1,"remainingAfterPage":1,"hasMore":true,"nextCursor":"A".repeat(540),"changed":changes});
        source["access"] =
            json!({"mode":"shared","subject":format!("agent{}","\u{0001}".repeat(240))});
        let reply = result_with_budget("mother_get_context", source, Some(4096));
        assert!(fits(&reply, 4096));
        let page = data(&reply);
        assert_eq!(page["records"][0]["id"], "last");
        assert_eq!(page["records"][0]["actor"], "writer");
        assert_eq!(page["pagination"]["nextCursor"], "A".repeat(540));
        assert_eq!(page["pagination"]["changedOmittedForBudget"], 32);
        assert!(
            page["pagination"]["changesRecovery"]
                .as_str()
                .unwrap()
                .contains("without cursor")
        );
        assert_eq!(page["access"]["mode"], "shared");
    }

    fn context() -> Value {
        let counts =
            json!({"memory":70,"checkpoint":70,"decision":0,"task":0,"artifact":0,"action":0});
        let shown =
            json!({"memory":50,"checkpoint":50,"decision":0,"task":0,"artifact":0,"action":0});
        let omitted =
            json!({"memory":20,"checkpoint":20,"decision":0,"task":0,"artifact":0,"action":0});
        let records: Vec<_> = (0..100).map(|i| json!({
            "id":uuid::Uuid::new_v4().to_string(),"kind":if i%2==0 {"memory"} else {"checkpoint"},
            "title":format!("Synthetic memory {i}"),"status":"active","revision":1,
            "actor":"synthetic","updatedAt":"2026-11-16T00:00:00Z",
            "excerpt":"記憶\\\"".repeat(70),"truncated":true
        })).collect();
        json!({"workspace":{"id":uuid::Uuid::new_v4().to_string(),"generation":uuid::Uuid::new_v4().to_string(),"schemaVersion":1},
            "access":{"version":1,"mode":"companion","subject":"synthetic-agent"},
            "capturedAt":"2026-11-16T00:00:00Z","persona":{"content":"p".repeat(7_600),"hash":"synthetic"},
            "inventory":{"totalRecords":140,"recallableRecords":140,"excludedRecords":0,"byKind":counts,"recallableByKind":counts},
            "selection":{"query":null,"kind":null,"order":"balanced","matchingRecords":140,
                "returnedRecords":100,"omittedRecords":40,"returnedByKind":shown,"omittedByKind":omitted},
            "summary":"140 recallable records; this request returns 100 previews.","records":records,"omitted":40,
            "pinned":[],"pinnedSummary":{"total":0,"shown":0,"inactive":0,"limit":12},
            "assignedToYou":[],"assignedToYouSummary":{"total":0,"shown":0},
            "unsettledWork":[],"unsettledWorkSummary":{"total":0,"returned":0,"omitted":0},"unsettledWorkTruncated":false,
            "harnesses":["synthetic-first","synthetic-second"]})
    }

    fn data(reply: &CallToolResult) -> Value {
        let reply = serde_json::to_value(reply).unwrap();
        assert_ne!(reply["isError"], true);
        reply["structuredContent"].clone()
    }

    #[test]
    fn preview_context_fits_actual_wire_and_keeps_counts_and_complete_items() {
        let original = context();
        let reply = result("mother_get_context", original.clone());
        let value = data(&reply);
        assert!(serde_json::to_vec(&value).unwrap().len() <= BUDGET);
        let frame = json!({"jsonrpc":"2.0","id":"x".repeat(12*1024),"result":reply});
        assert!(serde_json::to_vec(&frame).unwrap().len() < 64 * 1024);
        let records = value["records"].as_array().unwrap();
        assert!(!records.is_empty() && records.len() < 100);
        assert_eq!(value["inventory"], original["inventory"]);
        for key in [
            "workspace",
            "access",
            "persona",
            "pinned",
            "assignedToYou",
            "harnesses",
            "unsettledWorkSummary",
        ] {
            assert_eq!(value[key], original[key], "required field {key}");
        }
        let original_records = original["records"].as_array().unwrap();
        let mut positions = Vec::new();
        for actual in records {
            let position = original_records
                .iter()
                .position(|record| record["id"] == actual["id"])
                .unwrap();
            let mut expected = original_records[position].clone();
            if actual["compact"] == true {
                expected["excerpt"] = json!("");
                expected["compact"] = json!(true);
            }
            assert_eq!(actual, &expected, "never cut a preview mid-value");
            positions.push(position);
        }
        assert!(
            positions.windows(2).all(|pair| pair[0] < pair[1]),
            "retained display order must stay deterministic"
        );
        assert_eq!(value["selection"]["returnedRecords"], records.len());
        assert_eq!(value["selection"]["omittedRecords"], 140 - records.len());
        assert_eq!(value["omitted"], 140 - records.len());
        for kind in ["memory", "checkpoint"] {
            let count = records.iter().filter(|r| r["kind"] == kind).count();
            assert_eq!(value["selection"]["returnedByKind"][kind], count);
            assert_eq!(value["selection"]["omittedByKind"][kind], 70 - count);
        }
        assert!(
            value["summary"]
                .as_str()
                .unwrap()
                .contains(&format!("{} previews", records.len()))
        );
        assert_eq!(value["responseBudget"]["reason"], "byte_budget");
    }

    #[test]
    fn preview_search_preserves_index_coverage_and_reports_byte_omissions() {
        let mut original = context();
        original.as_object_mut().unwrap().remove("selection");
        original["search"] = json!({"effectiveMode":"literal","eligibleRecords":140,"indexedRecords":13,"unindexedRecords":127,"partialRecords":2});
        let reply = result("mother_search_context", original.clone());
        let value = data(&reply);
        assert!(serde_json::to_vec(&value).unwrap().len() <= BUDGET);
        assert_eq!(value["search"], original["search"]);
        assert_eq!(
            value["omitted"],
            140 - value["records"].as_array().unwrap().len()
        );
    }

    #[test]
    fn preview_balanced_categories_survive_newest_first_display_order() {
        let mut original = context();
        let kinds = [
            "checkpoint",
            "task",
            "decision",
            "memory",
            "action",
            "artifact",
        ];
        let mut records = Vec::new();
        for (group, kind) in kinds.iter().enumerate() {
            for index in 0..16 {
                records.push(json!({"id":uuid::Uuid::new_v4().to_string(),"kind":kind,"title":format!("Synthetic {kind} {index}"),
                    "updatedAt":format!("2026-11-{:02}T00:00:00Z",16-group),"excerpt":"a".repeat(128),"truncated":true}));
            }
        }
        let counts: serde_json::Map<String, Value> = kinds
            .iter()
            .map(|kind| ((*kind).into(), json!(16)))
            .collect();
        let zero: serde_json::Map<String, Value> = kinds
            .iter()
            .map(|kind| ((*kind).into(), json!(0)))
            .collect();
        original["records"] = json!(records);
        original["inventory"] = json!({"totalRecords":96,"recallableRecords":96,"excludedRecords":0,"byKind":counts,"recallableByKind":counts});
        original["selection"] = json!({"order":"balanced","matchingRecords":96,"returnedRecords":96,"omittedRecords":0,"returnedByKind":counts,"omittedByKind":zero});
        original["omitted"] = json!(0);
        let value = data(&result("mother_get_context", original.clone()));
        let records = value["records"].as_array().unwrap();
        assert!(records.len() >= 6 && records.len() < 96);
        let shown: Vec<_> = kinds
            .iter()
            .map(|kind| records.iter().filter(|r| r["kind"] == *kind).count())
            .collect();
        assert!(
            shown.iter().all(|count| *count > 0),
            "older categories disappeared: {shown:?}"
        );
        assert!(shown.iter().max().unwrap() - shown.iter().min().unwrap() <= 1);
        assert_eq!(value["selection"]["order"], "balanced");

        for card in original["records"].as_array_mut().unwrap() {
            card["title"] = json!("橋".repeat(240));
        }
        original["assignedToYou"] = json!(
            (0..9)
                .map(|i| json!({"id":i,"content":"a".repeat(600)}))
                .collect::<Vec<_>>()
        );
        original["assignedToYouSummary"] = json!({"total":9,"shown":9});
        let crowded = data(&result("mother_get_context", original.clone()));
        assert_eq!(crowded["assignedToYou"], original["assignedToYou"]);
        let previews = crowded["records"].as_array().unwrap();
        assert!(previews.len() >= RECORD_FLOOR);
        assert!(
            previews
                .iter()
                .all(|r| !r["excerpt"].as_str().unwrap().is_empty())
        );
    }

    #[test]
    fn preview_oversized_persona_is_marked_omitted_and_records_still_return() {
        let mut original = context();
        original["persona"]["content"] = json!("人".repeat(12_000));
        let value = data(&result("mother_get_context", original));
        assert!(fits(&value, BUDGET));
        assert_eq!(value["persona"]["omitted"], true);
        assert_eq!(value["persona"]["hash"], "synthetic");
        assert_eq!(value["responseBudget"]["personaOmitted"], true);
        assert!(value["records"].as_array().unwrap().len() >= RECORD_FLOOR);
    }

    #[test]
    fn only_the_owner_designated_overview_can_stand_in_for_a_persona() {
        let marked = "## Context overview\n\nUse the original. 🪴\n\nExtra detail.";
        assert_eq!(
            owner_overview(&json!({"content":marked})),
            Some("Use the original. 🪴")
        );
        for body in [
            "Undesignated opening.\n\nMore text.".to_owned(),
            format!("## Private notes\n{marked}"),
            "## Context overview\n\n".to_owned(),
            "## Context overview\nOne line\nfollowed by a condition.".to_owned(),
            format!("## Context overview\n{}", "庭".repeat(300)),
        ] {
            assert!(owner_overview(&json!({"content":body})).is_none());
        }
    }

    #[test]
    fn preview_large_persona_and_pins_never_empty_matching_records() {
        let mut original = context();
        original["persona"]["content"] = json!("p".repeat(8_100));
        original["pinned"] = json!([{"id":uuid::Uuid::new_v4().to_string(),"kind":"memory",
            "title":"Synthetic pin","status":"active","revision":1,"updatedAt":"2026-11-17T00:00:00Z",
            "content":"q".repeat(1_550),"truncated":false,"pinnedBy":"synthetic","pinnedAt":"2026-11-17T00:00:00Z"}]);
        original["pinnedSummary"] = json!({"total":1,"shown":1,"inactive":0,"limit":12});
        let value = data(&result("mother_get_context", original.clone()));
        assert!(fits(&value, BUDGET));
        assert_eq!(value["persona"], original["persona"], "persona stays whole");
        let records = value["records"].as_array().unwrap();
        assert!(records.len() >= RECORD_FLOOR, "{} records", records.len());
        assert_eq!(value["omitted"], 140 - records.len());
        assert_eq!(value["pinned"][0]["id"], original["pinned"][0]["id"]);
    }

    #[test]
    fn shortened_excerpts_stop_before_a_split_unicode_character() {
        let mut source = context();
        let prefix = "a".repeat(SHORT_EXCERPT_BYTES - 2);
        for record in source["records"].as_array_mut().unwrap() {
            record["excerpt"] = json!(format!("{prefix}{}", "🪽".repeat(400)));
            record["truncated"] = json!(false);
        }
        let page = data(&result("mother_get_context", source));
        assert_eq!(page["responseBudget"]["shortenedExcerpts"], RECORD_FLOOR);
        for record in page["records"].as_array().unwrap() {
            assert_eq!(record["excerpt"], prefix);
            assert_eq!(record["truncated"], true);
            assert_ne!(record["compact"], true);
        }
    }

    #[test]
    fn crowded_overview_keeps_readable_attributed_previews_and_current_coverage() {
        let mut source = context();
        source["persona"]["content"] = json!("p".repeat(8_100));
        source["pinned"] = json!([{"id":"first","kind":"memory","revision":3,"pinnedBy":"owner",
            "content":"庭🪽\\\"".repeat(250),"truncated":false}]);
        source["pinnedSummary"] = json!({"total":1,"shown":1,"inactive":0,"limit":12});
        source["contextSections"] = json!({"persona":"included","pinned":"included"});
        source["memoryStatus"] = json!({"coverage":{"details":"complete_for_query"}});
        source["harnesses"] = json!(
            (0..8)
                .map(|i| format!("client-{i}-{}", "h".repeat(145)))
                .collect::<Vec<_>>()
        );
        source["records"].as_array_mut().unwrap().truncate(20);
        source["selection"]["matchingRecords"] = json!(20);
        source["selection"]["returnedRecords"] = json!(20);
        source["selection"]["omittedRecords"] = json!(0);
        source["omitted"] = json!(0);
        for kind in ["memory", "checkpoint"] {
            source["selection"]["returnedByKind"][kind] = json!(10);
            source["selection"]["omittedByKind"][kind] = json!(0);
        }
        source["pagination"] = json!({"order":"balanced","returnedRecords":20,
            "matchingRecords":20,"remainingAfterPage":0,"hasMore":false,"nextCursor":null});
        let reply = result("mother_get_context", source.clone());
        assert!(fits(&reply, READ_REPLY_BYTES));
        let view = data(&reply);
        assert!(fits(&view, BUDGET));
        let cards = view["records"].as_array().unwrap();
        assert!(cards.len() >= RECORD_FLOOR, "only {} previews", cards.len());
        for kind in ["memory", "checkpoint"] {
            assert!(cards.iter().any(|r| r["kind"] == kind));
        }
        for card in cards {
            let excerpt = card["excerpt"].as_str().unwrap();
            assert!(!excerpt.is_empty(), "empty excerpt for {}", card["id"]);
            assert!(
                source["records"][0]["excerpt"]
                    .as_str()
                    .unwrap()
                    .starts_with(excerpt)
            );
            assert_eq!(card["actor"], "synthetic");
        }
        assert_eq!(view["pinned"][0]["pinnedBy"], "owner");
        assert_eq!(view["pinned"][0]["id"], "first");
        assert_eq!(view["memoryStatus"]["coverage"]["details"], "partial");
        assert_eq!(view["pagination"]["remainingAfterPage"], 20 - cards.len());
        assert_eq!(view["pagination"]["returnedRecords"], cards.len());
        assert_eq!(
            view["responseBudget"]["repeatOptions"],
            json!({"includePersona":false,"includePinned":false})
        );
    }

    #[test]
    fn preview_required_assignments_and_work_fail_explicitly_when_too_large() {
        for key in ["assignedToYou", "unsettledWork"] {
            let mut original = context();
            original[key] =
                json!([{"id":uuid::Uuid::new_v4().to_string(),"content":"人".repeat(12_000)}]);
            let reply = serde_json::to_value(result("mother_get_context", original)).unwrap();
            assert_eq!(reply["isError"], true, "{key}");
            assert_eq!(
                reply["structuredContent"]["error"]["code"],
                "READ_RESULT_TOO_LARGE"
            );
            assert!(serde_json::to_vec(&reply).unwrap().len() < 2048);
        }
    }

    #[test]
    fn preview_pins_fit_without_losing_identity_or_changing_full_records() {
        for count in [3, 12] {
            let mut original = context();
            let pins: Vec<_> = (0..count).map(|i| json!({
                "id":uuid::Uuid::new_v4().to_string(),"kind":"memory",
                "title":format!("Synthetic core {i}"),"status":"active","revision":3,
                "updatedAt":"2026-11-17T00:00:00Z","content":"記憶🪽\\\"".repeat(250),
                "truncated":false,"pinnedBy":"synthetic-owner","pinnedAt":"2026-11-17T00:00:00Z"
            })).collect();
            original["pinned"] = json!(pins);
            original["pinnedSummary"] =
                json!({"total":count,"shown":count,"inactive":0,"limit":12});
            let reply = result("mother_get_context", original.clone());
            let value = data(&reply);
            assert!(fits(&value, BUDGET));
            assert!(fits(&reply, READ_REPLY_BYTES));
            assert!(!value["records"].as_array().unwrap().is_empty());
            if value["responseBudget"]["personaOmitted"] == true {
                assert_eq!(value["persona"]["omitted"], true);
                assert!(count > 3, "small pin sets keep the persona");
            } else {
                assert_eq!(value["persona"], original["persona"]);
            }
            assert_eq!(value["pinnedSummary"], original["pinnedSummary"]);
            assert_eq!(value["responseBudget"]["pinnedContentTruncated"], true);
            let actual = value["pinned"].as_array().unwrap();
            assert_eq!(actual.len(), count);
            for (pin, before) in actual.iter().zip(&pins) {
                let mut expected = before.clone();
                let content = pin["content"].as_str().unwrap();
                assert!(before["content"].as_str().unwrap().starts_with(content));
                assert!(!content.is_empty());
                assert!(content.len() < before["content"].as_str().unwrap().len());
                expected["content"] = pin["content"].clone();
                expected["truncated"] = json!(true);
                assert_eq!(*pin, expected);
                assert_eq!(data(&result("mother_get_record", before.clone())), *before);
            }
            assert_eq!(
                data(&result("mother_get_context", original)),
                value,
                "deterministic"
            );
        }
    }

    #[test]
    fn preview_pin_metadata_that_cannot_fit_still_fails_explicitly() {
        let mut original = context();
        original["pinned"] = json!([{"id":"synthetic","title":"x".repeat(BUDGET),"content":"small","truncated":false}]);
        let reply = serde_json::to_value(result("mother_get_context", original)).unwrap();
        assert_eq!(
            reply["structuredContent"]["error"]["code"],
            "READ_RESULT_TOO_LARGE"
        );
    }

    #[test]
    fn preview_small_pins_are_unchanged_and_filtered_reads_report_compaction() {
        let mut original = context();
        original["records"] = json!([]);
        original["pinned"] =
            json!([{"id":"synthetic-pin","content":"Core context","truncated":false}]);
        assert_eq!(
            data(&result("mother_get_context", original.clone())),
            original
        );
        original["pinned"][0]["content"] = json!("記憶🪽".repeat(1000));
        let value = data(&result("mother_get_context", original));
        assert_eq!(value["responseBudget"]["omittedItems"], 0);
        assert_eq!(value["responseBudget"]["reason"], "byte_budget");
        assert_eq!(value["pinned"][0]["truncated"], true);
        assert!(fits(&value, BUDGET));
    }

    #[test]
    fn preview_history_list_is_bounded_but_full_revision_is_complete() {
        let revisions:Vec<_>=(1..=100).map(|revision|json!({"revision":revision,"excerpt":"過去\\\"".repeat(70),"changed":["content"]})).collect();
        let original = json!({"id":uuid::Uuid::new_v4().to_string(),"returnedRevisions":100,"omittedRevisions":40,"revisions":revisions});
        let value = data(&result("mother_get_record_history", original));
        assert!(serde_json::to_vec(&value).unwrap().len() <= BUDGET);
        let shown = value["revisions"].as_array().unwrap().len();
        assert_eq!(value["returnedRevisions"], shown);
        assert_eq!(value["omittedRevisions"], 140 - shown);
        let revision = json!({"id":uuid::Uuid::new_v4().to_string(),"record":{"revision":1,"content":"人".repeat(2_000)}});
        assert_eq!(
            data(&result("mother_get_record_history", revision.clone())),
            revision
        );
    }

    #[test]
    fn preview_full_reads_stay_complete_or_return_a_small_size_error() {
        let record = json!({"id":uuid::Uuid::new_v4().to_string(),"kind":"memory","content":"人".repeat(2_000)});
        assert_eq!(data(&result("mother_get_record", record.clone())), record);
        let oversized = json!({"id":uuid::Uuid::new_v4().to_string(),"kind":"memory","content":"\"".repeat(12_000)});
        let reply = serde_json::to_value(result("mother_get_record", oversized)).unwrap();
        assert_eq!(reply["isError"], true);
        assert_eq!(
            reply["structuredContent"]["error"]["code"],
            "READ_RESULT_TOO_LARGE"
        );
        assert!(
            reply["structuredContent"]["error"]["message"]
                .as_str()
                .unwrap()
                .contains("mother_read_original")
        );
        assert!(serde_json::to_vec(&reply).unwrap().len() < 2048);
    }

    #[test]
    fn live_shaped_context_paginates_every_memory_through_the_budget() {
        use mother::{access::ClientAccess, garden::store::GardenStore};
        let dir = tempfile::tempdir().unwrap();
        let (workspace, generation) = (
            uuid::Uuid::new_v4().to_string(),
            uuid::Uuid::new_v4().to_string(),
        );
        let store =
            GardenStore::initialize(dir.path().join("native.redb"), &workspace, &generation)
                .unwrap();
        store
            .v1_initialize(&"Synthetic persona sentence. ".repeat(290))
            .unwrap();
        let auth = store
            .v1_grant(
                "synthetic-harness",
                &["read".into(), "memory:write".into()],
                &ClientAccess::default(),
                None,
            )
            .unwrap();
        let mut all = std::collections::HashSet::new();
        for i in 0..130 {
            let saved = store
                .v1_call(
                    &auth,
                    "mother_write_record",
                    json!({"workspaceId":workspace,"generation":generation,
                    "operationId":uuid::Uuid::new_v4().to_string(),"expectedRevision":0,
                    "record":{"kind":"memory","title":format!("Synthetic memory {i}"),
                        "content":"A long synthetic story about a day by the sea. ".repeat(40),
                        "status":"active","basis":"owner_statement"}}),
                )
                .unwrap();
            let id = saved["record"]["id"].as_str().unwrap().to_owned();
            if i == 0 {
                store
                    .v1_call(&auth, "mother_pin_record", json!({"id":id,"pinned":true}))
                    .unwrap();
            }
            all.insert(id);
        }
        let overview = data(&result(
            "mother_get_context",
            store
                .v1_call(&auth, "mother_get_context", json!({}))
                .unwrap(),
        ));
        assert!(fits(&overview, BUDGET));
        assert_eq!(overview["contextSections"]["persona"], "omitted_budget");
        assert_eq!(overview["responseBudget"]["personaOmitted"], true);
        assert_eq!(overview["persona"]["omitted"], true);
        assert!(overview["persona"].get("overview").is_none());
        let records = overview["records"].as_array().unwrap();
        assert!(records.len() >= RECORD_FLOOR);
        assert!(
            records
                .iter()
                .all(|card| !card["excerpt"].as_str().unwrap().is_empty())
        );
        assert_eq!(overview["pagination"]["order"], "balanced");
        let focused = data(&result(
            "mother_get_context",
            store
                .v1_call(
                    &auth,
                    "mother_get_context",
                    json!({"limit":1,"includePinned":false,"previewMaxChars":0}),
                )
                .unwrap(),
        ));
        assert_eq!(focused["contextSections"]["persona"], "included");
        assert_eq!(
            focused["persona"]["content"],
            "Synthetic persona sentence. ".repeat(290)
        );
        assert_eq!(focused["persona"]["hash"], overview["persona"]["hash"]);

        let mut crowded = store
            .v1_call(
                &auth,
                "mother_get_context",
                json!({"order":"created","limit":1,"includePersona":false,"includePinned":false,"previewMaxChars":0}),
            )
            .unwrap();
        assert_eq!(crowded["pagination"]["hasMore"], true);
        crowded["records"][0]["title"] = json!("頁".repeat(240));
        let padding = BUDGET - serde_json::to_vec(&crowded).unwrap().len() + 128;
        crowded["assignedToYou"] = json!([{"excerpt":"x".repeat(padding)}]);
        let error = result("mother_get_context", crowded);
        assert_eq!(error.is_error, Some(true));
        assert_eq!(
            error.structured_content.unwrap()["error"]["code"],
            "READ_RESULT_TOO_LARGE"
        );

        for args in [
            json!({"kind":"memory","order":"created","limit":100}),
            json!({"kind":"memory","order":"recent","limit":100}),
            json!({"kind":"memory","limit":50,"includePersona":false,"includePinned":false,"previewMaxChars":120}),
        ] {
            let mut seen = Vec::new();
            let mut next = args.clone();
            for _ in 0..200 {
                let page = data(&result(
                    "mother_get_context",
                    store
                        .v1_call(&auth, "mother_get_context", next.clone())
                        .unwrap(),
                ));
                assert!(fits(&page, BUDGET));
                let records = page["records"].as_array().unwrap();
                assert!(!records.is_empty() || page["pagination"]["hasMore"] == false);
                assert!(
                    records
                        .iter()
                        .all(|r| !r["excerpt"].as_str().unwrap().is_empty())
                );
                seen.extend(records.iter().map(|r| r["id"].as_str().unwrap().to_owned()));
                if page["pagination"]["hasMore"] == false {
                    break;
                }
                next["cursor"] = page["pagination"]["nextCursor"].clone();
                if args["order"] == "recent"
                    && let Some(options) = page["responseBudget"]["repeatOptions"].as_object()
                {
                    next.as_object_mut().unwrap().extend(options.clone());
                }
            }
            assert_eq!(seen.len(), 130, "{args}");
            assert_eq!(
                seen.into_iter().collect::<std::collections::HashSet<_>>(),
                all
            );
        }
    }

    #[test]
    fn preview_small_values_and_mutation_receipts_are_never_changed() {
        let small = json!({"records":[],"omitted":0,"inventory":{"totalRecords":0}});
        assert_eq!(data(&result("mother_get_context", small.clone())), small);
        let receipt = json!({"operationId":uuid::Uuid::new_v4().to_string(),"record":{"content":"x".repeat(80_000)},"revision":1});
        for name in [
            "mother_save_memory",
            "mother_propose_memory",
            "mother_garden_apply",
        ] {
            assert_eq!(data(&result(name, receipt.clone())), receipt);
        }
    }
}
