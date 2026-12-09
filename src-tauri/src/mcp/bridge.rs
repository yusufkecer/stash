//! The local channel between `stash.exe mcp` and the running app.
//!
//! The MCP server writes notes straight into the database (so it works while the app is
//! closed too). When the app is running, it listens on a named pipe that only accepts
//! clients on this computer (no network port); the MCP server uses it to:
//! - ask which notes have unsaved typing in their window (it leaves those alone),
//! - tell it which notes changed, so the Hub, the open note windows and the edge rails
//!   refresh at once (and windows of archived, trashed or deleted notes close),
//! - ask it to open a note's window.
//!
//! Each connection carries one JSON request line and one JSON reply line.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum BridgeRequest {
    /// Which of these notes have unsaved typing in their open window
    Busy { ids: Vec<String> },
    /// These notes changed in the database: refresh (or close) their windows and the Hub
    Changed { ids: Vec<String> },
    /// Open this note's window
    Open { id: String },
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BridgeResponse {
    pub ok: bool,
    #[serde(default)]
    pub busy: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Longest request line the app reads (a few thousand note ids at most)
const MAX_REQUEST_BYTES: u64 = 256 * 1024;

/// One pipe per Windows account: `\\.\pipe\stash-mcp-<user SID>`. Pipe names are shared by
/// the whole machine, so the name comes from the account's SID, read from this process's
/// own token: two accounts never share it (CORP\john and PC\john have different SIDs),
/// and it does not depend on the environment an MCP client passes to `stash.exe mcp`.
pub fn pipe_name() -> String {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(|| {
        let user = account_id().unwrap_or_else(|| {
            // Only if the token cannot be read: the user name is the next best thing
            let user: String = std::env::var("USERNAME")
                .unwrap_or_default()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
                .collect();
            if user.is_empty() { "user".to_string() } else { format!("name-{user}") }
        });
        format!(r"\\.\pipe\stash-mcp-{user}")
    })
    .clone()
}

/// This process's account SID, as hex of its bytes.
#[cfg(windows)]
fn account_id() -> Option<String> {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        GetLengthSid, GetTokenInformation, IsValidSid, TokenUser, TOKEN_QUERY, TOKEN_USER,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    // SAFETY: the token handle is closed before returning; the buffer is sized by the first
    // GetTokenInformation call, 8-byte aligned for TOKEN_USER, and outlives every read of
    // the SID inside it; GetLengthSid is only called on a SID IsValidSid accepted.
    unsafe {
        let mut token: HANDLE = std::mem::zeroed();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let mut len = 0u32;
        GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut len);
        if len == 0 {
            CloseHandle(token);
            return None;
        }
        let mut buf = vec![0u64; (len as usize).div_ceil(8)];
        let ok = GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), len, &mut len);
        CloseHandle(token);
        if ok == 0 {
            return None;
        }
        let user = &*(buf.as_ptr() as *const TOKEN_USER);
        let sid = user.User.Sid;
        if sid.is_null() || IsValidSid(sid) == 0 {
            return None;
        }
        let bytes = std::slice::from_raw_parts(sid as *const u8, GetLengthSid(sid) as usize);
        Some(bytes.iter().map(|b| format!("{b:02x}")).collect())
    }
}

#[cfg(not(windows))]
fn account_id() -> Option<String> {
    None
}

/// Reads one request line and writes the reply line.
fn serve<S: std::io::Read + std::io::Write>(
    stream: S,
    handle: impl FnOnce(BridgeRequest) -> BridgeResponse,
) -> std::io::Result<()> {
    use std::io::{BufRead, BufReader, Read, Write};
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    (&mut reader).take(MAX_REQUEST_BYTES).read_line(&mut line)?;
    let response = match serde_json::from_str::<BridgeRequest>(line.trim()) {
        Ok(request) => handle(request),
        Err(err) => BridgeResponse {
            ok: false,
            busy: Vec::new(),
            error: Some(format!("Bad request: {err}")),
        },
    };
    let mut reply = serde_json::to_string(&response).unwrap_or_else(|_| "{\"ok\":false}".to_string());
    reply.push('\n');
    let stream = reader.get_mut();
    stream.write_all(reply.as_bytes())?;
    stream.flush()
}

