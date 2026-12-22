//! Direct owner inspection. No MCP dispatch, model, write transaction, or stored cursor.
#[path = "database_entries.rs"]
mod entries;

use super::{
    ASSIGNMENTS, CURRENT, GardenStore, PINS, PROPOSALS, RECORDS, View, graph, history, not_found,
    settings::Settings, unavailable, visit_rows,
};
use crate::{
    contracts,
    error::{Error, Result, invalid},
    garden::{history as graph_history, store::state_read},
};
use redb::{
    ReadTransaction, ReadableDatabase, ReadableTableMetadata, TableDefinition, TableHandle,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const MAX_HISTORY: usize = 100;
const MAX_LINKS: usize = 100;

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
enum Table {
    #[serde(rename = "garden_v1_records")]
    Records,
    #[serde(rename = "garden_current")]
    Graph,
    #[serde(rename = "garden_v1_proposals")]
    Proposals,
    #[serde(rename = "garden_v1_pins")]
    Pins,
    #[serde(rename = "garden_v1_assignments")]
    Assignments,
}

impl Table {
    const ALL: [Self; 5] = [
        Self::Records,
        Self::Graph,
        Self::Proposals,
        Self::Pins,
        Self::Assignments,
    ];

    fn definition(self) -> TableDefinition<'static, &'static str, &'static [u8]> {
        match self {
            Self::Records => RECORDS,
            Self::Graph => CURRENT,
            Self::Proposals => PROPOSALS,
            Self::Pins => PINS,
            Self::Assignments => ASSIGNMENTS,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
enum Sort {
    #[default]
    Updated,
    Title,
    Kind,
    Actor,
    Status,
    Revision,
    Id,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Page {
    table: Table,
    #[serde(default)]
    search: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    actor: String,
    #[serde(default)]
    status: String,
    id: Option<String>,
    related_to: Option<String>,
    #[serde(default)]
    sort: Sort,
    descending: Option<bool>,
    #[serde(default)]
    offset: usize,
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
enum Query {
    Catalog {},
    Rows(Page),
    Row {
        table: Table,
        id: String,
        revision: Option<u64>,
    },
    History {
        table: Table,
        id: String,
    },
    Entries(entries::Request),
}

impl GardenStore {
    /// Inspect selected canonical tables on the owner's existing handle.
    /// Only the independent owner viewer may publish these results.
    ///
    /// # Errors
    /// Rejects unknown tables, invalid paging, missing rows and unavailable storage.
    pub fn inspect_database(&self, request: Value) -> Result<Value> {
        let query: Query =
            serde_json::from_value(request).map_err(|_| invalid("Invalid inspection request."))?;
        let tx = self.db.begin_read().map_err(unavailable)?;
        match query {
            Query::Catalog {} => catalog(&tx),
            Query::Rows(page) => page.read(&tx),
            Query::Row {
                table,
                id,
                revision,
            } => detail(&tx, table, &id, revision),
            Query::History { table, id } => revisions(&tx, table, &id),
            Query::Entries(request) => request.read(&tx),
        }
    }
}

fn catalog(tx: &ReadTransaction) -> Result<Value> {
    let state = state_read(tx).map_err(graph)?;
    let mut tables = Vec::new();
    for handle in tx.list_tables().map_err(unavailable)? {
        let name = handle.name().to_owned();
        let browse = Table::ALL.iter().any(|t| t.definition().name() == name);
        let rows = tx
            .open_untyped_table(handle)
            .map_err(unavailable)?
            .len()
            .map_err(unavailable)?;
        tables.push(
            json!({"name":name, "rows":rows, "browse":browse, "entries":entries::available(&name)}),
        );
    }
    Ok(
        json!({"workspace":{"id":state.workspace_id,"generation":state.generation,"sequence":state.sequence},
        "tables":tables}),
    )
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Summary {
    id: String,
    kind: String,
    title: String,
    status: String,
    actor: String,
    updated_at: String,
    revision: Option<u64>,
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

impl Summary {
    fn new(table: Table, id: &str, value: &Value) -> Self {
        let (core, kind, title, actor, updated, status) = match table {
            Table::Graph => {
                let m = &value["metadata"];
                let draft = &value["draft"];
                let title = match text(&draft["kind"]) {
                    "entity" => text(&draft["displayName"]),
                    "assertion" => text(&draft["predicate"]),
                    _ => draft["excerpt"]
                        .as_str()
                        .or_else(|| draft["source"]["uri"].as_str())
                        .unwrap_or_else(|| text(&draft["source"]["sha256"])),
                };
                (
                    m,
                    text(&draft["kind"]),
                    title,
                    &m["actor"],
                    &m["transactionTime"],
                    text(&m["lifecycle"]),
                )
            }
            Table::Pins => (
                value,
                "pin",
                id,
                &value["actor"],
                &value["pinnedAt"],
                "pinned",
            ),
            Table::Assignments => (
                value,
                "assignment",
                text(&value["assignee"]),
                &value["assignedBy"],
                &value["assignedAt"],
                "assigned",
            ),
            Table::Records | Table::Proposals => {
                let r = if table == Table::Proposals {
                    &value["record"]
                } else {
                    value
                };
                (
                    value,
                    text(&r["kind"]),
                    text(&r["title"]),
                    &value["actor"],
                    &value["updatedAt"],
                    text(&value["status"]),
                )
            }
        };
        Self {
            id: id.to_owned(),
            kind: kind.to_owned(),
            title: super::excerpt(if title.is_empty() { id } else { title }, 320),
            actor: text(actor).to_owned(),
            updated_at: text(updated).to_owned(),
            status: status.to_owned(),
            revision: core["revision"].as_u64(),
        }
    }
}

fn contains(value: &Value, query: &str) -> bool {
    match value {
        Value::String(s) => s.to_lowercase().contains(query),
        Value::Array(items) => items.iter().any(|v| contains(v, query)),
        Value::Object(fields) => fields.values().any(|v| contains(v, query)),
        _ => false,
    }
}

impl Page {
    fn read(self, tx: &ReadTransaction) -> Result<Value> {
        let limit = self.limit.unwrap_or(50);
        if !(1..=100).contains(&limit)
            || self.search.len() > 320
            || self.kind.len() > 64
            || self.actor.len() > 256
            || self.status.len() > 64
        {
            return Err(invalid("Invalid page or filter."));
        }
        for id in [self.id.as_ref(), self.related_to.as_ref()]
            .into_iter()
            .flatten()
        {
            contracts::id(id)?;
        }
        let mut rows = Vec::new();
        let mut kinds = BTreeMap::new();
        let mut actors = BTreeSet::new();
        let mut statuses = BTreeSet::new();
        let needle = self.search.trim().to_lowercase();
        visit_rows(tx, self.table.definition(), |id, value| {
            let mut row = Summary::new(self.table, id, &value);
            if matches!(self.table, Table::Pins | Table::Assignments)
                && let Some(r) = tx.get(RECORDS, id)?
                && let Some(title) = r["title"].as_str()
            {
                row.title = super::excerpt(title, 320);
            }
            *kinds.entry(row.kind.clone()).or_insert(0usize) += 1;
            if (!self.kind.is_empty() && self.kind != row.kind)
                || self.id.as_ref().is_some_and(|wanted| id != wanted)
                || self.related_to.as_ref().is_some_and(|target| {
                    !references(self.table, &value)
                        .iter()
                        .any(|(_, id)| id == target)
                })
            {
                return Ok(());
            }
            actors.insert(row.actor.clone());
            statuses.insert(row.status.clone());
            if (!self.actor.is_empty() && self.actor != row.actor)
                || (!self.status.is_empty() && self.status != row.status)
                || (!needle.is_empty()
                    && !id.contains(&needle)
                    && !row.title.to_lowercase().contains(&needle)
                    && !contains(&value, &needle))
            {
                return Ok(());
            }
            rows.push(row);
            Ok(())
        })?;
        let descending = self.descending.unwrap_or(true);
        rows.sort_unstable_by(|a, b| {
            let order = match self.sort {
                Sort::Updated => a.updated_at.cmp(&b.updated_at),
                Sort::Title => a.title.cmp(&b.title),
                Sort::Kind => a.kind.cmp(&b.kind),
                Sort::Actor => a.actor.cmp(&b.actor),
                Sort::Status => a.status.cmp(&b.status),
                Sort::Revision => a.revision.cmp(&b.revision),
                Sort::Id => a.id.cmp(&b.id),
            };
            (if descending { order.reverse() } else { order }).then(a.id.cmp(&b.id))
        });
        let total = rows.len();
        let offset = self.offset.min(total.saturating_sub(1) / limit * limit);
        let end = (offset + limit).min(total);
        Ok(
            json!({"rows":rows[offset..end],"total":total,"offset":offset,"limit":limit,
            "actors":actors,"statuses":statuses,"kinds":kinds}),
        )
    }
}

fn references(table: Table, value: &Value) -> Vec<(&'static str, &str)> {
    let mut refs = Vec::new();
    match table {
        Table::Graph => {
            let draft = &value["draft"];
            if let Some(id) = draft["subject"]["id"].as_str() {
                refs.push(("Subject", id));
            }
            if let Some(id) = draft["object"]["entityRef"]["id"].as_str() {
                refs.push(("Object", id));
            }
            for source in draft["evidence"].as_array().into_iter().flatten() {
                if let Some(id) = source["id"].as_str() {
                    refs.push(("Evidence", id));
                }
            }
        }
        Table::Records | Table::Proposals => {
            let record = if table == Table::Proposals {
                &value["record"]
            } else {
                value
            };
            for reference in record["references"].as_array().into_iter().flatten() {
                if let Some(id) = reference.as_str() {
                    refs.push(("Reference", id));
                }
            }
            if let Some(id) = value["targetId"].as_str() {
                refs.push(("Target", id));
            }
            if let Some(id) = value["receipt"]["receipt"]["record"]["id"].as_str() {
                refs.push(("Saved record", id));
            }
        }
        Table::Assignments | Table::Pins => {
            if let Some(id) = value["recordId"].as_str() {
                refs.push(("Record", id));
            }
        }
    }
    refs
}

fn detail(tx: &ReadTransaction, table: Table, id: &str, revision: Option<u64>) -> Result<Value> {
    contracts::id(id)?;
    let current = tx.get(table.definition(), id)?.ok_or_else(not_found)?;
    let latest = Summary::new(table, id, &current).revision;
    if revision == Some(0) || revision.is_some() && !matches!(table, Table::Records | Table::Graph)
    {
        return Err(invalid("Invalid revision."));
    }
    let historical = revision.is_some() && revision != latest;
    let value = match (table, revision) {
        (Table::Records, Some(rev)) if historical => {
            history(tx, json!({"id":id,"revision":rev}))?["record"].take()
        }
        (Table::Graph, Some(rev)) if historical => serde_json::to_value(
            graph_history::get(tx, id, Some(rev), None)
                .map_err(graph)?
                .ok_or_else(not_found)?,
        )?,
        _ => current,
    };
    let mut links = Vec::new();
    let target = if table == Table::Graph {
        Table::Graph
    } else {
        Table::Records
    };
    let refs = references(table, &value);
    for (relation, key) in refs.iter().take(MAX_LINKS) {
        let record = tx.get(target.definition(), key)?;
        let title = record.as_ref().map(|v| Summary::new(target, key, v).title);
        links.push(
            json!({"table":target.definition().name(),"id":key,"title":title,"relation":relation}),
        );
    }
    let mut context = Value::Null;
    if table == Table::Records && !historical {
        let settings = Settings::load(tx)?;
        context = json!({"archived":settings.archived(&value),"keepsake":settings.keepsake(id),
            "pin":tx.get(PINS,id)?,"assignment":tx.get(ASSIGNMENTS,id)?});
    }
    let mut summary = Summary::new(table, id, &value);
    if matches!(table, Table::Pins | Table::Assignments)
        && let Some(title) = links.first().and_then(|link| link["title"].as_str())
    {
        summary.title = title.into();
    }
    Ok(
        json!({"summary":summary,"valueJson":serde_json::to_string_pretty(&value)?,"links":links,
        "omittedLinks":refs.len().saturating_sub(MAX_LINKS),"context":context,
        "historical":historical,"currentRevision":latest}),
    )
}

fn revisions(tx: &ReadTransaction, table: Table, id: &str) -> Result<Value> {
    contracts::id(id)?;
    match table {
        Table::Records => history(tx, json!({"id":id,"limit":MAX_HISTORY})),
        Table::Graph => {
            let history = tx.open_table(graph_history::HISTORY).map_err(unavailable)?;
            let mut revisions = Vec::new();
            for entry in history
                .range((id, 0)..=(id, u64::MAX))
                .map_err(unavailable)?
                .rev()
                .take(MAX_HISTORY)
            {
                let (_, bytes) = entry.map_err(unavailable)?;
                let row = Summary::new(table, id, &serde_json::from_slice(bytes.value())?);
                revisions.push(
                    json!({"revision":row.revision,"title":row.title,"actor":row.actor,
                    "status":row.status,"committedAt":row.updated_at}),
                );
            }
            let current = revisions.first().ok_or_else(not_found)?["revision"]
                .as_u64()
                .ok_or_else(|| Error::domain("STORE_UNAVAILABLE", "Invalid graph revision."))?;
            Ok(json!({"revisions":revisions,"currentRevision":current,
                "omittedRevisions":current.saturating_sub(revisions.len() as u64)}))
        }
        _ => Err(invalid("This table has no revision history.")),
    }
}
