//! Bind graph evidence to the latest eligible local source at the requested cutoff.
//! A URI is data, never a grant or a network location.
use super::super::{OPERATIONS, RECORDS, View, recallable, unavailable};
use super::{Authority, Question, Relation, Stop};
use crate::{capture, contracts, garden::history};
use redb::{ReadTransaction, ReadableTable};
use serde_json::Value;
use std::collections::BTreeMap;

// The compatibility receipt table has no record index. Scan at most once per historical
// question and refuse an incomplete proof. Current recall never scans the receipt table.
const MAX_RECEIPTS: usize = 10_000;
const MAX_RECEIPT_BYTES: usize = 16 * 1024 * 1024;
const MAX_REVISIONS: u64 = 100;
type Archive = BTreeMap<String, BTreeMap<u64, Value>>;

#[derive(Default)]
pub(super) struct Sources {
    revisions: BTreeMap<String, Option<u64>>,
    archive: Option<Archive>,
}

pub(super) struct Original {
    pub key: (String, u64),
    pub actor: String,
    pub author: Option<String>,
    account: Account,
}

enum Account {
    Selected(Box<capture::Saved>),
    Statement(String),
}

fn binding<'a>(uri: &'a str, q: &Question<'_>) -> Option<(&'a str, u64)> {
    let prefix = format!("urn:mother:v1:{}:{}:memory:", q.workspace_id, q.generation);
    let (id, raw) = uri.strip_prefix(&prefix)?.split_once(":revision:")?;
    contracts::id(id).ok()?;
    let revision = raw.parse::<u64>().ok()?;
    (revision != 0 && raw == revision.to_string()).then_some((id, revision))
}

fn archive(tx: &ReadTransaction, generation: &str) -> Result<Archive, Stop> {
    let mut remaining = MAX_RECEIPT_BYTES;
    let mut records = Archive::new();
    for (index, entry) in tx
        .table(OPERATIONS)?
        .iter()
        .map_err(unavailable)?
        .enumerate()
    {
        let (_, bytes) = entry.map_err(unavailable)?;
        remaining = remaining
            .checked_sub(bytes.value().len())
            .ok_or(Stop::Incomplete)?;
        if index >= MAX_RECEIPTS {
            return Err(Stop::Incomplete);
        }
        let mut op: Value = serde_json::from_slice(bytes.value()).map_err(unavailable)?;
        let receipt = op["receipt"].take();
        if receipt["generation"] != generation {
            continue;
        }
        let record = &receipt["record"];
        let id = contracts::string(record, "id")?;
        let revision = record["revision"].as_u64().ok_or(Stop::Incomplete)?;
        if records
            .entry(id.into())
            .or_default()
            .insert(revision, receipt)
            .is_some()
        {
            return Err(Stop::Incomplete);
        }
    }
    Ok(records)
}

fn at_cutoff<'a>(
    archive: &'a Archive,
    id: &str,
    current: &Value,
    at: &str,
) -> Result<Option<&'a Value>, Stop> {
    let revisions = archive.get(id).ok_or(Stop::Incomplete)?;
    let count = current["revision"].as_u64().ok_or(Stop::Incomplete)?;
    if count > MAX_REVISIONS
        || revisions.len() as u64 != count
        || revisions
            .get(&count)
            .is_none_or(|last| last["record"] != *current)
    {
        return Err(Stop::Incomplete);
    }
    let cutoff = history::instant(at)?;
    let mut latest = None;
    let mut prior = None;
    for (index, (&revision, receipt)) in revisions.iter().enumerate() {
        let committed = contracts::timestamp(contracts::string(receipt, "committedAt")?)?;
        if revision != index as u64 + 1 || prior.is_some_and(|time| time > committed) {
            return Err(Stop::Incomplete);
        }
        prior = Some(committed);
        if committed <= cutoff {
            latest = Some(&receipt["record"]);
        }
    }
    Ok(latest)
}

