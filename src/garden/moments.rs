use super::{
    Auth, ClientAccess, Result, Value, contracts, excerpt, graph, invalid, metadata, recallable,
    recent, settings, view::match_excerpt,
};
use crate::{
    lexical,
    word_forms::{Term, locate, word_char},
};
use serde_json::json;
use std::collections::HashSet;

const STOP: &str = "a an and are at by can day did do find for from i in it me moment my of on please recall remember show that the this to was we when where with you";
pub(super) fn clue_terms(lower: &str) -> impl Iterator<Item = &str> {
    lower
        .split(|c| !word_char(c))
        .map(|s| s.trim_start_matches(|c: char| !c.is_alphanumeric()))
        .filter(|s| !s.is_empty())
        .filter(|t| !STOP.split_whitespace().any(|s| s == *t))
}
/// Chinese and Japanese clues arrive as one unbroken run. Look for the parts
/// between particles, so a question finds the words it shares with a story.
fn clue_parts(word: &str) -> Vec<&str> {
    if !word.chars().any(lexical::spaceless) {
        return vec![word];
    }
    // Isolated letters in unspaced scripts match almost anything.
    if !word.chars().any(lexical::is_han) && word.chars().count() == 1 {
        return Vec::new();
    }
    let parts: Vec<_> = lexical::segments(word)
        .filter(|s| s.chars().count() > 1)
        .collect();
    if parts.is_empty() { vec![word] } else { parts }
}
fn references(r: &Value, id: &str) -> bool {
    r["references"]
        .as_array()
        .is_some_and(|a| a.iter().any(|v| v == id))
}
pub(super) fn find(
    tx: &redb::ReadTransaction,
    auth: &Auth,
    access: &ClientAccess,
    args: &Value,
) -> Result<Value> {
    contracts::strict(args, &["clue", "includeKeepsakes"])?;
    let clue = contracts::string(args, "clue")?;
    if clue.len() > 320 {
        return Err(invalid("Use a clue of up to 320 bytes."));
    }
    let include = args
        .get("includeKeepsakes")
        .map(|v| {
            v.as_bool()
                .ok_or_else(|| invalid("includeKeepsakes must be a boolean."))
        })
        .transpose()?
        .unwrap_or(false);
    let lower = clue.to_lowercase();
    let mut seen = HashSet::new();
    let terms: Vec<_> = clue_terms(&lower)
        .flat_map(clue_parts)
        .filter(|word| seen.insert(*word))
        .map(Term::new)
        .collect();
    if terms.is_empty() {
        return Err(invalid("Include a distinctive word from the moment."));
    }
    let settings = settings::Settings::load(tx)?;
    let area = super::memory_controls::owner_areas(tx)?;
    let workspace = metadata(tx, "workspace")?;
    let records: Vec<_> = super::summary_review::living(tx, &settings, |id| {
        access.allows(id) && (include || !settings.keepsake(id))
    })?
    .into_iter()
    .filter(recallable)
    .filter(|r| super::engineering::show(r, area(r)))
    .collect();
    let mut hits = Vec::new();
    for r in &records {
        let title = r["title"].as_str().unwrap_or_default().to_lowercase();
        let body = crate::capture::search_content(r["content"].as_str().unwrap_or_default())
            .to_lowercase();
        let mut score = (0, 0, 0);
        let mut matched = Vec::new();
        let mut first = None;
        for term in &terms {
            let Some(found) = locate(term, &title, &body) else {
                continue;
            };
            first = first.or(found.body_at);
            score.0 += 1;
            score.1 += usize::from(found.exact);
            score.2 += usize::from(found.in_title);
            matched.push(found.text.to_owned());
        }
        if !matched.is_empty() {
            hits.push((score, matched, r, first));
        }
    }
    hits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| recent(a.2, b.2)));
    let count = hits.len();
    let mut shown = Vec::new();
    for (_, terms, r, first) in hits.into_iter().take(3) {
        let id = contracts::string(r, "id")?;
        let mut links: Vec<_> = records
            .iter()
            .filter(|v| {
                v["id"] != id
                    && (references(v, id) || references(r, v["id"].as_str().unwrap_or_default()))
            })
            .collect();
        links.sort_by(|a, b| recent(a, b));
        let content = crate::capture::search_content(r["content"].as_str().unwrap_or_default());
        shown.push(json!({"id":id,"revision":r["revision"],"title":excerpt(r["title"].as_str().unwrap_or_default(),120),"excerpt":match_excerpt(&content,first.unwrap_or(0),180),
            "kind":r["kind"],"basis":r["basis"],"recordedAt":r["createdAt"],"eventDate":settings.date(id),"recallReason":{"matchedWords":terms},
            "linkedRecords":links.iter().take(4).map(|v|json!({"id":v["id"],"kind":v["kind"],"title":excerpt(v["title"].as_str().unwrap_or_default(),72)})).collect::<Vec<_>>(),"linkedRecordsOmitted":links.len().saturating_sub(4)}));
    }
    let media = super::super::media::moment_media(tx, auth, &mut shown).map_err(graph)?;
    Ok(
        json!({"workspaceId":workspace["id"],"generation":workspace["generation"],"records":shown,"otherMatches":count.saturating_sub(3),"mediaCoverage":media}),
    )
}
