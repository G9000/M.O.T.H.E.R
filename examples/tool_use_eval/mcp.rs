//! A minimal MCP client over the stdio of `mother mcp --config <file>`.
use super::{fixture::EvalResult, scorer::Call};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

/// A reply normally takes milliseconds. On a busy machine the first reply of a
/// test process has been seen to take about half a minute (cause not established),
/// so the limit is generous.
const REPLY_LIMIT: Duration = Duration::from_secs(120);

pub struct McpClient {
    child: Child,
    stdin: Option<ChildStdin>,
    responses: mpsc::Receiver<Value>,
    reader: Option<thread::JoinHandle<()>>,
    next_id: u64,
    stderr: PathBuf,
}

impl McpClient {
    /// Start the server for one private configuration, with `home` as its working
    /// directory. The evaluation passes a model directory that does not exist, so
    /// search reports its literal fallback.
    pub fn connect(
        mother_bin: &Path,
        config: &Path,
        home: &Path,
        model_dir: &Path,
    ) -> EvalResult<Self> {
        let stderr = home.join(format!(
            "{}.stderr.log",
            config.file_stem().unwrap_or_default().to_string_lossy()
        ));
        let mut child = Command::new(mother_bin)
            .arg("mcp")
            .arg("--config")
            .arg(config)
            .env("MOTHER_HOME", home)
            .env("MOTHER_MODEL_DIR", model_dir)
            .current_dir(home)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(std::fs::File::create(&stderr)?)
            .spawn()
            .map_err(|e| format!("cannot start {}: {e}", mother_bin.display()))?;
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().ok_or("MCP server has no stdout")?;
        let (tx, responses) = mpsc::channel();
        let reader = thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                let Ok(value) = serde_json::from_str(&line) else {
                    break;
                };
                if tx.send(value).is_err() {
                    break;
                }
            }
        });
        let mut client = Self {
            child,
            stdin,
            responses,
            reader: Some(reader),
            next_id: 0,
            stderr,
        };
        let initialized = client.rpc(
            "initialize",
            json!({
                "protocolVersion":"2025-06-18","capabilities":{},
                "clientInfo":{"name":"mother-tool-use-eval","version":"1.0.0"}
            }),
        )?;
        if initialized["result"]["serverInfo"]["name"] != "mother-garden" {
            return Err(format!("unexpected MCP initialize reply: {initialized}").into());
        }
        client.send(&json!({"jsonrpc":"2.0","method":"notifications/initialized"}))?;
        Ok(client)
    }

    fn send(&mut self, value: &Value) -> EvalResult<()> {
        let stdin = self.stdin.as_mut().ok_or("MCP server stdin is closed")?;
        writeln!(stdin, "{value}")?;
        stdin.flush()?;
        Ok(())
    }

    /// Send a request and wait for its whole reply message (`result` or `error`).
    fn rpc(&mut self, method: &str, params: Value) -> EvalResult<Value> {
        self.next_id += 1;
        let id = self.next_id;
        let sent = self.send(&json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}));
        let deadline = Instant::now() + REPLY_LIMIT;
        while sent.is_ok() {
            let wait = deadline.saturating_duration_since(Instant::now());
            match self.responses.recv_timeout(wait) {
                Ok(message) if message["id"] == id => return Ok(message),
                Ok(_) => {}
                Err(_) => break,
            }
        }
        let ended = match self.child.try_wait() {
            Ok(Some(status)) => format!("the server exited with {status}"),
            _ => format!(
                "the server is still running after {} s",
                REPLY_LIMIT.as_secs()
            ),
        };
        let log = std::fs::read_to_string(&self.stderr).unwrap_or_default();
        Err(format!(
            "no MCP reply to {method}: {ended}; its stderr: {}",
            log.trim()
        )
        .into())
    }

    /// The server's advertised tools, across pages.
    pub fn list_tools(&mut self) -> EvalResult<Vec<Value>> {
        let mut tools = Vec::new();
        let mut cursor: Option<Value> = None;
        loop {
            let params = cursor.take().map_or(json!({}), |c| json!({"cursor":c}));
            let reply = self.rpc("tools/list", params)?;
            let page = reply["result"]["tools"]
                .as_array()
                .ok_or_else(|| format!("unexpected tools/list reply: {reply}"))?;
            tools.extend(page.iter().cloned());
            match &reply["result"]["nextCursor"] {
                Value::Null => return Ok(tools),
                next => cursor = Some(next.clone()),
            }
        }
    }

    /// Call one tool. A tool error and a protocol error both come back as an
    /// errored call, so a transcript can hold them.
    pub fn call(&mut self, tool: &str, arguments: &Value) -> EvalResult<Call> {
        let reply = self.rpc("tools/call", json!({"name":tool,"arguments":arguments}))?;
        let (is_error, result) = match reply.get("error") {
            Some(error) => (
                true,
                json!({"error":{"code":"PROTOCOL_ERROR","message":error["message"],"jsonRpcCode":error["code"]}}),
            ),
            None => (
                reply["result"]["isError"] == true,
                reply["result"]["structuredContent"].clone(),
            ),
        };
        Ok(Call {
            tool: tool.to_owned(),
            arguments: arguments.clone(),
            is_error,
            result,
        })
    }
}

impl Drop for McpClient {
    /// Close stdin so the server ends its session, then make sure it is gone: the
    /// database must be free before the evaluator opens it for the end state.
    fn drop(&mut self) {
        drop(self.stdin.take());
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline && matches!(self.child.try_wait(), Ok(None)) {
            thread::sleep(Duration::from_millis(5));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

/// The deliberately absent model directory of a case.
pub fn missing_model_dir(home: &Path) -> PathBuf {
    home.join("missing-model")
}
