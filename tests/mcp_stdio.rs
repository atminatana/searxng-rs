//! Integration test of the stdio MCP transport (`searxng-rs mcp`).
//!
//! In stdio mode stdout IS the JSON-RPC channel: the MCP spec forbids writing
//! anything else there. Log lines on stdout break strict MCP clients, so every
//! line the server prints to stdout must parse as a JSON-RPC message.
//!
//! These tests use either an unregistered engine or a loopback-only fixture.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use serde_json::{json, Value};

const RESPONSE_TIMEOUT: Duration = Duration::from_secs(15);
const NONEXISTENT_ENGINE: &str = "no_such_engine";
/// `debug = true` switches logging to TRACE: maximum log volume for the check.
const DEBUG_CONFIG: &str = "[general]\ndebug = true\n";

struct StdioServer {
    child: Child,
    stdin: ChildStdin,
    stdout_lines: Receiver<String>,
}

impl StdioServer {
    fn start(work_dir: &std::path::Path, config_path: &std::path::Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_searxng-rs"))
            .arg("--config")
            .arg(config_path)
            .arg("mcp")
            // Debug builds write `searxng-rs.log` in their working directory.
            .current_dir(work_dir)
            // Ignore inherited proxy settings for the loopback fixture.
            .env("no_proxy", "127.0.0.1")
            .env("NO_PROXY", "127.0.0.1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn searxng-rs mcp");

        let stdin = child.stdin.take().expect("child stdin");
        let stdout = child.stdout.take().expect("child stdout");
        let (sender, stdout_lines) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    break;
                }
            }
        });

        Self {
            child,
            stdin,
            stdout_lines,
        }
    }

    fn send(&mut self, message: &Value) {
        writeln!(self.stdin, "{message}").expect("write to server stdin");
        self.stdin.flush().expect("flush server stdin");
    }

    /// Read stdout until the response with `id` arrives. Panics on any stdout
    /// line that is not a JSON-RPC message.
    fn receive_response(&self, id: u64) -> Value {
        loop {
            let line = self
                .stdout_lines
                .recv_timeout(RESPONSE_TIMEOUT)
                .unwrap_or_else(|_| panic!("no response with id={id} within {RESPONSE_TIMEOUT:?}"));
            let message: Value = serde_json::from_str(&line)
                .unwrap_or_else(|e| panic!("non-JSON line on MCP stdout ({e}): {line:?}"));
            assert_eq!(message["jsonrpc"], "2.0", "not a JSON-RPC message: {line}");
            if message["id"] == id {
                return message;
            }
        }
    }
}

