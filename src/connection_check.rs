//! Read-only credential probes, separate from requests made by a real host.
mod screen;

use mother::{
    config::{check_credential_input, check_private_output, data_directory, service_config_paths},
    error::{Error, Result},
    service::{LocalClient, load_service_config},
};
use serde_json::{Value, json};
use std::{
    io::IsTerminal,
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
    time::Instant,
};

fn probe(client: &LocalClient, caps: &Value, report: &mut Value) -> Result<()> {
    report["relationships"] = mother::recall_status::graph_status(caps, None, None);
    report["indexing"] = mother::recall_status::index_status(&caps["semanticIndex"]);
    report["boundedReads"] =
        json!(caps["v1"]["available"] == true && caps["v1"]["explicitReadBudget"] == 1);
    report["hostActivity"] = if caps["bridgeObservations"] == 1 {
        client.call_on_original_instance("local_bridge_activity", &json!({}))?
    } else {
        json!({"available":false})
    };
    report["stage"] = json!("authorized_read");
    let query = json!({"limit":1,"order":"recent","includePersona":false,"includePinned":false,"previewMaxChars":0});
    let result = if caps["v1"]["available"] == true {
        client.call_on_original_instance("mother_get_context", &query)
    } else {
        Err(Error::domain("FORBIDDEN", "No context grant"))
    };
    let records = match result {
        Ok(value) => {
            report["memoryUpdates"] = mother::recall_status::context_status(&value);
            value["records"].as_array().map(Vec::len)
        },
        Err(e) if e.code() == "FORBIDDEN" && caps["garden"]["available"] == true => {
            let args = json!({"version":2,"workspaceId":client.info().workspace_id,"generation":client.info().generation,"requiredExtensions":{},"ids":[],"kinds":[],"limit":1});
            let response = client.call_on_original_instance("mother_garden_query", &args);
            match response {
                Ok(value) => {
                    let matches = value["hits"].as_array().map(Vec::len);
                    report["relationships"] = mother::recall_status::graph_status(caps, None, matches);
                    matches
                },
                Err(error) => {
                    report["relationships"] = mother::recall_status::graph_status(caps, Some(error.code()), None);
                    return Err(error);
                }
            }
        },
        Err(e) => return Err(e),
    }.ok_or_else(|| Error::domain("INVALID_INPUT","Unexpected read response"))?;
    report["probe"] = json!(if records == 0 { "empty" } else { "record" });
    let activity = &report["hostActivity"];
    report["nextStep"] = json!(match activity["lastRead"]["outcome"].as_str() {
        Some("record") => "The bridge prepared a record for the host. Confirm receipt in the host.",
        Some("too_large") => "Ask the host for a smaller page with short previews.",
        Some("failed") => "Retry a bounded read in the host and inspect its tool error.",
        Some("empty") =>
            "The last host query returned no records. Check the search and granted records.",
        _ if activity["available"] == false =>
            "Update the owner and bridge to collect host activity.",
        _ if activity["lastHostRequestAt"].is_string() =>
            "A host request reached the bridge. Ask the host to read one authorized record.",
        _ => "Open the intended host and request a Garden record using this connection.",
    });
    Ok(())
}

#[derive(Clone, Copy)]
enum Selection {
    Explicit,
    Directory,
}

