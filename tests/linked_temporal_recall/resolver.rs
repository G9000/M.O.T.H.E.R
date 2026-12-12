//! Test adapter for the two-part scripted question. All retrieval is native.
use super::{GENERATION, WORKSPACE};
pub use mother::garden::linked_recall::{Citation, Stop};
use mother::{
    contracts::Auth,
    garden::{
        contracts::ExternalReference,
        linked_recall::{Question, Relation},
        store::GardenStore,
    },
};

#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub valid_at: String,
    pub known_at: Option<String>,
    pub sister_sources: Vec<Citation>,
    pub employers: Vec<Citation>,
}

pub fn resolve(
    store: &GardenStore,
    auth: &Auth,
    speaker: &ExternalReference,
    valid_at: &str,
    known_at: Option<&str>,
    work: usize,
    after_part: &mut dyn FnMut(),
) -> Result<Answer, Stop> {
    let query = Question {
        workspace_id: WORKSPACE,
        generation: GENERATION,
        anchor: speaker,
        path: &[Relation::Personal("sister"), Relation::WorksAt],
        valid_at,
        known_at,
        max_work: work,
        max_bytes: 32_768,
    };
    let result = store.linked_recall_observed(auth, &query, after_part)?;
    let [sister_sources, employers] = result.parts.try_into().unwrap();
    Ok(Answer {
        valid_at: result.valid_at,
        known_at: result.known_at,
        sister_sources,
        employers,
    })
}
