//! Tag vocabulary is reconstructed from the caller's current recallable records.
//! Build the same normalized, single-record delta for review and automatic curation.
use super::{
    Auth, INBOX_OPERATIONS, Result, Value, View, contracts, integer, invalid, key, memory_controls,
    principal, recallable, settings, string, summary_review, visible_records,
};
use crate::{error::Error, tags};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn catalog(
    tx: &impl View,
    auth: &Auth,
    access: &crate::access::ClientAccess,
    tool: &str,
    args: &Value,
) -> Result<Value> {
    let query = if tool == "mother_search_tags" {
        contracts::strict(args, &["query", "offset", "limit"])?;
        tags::name(string(args, "query")?)?
    } else {
        contracts::strict(args, &["offset", "limit"])?;
        String::new()
    };
    let limit = args
        .get("limit")
        .map(|_| integer(args, "limit", 1, 50))
        .transpose()?
        .unwrap_or(25) as usize;
    let offset = args
        .get("offset")
        .map(|_| integer(args, "offset", 0, u32::MAX.into()))
        .transpose()?
        .unwrap_or(0) as usize;
    let settings = settings::Settings::load(tx)?;
    let classify = memory_controls::destinations(tx)?;
    let include = super::gardener::vocabulary_filter(tx, auth)?;
    let mut vocabulary = BTreeMap::<String, (usize, BTreeSet<String>)>::new();
    for r in visible_records(tx, access, &settings)?
        .iter()
        .filter(|r| r["kind"] == "memory" && recallable(r))
        .filter(|r| {
            let destination = classify(r);
            include(r, &destination) && super::engineering::show(r, destination.area)
        })
    {
        for tag in tags::names(r, "tags")? {
            vocabulary.entry(tag).or_default().0 += 1;
        }
        for (alias, tag) in tags::aliases(r)? {
            vocabulary.entry(tag).or_default().1.insert(alias);
        }
    }
    let mut hits = Vec::new();
    for (tag, (count, aliases)) in vocabulary {
        let exact = tag == query || aliases.contains(&query);
        if !tag.contains(&query) && !aliases.iter().any(|a| a.contains(&query)) {
            continue;
        }
        let mut aliases: Vec<_> = aliases.into_iter().collect();
        aliases.sort_by_key(|a| !a.contains(&query));
        let omitted = aliases.len().saturating_sub(8);
        aliases.truncate(8);
        hits.push((!exact, std::cmp::Reverse(count), tag, aliases, omitted));
    }
    hits.sort();
    let total = hits.len();
    let rows = hits
        .into_iter()
        .skip(offset)
        .take(limit)
        .map(|(_, count, tag, aliases, omitted)| {
            json!({"tag":tag, "count":count.0, "aliases":aliases, "omittedAliases":omitted})
        })
        .collect::<Vec<_>>();
    let next = offset.saturating_add(rows.len());
    Ok(json!({"tags":rows, "total":total, "nextOffset":(next < total).then_some(next)}))
}

pub(super) fn draft(
    tx: &redb::WriteTransaction,
    auth: &Auth,
    tool: &str,
    mut args: Value,
) -> Result<Value> {
    const BASE: [&str; 5] = [
        "workspaceId",
        "generation",
        "operationId",
        "id",
        "expectedRevision",
    ];
    let mut fields = BASE.to_vec();
    fields.extend(match tool {
        "mother_create_tag" => ["tag", "aliases"],
        "mother_merge_tags" => ["from", "into"],
        _ => ["add", "remove"],
    });
    contracts::strict(&args, &fields)?;
    let id = string(&args, "id")?;
    contracts::id(id)?;
    contracts::id(string(&args, "operationId")?)?;
    super::identity(tx, &args)?;
    let mut caller = principal(tx, auth, "read")?;
    memory_controls::narrow(tx, auth, &mut caller)?;
    caller.access.require(id)?;
    let current = summary_review::inspect(tx, &caller.access, id)?;
    if current["kind"] != "memory"
        || !recallable(&current)
        || settings::Settings::load(tx)?.hidden(id)
    {
        return Err(super::not_found());
    }
    // Rebuild the same normalized request for an uncertain replay even if the
    // owner already accepted it. The normal proposal writer checks its hash.
    let prior = tx.get(INBOX_OPERATIONS, &key(&args, &auth.client_id)?)?;
    let before = prior
        .as_ref()
        .map_or(&current, |op| &op["receipt"]["proposal"]["before"]);
    if before["id"] != id {
        return Err(super::reused());
    }
    if before["revision"] != args["expectedRevision"] {
        return Err(Error::domain(
            "CONFLICT",
            "Read the current memory before editing tags.",
        ));
    }
    let mut draft = crate::inbox::candidate(before)?;
    let mut labels = tags::names(&draft, "tags")?;
    let mut aliases = tags::aliases(&draft)?;
    let detail = match tool {
        "mother_create_tag" => {
            let tag = tags::name(string(&args, "tag")?)?;
            let names = tags::names(&args, "aliases")?;
            labels.insert(tag.clone());
            for alias in names {
                if aliases
                    .insert(alias, tag.clone())
                    .is_some_and(|old| old != tag)
                {
                    return Err(invalid("This alias already names a different tag"));
                }
            }
            format!("Add #{tag} to this memory")
        }
        "mother_merge_tags" => {
            let from = tags::name(string(&args, "from")?)?;
            let into = tags::name(string(&args, "into")?)?;
            if from == into || !labels.remove(&from) {
                return Err(invalid("Choose a current tag and a distinct destination"));
            }
            labels.insert(into.clone());
            if aliases.get(&into) == Some(&from) {
                aliases.remove(&into);
            }
            for target in aliases.values_mut() {
                if *target == from {
                    target.clone_from(&into);
                }
            }
            aliases.insert(from.clone(), into.clone());
            format!("Merge #{from} into #{into} on this memory and retain the old name as an alias")
        }
        _ => {
            let add = tags::names(&args, "add")?;
            let remove = tags::names(&args, "remove")?;
            if !add.is_disjoint(&remove) || !remove.is_subset(&labels) || !add.is_disjoint(&labels)
            {
                return Err(invalid("Add only new tags and remove only current tags"));
            }
            labels.retain(|t| !remove.contains(t));
            aliases.retain(|_, t| !remove.contains(t));
            labels.extend(add);
            "Edit tags on this memory".to_owned()
        }
    };
    if labels == tags::names(before, "tags")? && aliases == tags::aliases(before)? {
        return Err(invalid("No tag change requested"));
    }
    tags::set(&mut draft, &labels, &aliases)?;
    args.as_object_mut()
        .ok_or_else(|| invalid("Expected an object"))?
        .retain(|k, _| BASE.contains(&k.as_str()));
    args["source"] = json!(detail);
    args["basis"] = draft["basis"].clone();
    args["record"] = draft;
    Ok(args)
}
