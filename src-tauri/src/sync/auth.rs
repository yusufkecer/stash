//! "GitHub ile giriş": GitHub's device flow. Stash asks GitHub for a short code, the user
//! enters it on github.com/login/device and approves, and Stash, asking every few
//! seconds meanwhile, receives a token. The token is kept in Windows' Credential Manager,
//! never in the notes database or its backups.

use serde_json::Value;

use super::engine::SyncError;
use super::github::agent;

/// The OAuth App's client id. Public by design (the device flow has no secret); it can
/// be set at build time with `STASH_GITHUB_CLIENT_ID`.
const BUILT_IN_CLIENT_ID: &str = "";

pub fn client_id() -> Option<&'static str> {
    option_env!("STASH_GITHUB_CLIENT_ID")
        .filter(|id| !id.trim().is_empty())
        .or(Some(BUILT_IN_CLIENT_ID).filter(|id| !id.trim().is_empty()))
}

const CREDENTIAL_SERVICE: &str = "Stash";
const CREDENTIAL_USER: &str = "github-sync";

#[derive(Debug, Clone, serde::Serialize)]
pub struct DeviceCode {
    #[serde(skip_serializing)]
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
}

/// What asking for the token once gave.
#[derive(Debug, Clone, PartialEq)]
pub enum Poll {
    Token(String),
    /// Not approved yet: ask again after `interval` seconds (GitHub may ask to slow down).
    Pending { interval: u64 },
    Expired,
    Denied,
}

fn post_form(url: &str, form: &[(&str, &str)]) -> Result<Value, SyncError> {
    match agent().post(url).set("Accept", "application/json").send_form(form) {
        Ok(response) => response
            .into_json::<Value>()
            .map_err(|e| SyncError::Network(e.to_string())),
        Err(ureq::Error::Status(code, _)) => Err(SyncError::Other(format!("GitHub {code}"))),
        Err(ureq::Error::Transport(transport)) => Err(SyncError::Network(transport.to_string())),
    }
}

fn text(value: &Value, key: &str) -> String {
    value.get(key).and_then(|v| v.as_str()).unwrap_or_default().to_string()
}

fn number(value: &Value, key: &str, fallback: u64) -> u64 {
    value.get(key).and_then(|v| v.as_u64()).unwrap_or(fallback)
}

/// Starts a sign-in: the code to show the user and where they enter it.
pub fn start_device_flow() -> Result<DeviceCode, SyncError> {
    let client_id = client_id()
        .ok_or_else(|| SyncError::Other("GitHub sign-in is not set up in this build".to_string()))?;
    let answer = post_form(
        "https://github.com/login/device/code",
        &[("client_id", client_id), ("scope", "repo")],
    )?;
    if let Some(error) = answer.get("error").and_then(|e| e.as_str()) {
        return Err(SyncError::Other(format!("GitHub refused the sign-in: {error}")));
    }
    let code = DeviceCode {
        device_code: text(&answer, "device_code"),
        user_code: text(&answer, "user_code"),
        verification_uri: {
            let uri = text(&answer, "verification_uri");
            if uri.is_empty() { "https://github.com/login/device".to_string() } else { uri }
        },
        expires_in: number(&answer, "expires_in", 900),
        interval: number(&answer, "interval", 5).max(1),
    };
    if code.device_code.is_empty() || code.user_code.is_empty() {
        return Err(SyncError::Other("GitHub gave no sign-in code".to_string()));
    }
    Ok(code)
}

/// Reads GitHub's answer to one token request.
pub fn read_poll_answer(answer: &Value, interval: u64) -> Result<Poll, SyncError> {
    let token = text(answer, "access_token");
    if !token.is_empty() {
        return Ok(Poll::Token(token));
    }
    match answer.get("error").and_then(|e| e.as_str()).unwrap_or("") {
        "authorization_pending" => Ok(Poll::Pending { interval }),
        "slow_down" => Ok(Poll::Pending { interval: number(answer, "interval", interval + 5) }),
        "expired_token" => Ok(Poll::Expired),
        "access_denied" => Ok(Poll::Denied),
        other => Err(SyncError::Other(format!("GitHub sign-in failed: {other}"))),
    }
}

/// Asks once whether the user approved the code yet.
pub fn poll_device_flow(device_code: &str, interval: u64) -> Result<Poll, SyncError> {
    let client_id = client_id()
        .ok_or_else(|| SyncError::Other("GitHub sign-in is not set up in this build".to_string()))?;
    let answer = post_form(
        "https://github.com/login/oauth/access_token",
        &[
            ("client_id", client_id),
            ("device_code", device_code),
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
        ],
    )?;
    read_poll_answer(&answer, interval)
}

fn entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new(CREDENTIAL_SERVICE, CREDENTIAL_USER).map_err(|e| e.to_string())
}

pub fn save_token(token: &str) -> Result<(), String> {
    entry()?.set_password(token).map_err(|e| e.to_string())
}

pub fn load_token() -> Option<String> {
    entry()
        .ok()?
        .get_password()
        .ok()
        .filter(|token| !token.trim().is_empty())
}

pub fn forget_token() {
    if let Ok(entry) = entry() {
        let _ = entry.delete_credential();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_every_answer_github_gives_while_waiting() {
        assert_eq!(
            read_poll_answer(&json!({ "access_token": "gho_x", "token_type": "bearer" }), 5),
            Ok(Poll::Token("gho_x".to_string()))
        );
        assert_eq!(
            read_poll_answer(&json!({ "error": "authorization_pending" }), 5),
            Ok(Poll::Pending { interval: 5 })
        );
        assert_eq!(
            read_poll_answer(&json!({ "error": "slow_down", "interval": 10 }), 5),
            Ok(Poll::Pending { interval: 10 })
        );
        assert_eq!(read_poll_answer(&json!({ "error": "expired_token" }), 5), Ok(Poll::Expired));
        assert_eq!(read_poll_answer(&json!({ "error": "access_denied" }), 5), Ok(Poll::Denied));
        assert!(read_poll_answer(&json!({ "error": "unsupported_grant_type" }), 5).is_err());
    }
}