impl Sources {
    pub(super) fn resolve(
        &mut self,
        tx: &ReadTransaction,
        authority: &Authority,
        q: &Question<'_>,
        uri: &str,
    ) -> Result<Option<Original>, Stop> {
        let Some((id, revision)) = binding(uri, q) else {
            return Ok(None);
        };
        if !authority.principal.access.allows(id) || authority.settings.hidden(id) {
            return Ok(None);
        }
        let current = tx.get(RECORDS, id)?;
        self.revisions.insert(
            id.into(),
            current.as_ref().and_then(|r| r["revision"].as_u64()),
        );
        let Some(current) = current else {
            return Ok(None);
        };
        let eligible = |r: &Value| {
            r["id"] == id
                && r["kind"] == "memory"
                && r["status"] == "active"
                && matches!(r["basis"].as_str(), Some("owner_statement" | "source"))
                && recallable(r)
        };
        if !eligible(&current) {
            return Ok(None);
        }
        let record = if let Some(at) = q.known_at {
            if self.archive.is_none() {
                self.archive = Some(archive(tx, q.generation)?);
            }
            let Some(record) = at_cutoff(
                self.archive.as_ref().ok_or(Stop::Incomplete)?,
                id,
                &current,
                at,
            )?
            else {
                return Ok(None);
            };
            record
        } else {
            &current
        };
        if record["revision"] != revision || !eligible(record) {
            return Ok(None);
        }
        let content = contracts::string(record, "content")?;
        let (author, account) = match capture::saved(content) {
            Some(saved) => {
                let [passage] = saved.originals.as_slice() else {
                    return Ok(None);
                };
                if saved.has_corrections() {
                    return Ok(None);
                }
                (passage.author.clone(), Account::Selected(Box::new(saved)))
            }
            None if record["basis"] == "owner_statement" => {
                (None, Account::Statement(content.into()))
            }
            None => return Ok(None),
        };
        Ok(Some(Original {
            key: (id.into(), revision),
            actor: contracts::string(record, "actor")?.into(),
            author,
            account,
        }))
    }

    pub(super) fn unchanged(&self, tx: &ReadTransaction) -> Result<bool, Stop> {
        for (id, before) in &self.revisions {
            let now = tx.get(RECORDS, id)?.and_then(|r| r["revision"].as_u64());
            if &now != before {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

impl Original {
    pub(super) fn supports(&self, step: Relation<'_>, from: &str, to: &str, excerpt: &str) -> bool {
        if let Account::Selected(saved) = &self.account {
            let [passage] = saved.originals.as_slice() else {
                return false;
            };
            if passage.text != excerpt {
                return false;
            }
            let Some(person) = capture::person(passage) else {
                return false;
            };
            if person.name != from {
                return false;
            }
            return match step {
                Relation::Personal(role) => {
                    person.relationship == Some(role)
                        && person.target.is_none()
                        && passage.author.as_deref() == Some(to)
                }
                Relation::WorksAt => {
                    person.relationship == Some("works_at")
                        && person.target.is_some_and(|t| t.display_name == to)
                }
                Relation::LivesIn => {
                    person.relationship == Some("lives_in")
                        && person.target.is_some_and(|t| t.display_name == to)
                }
            };
        }
        if !matches!(&self.account,Account::Statement(text) if text == excerpt) {
            return false;
        }
        // Plain owner statements admit only a single, explicit affirmative declaration.
        // Names cannot smuggle in negation, uncertainty or a second clause.
        let name = |s: &str| {
            !s.is_empty()
                && s.len() <= 80
                && s.split(' ').all(|word| {
                    word.starts_with(char::is_uppercase)
                        && word
                            .chars()
                            .all(|c| c.is_alphabetic() || matches!(c, '-' | '\'' | '’'))
                        && !matches!(
                            word.to_ascii_lowercase().as_str(),
                            "not"
                                | "never"
                                | "maybe"
                                | "probably"
                                | "perhaps"
                                | "possibly"
                                | "and"
                                | "or"
                                | "she"
                                | "he"
                                | "they"
                        )
                })
        };
        if !name(from) || !name(to) {
            return false;
        }
        match step {
            Relation::Personal(role) => {
                excerpt == format!("{from} is {to}'s {role}.")
                    || excerpt == format!("{to}'s {role} is {from}.")
            }
            Relation::WorksAt => {
                excerpt == format!("{from} works at {to}.")
                    || excerpt == format!("{from}'s employer is {to}.")
                    || excerpt == format!("{from}'s only employer is {to}.")
            }
            Relation::LivesIn => excerpt == format!("{from} lives in {to}."),
        }
    }
}
