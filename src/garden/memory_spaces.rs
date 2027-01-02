//! Views over the current, authorized v1 snapshot. Labels never change authority.
use super::{
    Auth, ClientAccess, Result, contracts, excerpt, graph, integer, invalid, memory_controls,
    metadata, not_found, recallable, recent, settings, string, visible_records,
};
use crate::{
    capture::{self, Space},
    lexical, pagination,
};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};

pub(super) fn space(record: &Value, explicit: Option<Space>) -> Space {
    match (record["kind"].as_str(), record["status"].as_str()) {
        (Some("checkpoint"), Some("active"))
        | (Some("task"), Some("todo" | "doing" | "blocked"))
        | (Some("action"), Some("pending" | "unknown")) => Space::Working,
        (Some("decision"), _) => Space::Decision,
        (Some("memory"), _) if record["basis"] == "model_inference" => Space::Reflection,
        (Some("memory"), _) => explicit.unwrap_or(Space::General),
        _ => Space::General,
    }
}

pub(super) fn references(record: &Value) -> impl Iterator<Item = &str> {
    record["references"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
}

fn mentions_name(text: &str, name: &str) -> bool {
    let text = text.to_lowercase();
    let part = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '\'' | '’');
    text.match_indices(name).any(|(offset, matched)| {
        let tail = &text[offset + matched.len()..];
        let suffix = tail
            .strip_prefix("'s")
            .or_else(|| tail.strip_prefix("’s"))
            .unwrap_or(tail);
        !text[..offset].chars().next_back().is_some_and(part)
            && !suffix.chars().next().is_some_and(part)
    })
}

pub(super) fn matches_person(
    record: &Value,
    raw: &str,
    saved: Option<&capture::Saved>,
    name: &str,
) -> bool {
    record["kind"] == "memory"
        && record["basis"] != "model_inference"
        && match saved {
            Some(s) => !s.has_corrections() && s.user_texts().any(|t| mentions_name(t, name)),
            None => !raw.trim_start().starts_with(['{', '[']) && mentions_name(raw, name),
        }
}

fn fill_preview(card: &mut Value, record: &Value, person: Option<&str>) -> Result<()> {
    let raw = string(record, "content")?;
    let saved = capture::saved(raw);
    for key in ["title", "kind", "status", "actor", "basis"] {
        card[key] = record[key].clone();
    }
    let mut statement = false;
    if let Some(s) = &saved {
        if card["eventDate"].is_null()
            && let Some(date) = s.event_date
        {
            card["eventDate"] = json!({"value":date,"source":"selection"});
        }
        if record["kind"] == "memory"
            && record["basis"] != "model_inference"
            && !s.has_corrections()
        {
            let names = s
                .originals
                .iter()
                .filter_map(capture::person)
                .map(|p| p.name)
                .collect::<BTreeSet<_>>();
            if !names.is_empty() {
                statement =
                    person.is_some_and(|name| names.iter().any(|n| n.to_lowercase() == name));
                card["mentionedPeople"] = json!(names);
            }
        }
    }
    if person.is_some() {
        card["personMatch"] = json!(if statement { "statement" } else { "mention" });
    }
    let content = capture::projection(raw, saved);
    let preview = excerpt(&content, 220);
    card["truncated"] = json!(preview.len() < content.len());
    card["excerpt"] = Value::String(preview);
    Ok(())
}

pub(super) fn person_name(raw: &str) -> Result<String> {
    let name = raw.trim().to_lowercase();
    if !name.chars().any(char::is_alphabetic) || name.chars().count() > 100 {
        return Err(invalid(
            "Expected a person name with a letter and at most 100 characters",
        ));
    }
    Ok(name)
}

