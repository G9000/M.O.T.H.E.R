//! Attribute prose and evidence across both reviewed and automatic tag edits.
use super::super::{
    PROPOSALS, Result, V1_META, Value, View, contracts, inbox, integer, invalid, put, string,
};
use redb::WriteTransaction;
use serde_json::json;
use std::borrow::Cow;
use std::collections::HashMap;

fn key(id: &str, revision: u64) -> String {
    format!("gardeningText/{id}/{revision}")
}

fn stamp(r: &Value) -> Value {
    json!({"id":r["id"],"revision":r["revision"],"actor":r["actor"],"updatedAt":r["updatedAt"]})
}

fn resolve<'a>(tx: &impl View, r: &'a Value) -> Result<Cow<'a, Value>> {
    if let Some((id, revision)) = r["id"].as_str().zip(r["revision"].as_u64())
        && revision > 1
        && let Some(origin) = tx.get(V1_META, &key(id, revision))?
    {
        if origin["id"] != id || integer(&origin, "revision", 1, revision - 1).is_err() {
            return Err(invalid("Invalid original writing revision."));
        }
        return Ok(Cow::Owned(origin));
    }
    Ok(Cow::Borrowed(r))
}

pub(in super::super) struct Provenance {
    pub revision: u64,
    pub written_at: Value,
    pub writer: Value,
    pub review: &'static str,
    pub attribution: Value,
}

struct Approval {
    prior_text: Option<Value>,
    proposer: Value,
    source: Value,
}

#[derive(Default)]
pub(in super::super) struct History {
    approvals: Option<HashMap<(String, u64), Approval>>,
}

impl History {
    fn approval(&mut self, tx: &impl View, id: &str, revision: u64) -> Result<Option<&Approval>> {
        if self.approvals.is_none() {
            let mut approvals = HashMap::new();
            for p in tx.values(PROPOSALS)? {
                let written = &p["receipt"]["receipt"]["record"];
                if p["status"] != "saved" || written["actor"] != inbox::OWNER_ACTOR {
                    continue;
                }
                let id = string(written, "id")?;
                let rev = integer(written, "revision", 1, 9_007_199_254_740_991)?;
                let prior = &p["before"];
                let only_tags = prior["id"] == id
                    && prior["revision"].as_u64() == rev.checked_sub(1)
                    && crate::tags::only_change(prior, written);
                approvals.insert(
                    (id.to_owned(), rev),
                    Approval {
                        prior_text: only_tags.then(|| stamp(prior)),
                        proposer: p["actor"].clone(),
                        source: p["source"].clone(),
                    },
                );
            }
            self.approvals = Some(approvals);
        }
        Ok(self
            .approvals
            .as_ref()
            .and_then(|a| a.get(&(id.to_owned(), revision))))
    }

    pub(in super::super) fn author(
        &mut self,
        tx: &impl View,
        record: &Value,
    ) -> Result<Provenance> {
        let id = string(record, "id")?;
        let mut original = stamp(resolve(tx, record)?.as_ref());
        let mut review = "unknown";
        let mut attribution = Value::Null;
        let writer = loop {
            if original["actor"] != inbox::OWNER_ACTOR {
                break original["actor"].clone();
            }
            review = "reviewed";
            let revision = integer(&original, "revision", 1, 9_007_199_254_740_991)?;
            let Some(approval) = self.approval(tx, id, revision)? else {
                break Value::Null;
            };
            let Some(previous) = &approval.prior_text else {
                attribution = approval.source.clone();
                break approval.proposer.clone();
            };
            original = resolve(tx, previous)?.into_owned();
        };
        Ok(Provenance {
            revision: integer(&original, "revision", 1, 9_007_199_254_740_991)?,
            written_at: original["updatedAt"].clone(),
            writer,
            review,
            attribution,
        })
    }
}

pub(in super::super) fn carry(
    tx: &WriteTransaction,
    previous: &Value,
    current: &Value,
) -> Result<()> {
    if !crate::tags::only_change(previous, current) {
        return Err(invalid("Gardening cannot change the original account."));
    }
    let target = key(
        string(current, "id")?,
        integer(current, "revision", 2, 9_007_199_254_740_991)?,
    );
    if tx.get(V1_META, &target)?.is_some() {
        return Err(super::super::reused());
    }
    put(
        tx,
        V1_META,
        &target,
        &stamp(resolve(tx, previous)?.as_ref()),
    )
}

pub(super) fn verify(
    tx: &impl View,
    r: &Value,
    previous_actor: &str,
    previous_at: &str,
) -> Result<()> {
    contracts::timestamp(previous_at)?;
    let id = string(r, "id")?;
    let revision = integer(r, "revision", 2, 9_007_199_254_740_991)?;
    let previous =
        json!({"id":id,"revision":revision-1,"actor":previous_actor,"updatedAt":previous_at});
    if tx.get(V1_META, &key(id, revision))? != Some(stamp(resolve(tx, &previous)?.as_ref())) {
        return Err(invalid(
            "Gardening attribution disagrees with the previous revision.",
        ));
    }
    Ok(())
}