fn check(path: &Path, selection: Selection) -> Value {
    let started = Instant::now();
    let mut report = json!({"checkedAt":chrono::Utc::now(),"stage":"configuration","ownerAuthenticated":false,"probe":null,"hostActivity":null,"relationships":mother::recall_status::graph_status(&Value::Null,None,None)});
    let result: Result<()> = (|| {
        // An explicit input uses the same loader as `mcp --config`. Older hosts
        // can keep their service file outside the private runtime directory.
        // Directory discovery must recheck the parent and reject file aliases.
        match selection {
            Selection::Directory => check_private_output(path)?,
            Selection::Explicit => check_credential_input(path)?,
        }
        let config = load_service_config(path)?;
        report["client"] = json!(config.client_id);
        report["stage"] = json!("owner_connection");
        let (client, caps) = LocalClient::connect_with_capabilities(config)?;
        report["ownerAuthenticated"] = json!(true);
        report["stage"] = json!("host_activity");
        probe(&client, &caps, &mut report)?;
        report["stage"] = json!("complete");
        Ok(())
    })();
    if let Err(e) = result {
        if report["stage"] == "owner_connection" {
            report["relationships"] =
                mother::recall_status::graph_status(&Value::Null, Some(e.code()), None);
        }
        report["error"] = json!(e.code());
        report["nextStep"] = json!(match (report["stage"].as_str(), e.code()) {
            (_, "MIGRATION_FENCED") =>
                "Inspect the owner-private directory permissions and any active cutover fence.",
            (Some("configuration"), _) =>
                "Select the owner-issued service configuration for this host.",
            (_, "OWNER_BUSY") => "The owner is busy. Wait a moment and check again.",
            (_, "OWNER_CHANGED" | "RESTART_REQUIRED") =>
                "The owner restarted during this check. Refresh the connection report.",
            (_, "UNAUTHORIZED" | "FORBIDDEN") =>
                "Check the credential, its read grant and owner-private paths.",
            (_, "GENERATION_MISMATCH" | "WORKSPACE_MISMATCH") =>
                "Bind this host to the current workspace and owner endpoint.",
            (_, "CONTEXT_PATH_UNAVAILABLE" | "CONVERSATION_REQUIRED") =>
                "Check the active conversation and its selected memory context.",
            (Some("host_activity"), _) =>
                "Host observations could not be read. Check the running owner version.",
            (Some("owner_connection"), _) =>
                "Check that the owner service is running at the configured endpoint.",
            _ => "Inspect the authorized read error and retry the connection check.",
        });
    }
    report["elapsedMs"] = json!(started.elapsed().as_millis());
    report
}

fn print_report(report: &Value, success: bool) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(report)?);
    if success {
        Ok(())
    } else {
        Err(Error::domain(
            "CONNECTION_CHECK_FAILED",
            "See the reported stage and next step.",
        ))
    }
}

pub(crate) fn run(path: &Path) -> Result<()> {
    let report = check(path, Selection::Explicit);
    print_report(&report, report["stage"] == "complete")
}

#[derive(clap::Args, Debug)]
pub(crate) struct Connections {
    /// Private folder of *.service.json files. Defaults to native-runtime in the data directory.
    #[arg(long, conflicts_with = "config")]
    dir: Option<PathBuf>,
    /// Use only these service credentials, in order. Repeat for multiple agents.
    #[arg(long)]
    config: Vec<PathBuf>,
    /// Print a single JSON report even on a terminal.
    #[arg(long)]
    json: bool,
}

impl Connections {
    fn paths(self) -> Result<(Vec<PathBuf>, Selection)> {
        if !self.config.is_empty() {
            return Ok((self.config, Selection::Explicit));
        }
        let dir = match self.dir {
            Some(dir) => std::path::absolute(dir)?,
            None => data_directory()?.join("native-runtime"),
        };
        let paths = service_config_paths(&dir)?;
        if paths.is_empty() {
            return Err(Error::domain(
                "CONFIGURATION",
                "No *.service.json credentials found. Select each private service file with --config.",
            ));
        }
        Ok((paths, Selection::Directory))
    }
}

/// Limit each batch to two concurrent probes to leave capacity for host traffic.
fn start_checks(paths: &[PathBuf], selection: Selection) -> Result<mpsc::Receiver<(usize, Value)>> {
    const WORKERS: usize = 2;
    let (tx, rx) = mpsc::channel();
    for worker in 0..WORKERS.min(paths.len()) {
        let tx = tx.clone();
        let jobs: Vec<_> = paths
            .iter()
            .cloned()
            .enumerate()
            .skip(worker)
            .step_by(WORKERS)
            .collect();
        thread::Builder::new().spawn(move || {
            for (index, path) in jobs {
                let mut report = check(&path, selection);
                report["slot"] = json!(index + 1);
                if tx.send((index, report)).is_err() {
                    break;
                }
            }
        })?;
    }
    Ok(rx)
}

pub(crate) fn connections(args: Connections) -> Result<()> {
    let interactive =
        !args.json && std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    let (paths, selection) = args.paths()?;
    if interactive {
        return screen::run(&paths, selection);
    }
    let mut rows = vec![Value::Null; paths.len()];
    for (index, row) in start_checks(&paths, selection)? {
        rows[index] = row;
    }
    let ready = rows.iter().filter(|row| row["stage"] == "complete").count();
    print_report(
        &json!({"total":rows.len(),"ready":ready,"connections":rows}),
        ready == rows.len(),
    )
}
