//! The sync repo on GitHub, through its REST API (no git needed on the computer).
//! Reading: the branch, its commit, the commit's file tree, single files. Writing: all of
//! a cycle's files as one commit (blobs, a tree on top of the previous one, a commit, then
//! the branch moved to it without forcing: if someone else committed meanwhile, GitHub
//! refuses and the cycle starts over).

use std::collections::HashMap;
use std::time::Duration;

use base64::Engine;
use serde::Deserialize;
use serde_json::{json, Value};

use super::engine::{FileChange, RemoteHead, RemoteStore, SyncError, FORMAT_FILE};

const API: &str = "https://api.github.com";
/// Limits for each step of a request, never for the whole of it: uploading or downloading
/// a 20 MB image can take minutes on a slow line, and must not be cut off.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
/// Longest wait for the next bytes to arrive or be accepted.
const IO_TIMEOUT: Duration = Duration::from_secs(60);

pub fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(CONNECT_TIMEOUT)
        .timeout_read(IO_TIMEOUT)
        .timeout_write(IO_TIMEOUT)
        .user_agent(concat!("Stash/", env!("CARGO_PKG_VERSION")))
        .build()
}

/// A failed request: GitHub's answer code and message, or no answer at all.
#[derive(Debug)]
pub enum ApiError {
    Status { code: u16, message: String, rate_limited: bool },
    Transport(String),
}

impl ApiError {
    fn from_ureq(error: ureq::Error) -> ApiError {
        match error {
            ureq::Error::Status(code, response) => {
                let rate_limited = response.header("x-ratelimit-remaining") == Some("0");
                let message = response
                    .into_json::<Value>()
                    .ok()
                    .and_then(|body| body.get("message").and_then(|m| m.as_str()).map(str::to_string))
                    .unwrap_or_default();
                ApiError::Status { code, message, rate_limited }
            }
            ureq::Error::Transport(transport) => ApiError::Transport(transport.to_string()),
        }
    }

    pub fn code(&self) -> Option<u16> {
        match self {
            ApiError::Status { code, .. } => Some(*code),
            ApiError::Transport(_) => None,
        }
    }
}

fn map_error(error: ApiError) -> SyncError {
    match error {
        ApiError::Status { code: 401, .. } => SyncError::Unauthorized,
        ApiError::Status { rate_limited: true, .. } => {
            SyncError::Network("GitHub rate limit reached".to_string())
        }
        ApiError::Status { code, message, .. } => SyncError::Other(format!("GitHub {code}: {message}")),
        ApiError::Transport(message) => SyncError::Network(message),
    }
}

/// An authenticated connection to the GitHub API.
#[derive(Clone)]
pub struct GitHub {
    agent: ureq::Agent,
    token: String,
}

impl GitHub {
    pub fn new(token: String) -> GitHub {
        GitHub { agent: agent(), token }
    }

    fn request(&self, method: &str, path: &str) -> ureq::Request {
        let url = if path.starts_with("https://") { path.to_string() } else { format!("{API}{path}") };
        self.agent
            .request(method, &url)
            .set("Authorization", &format!("Bearer {}", self.token))
            .set("Accept", "application/vnd.github+json")
            .set("X-GitHub-Api-Version", "2022-11-28")
    }

    fn get(&self, path: &str) -> Result<Value, ApiError> {
        let response = self.request("GET", path).call().map_err(ApiError::from_ureq)?;
        response
            .into_json::<Value>()
            .map_err(|e| ApiError::Transport(e.to_string()))
    }

    fn send(&self, method: &str, path: &str, body: Value) -> Result<Value, ApiError> {
        let response = self
            .request(method, path)
            .send_json(body)
            .map_err(ApiError::from_ureq)?;
        response
            .into_json::<Value>()
            .map_err(|e| ApiError::Transport(e.to_string()))
    }

    /// The signed-in account's login name.
    pub fn login(&self) -> Result<String, SyncError> {
        let user = self.get("/user").map_err(map_error)?;
        Ok(str_field(&user, "login"))
    }

    /// The account's own repos, private ones first, most recently used first.
    pub fn list_repos(&self) -> Result<Vec<RepoInfo>, SyncError> {
        let list = self
            .get("/user/repos?per_page=100&sort=updated&affiliation=owner")
            .map_err(map_error)?;
        let mut repos: Vec<RepoInfo> = list
            .as_array()
            .map(|items| items.iter().map(RepoInfo::from_json).collect())
            .unwrap_or_default();
        repos.sort_by_key(|repo| !repo.private);
        Ok(repos)
    }