pub(super) fn recall(
    tx: &redb::ReadTransaction,
    auth: &Auth,
    access: &ClientAccess,
    args: &Value,
) -> Result<Value> {
    contracts::strict(
        args,
        &[
            "space",
            "person",
            "relatedTo",
            "query",
            "includeMedia",
            "mediaType",
            "limit",
            "cursor",
        ],
    )?;
    let limit = if args.get("limit").is_some() {
        integer(args, "limit", 1, 10)? as usize
    } else {
        5
    };
    let media_only = args["space"] == "media";
    let wanted = if !media_only {
        args.get("space")
            .map(|v| {
                serde_json::from_value::<Space>(v.clone())
                    .map_err(|_| invalid("Unknown memory space"))
            })
            .transpose()?
    } else {
        None
    };
    let media = match args.get("mediaType").map(Value::as_str) {
        None => None,
        Some(Some("image")) => Some("photos"),
        Some(Some("video")) => Some("videos"),
        Some(Some("audio")) => Some("audio"),
        _ => return Err(invalid("Expected image, video or audio")),
    };
    let include = args
        .get("includeMedia")
        .map(|v| {
            v.as_bool()
                .ok_or_else(|| invalid("Expected includeMedia boolean"))
        })
        .transpose()?;
    let person = args
        .get("person")
        .map(|_| person_name(string(args, "person")?))
        .transpose()?;
    let query = args
        .get("query")
        .map(|_| contracts::normalize_search_query(string(args, "query")?))
        .transpose()?;
    let terms = query.as_deref().map(lexical::Query::new);
    let related = args
        .get("relatedTo")
        .map(|_| string(args, "relatedTo"))
        .transpose()?;
    let settings = settings::Settings::load(tx)?;
    let records = visible_records(tx, access, &settings)?;
    let area = memory_controls::owner_areas(tx)?;
    let by_id = records
        .iter()
        .filter(|r| recallable(r))
        .filter(|r| {
            matches!(wanted, Some(Space::Working | Space::Decision))
                || super::engineering::show(r, area(r))
        })
        .map(|r| Ok((string(r, "id")?, r)))
        .collect::<Result<HashMap<_, _>>>()?;
    let archived_anchor;
    let mut link_anchor = None;
    let outgoing = if let Some(id) = related {
        contracts::id(id)?;
        let source = if let Some(&r) = by_id.get(id) {
            r
        } else if access.allows(id) && settings.archives.contains_key(id) && !settings.keepsake(id)
        {
            archived_anchor = super::summary_review::inspect(tx, access, id)?;
            if !recallable(&archived_anchor)
                || !super::engineering::show(&archived_anchor, area(&archived_anchor))
            {
                return Err(not_found());
            }
            &archived_anchor
        } else {
            return Err(not_found());
        };
        if !super::gardener::excluded(source) {
            link_anchor = Some(id);
        }
        references(source)
            .chain(settings.consolidated_into.get(id).map(|p| p.id.as_str()))
            .collect::<BTreeSet<_>>()
    } else {
        BTreeSet::new()
    };

    let mut cards = Vec::new();
    for (&id, &record) in &by_id {
        if let Some(anchor) = related
            && (id == anchor
                || (!outgoing.contains(id)
                    && !references(record).any(|r| r == anchor)
                    && !settings.related_to(link_anchor, record)
                    && settings
                        .consolidated_into
                        .get(id)
                        .is_none_or(|p| p.id != anchor)))
        {
            continue;
        }
        if wanted.is_some() || person.is_some() || query.is_some() {
            let raw = string(record, "content")?;
            let saved = capture::saved(raw);
            if wanted.is_some_and(|s| s != settings.space(record)) {
                continue;
            }
            if let Some(name) = &person
                && !matches_person(record, raw, saved.as_ref(), name)
            {
                continue;
            }
            if let (Some(q), Some(terms)) = (&query, &terms) {
                let title = string(record, "title")?;
                let content = capture::projection(raw, saved);
                if !lexical::contains_phrase(title, &content, q)
                    && lexical::qualifies_any_form(&lexical::Document::new(title, &content), terms)
                        .is_none()
                {
                    continue;
                }
            }
        }
        let links = references(record)
            .filter(|r| by_id.contains_key(*r))
            .collect::<Vec<_>>();
        let mut card = json!({"id":id,"revision":record["revision"],"updatedAt":record["updatedAt"],
            "eventDate":settings.date(id),"references":links,"memorySpace":settings.space(record)});
        let related: Vec<_> = settings
            .links(id)
            .filter(|r| {
                by_id
                    .get(*r)
                    .is_some_and(|peer| !super::gardener::excluded(peer))
                    && !super::gardener::excluded(record)
            })
            .collect();
        if !related.is_empty() {
            card["relatedMemoryIds"] = json!(related);
        }
        cards.push(card);
    }
    cards.sort_unstable_by(recent);
    let coverage = if media_only || media.is_some() || include.unwrap_or(false) {
        super::super::media::moment_media(tx, auth, &mut cards).map_err(graph)?
    } else {
        "not_requested"
    };
    if media_only || media.is_some() {
        cards.retain(|r| {
            ["photos", "videos", "audio"].into_iter().any(|k| {
                media.is_none_or(|field| k == field)
                    && r[k].as_array().is_some_and(|v| !v.is_empty())
            })
        });
    }
    let workspace = metadata(tx, "workspace")?;
    let binding = pagination::binding(&json!([
        "memory-spaces-v1",
        workspace["generation"],
        auth.client_id,
        auth.conversation_id,
        memory_controls::stamp(tx, auth)?,
        access,
        args["space"],
        person,
        related,
        query,
        include,
        media
    ]));
    let stamp = contracts::hash(&serde_json::to_string(&(coverage, &cards))?)[..32].to_owned();
    let start = pagination::search_offset(args, &binding, &stamp)?;
    let total = cards.len();
    let mut page = cards
        .into_iter()
        .skip(start)
        .take(limit)
        .collect::<Vec<_>>();
    for card in &mut page {
        let record = by_id[string(card, "id")?];
        fill_preview(card, record, person.as_deref())?;
    }
    loop {
        let end = start + page.len();
        let result = json!({"workspaceId":workspace["id"],"generation":workspace["generation"],
            "records":page,"mediaCoverage":coverage,"pagination":{"matchingRecords":total,
            "returnedRecords":page.len(),"hasMore":end<total,
            "nextCursor":(end<total).then(||pagination::search_cursor(&binding,&stamp,end))}});
        if page.len() <= 1
            || serde_json::to_vec(&rmcp::model::CallToolResult::structured(result.clone()))?.len()
                <= 48 * 1024
        {
            return Ok(result);
        }
        page.pop();
    }
}
