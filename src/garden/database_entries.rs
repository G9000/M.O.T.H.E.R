//! Physical keys and values for known, non-credential redb layouts.
use super::{ReadTransaction, Table, TableHandle, Value, invalid, json, not_found, unavailable};
use crate::error::Result;
use redb::{ReadableTable, ReadableTableMetadata, TableDefinition};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

// Keep selection requests small even when a composite key embeds an entire property.
const INLINE_KEY: usize = 1024;

fn long_key_id(encoded: &str) -> String {
    format!("@{:x}", Sha256::digest(encoded.as_bytes()))
}

fn entry(key: &str, value: Value) -> Result<Value> {
    Ok(json!({"keyJson":key, "valueJson":serde_json::to_string_pretty(&value)?}))
}

enum Layout {
    Document,
    History,
    Revision,
    Index,
    Replacement,
    Incoming,
    Sequence,
    Time,
    QueryIndex,
    Interval,
}

fn layout(name: &str) -> Option<Layout> {
    if Table::ALL.iter().any(|t| t.definition().name() == name) {
        return Some(Layout::Document);
    }
    Some(match name {
        "garden_v1_operations"
        | "garden_receipts"
        | "garden_media_assets"
        | "garden_media_acquisitions"
        | "garden_blob_metadata" => Layout::Document,
        "garden_history" => Layout::History,
        "garden_revisions" => Layout::Revision,
        "garden_ids" | "garden_outgoing" | "garden_incoming" | "garden_predicate"
        | "garden_valid_time" | "garden_evidence" | "garden_sources" | "garden_namespaces" => {
            Layout::Index
        }
        "garden_replacements" => Layout::Replacement,
        "garden_replacement_incoming" => Layout::Incoming,
        "garden_transaction_sequence" => Layout::Sequence,
        "garden_transaction_times" => Layout::Time,
        "garden_query_current_v1" | "garden_query_history_v1" => Layout::QueryIndex,
        "garden_valid_start_v1"
        | "garden_valid_end_v1"
        | "garden_current_valid_start_v1"
        | "garden_current_valid_end_v1" => Layout::Interval,
        _ => return None,
    })
}

pub(super) fn available(table: &str) -> bool {
    layout(table).is_some()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Request {
    table: String,
    key: Option<String>,
    #[serde(default)]
    search: String,
    #[serde(default)]
    offset: usize,
    limit: Option<usize>,
    #[serde(default)]
    descending: bool,
}

impl Request {
    pub(super) fn read(self, tx: &ReadTransaction) -> Result<Value> {
        if self.search.len() > 320 || self.limit.is_some_and(|n| !(1..=100).contains(&n)) {
            return Err(invalid("Invalid page or filter."));
        }
        match layout(&self.table).ok_or_else(|| invalid("This table is count only."))? {
            Layout::Document => self.typed::<&str, &[u8]>(tx, document),
            Layout::History => self.typed::<(&str, u64), &[u8]>(tx, document),
            Layout::Revision => self.typed::<(&str, u64), u64>(tx, |n| Ok(n.into())),
            Layout::Index => self.typed::<&str, u8>(tx, |n| Ok(n.into())),
            Layout::Replacement => self.typed::<&str, &str>(tx, |v| Ok(v.into())),
            Layout::Incoming => self.typed::<(&str, &str), u8>(tx, |n| Ok(n.into())),
            Layout::Sequence => self.typed::<(u64, &str), u64>(tx, |n| Ok(n.into())),
            Layout::Time => self.typed::<(i64, u32), u64>(tx, |n| Ok(n.into())),
            Layout::QueryIndex => self.typed::<(u8, &str, &str, u64), u8>(tx, |n| Ok(n.into())),
            Layout::Interval => self.typed::<((i64, u32), &str, u64), u8>(tx, |n| Ok(n.into())),
        }
    }

    fn typed<K, V>(
        mut self,
        tx: &ReadTransaction,
        decode: impl for<'a> Fn(V::SelfType<'a>) -> Result<Value>,
    ) -> Result<Value>
    where
        K: redb::Key + 'static,
        V: redb::Value + 'static,
        for<'a> K::SelfType<'a>: Serialize + Deserialize<'a>,
    {
        let definition = TableDefinition::<K, V>::new(&self.table);
        let table = tx.open_table(definition).map_err(unavailable)?;
        if let Some(id) = &self.key {
            if let Some(digest) = id.strip_prefix('@') {
                if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(invalid("Invalid key."));
                }
                for item in table.iter().map_err(unavailable)? {
                    let (key, value) = item.map_err(unavailable)?;
                    let encoded = serde_json::to_string(&key.value())?;
                    if encoded.len() > INLINE_KEY && long_key_id(&encoded) == *id {
                        return entry(&encoded, decode(value.value())?);
                    }
                }
                return Err(not_found());
            }
            let key: Value = serde_json::from_str(id).map_err(|_| invalid("Invalid key."))?;
            let typed = K::SelfType::deserialize(&key).map_err(|_| invalid("Invalid key."))?;
            let value = table
                .get(typed)
                .map_err(unavailable)?
                .ok_or_else(not_found)?;
            return entry(&key.to_string(), decode(value.value())?);
        }
        let limit = self.limit.unwrap_or(50);
        let needle = self.search.trim().to_lowercase();
        let mut rows = Vec::with_capacity(limit);
        let mut total = 0usize;
        let mut range = table.iter().map_err(unavailable)?;
        let mut offset = self.offset;
        if needle.is_empty() {
            let len = usize::try_from(table.len().map_err(unavailable)?).map_err(unavailable)?;
            offset = offset.min(len.saturating_sub(1) / limit * limit);
        }
        while let Some(entry) = if self.descending {
            range.next_back()
        } else {
            range.next()
        } {
            let (key, value) = entry.map_err(unavailable)?;
            if needle.is_empty() && total < offset {
                total += 1;
                continue;
            }
            let key = serde_json::to_string(&key.value())?;
            if !needle.is_empty() && !key.to_lowercase().contains(&needle) {
                continue;
            }
            if total >= offset && rows.len() < limit {
                let decoded = decode(value.value())?;
                let preview = decoded.to_string();
                let short = super::super::excerpt(&preview, 140);
                let (id, label) = if key.len() > INLINE_KEY {
                    (long_key_id(&key), Some(super::super::excerpt(&key, 140)))
                } else {
                    (key, None)
                };
                rows.push(json!({"id":id, "label":label, "preview":short, "truncated":short.len()<preview.len()}));
            }
            total += 1;
            if rows.len() == limit && needle.is_empty() {
                total = usize::try_from(table.len().map_err(unavailable)?).map_err(unavailable)?;
                break;
            }
        }
        if rows.is_empty() && offset > 0 {
            if total > 0 {
                self.offset = (total - 1) / limit * limit;
                return self.read(tx);
            }
            offset = 0;
        }
        Ok(json!({"rows":rows,"offset":offset,"total":total,"limit":limit}))
    }
}

fn document(bytes: &[u8]) -> Result<Value> {
    Ok(serde_json::from_slice(bytes)?)
}