/// Sends one request and reads the reply.
fn exchange<S: std::io::Read + std::io::Write>(
    mut stream: S,
    request: &BridgeRequest,
) -> Option<BridgeResponse> {
    use std::io::{BufRead, BufReader, Write};
    let mut line = serde_json::to_string(request).ok()?;
    line.push('\n');
    stream.write_all(line.as_bytes()).ok()?;
    stream.flush().ok()?;
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply).ok()?;
    serde_json::from_str(reply.trim()).ok()
}

/// Why the running app could not be asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkError {
    /// There is no pipe: Stash is not running.
    NotRunning,
    /// There is a pipe but no answer came: Stash runs with other rights (as administrator
    /// while the AI client does not), or it is stuck. Its windows may hold unsaved typing.
    Unreachable(String),
}

/// Connects to the running app's pipe.
#[cfg(windows)]
fn connect() -> Result<std::fs::File, LinkError> {
    const ERROR_FILE_NOT_FOUND: i32 = 2;
    const ERROR_PIPE_BUSY: i32 = 231;
    let name = pipe_name();
    let mut attempts = 0;
    loop {
        match std::fs::OpenOptions::new().read(true).write(true).open(&name) {
            Ok(file) => return Ok(file),
            Err(err) if err.raw_os_error() == Some(ERROR_FILE_NOT_FOUND) => {
                return Err(LinkError::NotRunning)
            }
            // Every instance is serving another request: wait for the next one
            Err(err) if err.raw_os_error() == Some(ERROR_PIPE_BUSY) && attempts < 40 => {
                attempts += 1;
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            Err(err) => return Err(LinkError::Unreachable(err.to_string())),
        }
    }
}

#[cfg(not(windows))]
fn connect() -> Result<std::fs::File, LinkError> {
    Err(LinkError::NotRunning)
}

/// Sends a request to the running app.
pub fn send(request: &BridgeRequest) -> Result<BridgeResponse, LinkError> {
    let file = connect()?;
    exchange(&file, request)
        .ok_or_else(|| LinkError::Unreachable("Stash did not reply".to_string()))
}

// ---------------------------------------------------------------------------------------
// App side
// ---------------------------------------------------------------------------------------

/// Answers a request inside the running app. Refreshing and opening windows happen after
/// the reply, on their own thread, so the MCP server never waits on window work.
fn handle_in_app(app: &tauri::AppHandle, request: BridgeRequest) -> BridgeResponse {
    use tauri::Manager;
    match request {
        BridgeRequest::Busy { ids } => {
            let Some(state) = app.try_state::<crate::state::AppState>() else {
                return BridgeResponse {
                    ok: false,
                    busy: Vec::new(),
                    error: Some("Stash is still starting".to_string()),
                };
            };
            let busy = ids.into_iter().filter(|id| state.is_typing(id)).collect();
            BridgeResponse {
                ok: true,
                busy,
                error: None,
            }
        }
        BridgeRequest::Changed { ids } => {
            let handle = app.clone();
            std::thread::spawn(move || refresh_notes(&handle, &ids));
            BridgeResponse {
                ok: true,
                ..Default::default()
            }
        }
        BridgeRequest::Open { id } => {
            let handle = app.clone();
            std::thread::spawn(move || open_note(&handle, &id));
            BridgeResponse {
                ok: true,
                ..Default::default()
            }
        }
    }
}

/// Shows the database's version of these notes everywhere: note windows reload (a window
/// keeps typing it has not saved, see `mergeServerNote` in NoteApp), windows of notes that
/// were archived, trashed or deleted close, and the Hub and edge rails refresh.
fn refresh_notes(app: &tauri::AppHandle, ids: &[String]) {
    use tauri::Manager;
    let Some(state) = app.try_state::<crate::state::AppState>() else {
        return;
    };
    for id in ids {
        let label = crate::windows::note_window_label(id);
        match state.db.get_note(id) {
            Ok(Some(note)) => {
                if let Some(win) = app.get_webview_window(&label) {
                    if note.is_archived || note.deleted_at.is_some() {
                        let _ = win.close();
                    } else {
                        let title = if note.title.trim().is_empty() {
                            "Stash Note".to_string()
                        } else {
                            note.title.clone()
                        };
                        let _ = win.set_title(&title);
                    }
                }
                crate::windows::emit_note_updated_only(app, &note);
            }
            Ok(None) => {
                if let Some(win) = app.get_webview_window(&label) {
                    let _ = win.close();
                }
            }
            Err(err) => eprintln!("MCP bridge: cannot read note {id}: {err}"),
        }
    }
    crate::windows::emit_notes_changed(app);
}

fn open_note(app: &tauri::AppHandle, id: &str) {
    use tauri::Manager;
    let Some(state) = app.try_state::<crate::state::AppState>() else {
        return;
    };
    state.flush_window_geometry(id);
    let Ok(Some(mut record)) = state.db.get_note(id) else {
        return;
    };
    if record.is_archived || record.deleted_at.is_some() {
        return;
    }
    record.window.is_open = true;
    let _ = state.db.set_window_open(id, true);
    if let Err(err) = crate::windows::open_note_window(app, &record) {
        eprintln!("MCP bridge: cannot open note {id}: {err}");
    }
    crate::windows::emit_note_updated(app, &record);
}

#[cfg(windows)]
mod pipe {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, RawHandle};

    use windows_sys::Win32::Foundation::{GetLastError, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
        PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    };

    /// Creates one instance of the pipe (the first one must not exist yet: then another
    /// program already holds the name). Remote clients are refused.
    pub fn create_instance(name: &str, first: bool) -> Result<std::fs::File, u32> {
        let wide: Vec<u16> = OsStr::new(name).encode_wide().chain(std::iter::once(0)).collect();
        let open_mode = if first {
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE
        } else {
            PIPE_ACCESS_DUPLEX
        };
        // SAFETY: `wide` is a NUL-terminated UTF-16 string that outlives the call; a null
        // security descriptor gives the pipe the default one (this user and the system).
        let handle = unsafe {
            CreateNamedPipeW(
                wide.as_ptr(),
                open_mode,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                64 * 1024,
                64 * 1024,
                0,
                std::ptr::null(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            // SAFETY: reads the calling thread's last error, no other effect
            return Err(unsafe { GetLastError() });
        }
        // SAFETY: the handle is valid and owned by nothing else; the File closes it
        Ok(unsafe { std::fs::File::from_raw_handle(handle as RawHandle) })
    }

    /// Waits for a client to connect to this instance.
    pub fn wait_for_client(pipe: &std::fs::File) -> bool {
        // SAFETY: the handle belongs to `pipe`, which outlives the call; no OVERLAPPED
        let connected = unsafe { ConnectNamedPipe(pipe.as_raw_handle() as _, std::ptr::null_mut()) };
        // A client that connected between creating the instance and this call counts too
        connected != 0 || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED
    }
}

/// Starts listening for the MCP server (Windows only; elsewhere nothing to do).
pub fn start_server(app: tauri::AppHandle) {
    #[cfg(windows)]
    std::thread::spawn(move || {
        let name = pipe_name();
        let mut first = true;
        let mut failures = 0u32;
        loop {
            let instance = match pipe::create_instance(&name, first) {
                Ok(instance) => instance,
                Err(code) => {
                    // Never give up: while Stash runs, a missing pipe would tell the MCP
                    // server that it is closed, and it would skip the typing check.
                    if failures % 60 == 0 {
                        eprintln!("MCP bridge: cannot create {name} (error {code}), retrying");
                    }
                    failures = failures.saturating_add(1);
                    let wait = if failures < 5 { 200 } else { 5_000 };
                    std::thread::sleep(std::time::Duration::from_millis(wait));
                    continue;
                }
            };
            first = false;
            if !pipe::wait_for_client(&instance) {
                continue;
            }
            failures = 0;
            let handle = app.clone();
            std::thread::spawn(move || {
                let _ = serve(&instance, |request| handle_in_app(&handle, request));
                // Waits until the client has read the reply, then the pipe closes
                let _ = instance.sync_all();
            });
        }
    });
    #[cfg(not(windows))]
    let _ = app;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// A two-way stream in memory: reads from `input`, collects writes in `output`.
    struct Duplex {
        input: Cursor<Vec<u8>>,
        output: Vec<u8>,
    }

    impl std::io::Read for Duplex {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            std::io::Read::read(&mut self.input, buf)
        }
    }

    impl std::io::Write for Duplex {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.output.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn requests_travel_as_one_json_line_each_way() {
        let request = BridgeRequest::Busy {
            ids: vec!["a".to_string(), "b".to_string()],
        };
        let line = serde_json::to_string(&request).unwrap();
        assert_eq!(line, r#"{"op":"busy","ids":["a","b"]}"#);

        let mut stream = Duplex {
            input: Cursor::new(format!("{line}\n").into_bytes()),
            output: Vec::new(),
        };
        serve(&mut stream, |req| match req {
            BridgeRequest::Busy { ids } => BridgeResponse {
                ok: true,
                busy: ids.into_iter().filter(|id| id == "b").collect(),
                error: None,
            },
            _ => BridgeResponse::default(),
        })
        .unwrap();
        let reply = String::from_utf8(stream.output.clone()).unwrap();
        assert_eq!(reply, "{\"ok\":true,\"busy\":[\"b\"]}\n");

        // The client side reads that reply back
        let mut client = Duplex {
            input: Cursor::new(reply.into_bytes()),
            output: Vec::new(),
        };
        let parsed = exchange(&mut client, &request).unwrap();
        assert_eq!(parsed.busy, vec!["b".to_string()]);
        assert_eq!(String::from_utf8(client.output).unwrap(), format!("{line}\n"));
    }

    #[test]
    fn a_bad_request_gets_an_error_reply() {
        let mut stream = Duplex {
            input: Cursor::new(b"{\"op\":\"format_disk\"}\n".to_vec()),
            output: Vec::new(),
        };
        serve(&mut stream, |_| BridgeResponse {
            ok: true,
            ..Default::default()
        })
        .unwrap();
        let reply: BridgeResponse =
            serde_json::from_slice(stream.output.trim_ascii_end()).unwrap();
        assert!(!reply.ok);
        assert!(reply.error.is_some());
    }

    #[test]
    fn pipe_name_is_local_and_per_user() {
        let name = pipe_name();
        assert!(name.starts_with(r"\\.\pipe\stash-mcp-"));
        assert!(!name["\\\\.\\pipe\\".len()..].contains('\\'));
        // Pipe names are limited to 256 characters
        assert!(name.len() < 256);
        // The same in every call, whatever the environment says
        assert_eq!(pipe_name(), name);
    }

    #[cfg(windows)]
    #[test]
    fn the_pipe_is_named_after_the_account_not_the_environment() {
        let id = account_id().expect("the process token has a user SID");
        // A SID is at least 8 bytes; its first byte (revision) is 1
        assert!(id.len() >= 16 && id.starts_with("01"), "{id}");
        assert!(id.bytes().all(|b| b.is_ascii_hexdigit()));
        assert!(pipe_name().ends_with(&id));
    }
}
