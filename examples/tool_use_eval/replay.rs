//! The replay lane: run an authored trajectory over real stdio and record the
//! transcript an agent making those calls would leave.
use super::{
    dataset::Step,
    fixture::{EvalResult, PreparedCase},
    mcp::McpClient,
    scorer::Transcript,
    values::{self, Run},
};
use std::{collections::BTreeMap, path::Path};

/// Run the steps in order, each on the connection of the client it acts as. A step
/// that does not execute as authored ends the run with an error naming the case,
/// the trajectory, the step and the server's actual answer.
pub fn replay(
    prepared: &PreparedCase,
    mother_bin: &Path,
    label: &str,
    steps: &[Step],
    final_answer: &str,
) -> EvalResult<Transcript> {
    let case = &prepared.case;
    let mut run = Run::default();
    let mut connections: BTreeMap<&str, McpClient> = BTreeMap::new();
    let mut transcript = Transcript {
        case_id: case.id.clone(),
        calls: Vec::new(),
        final_answer: final_answer.to_owned(),
        other_calls: Vec::new(),
    };
    for step in steps {
        let at = format!("case {:?} [{label}] step {:?}", case.id, step.id);
        let client = step.actor.as_deref().unwrap_or(&case.client);
        let arguments = values::resolve(&step.arguments, &prepared.names, Some(&mut run))
            .map_err(|error| format!("{at}: {error}"))?;
        if !connections.contains_key(client) {
            let config = prepared
                .config(client)
                .ok_or_else(|| format!("{at}: unknown client {client:?}"))?;
            let connection =
                McpClient::connect(mother_bin, config, prepared.home(), &prepared.model_dir())
                    .map_err(|error| format!("{at}: {error}"))?;
            connections.insert(client, connection);
        }
        let call = connections
            .get_mut(client)
            .ok_or("connection was just stored")?
            .call(&step.tool, &arguments)
            .map_err(|error| format!("{at}: {error}"))?;
        let outcome = call.error_code();
        if outcome != step.expect_error.as_deref() {
            let said = |code: Option<&str>| match code {
                Some(code) => format!("the error {code}"),
                None => "success".to_owned(),
            };
            return Err(format!(
                "{at}: {} as {client} was authored to return {} but returned {}; arguments: {arguments}; actual result: {}",
                step.tool,
                said(step.expect_error.as_deref()),
                said(outcome),
                call.result
            )
            .into());
        }
        run.results.insert(step.id.clone(), call.result.clone());
        if step.actor.is_none() {
            transcript.calls.push(call);
        }
    }
    // Dropping a connection stops its server, which frees the database.
    drop(connections);
    Ok(transcript)
}
