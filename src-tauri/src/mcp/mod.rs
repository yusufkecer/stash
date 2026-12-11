//! `stash.exe mcp`: a Model Context Protocol server over stdio, so AI clients (Claude
//! Desktop, Claude Code and others) can read, create, edit, delete and back up notes.
//!
//! It runs in its own process, without a window and without the app's single-instance
//! lock: it opens the same database as the app (SQLite in WAL mode handles both) and,
//! when the app is running, tells it about every change over a local pipe so the Hub and
//! open note windows refresh at once (see `bridge`). The tools are in `tools`.

pub mod bridge;
pub mod tools;

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::db::Database;
use crate::state::AppState;

/// Protocol versions this server speaks, newest first.
const PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "Stash is the user's sticky-notes app. Notes have a title, tags, a color, up to 5 tabs and an optional reminder. \
Read and write note content as Markdown. Underline and colors appear as <u>, <span style=\"color: …\"> and <mark data-color=\"…\"> tags, and a picture stored in a note as a short stash-image: reference: keep them when you rewrite a note and they stay as they were. A value the user copies with one click appears as <span data-type=\"copyable\">; a secret one (a password) as <span data-type=\"copyable\" data-secret=\"true\" data-ref=\"…\">••••••</span>: you never see its value, and it is kept only if you write that span back exactly as it is, data-ref included; a ref works only in the tab it was read from. \
To delete a note, use trash_note (the user can restore it); delete_permanently only works on notes already in the trash. \
Notes the user hid in Stash are matched by title and tags only and their content is left out unless you pass include_hidden_content: do that only when the user asks for that note's content. \
If a change is refused because the user is typing in the note, wait a few seconds and try again. \
An automatic backup is taken before permanent deletes, bulk changes and restores; restore_backup brings notes back from any backup.";

pub struct Server {
    ctx: tools::Context,
}

fn error_response(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

impl Server {
    pub fn new(ctx: tools::Context) -> Self {
        Self { ctx }
    }

    /// Handles one line from the client; returns the reply line, if there is one.
    pub fn handle_line(&self, line: &str) -> Option<String> {
        let line = line.trim();
        if line.is_empty() {
            return None;
        }
        let message: Value = match serde_json::from_str(line) {
            Ok(value) => value,
            Err(err) => {
                return Some(error_response(Value::Null, -32700, &format!("Parse error: {err}")).to_string())
            }
        };
        match message {
            Value::Array(batch) => {
                let replies: Vec<Value> = batch.iter().filter_map(|m| self.handle_message(m)).collect();
                if replies.is_empty() {
                    None
                } else {
                    Some(Value::Array(replies).to_string())
                }
            }
            other => self.handle_message(&other).map(|reply| reply.to_string()),
        }
    }

    fn handle_message(&self, message: &Value) -> Option<Value> {
        let id = message.get("id").cloned();
        let Some(method) = message.get("method").and_then(Value::as_str) else {
            // Replies from the client (this server sends no requests) need no answer
            if message.get("result").is_some() || message.get("error").is_some() {
                return None;
            }
            return Some(error_response(id.unwrap_or(Value::Null), -32600, "Invalid request"));
        };
        // Notifications (no id) get no reply
        let id = id?;
        let params = message.get("params").cloned().unwrap_or(Value::Null);
        let result = match method {
            "initialize" => Ok(self.initialize(&params)),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tools::definitions() })),
            "tools/call" => self.call_tool(&params),
            "resources/list" => Ok(json!({ "resources": [] })),
            "resources/templates/list" => Ok(json!({ "resourceTemplates": [] })),
            "prompts/list" => Ok(json!({ "prompts": [] })),
            _ => Err((-32601, format!("Method not found: {method}"))),
        };
        Some(match result {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err((code, msg)) => error_response(id, code, &msg),
        })
    }

    fn initialize(&self, params: &Value) -> Value {
        let requested = params
            .get("protocolVersion")
            .and_then(Value::as_str)
            .unwrap_or(PROTOCOL_VERSIONS[0]);
        let version = PROTOCOL_VERSIONS
            .iter()
            .find(|v| **v == requested)
            .copied()
            .unwrap_or(PROTOCOL_VERSIONS[0]);
        json!({
            "protocolVersion": version,
            "capabilities": { "tools": { "listChanged": false } },
            "serverInfo": { "name": "stash", "title": "Stash", "version": env!("CARGO_PKG_VERSION") },
            "instructions": INSTRUCTIONS,
        })
    }

    fn call_tool(&self, params: &Value) -> Result<Value, (i64, String)> {
        let name = params
            .get("name")
            .and_then(Value::as_str)
            .ok_or((-32602, "Missing tool name".to_string()))?;
        let empty = json!({});
        let args = match params.get("arguments") {
            None | Some(Value::Null) => &empty,
            Some(value @ Value::Object(_)) => value,
            Some(_) => return Err((-32602, "Tool arguments must be an object".to_string())),
        };
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            tools::call(&self.ctx, name, args)
        }));
        let result = match outcome {
            Ok(None) => return Err((-32602, format!("Unknown tool: {name}"))),
            Ok(Some(result)) => result,
            Err(_) => Err(format!("{name} failed unexpectedly; nothing more is known.")),
        };
        Ok(match result {
            Ok(value) => json!({
                "content": [{
                    "type": "text",
                    "text": serde_json::to_string_pretty(&value).unwrap_or_default()
                }],
                "isError": false
            }),
            Err(message) => json!({
                "content": [{ "type": "text", "text": message }],
                "isError": true
            }),
        })
    }
}

