//! A bounded, read-only work list. Fingerprints only group candidates, never authorize a write.
use super::super::{
    Auth, PENDING, PROPOSALS, Principal, Result, Value, View, contracts, curation, integer,
    invalid, memory_controls, metadata, not_found, recallable, record, settings::Settings, string,
    view, visible_records,
};
use super::{excluded, origin::History, policy, protected, shared_ids};
use crate::{capture::Space, pagination};
use serde_json::json;
use std::collections::{HashMap, HashSet};

fn evidence(
    tx: &impl View,
    history: &mut History,
    settings: &Settings,
    r: &Value,
) -> Result<Value> {
    let id = string(r, "id")?;
    let author = history.author(tx, r)?;
    if author.writer.is_null() {
        return Ok(json!({"unverifiedWriter":id}));
    }
    Ok(json!([
        crate::inbox::candidate(r)?,
        author.writer,
        author.attribution,
        settings.date(id),
        settings.space(r),
        settings.privacy(r)
    ]))
}

pub(in super::super) fn identical(
    tx: &impl View,
    settings: &Settings,
    id: &str,
    peer: &str,
) -> Result<bool> {
    let a = record(tx, id)?;
    let b = record(tx, peer)?;
    let mut history = History::default();
    Ok(
        evidence(tx, &mut history, settings, &a)? == evidence(tx, &mut history, settings, &b)?
            && !settings.consolidated_into.contains_key(id)
            && !settings.related.contains_key(id)
            && !settings.related.values().any(|links| links.contains(id)),
    )
}

fn pending_reviews(tx: &impl View, auth: &Auth, workspace: &Value) -> Result<HashSet<String>> {
    let mut waiting = HashSet::new();
    let scoped = memory_controls::restricted(tx, auth)?;
    for id in tx.values(PENDING)? {
        let id = id.as_str().ok_or_else(not_found)?;
        let proposal = tx.get(PROPOSALS, id)?.ok_or_else(not_found)?;
        if proposal["actor"] != auth.client_id || proposal["generation"] != workspace["generation"]
        {
            continue;
        }
        if scoped {
            match memory_controls::proposal_status(tx, auth, id) {
                Err(e) if e.code() == "NOT_FOUND" => continue,
                Err(e) => return Err(e),
                Ok(_) => {}
            }
        }
        if let Some(target) = proposal["targetId"].as_str()
            && proposal["record"]["kind"] == "memory"
            && !super::stale_review(tx, &proposal)?
            && record(tx, target)?["revision"] == proposal["expectedRevision"]
        {
            waiting.insert(target.to_owned());
        }
        for item in proposal["lifecycle"]["items"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let target = string(item, "id")?;
            if record(tx, target)?["revision"] == item["expectedRevision"]
                && curation::revision(tx, target)? == item["expectedCurationRevision"]
            {
                waiting.insert(target.to_owned());
            }
        }
    }
    Ok(waiting)
}

pub(in super::super) fn scan(
    tx: &impl View,
    auth: &Auth,
    p: &Principal,
    args: &Value,
) -> Result<Value> {
    contracts::strict(args, &["focus", "limit", "cursor"])?;
    let limit = if args.get("limit").is_some() {
        integer(args, "limit", 1, 25)? as usize
    } else {
        10
    };
    let focus = match args.get("focus") {
        None => "all",
        Some(Value::String(s))
            if matches!(s.as_str(), "all" | "duplicates" | "untagged" | "working") =>
        {
            s
        }
        _ => return Err(invalid("Choose all, duplicates, untagged or working.")),
    };
    let grant = super::principal(tx, auth, "read")?;
    let policy = policy::load(tx, &auth.client_id, &grant)?;
    if !policy.current_grant() {
        return Err(super::forbidden());
    }
    let workspace = metadata(tx, "workspace")?;
    let pending = pending_reviews(tx, auth, &workspace)?;
    let settings = Settings::load(tx)?;
    let shared = shared_ids(tx)?;
    let destination = memory_controls::destinations(tx)?;
    let mut records = visible_records(tx, &p.access, &settings)?;
    records.retain(|r| {
        r["kind"] == "memory"
            && recallable(r)
            && !excluded(r)
            && p.access.references(r).is_ok()
            && policy.includes(&destination(r))
            && r.get("sourceReview").is_none()
    });
    records.sort_unstable_by(|a, b| {
        (a["createdAt"].as_str(), a["id"].as_str())
            .cmp(&(b["createdAt"].as_str(), b["id"].as_str()))
    });
    let mut groups = HashMap::new();
    let mut history = History::default();
    let mut items = Vec::new();
    for r in records {
        let id = string(&r, "id")?;
        let mut findings = Vec::new();
        let mut primary = Value::Null;
        if matches!(focus, "duplicates" | "all") {
            let fingerprint = contracts::hash(&contracts::canonical(&json!([
                destination(&r),
                evidence(tx, &mut history, &settings, &r)?
            ])));
            if let Some(first) = groups.get(&fingerprint) {
                findings.push("exact_duplicate");
                primary = Value::clone(first);
            } else {
                groups.insert(
                    fingerprint,
                    json!({"id":id,"expectedRevision":r["revision"]}),
                );
            }
        }
        if matches!(focus, "untagged" | "all") && r["tags"].as_array().is_none_or(Vec::is_empty) {
            findings.push("untagged");
        }
        if matches!(focus, "working" | "all") && view::memory_space(&r) == Space::Working {
            findings.push("working");
        }
        if findings.is_empty() {
            continue;
        }
        let mut item = json!({"id":id,"expectedRevision":r["revision"],
            "expectedCurationRevision":curation::revision(tx,id)?,"findings":findings,
            "protected":protected(&settings,&r) || shared.contains(id),"pendingReview":pending.contains(id),
            "pinned":tx.get(super::PINS,id)?.is_some()});
        if !primary.is_null() {
            item["possiblePrimary"] = primary;
        }
        items.push(item);
    }
    let binding = pagination::binding(&json!([
        "gardening-v1",
        workspace,
        auth.client_id,
        p.access,
        memory_controls::stamp(tx, auth)?,
        policy.revision,
        focus
    ]));
    let stamp = contracts::hash(&serde_json::to_string(&items)?)[..32].to_owned();
    let start = pagination::search_offset(args, &binding, &stamp)?;
    let total = items.len();
    let page: Vec<_> = items.into_iter().skip(start).take(limit).collect();
    let end = start + page.len();
    Ok(
        json!({"workspace":workspace,"readOnly":true,"items":page,"total":total,
        "pagination":{"hasMore":end<total,"nextCursor":(end<total).then(||pagination::search_cursor(&binding,&stamp,end))}}),
    )
}
