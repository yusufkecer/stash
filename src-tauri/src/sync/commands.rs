//! The Hub's sync controls. Commands that talk to GitHub run off the main thread.

use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

use super::auth::{self, Poll};
use super::engine::SyncError;
use super::github::{GitHub, RepoInfo};
use super::{
    emit_status, request_now, set_setting, setting, status, SyncRuntime, SyncStatus, KEY_ACCOUNT,
    KEY_DEVICE_NAME, KEY_ENABLED, KEY_INTERVAL, KEY_LAST_ERROR, KEY_LAST_HEAD, KEY_REPO,
};
use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
pub struct LoginCode {
    pub user_code: String,
    pub verification_uri: String,
    pub interval: u64,
    pub expires_in: u64,
}

#[tauri::command]
pub fn sync_get_status(app: AppHandle) -> SyncStatus {
    status(&app)
}

/// Starts "GitHub ile giriş": returns the code to show and opens GitHub's page for it.
#[tauri::command(async)]
pub fn sync_start_login(app: AppHandle) -> Result<LoginCode, String> {
    let runtime = app.state::<SyncRuntime>();
    let code = auth::start_device_flow().map_err(|e| e.to_string())?;
    let shown = LoginCode {
        user_code: code.user_code.clone(),
        verification_uri: code.verification_uri.clone(),
        interval: code.interval,
        expires_in: code.expires_in,
    };
    let _ = app.opener().open_url(code.verification_uri.clone(), None::<&str>);
    *runtime.login.lock().unwrap_or_else(|p| p.into_inner()) = Some(code);
    Ok(shown)
}

/// One sign-in check's answer: `state` is "pending", "done", "expired" or "denied"; while
/// pending, `interval` is how many seconds the Hub waits before asking again.
#[derive(Debug, Clone, Serialize)]
pub struct LoginPoll {
    pub state: &'static str,
    pub interval: u64,
}

impl LoginPoll {
    fn over(state: &'static str) -> LoginPoll {
        LoginPoll { state, interval: 0 }
    }
}

/// Asks GitHub once whether the code was approved. The Hub calls it while the code is
/// shown, waiting the returned `interval` between calls (GitHub raises it with
/// `slow_down` when asked too often, and keeps refusing faster polling).
#[tauri::command(async)]
pub fn sync_poll_login(app: AppHandle) -> Result<LoginPoll, String> {
    let runtime = app.state::<SyncRuntime>();
    let code = runtime
        .login
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
        .ok_or_else(|| "No sign-in in progress".to_string())?;
    let answer = match auth::poll_device_flow(&code.device_code, code.interval) {
        Ok(answer) => answer,
        // No answer this time (the connection dropped): the code is still good, ask again
        Err(SyncError::Network(_)) => {
            return Ok(LoginPoll { state: "pending", interval: code.interval })
        }
        Err(other) => return Err(other.to_string()),
    };
    match answer {
        Poll::Token(token) => {
            auth::save_token(&token)?;
            *runtime.login.lock().unwrap_or_else(|p| p.into_inner()) = None;
            let state = app.state::<AppState>();
            if let Ok(login) = GitHub::new(token).login() {
                set_setting(&state, KEY_ACCOUNT, Some(&login));
            }
            set_setting(&state, KEY_LAST_ERROR, None);
            emit_status(&app);
            // Signed in again after the old token was refused: sync picks up at once
            request_now(&app);
            Ok(LoginPoll::over("done"))
        }
        Poll::Pending { interval } => {
            if let Some(current) = runtime.login.lock().unwrap_or_else(|p| p.into_inner()).as_mut() {
                current.interval = interval;
            }
            Ok(LoginPoll { state: "pending", interval })
        }
        Poll::Expired => {
            *runtime.login.lock().unwrap_or_else(|p| p.into_inner()) = None;
            Ok(LoginPoll::over("expired"))
        }
        Poll::Denied => {
            *runtime.login.lock().unwrap_or_else(|p| p.into_inner()) = None;
            Ok(LoginPoll::over("denied"))
        }
    }
}

#[tauri::command]
pub fn sync_cancel_login(runtime: State<'_, SyncRuntime>) {
    *runtime.login.lock().unwrap_or_else(|p| p.into_inner()) = None;
}

fn api() -> Result<GitHub, String> {
    auth::load_token()
        .map(GitHub::new)
        .ok_or_else(|| "Not signed in to GitHub".to_string())
}

#[tauri::command(async)]
pub fn sync_list_repos() -> Result<Vec<RepoInfo>, String> {
    api()?.list_repos().map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn sync_create_repo(name: String) -> Result<RepoInfo, String> {
    let name = name.trim();
    let valid = !name.is_empty()
        && name.len() <= 100
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.');
    if !valid {
        return Err("Repo adı yalnızca harf, rakam, - _ ve . içerebilir".to_string());
    }
    api()?.create_repo(name).map_err(|e| e.to_string())
}

/// Changes sync settings; a field left out keeps its value. Picking another repo starts
/// its sync afresh (what was synced with the old repo says nothing about the new one).
/// Runs off the main thread: switching repo waits for a cycle still running.
#[tauri::command(async)]
pub fn sync_configure(
    app: AppHandle,
    repo: Option<String>,
    device_name: Option<String>,
    interval_min: Option<u64>,
    enabled: Option<bool>,
) -> Result<SyncStatus, String> {
    let state = app.state::<AppState>();
    if let Some(repo) = repo {
        let repo = repo.trim().to_string();
        let valid = repo.split('/').count() == 2
            && repo.split('/').all(|part| {
                !part.is_empty()
                    && part
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
            });
        if !valid {
            return Err("Repo sahip/ad biçiminde olmalı".to_string());
        }
        if setting(&state, KEY_REPO).as_deref() != Some(repo.as_str()) {
            // A cycle still running against the old repo would write its sync state after
            // this, and the new repo's next cycle would read the old notes as deleted there
            let runtime = app.state::<SyncRuntime>();
            let _cycle = runtime.lock_cycle();
            state.db.clear_sync_bases()?;
            set_setting(&state, KEY_LAST_HEAD, None);
            set_setting(&state, KEY_REPO, Some(&repo));
        }
    }
    if let Some(name) = device_name {
        let name: String = name.trim().chars().take(40).collect();
        set_setting(&state, KEY_DEVICE_NAME, Some(&name));
    }
    if let Some(minutes) = interval_min {
        set_setting(&state, KEY_INTERVAL, Some(&minutes.clamp(1, 120).to_string()));
    }
    if let Some(enabled) = enabled {
        set_setting(&state, KEY_ENABLED, Some(if enabled { "1" } else { "0" }));
        if enabled {
            request_now(&app);
        }
    }
    emit_status(&app);
    Ok(status(&app))
}

#[tauri::command]
pub fn sync_now(app: AppHandle) {
    request_now(&app);
}

/// Signs out of GitHub and turns sync off. The repo and the notes stay as they are.
#[tauri::command]
pub fn sync_sign_out(app: AppHandle, state: State<'_, AppState>) -> Result<SyncStatus, String> {
    auth::forget_token();
    set_setting(&state, KEY_ENABLED, Some("0"));
    set_setting(&state, KEY_ACCOUNT, None);
    set_setting(&state, KEY_LAST_ERROR, None);
    emit_status(&app);
    Ok(status(&app))
}