/// `%APPDATA%\Stash`, or the old `%APPDATA%\com.stash.stickynotes` while the app still
/// uses that one (a migration that could not finish), like the app picks it.
fn pick_data_dir(base: &Path) -> PathBuf {
    let stash = base.join("Stash");
    let legacy = base.join("com.stash.stickynotes");
    if !stash.join("stash.db").is_file() && legacy.join("stash.db").is_file() {
        legacy
    } else {
        stash
    }
}

#[cfg(windows)]
fn data_base_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}

#[cfg(not(windows))]
fn data_base_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        home.map(|h| h.join("Library").join("Application Support"))
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| home.map(|h| h.join(".local").join("share")))
    }
}

/// The data folder: `--data-dir <folder>`, then `STASH_DATA_DIR`, then the app's own.
fn resolve_data_dir(args: &[String]) -> Result<PathBuf, String> {
    if let Some(pos) = args.iter().position(|a| a == "--data-dir") {
        return args
            .get(pos + 1)
            .map(PathBuf::from)
            .ok_or_else(|| "--data-dir needs a folder".to_string());
    }
    if let Ok(dir) = std::env::var("STASH_DATA_DIR") {
        if !dir.trim().is_empty() {
            return Ok(PathBuf::from(dir.trim()));
        }
    }
    data_base_dir()
        .map(|base| pick_data_dir(&base))
        .ok_or_else(|| "Cannot find the AppData folder".to_string())
}

