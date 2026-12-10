//! Minimal MCP server over stdio (newline-delimited JSON-RPC 2.0), no SDK.
//! Tools: `record`, `minimize` and `check`. `check` returns `done: true` only when every case is identical,
//! which is the stop criterion an agent can rely on.

use crate::{check, config::Config};
use anyhow::Result;
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

pub fn serve(default_config: &Path) -> Result<()> {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let msg: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                write_json(
                    &mut out,
                    &error(Value::Null, -32700, &format!("parse error: {e}")),
                )?;
                continue;
            }
        };
        if let Some(resp) = handle(&msg, default_config) {
            write_json(&mut out, &resp)?;
        }
    }
    Ok(())
}

fn write_json(out: &mut impl Write, v: &Value) -> Result<()> {
    serde_json::to_writer(&mut *out, v)?;
    out.write_all(b"\n")?;
    out.flush()?;
    Ok(())
}

fn error(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// None for notifications (no id): they get no response.
pub fn handle(msg: &Value, default_config: &Path) -> Option<Value> {
    if msg.is_array() {
        return Some(error(Value::Null, -32600, "batches are not supported"));
    }
    let id = msg.get("id").cloned()?;
    // No `method`: a response to something we never sent. Ignore it.
    let method = msg.get("method").and_then(Value::as_str)?;
    let result = match method {
        "initialize" => json!({
            "protocolVersion": if matches!(
                msg["params"]["protocolVersion"].as_str(),
                Some("2024-11-05")
            ) {
                "2024-11-05"
            } else {
                "2025-03-26"
            },
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "tests-decide", "version": env!("CARGO_PKG_VERSION")},
            "instructions": "Call `check` after every change to the rewrite. You are done only when it returns done=true. Never edit the recording or the config to make it pass."
        }),
        "ping" => json!({}),
        "tools/list" => json!({"tools": [tool("record",
            "Run the ORIGINAL on every case and save what it did. Do this once, before porting. Runs in locked mode: it fails if the comparison config changed since the lock was written.",
        ), tool("minimize",
            "Shrink the first failing case (or `case`) to the smallest input that still makes the rewrite differ from the original. Runs both programs live. Use it when a check failure is hard to read.",
        ), tool("check",
            "Replay every recorded case on the REWRITE and diff stdout, stderr, exit code (and the output file if configured) as configured. Returns done=true only if every case is identical; otherwise lists the first differing cases with the first differing byte.",
        )]}),
        "tools/call" => {
            let name = msg["params"]["name"].as_str().unwrap_or("");
            let cfg_path = msg["params"]["arguments"]["config"]
                .as_str()
                .map(PathBuf::from)
                .unwrap_or_else(|| default_config.to_path_buf());
            let show = msg["params"]["arguments"]["show"].as_u64().unwrap_or(5) as usize;
            match call(name, &cfg_path, show, &msg["params"]["arguments"]) {
                Ok(v) => {
                    json!({"content": [{"type": "text", "text": serde_json::to_string_pretty(&v).unwrap()}], "isError": false})
                }
                Err(e) => {
                    json!({"content": [{"type": "text", "text": format!("error: {e:#}")}], "isError": true})
                }
            }
        }
        _ => return Some(error(id, -32601, &format!("method not found: {method}"))),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

fn tool(name: &str, description: &str) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {"type": "object", "properties": {
            "config": {"type": "string", "description": "Path to tests-decide.toml (default: ./tests-decide.toml)"},
            "show": {"type": "integer", "description": "How many differing cases to list (check only, default 5)"},
            "case": {"type": "integer", "description": "Recorded case index to shrink (minimize only; default: first failing)"},
            "max_runs": {"type": "integer", "description": "Run budget (minimize only, default 300)"},
            "min_bytes": {"type": "integer", "description": "Smallest input to try (minimize only, default 0; use 1 to skip the empty input)"}
        }}
    })
}

fn call(name: &str, cfg_path: &Path, show: usize, msg_args: &Value) -> Result<Value> {
    let (cfg, root) = load(cfg_path)?;
    match name {
        "record" => {
            let n = crate::record(&cfg, &root, true, true, |_, _, _| {})?;
            Ok(
                json!({"recorded": n.recorded, "timed_out_on_original": n.timeouts, "unstable_on_rerun": n.unstable}),
            )
        }
        "minimize" => {
            let case = msg_args["case"].as_u64().map(|c| c as usize);
            let max_runs = msg_args["max_runs"].as_u64().unwrap_or(300) as usize;
            let m = check::minimize(
                &cfg,
                &root,
                case,
                max_runs,
                msg_args["min_bytes"].as_u64().unwrap_or(0) as usize,
            )?;
            Ok(json!(m))
        }
        "check" => {
            let r = check::run_check(&cfg, &root, |_, _| {})?;
            Ok(json!({
                "done": r.passed(),
                "total": r.total,
                "identical": r.identical,
                "differing": r.differing,
                "compared": r.compared,
                "failures": r.failures.iter().take(show).collect::<Vec<_>>(),
                "next_step": if r.passed() { "Every recorded case is identical. You can stop." }
                    else { "Fix the cause in the rewrite, then call check again. Do not edit the recording or the config." },
            }))
        }
        other => anyhow::bail!("unknown tool {other:?}"),
    }
}

fn load(path: &Path) -> Result<(Config, PathBuf)> {
    crate::load(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_tools_and_ignores_notifications() {
        let p = Path::new("tests-decide.toml");
        let r = handle(&json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}), p).unwrap();
        let names: Vec<_> = r["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["record", "minimize", "check"]);
        assert!(
            handle(
                &json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
                p
            )
            .is_none()
        );
        let r = handle(&json!({"jsonrpc":"2.0","id":2,"method":"nope"}), p).unwrap();
        assert_eq!(r["error"]["code"], -32601);
    }
}