impl Drop for StdioServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn tool_text(response: &Value) -> &str {
    response["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("tool response without text content: {response}"))
}

#[test]
fn stdio_stdout_carries_only_json_rpc() {
    let work_dir = tempfile::tempdir().expect("temp dir");
    let config_path = work_dir.path().join("searxng-rs.toml");
    std::fs::write(&config_path, DEBUG_CONFIG).expect("write test config");
    let mut server = StdioServer::start(work_dir.path(), &config_path);

    server.send(&json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": {"name": "stdio-test", "version": "1"}
        }
    }));
    let init = server.receive_response(1);
    assert!(
        init["result"]["serverInfo"].is_object(),
        "bad initialize: {init}"
    );

    server.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));

    server.send(&json!({
        "jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": {"name": "engine_status", "arguments": {"engine": "bing"}}
    }));
    let status = server.receive_response(2);
    assert_eq!(tool_text(&status), "bing: enabled (general)");

    server.send(&json!({
        "jsonrpc": "2.0", "id": 3, "method": "tools/call",
        "params": {"name": "search", "arguments": {"query": "rust", "engines": NONEXISTENT_ENGINE}}
    }));
    let search = server.receive_response(3);
    assert_eq!(
        tool_text(&search),
        format!("no results; unknown engine: {NONEXISTENT_ENGINE}")
    );

    let log_path = work_dir.path().join("searxng-rs.log");
    if cfg!(debug_assertions) {
        let log = std::fs::read_to_string(log_path).expect("debug build writes a log file");
        assert!(log.contains("mcp::search"));
    } else {
        assert!(
            !log_path.exists(),
            "release build must not create a log file"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn stdio_search_returns_local_json_result() {
    let work_dir = tempfile::tempdir().expect("temp dir");
    let (fixture, config_path) = common::start_json_fixture(work_dir.path()).await;
    let mut config = std::fs::OpenOptions::new()
        .append(true)
        .open(&config_path)
        .expect("open fixture config");
    writeln!(
        config,
        r#"
[search]
engine_min_interval = 0

[search.suspended_times]
access_denied = 0

[[engines.custom]]
name = "blocked"
type = "json"
enabled = true
search_url = "{}"
"#,
        fixture.url("/blocked")
    )
    .expect("add blocked fixture");
    drop(config);
    let mut server = StdioServer::start(work_dir.path(), &config_path);

    server.send(&json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": {"name": "stdio-search-test", "version": "1"}
        }
    }));
    let init = server.receive_response(1);
    assert!(
        init["result"]["serverInfo"].is_object(),
        "bad initialize: {init}"
    );
    server.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));

    let engines = format!("fixture,blocked,{NONEXISTENT_ENGINE}");
    server.send(&json!({
        "jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": {"name": "search", "arguments": {
            "query": "rust", "engines": engines, "include_diagnostics": true
        }}
    }));
    let response = server.receive_response(2);
    let detailed: Value = serde_json::from_str(tool_text(&response)).expect("JSON search response");
    let results = detailed["results"]
        .as_array()
        .expect("results array in diagnostic object");
    assert_eq!(results.len(), 1, "{response}");
    assert_eq!(results[0]["title"], "Fixture result");
    assert_eq!(results[0]["url"], "https://example.com/result");
    assert_eq!(
        detailed["engine_errors"],
        json!([{"engine": "blocked", "reason": "Access denied"}])
    );
    assert_eq!(detailed["unknown_engines"], json!([NONEXISTENT_ENGINE]));
    assert!(detailed.get("redirect").is_none());

    for (id, arguments) in [
        (3, json!({"query": "rust", "engines": engines})),
        (
            4,
            json!({"query": "rust", "engines": engines, "include_diagnostics": false}),
        ),
    ] {
        server.send(&json!({
            "jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": {"name": "search", "arguments": arguments}
        }));
        let response = server.receive_response(id);
        let legacy: Value = serde_json::from_str(tool_text(&response)).expect("legacy JSON array");
        assert_eq!(legacy, detailed["results"]);
    }

    server.send(&json!({
        "jsonrpc": "2.0", "id": 5, "method": "tools/call",
        "params": {"name": "search", "arguments": {
            "query": "rust", "engines": NONEXISTENT_ENGINE, "include_diagnostics": true
        }}
    }));
    let response = server.receive_response(5);
    let empty: Value = serde_json::from_str(tool_text(&response)).expect("empty diagnostic object");
    assert_eq!(
        empty,
        json!({"results": [], "engine_errors": [], "unknown_engines": [NONEXISTENT_ENGINE]})
    );

    server.send(&json!({
        "jsonrpc": "2.0", "id": 6, "method": "tools/call",
        "params": {"name": "search", "arguments": {"query": "!!ddg rust", "include_diagnostics": true}}
    }));
    let response = server.receive_response(6);
    let redirect: Value =
        serde_json::from_str(tool_text(&response)).expect("redirect diagnostic object");
    assert_eq!(
        redirect,
        json!({
            "results": [], "engine_errors": [], "unknown_engines": [], "redirect": "https://duckduckgo.com/?q=rust"
        })
    );

    server.send(&json!({
        "jsonrpc": "2.0", "id": 7, "method": "tools/call",
        "params": {"name": "search", "arguments": {
            "query": "!! rust", "engines": engines, "include_diagnostics": true
        }}
    }));
    let response = server.receive_response(7);
    let lucky: Value =
        serde_json::from_str(tool_text(&response)).expect("first result diagnostic object");
    assert_eq!(lucky["redirect"], "https://example.com/result");
    assert_eq!(lucky["results"], detailed["results"]);
    assert_eq!(lucky["engine_errors"], detailed["engine_errors"]);
    assert_eq!(lucky["unknown_engines"], detailed["unknown_engines"]);

    server.send(&json!({
        "jsonrpc": "2.0", "id": 8, "method": "tools/call",
        "params": {"name": "search", "arguments": {"query": "!! rust", "engines": engines}}
    }));
    assert_eq!(
        tool_text(&server.receive_response(8)),
        "redirect: https://example.com/result"
    );

    server.send(&json!({
        "jsonrpc": "2.0", "id": 9, "method": "tools/call",
        "params": {"name": "search", "arguments": {
            "query": "rust", "pageno": 0, "include_diagnostics": true
        }}
    }));
    let response = server.receive_response(9);
    assert_eq!(response["error"]["code"], -32602);
}