    /// Makes a new private repo for the notes.
    pub fn create_repo(&self, name: &str) -> Result<RepoInfo, SyncError> {
        let repo = self
            .send(
                "POST",
                "/user/repos",
                json!({
                    "name": name,
                    "private": true,
                    "auto_init": false,
                    "description": "Stash notes"
                }),
            )
            .map_err(map_error)?;
        Ok(RepoInfo::from_json(&repo))
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct RepoInfo {
    pub full_name: String,
    pub private: bool,
    pub default_branch: String,
}

impl RepoInfo {
    fn from_json(value: &Value) -> RepoInfo {
        RepoInfo {
            full_name: str_field(value, "full_name"),
            private: value.get("private").and_then(|p| p.as_bool()).unwrap_or(false),
            default_branch: {
                let branch = str_field(value, "default_branch");
                if branch.is_empty() { "main".to_string() } else { branch }
            },
        }
    }
}

fn str_field(value: &Value, key: &str) -> String {
    value.get(key).and_then(|v| v.as_str()).unwrap_or_default().to_string()
}

fn sha_at(value: &Value, pointer: &str) -> Result<String, SyncError> {
    value
        .pointer(pointer)
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| SyncError::Other(format!("Unexpected GitHub answer (no {pointer})")))
}

#[derive(Deserialize)]
struct TreeEntry {
    path: String,
    #[serde(rename = "type")]
    kind: String,
    sha: String,
}

/// What one cycle learned about a repo, handed to the next one, so an unchanged repo costs
/// a single request (its branch ref) instead of a full tree listing.
#[derive(Debug, Clone)]
pub struct RepoCache {
    repo: String,
    branch: Option<String>,
    head: Option<RemoteHead>,
}

/// One sync repo (`owner/name`) as a `RemoteStore`.
pub struct GitHubRepo {
    api: GitHub,
    repo: String,
    branch: Option<String>,
    /// The last head read: an unchanged branch is not read again.
    cached: Option<RemoteHead>,
}

impl GitHubRepo {
    /// `cache` from an earlier cycle is used only if it is of this same repo.
    pub fn new(api: GitHub, repo: &str, cache: Option<RepoCache>) -> GitHubRepo {
        let (branch, cached) = match cache {
            Some(cache) if cache.repo == repo => (cache.branch, cache.head),
            _ => (None, None),
        };
        GitHubRepo { api, repo: repo.to_string(), branch, cached }
    }

    pub fn cache(&self) -> RepoCache {
        RepoCache {
            repo: self.repo.clone(),
            branch: self.branch.clone(),
            head: self.cached.clone(),
        }
    }

    fn path(&self, rest: &str) -> String {
        format!("/repos/{}{rest}", self.repo)
    }

    fn branch(&mut self) -> Result<String, SyncError> {
        if let Some(branch) = &self.branch {
            return Ok(branch.clone());
        }
        let info = match self.api.get(&self.path("")) {
            Ok(info) => info,
            Err(error) if error.code() == Some(404) => {
                return Err(SyncError::Other(format!("Repo {} not found", self.repo)));
            }
            Err(error) => return Err(map_error(error)),
        };
        let branch = RepoInfo::from_json(&info).default_branch;
        self.branch = Some(branch.clone());
        Ok(branch)
    }

    fn read_tree(&self, commit: &str) -> Result<HashMap<String, String>, SyncError> {
        let commit_json = self
            .api
            .get(&self.path(&format!("/git/commits/{commit}")))
            .map_err(map_error)?;
        let tree_sha = sha_at(&commit_json, "/tree/sha")?;
        let tree = self
            .api
            .get(&self.path(&format!("/git/trees/{tree_sha}?recursive=1")))
            .map_err(map_error)?;
        if tree.get("truncated").and_then(|t| t.as_bool()).unwrap_or(false) {
            return Err(SyncError::Other("The repo is too large to read in one go".to_string()));
        }
        let entries: Vec<TreeEntry> = tree
            .get("tree")
            .cloned()
            .map(|t| serde_json::from_value(t).unwrap_or_default())
            .unwrap_or_default();
        Ok(entries
            .into_iter()
            .filter(|entry| entry.kind == "blob")
            .map(|entry| (entry.path, entry.sha))
            .collect())
    }

    fn tree_sha_of(&self, commit: &str) -> Result<String, SyncError> {
        let commit_json = self
            .api
            .get(&self.path(&format!("/git/commits/{commit}")))
            .map_err(map_error)?;
        sha_at(&commit_json, "/tree/sha")
    }

