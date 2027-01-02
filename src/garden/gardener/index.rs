//! One-shot local indexing requests. The existing verified encoder owns all vector writes.
use super::super::{Result, View, curation::LOCAL, invalid, put};
use redb::WriteTransaction;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const KEY: &str = "gardeningIndexRequests";

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Request {
    actor: String,
    operation: String,
    revision: u64,
}

#[derive(Default, Serialize, Deserialize)]
pub(in super::super) struct Requests(BTreeMap<String, Request>);

impl Requests {
    pub fn load(tx: &impl View) -> Result<Self> {
        Ok(tx
            .optional_get(LOCAL, KEY)?
            .map(serde_json::from_value)
            .transpose()?
            .unwrap_or_default())
    }

    fn save(&self, tx: &WriteTransaction) -> Result<()> {
        put(tx, LOCAL, KEY, &serde_json::to_value(self)?)
    }

    pub fn schedule(
        tx: &WriteTransaction,
        id: &str,
        revision: u64,
        actor: &str,
        operation: &str,
    ) -> Result<()> {
        let mut requests = Self::load(tx)?;
        requests.0.insert(
            id.into(),
            Request {
                actor: actor.into(),
                operation: operation.into(),
                revision,
            },
        );
        if requests.0.len() > 1024 {
            return Err(invalid(
                "Local reindex requests are full. Let the indexer finish before requesting more.",
            ));
        }
        requests.save(tx)
    }

    pub fn pending(&self, id: &str, revision: u64) -> bool {
        self.0
            .get(id)
            .is_some_and(|request| request.revision == revision)
    }

    pub fn matches(&self, id: &str, actor: &str, operation: &str) -> bool {
        self.0
            .get(id)
            .is_some_and(|r| r.actor == actor && r.operation == operation)
    }

    pub fn consume(&self, tx: &WriteTransaction, id: &str) -> Result<bool> {
        let mut current = Self::load(tx)?;
        if !self.0.contains_key(id) || self.0.get(id) != current.0.get(id) {
            return Ok(false);
        }
        current.0.remove(id);
        current.save(tx)?;
        Ok(true)
    }

    pub fn stale(&self, keep: impl Fn(&str, u64) -> bool) -> Vec<&str> {
        self.0
            .iter()
            .filter(|(id, r)| !keep(id, r.revision))
            .map(|(id, _)| id.as_str())
            .collect()
    }

    pub fn discard(&self, tx: &WriteTransaction, ids: &[&str]) -> Result<()> {
        if ids.is_empty() {
            return Ok(());
        }
        let mut current = Self::load(tx)?;
        for &id in ids {
            if self.0.get(id) == current.0.get(id) {
                current.0.remove(id);
            }
        }
        current.save(tx)
    }
}