/// Runs the server until the client closes stdin; returns the process exit code.
pub fn run_stdio() -> i32 {
    let args: Vec<String> = std::env::args().collect();
    let data_dir = match resolve_data_dir(&args) {
        Ok(dir) => dir,
        Err(err) => {
            eprintln!("stash mcp: {err}");
            return 1;
        }
    };
    let db = match Database::init(&data_dir.join("stash.db")) {
        Ok(db) => db,
        Err(err) => {
            eprintln!("stash mcp: {err}");
            return 1;
        }
    };
    let state = AppState::new(db, data_dir.join("attachments"), data_dir.join("backups"));
    let server = Server::new(tools::Context {
        state,
        link: Box::new(tools::PipeLink),
    });
    eprintln!("Stash MCP server ready ({})", data_dir.display());

    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else {
            break;
        };
        if let Some(reply) = server.handle_line(&line) {
            if writeln!(stdout, "{reply}").is_err() || stdout.flush().is_err() {
                break;
            }
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoApp;

    impl tools::AppLink for NoApp {
        fn busy_notes(&self, _ids: &[String]) -> Result<Vec<String>, String> {
            Ok(Vec::new())
        }
        fn notes_changed(&self, _ids: &[String]) {}
        fn open_note(&self, _id: &str) -> bool {
            false
        }
    }

    fn server() -> (Server, PathBuf) {
        let dir = std::env::temp_dir().join(format!("stash-mcp-srv-{}", uuid::Uuid::new_v4()));
        let db = Database::init(&dir.join("stash.db")).expect("init db");
        let state = AppState::new(db, dir.join("attachments"), dir.join("backups"));
        (
            Server::new(tools::Context {
                state,
                link: Box::new(NoApp),
            }),
            dir,
        )
    }

    fn reply(server: &Server, request: Value) -> Value {
        let line = server
            .handle_line(&request.to_string())
            .expect("a reply");
        assert!(!line.contains('\n'), "one line per message");
        serde_json::from_str(&line).unwrap()
    }

    #[test]
    fn initialize_agrees_on_a_protocol_version_and_offers_tools() {
        let (server, dir) = server();
        let init = reply(
            &server,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
                "protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" }
            }}),
        );
        assert_eq!(init["id"], json!(1));
        assert_eq!(init["result"]["protocolVersion"], json!("2025-03-26"));
        assert!(init["result"]["capabilities"]["tools"].is_object());
        assert_eq!(init["result"]["serverInfo"]["name"], json!("stash"));

        // An unknown version gets the newest one
        let other = reply(
            &server,
            json!({ "jsonrpc": "2.0", "id": 2, "method": "initialize", "params": { "protocolVersion": "1999-01-01" } }),
        );
        assert_eq!(other["result"]["protocolVersion"], json!(PROTOCOL_VERSIONS[0]));

        // The initialized notification gets no reply
        assert!(server
            .handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
            .is_none());
        assert_eq!(reply(&server, json!({ "jsonrpc": "2.0", "id": "p", "method": "ping" }))["result"], json!({}));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn tools_list_and_call_round_trip() {
        let (server, dir) = server();
        let list = reply(&server, json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/list" }));
        let tools = list["result"]["tools"].as_array().unwrap();
        assert!(tools.iter().any(|t| t["name"] == "create_note"));
        assert!(tools.iter().all(|t| t["inputSchema"]["type"] == "object"));

        let created = reply(
            &server,
            json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {
                "name": "create_note", "arguments": { "title": "From AI", "content": "- [ ] check" }
            }}),
        );
        assert_eq!(created["result"]["isError"], json!(false));
        let text = created["result"]["content"][0]["text"].as_str().unwrap();
        let note: Value = serde_json::from_str(text).unwrap();
        assert_eq!(note["title"], json!("From AI"));

        // A tool that refuses answers with isError, not a protocol error
        let refused = reply(
            &server,
            json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {
                "name": "delete_permanently", "arguments": { "note_id": note["id"] }
            }}),
        );
        assert_eq!(refused["result"]["isError"], json!(true));
        assert!(refused["result"]["content"][0]["text"].as_str().unwrap().contains("trash"));

        let unknown = reply(
            &server,
            json!({ "jsonrpc": "2.0", "id": 6, "method": "tools/call", "params": { "name": "nope" } }),
        );
        assert_eq!(unknown["error"]["code"], json!(-32602));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn bad_input_gets_json_rpc_errors() {
        let (server, dir) = server();
        let parse = reply_raw(&server, "{not json");
        assert_eq!(parse["error"]["code"], json!(-32700));
        let missing = reply(&server, json!({ "jsonrpc": "2.0", "id": 7, "method": "nope/nope" }));
        assert_eq!(missing["error"]["code"], json!(-32601));
        assert!(server.handle_line("   ").is_none());

        // A batch gets one array of replies
        let batch = reply_raw(
            &server,
            r#"[{"jsonrpc":"2.0","id":1,"method":"ping"},{"jsonrpc":"2.0","method":"notifications/initialized"}]"#,
        );
        assert_eq!(batch.as_array().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    fn reply_raw(server: &Server, line: &str) -> Value {
        serde_json::from_str(&server.handle_line(line).expect("a reply")).unwrap()
    }

    #[test]
    fn data_dir_follows_the_app() {
        let base = std::env::temp_dir().join(format!("stash-mcp-dir-{}", uuid::Uuid::new_v4()));
        // Fresh: the new folder
        assert_eq!(pick_data_dir(&base), base.join("Stash"));
        // Only the old folder has a database: the app still uses it
        std::fs::create_dir_all(base.join("com.stash.stickynotes")).unwrap();
        std::fs::write(base.join("com.stash.stickynotes").join("stash.db"), b"").unwrap();
        assert_eq!(pick_data_dir(&base), base.join("com.stash.stickynotes"));
        // Once migrated, the new one
        std::fs::create_dir_all(base.join("Stash")).unwrap();
        std::fs::write(base.join("Stash").join("stash.db"), b"").unwrap();
        assert_eq!(pick_data_dir(&base), base.join("Stash"));

        let args = vec!["stash".to_string(), "mcp".to_string(), "--data-dir".to_string(), "D:\\x".to_string()];
        assert_eq!(resolve_data_dir(&args).unwrap(), PathBuf::from("D:\\x"));
        let _ = std::fs::remove_dir_all(base);
    }
}