    /// An empty repo has no branch to build on: its first file goes in through the
    /// contents API, which makes the first commit.
    fn first_commit(&mut self) -> Result<RemoteHead, SyncError> {
        let content = base64::engine::general_purpose::STANDARD.encode(b"{\n  \"format\": 1\n}\n");
        match self.api.send(
            "PUT",
            &self.path(&format!("/contents/{FORMAT_FILE}")),
            json!({ "message": "sync: start", "content": content }),
        ) {
            Ok(_) => {}
            // Another computer made the first commit meanwhile (the file exists now, and a
            // PUT without its sha is refused): the cycle starts over on top of it
            Err(error) if error.code() == Some(422) => {
                self.branch = None;
                self.cached = None;
                return Err(SyncError::Moved);
            }
            Err(error) => return Err(map_error(error)),
        }
        self.branch = None;
        self.cached = None;
        self.head()?
            .ok_or_else(|| SyncError::Other("The repo is still empty".to_string()))
    }
}

impl RemoteStore for GitHubRepo {
    fn head(&mut self) -> Result<Option<RemoteHead>, SyncError> {
        let branch = self.branch()?;
        let reference = match self.api.get(&self.path(&format!("/git/ref/heads/{branch}"))) {
            Ok(reference) => reference,
            // An empty repo has no branch yet (409: "Git Repository is empty"). A 404 can
            // also mean the default branch was renamed: it is looked up again next time.
            Err(error) if matches!(error.code(), Some(404) | Some(409)) => {
                self.branch = None;
                self.cached = None;
                return Ok(None);
            }
            Err(error) => return Err(map_error(error)),
        };
        let commit = sha_at(&reference, "/object/sha")?;
        if let Some(cached) = &self.cached {
            if cached.commit == commit {
                return Ok(Some(cached.clone()));
            }
        }
        let files = self.read_tree(&commit)?;
        let head = RemoteHead { commit, files };
        self.cached = Some(head.clone());
        Ok(Some(head))
    }

    fn read_blob(&mut self, sha: &str) -> Result<Vec<u8>, SyncError> {
        let blob = self
            .api
            .get(&self.path(&format!("/git/blobs/{sha}")))
            .map_err(map_error)?;
        let content: String = str_field(&blob, "content")
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        base64::engine::general_purpose::STANDARD
            .decode(content)
            .map_err(|e| SyncError::Other(format!("Unreadable file from GitHub: {e}")))
    }

    fn commit(
        &mut self,
        parent: Option<&RemoteHead>,
        changes: &[FileChange],
        message: &str,
    ) -> Result<RemoteHead, SyncError> {
        let parent = match parent {
            Some(parent) => parent.clone(),
            None => {
                let first = self.first_commit()?;
                let rest: Vec<FileChange> = changes
                    .iter()
                    .filter(|change| change.path() != FORMAT_FILE)
                    .cloned()
                    .collect();
                if rest.is_empty() {
                    return Ok(first);
                }
                return self.commit(Some(&first), &rest, message);
            }
        };

        let mut files = parent.files.clone();
        let mut tree: Vec<Value> = Vec::new();
        for change in changes {
            match change {
                FileChange::Put { path, bytes } => {
                    let blob = self
                        .api
                        .send(
                            "POST",
                            &self.path("/git/blobs"),
                            json!({
                                "content": base64::engine::general_purpose::STANDARD.encode(bytes),
                                "encoding": "base64"
                            }),
                        )
                        .map_err(map_error)?;
                    let sha = sha_at(&blob, "/sha")?;
                    tree.push(json!({ "path": path.clone(), "mode": "100644", "type": "blob", "sha": sha.clone() }));
                    files.insert(path.clone(), sha);
                }
                FileChange::Delete { path } => {
                    // Deleting a file that is not there makes GitHub refuse the tree
                    if files.remove(path).is_some() {
                        tree.push(json!({ "path": path.clone(), "mode": "100644", "type": "blob", "sha": Value::Null }));
                    }
                }
            }
        }
        if tree.is_empty() {
            return Ok(parent);
        }

        let base_tree = self.tree_sha_of(&parent.commit)?;
        let new_tree = self
            .api
            .send("POST", &self.path("/git/trees"), json!({ "base_tree": base_tree, "tree": tree }))
            .map_err(map_error)?;
        let new_commit = self
            .api
            .send(
                "POST",
                &self.path("/git/commits"),
                json!({
                    "message": message,
                    "tree": sha_at(&new_tree, "/sha")?,
                    "parents": [parent.commit.clone()],
                }),
            )
            .map_err(map_error)?;
        let commit = sha_at(&new_commit, "/sha")?;

        let branch = self.branch()?;
        match self.api.send(
            "PATCH",
            &self.path(&format!("/git/refs/heads/{branch}")),
            json!({ "sha": commit.clone(), "force": false }),
        ) {
            Ok(_) => {}
            // Not a fast-forward: another computer committed meanwhile
            Err(error) if error.code() == Some(422) => {
                self.cached = None;
                return Err(SyncError::Moved);
            }
            Err(error) => return Err(map_error(error)),
        }

        let head = RemoteHead { commit, files };
        self.cached = Some(head.clone());
        Ok(head)
    }
}
