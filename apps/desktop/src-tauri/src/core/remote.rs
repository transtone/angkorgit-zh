use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use git2::{
    build::CheckoutBuilder, AutotagOption, Cred, CredentialType, FetchOptions, PushOptions,
    RemoteCallbacks, RemoteRedirect, Repository,
};

use crate::error::{AppError, AppResult};

use super::accounts::{self, AccountInfo, AccountRef};
use super::group_update::{FetchProgress, GroupUpdateControl};
use super::hooks::{pre_push_input, PostHook, PostHooks, PrePush, PushedRef};
use super::types::{GeneratedKey, GroupUpdateResult, OpOutcome, RefMovement, RemoteInfo};

static CREDENTIAL_PREFS: OnceLock<RwLock<CredentialPrefs>> = OnceLock::new();

const DEFAULT_SSH_KEYS: [&str; 2] = ["id_ed25519", "id_rsa"];

#[derive(Clone)]
pub struct CredentialPrefs {
    pub ssh_key_path: Option<String>,
    pub use_agent: bool,
    pub use_credential_helper: bool,
}

impl Default for CredentialPrefs {
    fn default() -> Self {
        Self {
            ssh_key_path: None,
            use_agent: true,
            use_credential_helper: true,
        }
    }
}

fn credential_prefs() -> &'static RwLock<CredentialPrefs> {
    CREDENTIAL_PREFS.get_or_init(|| RwLock::new(CredentialPrefs::default()))
}

pub fn set_credential_prefs(
    ssh_key_path: Option<String>,
    use_agent: bool,
    use_credential_helper: bool,
) {
    let cleaned = ssh_key_path
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    if let Ok(mut slot) = credential_prefs().write() {
        *slot = CredentialPrefs {
            ssh_key_path: cleaned,
            use_agent,
            use_credential_helper,
        };
    }
}

fn prefs_snapshot() -> CredentialPrefs {
    credential_prefs()
        .read()
        .map(|prefs| prefs.clone())
        .unwrap_or_default()
}

pub(crate) fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

pub(crate) fn expand_home(path: &str, home: Option<&Path>) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Some(home) = home {
            return home.join(rest.trim_start_matches('/'));
        }
    }
    PathBuf::from(path)
}

const MAX_SSH_KEYS: usize = 5;

pub(crate) fn ssh_key_candidates(
    configured: Option<&str>,
    home: Option<&Path>,
    discovered: &[PathBuf],
) -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    let push = |path: PathBuf, candidates: &mut Vec<PathBuf>| {
        if !candidates.contains(&path) && candidates.len() < MAX_SSH_KEYS {
            candidates.push(path);
        }
    };
    if let Some(configured) = configured.map(str::trim).filter(|value| !value.is_empty()) {
        push(expand_home(configured, home), &mut candidates);
    }
    if let Some(home) = home {
        for name in DEFAULT_SSH_KEYS {
            push(home.join(".ssh").join(name), &mut candidates);
        }
    }
    for path in discovered {
        push(path.clone(), &mut candidates);
    }
    candidates
}

fn discover_ssh_keys(home: Option<&Path>) -> Vec<PathBuf> {
    let Some(dir) = home.map(|home| home.join(".ssh")) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "pub"))
        .map(|path| PathBuf::from(path.display().to_string().trim_end_matches(".pub")))
        .filter(|path| path.is_file())
        .collect();
    found.sort();
    found
}

fn resolved_key_path(path: &str) -> AppResult<PathBuf> {
    let resolved = expand_home(path.trim(), home_dir().as_deref());
    if resolved.as_os_str().is_empty() {
        return Err(AppError::other("为密钥选择路径"));
    }
    Ok(resolved)
}

pub fn ssh_public_key(path: &str) -> AppResult<String> {
    let private = resolved_key_path(path)?;
    let public = PathBuf::from(format!("{}.pub", private.display()));
    if !public.exists() {
        return Err(AppError::other(format!(
            "{} 旁边没有公钥——预期为 {}",
            private.display(),
            public.display()
        )));
    }
    Ok(std::fs::read_to_string(public)?.trim().to_string())
}

pub(crate) fn free_key_path(base: &Path, taken: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let candidate = base.to_path_buf();
    if !taken(&candidate) {
        return Some(candidate);
    }
    (2..100).find_map(|suffix| {
        let candidate = PathBuf::from(format!("{}_{suffix}", base.display()));
        (!taken(&candidate)).then_some(candidate)
    })
}

fn path_in_use(path: &Path) -> bool {
    path.exists() || PathBuf::from(format!("{}.pub", path.display())).exists()
}

pub fn ssh_key_generate(base: &str, comment: &str) -> AppResult<GeneratedKey> {
    let requested = resolved_key_path(base)?;
    let private = free_key_path(&requested, path_in_use).ok_or_else(|| {
        AppError::other(format!(
            "在 {} 旁边找不到可用名称——请先删除一些旧密钥",
            requested.display()
        ))
    })?;
    if let Some(parent) = private.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let output = crate::proc::hidden("ssh-keygen")
        .args(["-t", "ed25519", "-N", "", "-C", comment, "-f"])
        .arg(&private)
        .output()
        .map_err(|e| AppError::other(format!("无法运行 ssh-keygen：{e}")))?;
    if !output.status.success() {
        return Err(AppError::other(format!(
            "ssh-keygen 失败：{}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    let path = private.to_string_lossy().to_string();
    Ok(GeneratedKey {
        public_key: ssh_public_key(&path)?,
        path,
    })
}

pub fn credential_approve(host: &str, username: &str, password: &str) -> AppResult<()> {
    use std::io::Write;
    use std::process::Stdio;

    let mut child = crate::proc::hidden("git")
        .args(["credential", "approve"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let input =
        format!("protocol=https\nhost={host}\nusername={username}\npassword={password}\n\n");
    child
        .stdin
        .as_mut()
        .ok_or_else(|| AppError::other("无法写入 git 凭据"))?
        .write_all(input.as_bytes())?;
    let status = child.wait()?;
    if !status.success() {
        return Err(AppError::other("git 凭据批准失败——是否已配置凭据助手？"));
    }
    Ok(())
}

fn credentials_from_git_cli(url: &str, username: Option<&str>) -> Option<(String, String)> {
    use std::io::Write;
    use std::process::Stdio;

    let mut input = format!("url={url}\n");
    if let Some(user) = username {
        input.push_str(&format!("username={user}\n"));
    }
    input.push('\n');

    let mut child = crate::proc::hidden("git")
        .args(["credential", "fill"])
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    child.stdin.as_mut()?.write_all(input.as_bytes()).ok()?;
    let output = child.wait_with_output().ok()?;
    if !output.status.success() {
        return None;
    }

    let text = String::from_utf8_lossy(&output.stdout);
    let mut user = None;
    let mut pass = None;
    for line in text.lines() {
        if let Some(v) = line.strip_prefix("username=") {
            user = Some(v.to_string());
        } else if let Some(v) = line.strip_prefix("password=") {
            pass = Some(v.to_string());
        }
    }
    Some((user?, pass?))
}

thread_local! {
    static REPO_ACCOUNT_BINDINGS: RefCell<HashMap<String, String>> =
        RefCell::new(HashMap::new());
}

pub(crate) fn parse_account_bindings(raw: &str) -> HashMap<String, String> {
    raw.split(',')
        .filter_map(|pair| pair.trim().split_once('='))
        .map(|(host, user)| (host.trim().to_lowercase(), user.trim().to_string()))
        .filter(|(host, user)| !host.is_empty() && !user.is_empty())
        .collect()
}

pub(crate) fn read_account_bindings(repo: &Repository) -> HashMap<String, String> {
    repo.config()
        .ok()
        .and_then(|c| c.get_string("angkorgit.accounts").ok())
        .map(|raw| parse_account_bindings(&raw))
        .unwrap_or_default()
}

fn prime_account_bindings(repo: Option<&Repository>) {
    let map = repo.map(read_account_bindings).unwrap_or_default();
    REPO_ACCOUNT_BINDINGS.with(|slot| *slot.borrow_mut() = map);
}

fn bound_account(host: &str) -> Option<String> {
    REPO_ACCOUNT_BINDINGS.with(|slot| slot.borrow().get(host).cloned())
}

fn refused_account_hint(offered: &Mutex<Option<(String, String)>>) -> String {
    let Some((host, username)) = offered.lock().ok().and_then(|guard| guard.clone()) else {
        return String::new();
    };
    let _ = super::accounts::mark_unverified(&host, &username);
    format!(" {}", refused_account_message(&host, &username))
}

fn refused_account_message(host: &str, username: &str) -> String {
    format!(
        " 已关联的 {host} 账户“{username}”被拒绝——其令牌可能已过期 \
         或已被吊销。请在“设置 → 身份验证”中重新连接。"
    )
}

pub(crate) fn make_callbacks<'a>() -> RemoteCallbacks<'a> {
    let mut callbacks = RemoteCallbacks::new();
    let attempts = AtomicUsize::new(0);
    let offered_account: Mutex<Option<(String, String)>> = Mutex::new(None);
    let offered_usernames: Mutex<HashSet<String>> = Mutex::new(HashSet::new());
    callbacks.credentials(move |url, username_from_url, allowed| {
        let attempt = attempts.fetch_add(1, Ordering::SeqCst);
        if attempt > 6 {
            return Err(git2::Error::from_str(&format!(
                "{url} 的身份验证被拒绝——服务器拒绝了凭据 \
                 由你的 SSH 代理 / git 凭据助手提供。{}",
                refused_account_hint(&offered_account)
            )));
        }
        let prefs = prefs_snapshot();
        if allowed.contains(CredentialType::SSH_KEY) {
            let user = username_from_url.unwrap_or("git");
            if attempt == 0 && prefs.use_agent {
                if let Ok(cred) = Cred::ssh_key_from_agent(user) {
                    return Ok(cred);
                }
            }
            let home = home_dir();
            let discovered = discover_ssh_keys(home.as_deref());
            let usable: Vec<PathBuf> =
                ssh_key_candidates(prefs.ssh_key_path.as_deref(), home.as_deref(), &discovered)
                    .into_iter()
                    .filter(|path| path.exists())
                    .collect();
            let index = if prefs.use_agent {
                attempt.saturating_sub(1)
            } else {
                attempt
            };
            if let Some(private) = usable.get(index) {
                let pubkey = PathBuf::from(format!("{}.pub", private.display()));
                let pubkey = if pubkey.exists() { Some(pubkey) } else { None };
                if let Ok(cred) = Cred::ssh_key(user, pubkey.as_deref(), private, None) {
                    return Ok(cred);
                }
            }
        }
        if allowed.contains(CredentialType::USER_PASS_PLAINTEXT) {
            if let Some(host) = super::accounts::host_of_url(url) {
                let preferred = bound_account(&host);
                let candidates = super::accounts::candidates(&host, preferred.as_deref());
                if let Ok(mut offered) = offered_usernames.lock() {
                    if let Some((user, token)) = candidates
                        .into_iter()
                        .find(|(user, _)| !offered.contains(user))
                    {
                        if let Ok(cred) = Cred::userpass_plaintext(&user, &token) {
                            offered.insert(user.clone());
                            if let Ok(mut guard) = offered_account.lock() {
                                *guard = Some((host, user));
                            }
                            return Ok(cred);
                        }
                    }
                }
            }
            if prefs.use_credential_helper {
                if let Some((user, pass)) = credentials_from_git_cli(url, username_from_url) {
                    if let Ok(cred) = Cred::userpass_plaintext(&user, &pass) {
                        return Ok(cred);
                    }
                }
                if let Ok(config) = git2::Config::open_default() {
                    if let Ok(cred) = Cred::credential_helper(&config, url, username_from_url) {
                        return Ok(cred);
                    }
                }
            }
        }
        if allowed.contains(CredentialType::DEFAULT) {
            if let Ok(cred) = Cred::default() {
                return Ok(cred);
            }
        }
        Err(git2::Error::from_str(&format!(
            "{url} 没有可用的身份验证——已尝试 SSH 代理、~/.ssh 密钥和 git \
             credential helpers. Check `git credential fill` works for this remote, or add \
             your key to the SSH agent (ssh-add).{}",
            refused_account_hint(&offered_account)
        )))
    });
    callbacks
}

pub fn list(path: &str) -> AppResult<Vec<RemoteInfo>> {
    let repo = super::repo::open(path)?;
    let names = repo.remotes()?;
    let mut result = Vec::new();
    for name in names.iter().flatten() {
        if let Ok(remote) = repo.find_remote(name) {
            result.push(RemoteInfo {
                name: name.to_string(),
                url: remote.url().unwrap_or("").to_string(),
            });
        }
    }
    Ok(result)
}

pub fn add(path: &str, name: &str, url: &str) -> AppResult<()> {
    let name = name.trim();
    let url = url.trim();
    if name.is_empty() || url.is_empty() {
        return Err(crate::error::AppError::other("远端名称和 URL 均不能为空"));
    }
    let repo = super::repo::open(path)?;
    if repo.find_remote(name).is_ok() {
        return Err(crate::error::AppError::other(format!(
            "名为“{name}”的远端已存在"
        )));
    }
    repo.remote(name, url)?;
    Ok(())
}

pub fn edit(path: &str, name: &str, new_name: &str, url: &str) -> AppResult<()> {
    let new_name = new_name.trim();
    let url = url.trim();
    if new_name.is_empty() || url.is_empty() {
        return Err(crate::error::AppError::other("远端名称和 URL 均不能为空"));
    }
    let repo = super::repo::open(path)?;
    let url_changed = repo.find_remote(name)?.url() != Some(url);
    let mut current = name.to_string();
    if new_name != name {
        let _ = repo.remote_rename(name, new_name)?;
        move_remote_tags(&repo, name, Some(new_name))?;
        current = new_name.to_string();
    }
    repo.remote_set_url(&current, url)?;
    if url_changed {
        move_remote_tags(&repo, &current, None)?;
    }
    Ok(())
}

pub fn remove(path: &str, name: &str) -> AppResult<()> {
    let repo = super::repo::open(path)?;
    repo.remote_delete(name)?;
    move_remote_tags(&repo, name, None)?;
    Ok(())
}

/// Combined read-only status from one authenticated remote advertisement.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteRefStatus {
    pub stale_refs: Vec<String>,
    pub tags: Vec<RemoteTagStatus>,
}

/// A local tag compared with the selected remote's direct tag object ID.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteTagStatus {
    pub name: String,
    pub status: TagSyncStatus,
}

/// Relationship between a local tag and its remote counterpart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TagSyncStatus {
    Synced,
    LocalOnly,
    Different,
}

/// Lists absent advertised sources for direct local refs covered by this remote's fetch mappings.
pub fn stale_refs(path: &str, remote_name: &str) -> AppResult<Vec<String>> {
    Ok(ref_status(path, remote_name)?.stale_refs)
}

/// Compares tracking refs and all local tags without fetching or updating local state.
///
/// # Errors
/// Returns errors from opening the repository, reading refs, or querying the remote.
pub fn ref_status(path: &str, remote_name: &str) -> AppResult<RemoteRefStatus> {
    let repo = super::repo::open(path)?;
    let mut remote = repo.find_remote(remote_name)?;
    let advertised = advertised_refs(&repo, &mut remote)?;
    let mut stale = Vec::new();
    for reference in repo.references_glob("refs/remotes/*")? {
        let reference = reference?;
        let Some(name) = reference.name() else {
            continue;
        };
        if reference.symbolic_target().is_some() || name.ends_with("/HEAD") {
            continue;
        }
        let sources = fetch_sources(&remote, name)?;
        if !sources.is_empty()
            && sources
                .iter()
                .all(|source| !advertised.contains_key(source))
        {
            stale.push(name.to_owned());
        }
    }
    stale.sort();
    let mut tags = Vec::new();
    for reference in repo.references_glob("refs/tags/*")? {
        let reference = reference?;
        let name = reference
            .name()
            .ok_or_else(|| AppError::other("标签引用不是 UTF-8"))?;
        let oid = reference
            .resolve()?
            .target()
            .ok_or_else(|| AppError::other("标签引用没有对象 ID"))?;
        let status = match advertised.get(name) {
            None => TagSyncStatus::LocalOnly,
            Some(remote_oid) if *remote_oid == oid => TagSyncStatus::Synced,
            Some(_) => TagSyncStatus::Different,
        };
        tags.push(RemoteTagStatus {
            name: name.strip_prefix("refs/tags/").unwrap_or(name).to_owned(),
            status,
        });
    }
    tags.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(RemoteRefStatus {
        stale_refs: stale,
        tags,
    })
}

fn advertised_refs(
    repo: &Repository,
    remote: &mut git2::Remote<'_>,
) -> AppResult<HashMap<String, git2::Oid>> {
    Ok(advertised_tag_refs(repo, remote)?
        .into_iter()
        .filter(|(name, _)| !name.ends_with("^{}"))
        .collect())
}

fn advertised_tag_refs(
    repo: &Repository,
    remote: &mut git2::Remote<'_>,
) -> AppResult<HashMap<String, git2::Oid>> {
    prime_account_bindings(Some(repo));
    // A connection guard disconnects on every exit; no fetch or local ref update occurs.
    let connection = remote.connect_auth(git2::Direction::Fetch, Some(make_callbacks()), None)?;
    Ok(connection
        .list()?
        .iter()
        .map(|head| (head.name().to_owned(), head.oid()))
        .collect())
}

fn ref_pattern_matches(pattern: &str, name: &str) -> bool {
    match pattern.split_once('*') {
        Some((prefix, suffix)) => {
            name.len() >= prefix.len() + suffix.len()
                && name.starts_with(prefix)
                && name.ends_with(suffix)
        }
        None => pattern == name,
    }
}

fn fetch_sources(remote: &git2::Remote<'_>, local_ref: &str) -> AppResult<Vec<String>> {
    let exclusions: Vec<_> = remote
        .refspecs()
        .filter(|spec| spec.direction() == git2::Direction::Fetch)
        .filter_map(|spec| {
            spec.str()
                .and_then(|s| s.strip_prefix('^'))
                .map(str::to_owned)
        })
        .collect();
    let mut sources = Vec::new();
    for spec in remote.refspecs() {
        if spec.direction() != git2::Direction::Fetch
            || spec.str().is_some_and(|s| s.starts_with('^'))
            || !spec.dst_matches(local_ref)
        {
            continue;
        }
        let source = spec.rtransform(local_ref)?;
        let source = source
            .as_str()
            .ok_or_else(|| AppError::other("远端引用不是 UTF-8"))?;
        if !exclusions
            .iter()
            .any(|pattern| ref_pattern_matches(pattern, source))
        {
            sources.push(source.to_owned());
        }
    }
    Ok(sources)
}

/// Rechecks remote absence and deletes only the selected tracking ref under a reference lock.
pub fn delete_stale_ref(path: &str, ref_name: &str, expected_oid: &str) -> AppResult<OpOutcome> {
    if !ref_name.starts_with("refs/remotes/")
        || !git2::Reference::is_valid_name(ref_name)
        || ref_name.ends_with("/HEAD")
    {
        return Err(AppError::other("只能删除有效的远程跟踪引用"));
    }
    let expected = git2::Oid::from_str(expected_oid)?;
    let repo = super::repo::open(path)?;
    let mut owner = None;
    for name in repo.remotes()?.iter().flatten() {
        let remote = repo.find_remote(name)?;
        let sources = fetch_sources(&remote, ref_name)?;
        if !sources.is_empty() {
            if owner.is_some() {
                return Err(AppError::other("多个远端映射到此引用，无法安全删除"));
            }
            owner = Some((name.to_owned(), sources));
        }
    }
    let (remote_name, sources) =
        owner.ok_or_else(|| AppError::other("此引用没有所属远端的抓取映射"))?;
    let mut remote = repo.find_remote(&remote_name)?;
    let advertised = advertised_refs(&repo, &mut remote)?;
    if sources.iter().any(|source| advertised.contains_key(source)) {
        return Ok(OpOutcome {
            status: "skipped".into(),
            message: format!("远端分支已恢复，已跳过删除 {ref_name}"),
        });
    }
    let mut transaction = repo.transaction()?;
    transaction.lock_ref(ref_name)?;
    // Read after locking: a concurrent fetch cannot replace the ref between comparison and removal.
    let reference = repo.find_reference(ref_name)?;
    if reference.symbolic_target().is_some() || reference.target() != Some(expected) {
        return Err(AppError::other("本地引用已变化，请刷新后重试"));
    }
    transaction.remove(ref_name)?;
    transaction.commit()?;
    Ok(OpOutcome {
        status: "ok".into(),
        message: format!("已删除远程跟踪引用 {ref_name}"),
    })
}

/// Deletes the selected commit's local and tracked remote tag sources.
///
/// Each remote is checked again before pushing; failed sources remain available for retry.
pub fn tag_delete_sources(path: &str, name: &str, oid: &str) -> AppResult<OpOutcome> {
    let tag_ref = format!("refs/tags/{name}");
    if name.is_empty() || !git2::Reference::is_valid_name(&tag_ref) {
        return Err(AppError::other("无效的标签名称"));
    }
    if oid.len() != 40 {
        return Err(AppError::other("需要完整的提交对象 ID"));
    }
    let expected = git2::Oid::from_str(oid)?;
    let repo = super::repo::open(path)?;
    repo.find_commit(expected)?;
    let mut failures = Vec::new();
    let mut deleted = 0;
    // Discover first, so partial failures cannot prevent other sources from being attempted.
    let mut sources = Vec::new();
    for remote in repo.remotes()?.iter().flatten() {
        let tracking = format!("{}{name}", remote_tag_prefix(remote));
        match repo.find_reference(&tracking) {
            Ok(reference) => {
                if reference.peel_to_commit()?.id() == expected {
                    sources.push((remote.to_owned(), tracking, reference.resolve()?.target()));
                }
            }
            Err(error) if error.code() == git2::ErrorCode::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    for (name, tracking, raw) in sources {
        let result = (|| -> AppResult<()> {
            let mut remote = repo.find_remote(&name)?;
            // A separate push URL may point at a different repository from the fetch URL.
            let url = remote
                .pushurl()
                .or_else(|| remote.url())
                .ok_or_else(|| AppError::other("远端没有推送 URL"))?;
            let mut endpoint = repo.remote_anonymous(url)?;
            let advertised = advertised_tag_refs(&repo, &mut endpoint)?;
            let Some(raw_remote) = advertised.get(&tag_ref) else {
                // Already absent is a successful deletion; remove only our unchanged snapshot.
                return remove_tag_ref(&repo, &tracking, raw);
            };
            let peeled = advertised
                .get(&format!("{tag_ref}^{{}}"))
                .unwrap_or(raw_remote);
            if *peeled != expected {
                return Err(AppError::other("远端标签已移至其他提交，已保留"));
            }
            let pre_push = PrePush::prepare(&repo, &remote, true)?;
            send_with_lease(
                &repo,
                &mut remote,
                &name,
                &[format!(":{tag_ref}")],
                &pre_push,
                Some((&tag_ref, *raw_remote)),
            )?;
            remove_tag_ref(&repo, &tracking, raw)?;
            Ok(())
        })();
        match result {
            Ok(()) => deleted += 1,
            Err(error) => failures.push(format!("{name}: {error}")),
        }
    }
    let local = (|| -> AppResult<bool> {
        let mut transaction = repo.transaction()?;
        transaction.lock_ref(&tag_ref)?;
        let reference = match repo.find_reference(&tag_ref) {
            Ok(reference) => reference,
            Err(error) if error.code() == git2::ErrorCode::NotFound => return Ok(false),
            Err(error) => return Err(error.into()),
        };
        if reference.symbolic_target().is_some() || reference.peel_to_commit()?.id() != expected {
            return Ok(false);
        }
        transaction.remove(&tag_ref)?;
        transaction.commit()?;
        Ok(true)
    })();
    match local {
        Ok(true) => deleted += 1,
        Ok(false) => {}
        Err(error) => failures.push(format!("本地: {error}")),
    }
    if !failures.is_empty() {
        return Err(AppError::other(format!(
            "已删除 {deleted} 个标签来源；失败：{}",
            failures.join("; ")
        )));
    }
    Ok(OpOutcome {
        status: if deleted == 0 { "skipped" } else { "ok" }.into(),
        message: format!("已删除标签 {name} 的 {deleted} 个来源"),
    })
}

fn remove_tag_ref(repo: &Repository, name: &str, expected: Option<git2::Oid>) -> AppResult<()> {
    let mut transaction = repo.transaction()?;
    transaction.lock_ref(name)?;
    match repo.find_reference(name) {
        Ok(reference) => {
            if reference.symbolic_target().is_some() || reference.target() != expected {
                return Err(AppError::other("远端删除成功，但跟踪引用已变化，请刷新"));
            }
            transaction.remove(name)?;
            transaction.commit()?;
        }
        Err(error) if error.code() == git2::ErrorCode::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(())
}

pub(crate) fn remote_tag_prefix(remote: &str) -> String {
    use std::fmt::Write;
    let mut encoded = String::with_capacity(remote.len() * 2);
    for byte in remote.bytes() {
        write!(&mut encoded, "{byte:02x}").expect("writing to String cannot fail");
    }
    format!("refs/angkorgit/remote-tags/{encoded}/tags/")
}

pub(crate) fn remote_tag_source(repo: &Repository, name: &str) -> Option<(String, String)> {
    name.strip_prefix("refs/angkorgit/remote-tags/")?;
    repo.remotes().ok()?.iter().flatten().find_map(|remote| {
        name.strip_prefix(&remote_tag_prefix(remote))
            .map(|tag| (remote.to_owned(), tag.to_owned()))
    })
}

fn move_remote_tags(repo: &Repository, old: &str, new: Option<&str>) -> AppResult<()> {
    let prefix = remote_tag_prefix(old);
    for reference in repo.references_glob(&format!("{prefix}*"))? {
        let mut reference = reference?;
        if let Some(new) = new {
            let suffix = reference
                .name()
                .and_then(|name| name.strip_prefix(&prefix))
                .ok_or_else(|| AppError::other("invalid remote tag reference"))?;
            reference.rename(
                &format!("{}{suffix}", remote_tag_prefix(new)),
                true,
                "rename remote tags",
            )?;
        } else {
            reference.delete()?;
        }
    }
    Ok(())
}

fn sync_remote_tags(
    repo: &Repository,
    name: &str,
    tags: &HashMap<String, git2::Oid>,
) -> AppResult<()> {
    let prefix = remote_tag_prefix(name);
    for (reference, oid) in tags {
        let Some(tag) = reference.strip_prefix(&prefix) else {
            continue;
        };
        // Preserve Git's convenient creation of new local tags without moving existing tags.
        match repo.reference(&format!("refs/tags/{tag}"), *oid, false, "fetch new tag") {
            Ok(_) => {}
            Err(error) if error.code() == git2::ErrorCode::Exists => {}
            Err(error) => return Err(error.into()),
        }
    }
    for reference in repo.references_glob(&format!("{prefix}*"))? {
        let mut reference = reference?;
        if reference
            .name()
            .is_some_and(|name| !tags.contains_key(name))
        {
            reference.delete()?;
        }
    }
    Ok(())
}

pub fn fetch(path: &str, remote_name: &str, tags: bool, prune: bool) -> AppResult<OpOutcome> {
    let repo = super::repo::open(path)?;
    prime_account_bindings(Some(&repo));
    let mut remote = repo.find_remote(remote_name)?;
    let mut opts = FetchOptions::new();
    opts.remote_callbacks(make_callbacks());
    // Override remote.tagOpt=--tags: implicit tag updates must never overwrite local tags.
    opts.download_tags(AutotagOption::Auto);
    if prune {
        opts.prune(git2::FetchPrune::On);
    }
    if tags {
        let mut refspecs: Vec<String> = remote
            .fetch_refspecs()?
            .iter()
            .flatten()
            .map(str::to_owned)
            .collect();
        refspecs.push(format!("+refs/tags/*:{}*", remote_tag_prefix(remote_name)));
        opts.download_tags(AutotagOption::None);
        remote.download(&refspecs, Some(&mut opts))?;
        remote.disconnect()?;
        // Disable implicit tags so libgit2 honors the isolated tag destinations.
        // Capture this operation's tag set, including unchanged refs, without shared FETCH_HEAD.
        let prefix = remote_tag_prefix(remote_name);
        let mut tags = HashMap::new();
        let mut updates = RemoteCallbacks::new();
        updates.update_tips(|name, _, oid| {
            if name.starts_with(&prefix) {
                tags.insert(name.to_owned(), oid);
            }
            true
        });
        remote.update_tips(
            Some(&mut updates),
            git2::RemoteUpdateFlags::UPDATE_FETCHHEAD | git2::RemoteUpdateFlags::REPORT_UNCHANGED,
            AutotagOption::None,
            Some(&format!("fetch {remote_name}")),
        )?;
        drop(updates);
        sync_remote_tags(&repo, remote_name, &tags)?;
        let config = repo.config()?;
        let configured_prune = config
            .get_bool(&format!("remote.{remote_name}.prune"))
            .or_else(|error| {
                if error.code() == git2::ErrorCode::NotFound {
                    config.get_bool("fetch.prune")
                } else {
                    Err(error)
                }
            });
        let configured_prune = match configured_prune {
            Ok(value) => value,
            Err(error) if error.code() == git2::ErrorCode::NotFound => false,
            Err(error) => return Err(error.into()),
        };
        if prune || configured_prune {
            remote.prune(None)?;
        }
    } else {
        remote.fetch(&[] as &[&str], Some(&mut opts), None)?;
    }
    Ok(OpOutcome {
        status: "ok".into(),
        message: format!("已拉取 {remote_name}"),
    })
}

pub fn group_update(path: &str, pull: bool) -> AppResult<GroupUpdateResult> {
    group_update_controlled(path, pull, &GroupUpdateControl::default())
}

pub fn group_update_controlled(
    path: &str,
    pull: bool,
    control: &GroupUpdateControl,
) -> AppResult<GroupUpdateResult> {
    let result = group_update_inner(path, pull, control);
    match result {
        Ok(result) => {
            let _ = control.with_active_result(path, || Ok(result.clone()));
            Ok(result)
        }
        Err(_) if control.is_cancelled() && !control.has_completed(path) => Ok(GroupUpdateResult {
            status: "cancelled".into(),
            message: "完成仓库更新前已取消".into(),
            changes: Vec::new(),
            ..Default::default()
        }),
        Err(error) => Err(error),
    }
}

fn group_update_inner(
    path: &str,
    pull: bool,
    control: &GroupUpdateControl,
) -> AppResult<GroupUpdateResult> {
    control.ensure_active()?;
    let result = |status: &str, message: String| GroupUpdateResult {
        status: status.into(),
        message,
        changes: Vec::new(),
        ..Default::default()
    };
    if pull && super::submodule::is_registered_checkout(Path::new(path))? {
        return Ok(result("skipped", "子模块不在批量操作中单独更新。".into()));
    }
    if !Path::new(path).is_dir() {
        return Ok(result("skipped", "仓库文件夹已不存在".into()));
    }
    let repo = super::repo::open(path)?;
    if !pull {
        let names: Vec<String> = repo.remotes()?.iter().flatten().map(String::from).collect();
        if names.is_empty() {
            return Ok(result("skipped", "未配置任何远端".into()));
        }
        let mut progress = FetchProgress {
            before: Arc::new(fetched_refs(&repo)?),
            succeeded: 0,
            total: names.len(),
            failures: Vec::new(),
        };
        for name in &names {
            if control.is_cancelled() {
                break;
            }
            match group_fetch(&repo, path, name, control, None, Some(&progress)) {
                Ok(_) => progress.succeeded += 1,
                Err(error) => {
                    if !control.is_cancelled() {
                        progress.failures.push(format!("{name}: {error}"));
                    }
                }
            }
            if control.is_cancelled() {
                if let Some(saved) = control.fetch_progress(path) {
                    progress = saved;
                }
                break;
            }
            control.record_fetch(path, progress.clone())?;
        }
        return fetch_progress_result(&repo, &progress, control.is_cancelled());
    }

    if repo.is_bare() {
        return Ok(result("skipped", "裸仓库没有工作树".into()));
    }
    if repo.state() != git2::RepositoryState::Clean {
        return Ok(result("skipped", "有未完成的 Git 操作正在进行".into()));
    }
    if repo.head_detached()? {
        return Ok(result("skipped", "HEAD 处于游离状态".into()));
    }
    let head = match repo.head() {
        Ok(head) => head,
        Err(error) if error.code() == git2::ErrorCode::UnbornBranch => {
            return Ok(result("skipped", "分支尚无提交".into()));
        }
        Err(error) => return Err(error.into()),
    };
    let refname = head
        .name()
        .ok_or_else(|| AppError::other("无效的 HEAD 名称"))?
        .to_string();
    let branch_name = head.shorthand().unwrap_or(&refname).to_string();
    let merge_ref = match repo.branch_upstream_merge(&refname) {
        Ok(name) => name
            .as_str()
            .ok_or_else(|| AppError::other("无效的上游合并引用"))?
            .to_string(),
        Err(error) if error.code() == git2::ErrorCode::NotFound => {
            return Ok(result("skipped", format!("{branch_name} 未配置上游")));
        }
        Err(error) => return Err(error.into()),
    };
    let remote = match repo.branch_upstream_remote(&refname) {
        Ok(remote) => remote,
        Err(error) if error.code() == git2::ErrorCode::NotFound => {
            return Ok(result("skipped", format!("{branch_name} 未配置上游")));
        }
        Err(error) => return Err(error.into()),
    };
    let remote = remote
        .as_str()
        .ok_or_else(|| AppError::other("无效的上游远端"))?;
    let tracking_ref = if remote == "." {
        Some(merge_ref.clone())
    } else {
        match repo.find_remote(remote) {
            Ok(_) => match repo.branch_upstream_name(&refname) {
                Ok(name) => Some(
                    name.as_str()
                        .ok_or_else(|| AppError::other("无效的上游名称"))?
                        .to_string(),
                ),
                Err(error) if error.code() == git2::ErrorCode::NotFound => None,
                Err(error) => return Err(error.into()),
            },
            Err(error)
                if matches!(
                    error.code(),
                    git2::ErrorCode::NotFound | git2::ErrorCode::InvalidSpec
                ) =>
            {
                None
            }
            Err(error) => return Err(error.into()),
        }
    };
    let upstream_ref = tracking_ref.as_deref().unwrap_or(&merge_ref);
    let old = head.peel_to_commit()?.id();
    let submodules = super::submodule::at_recorded_commit(&repo);
    let fetched = if remote != "." {
        match group_fetch(
            &repo,
            path,
            remote,
            control,
            Some((&merge_ref, tracking_ref.as_deref())),
            None,
        ) {
            Ok(oid) => oid,
            Err(error) => {
                if matches!(&error, AppError::Git(error) if error.code() == git2::ErrorCode::NotFound)
                {
                    return Ok(result(
                        "skipped",
                        format!("配置的上游 {upstream_ref} 在远端 {remote} 上不存在"),
                    ));
                }
                return Err(error);
            }
        }
    } else {
        None
    };
    control.ensure_active()?;
    let target = match fetched {
        Some(oid) => repo.find_commit(oid)?,
        None => match repo.find_reference(upstream_ref) {
            Ok(reference) => reference.peel_to_commit()?,
            Err(error) if error.code() == git2::ErrorCode::NotFound => {
                return Ok(result(
                    "skipped",
                    format!("获取后找不到配置的上游 {upstream_ref}"),
                ));
            }
            Err(error) => return Err(error.into()),
        },
    };
    let new = target.id();
    let (ahead, behind) = repo.graph_ahead_behind(old, new)?;
    if behind == 0 {
        return Ok(result(
            "up_to_date",
            if ahead == 0 {
                format!("{branch_name} 已是最新")
            } else {
                format!("{branch_name} 领先 {ahead} 个提交，无需拉取")
            },
        ));
    }
    if ahead > 0 {
        return Ok(result(
            "skipped",
            format!("{branch_name} 已分叉（领先 {ahead}，落后 {behind}），无法快进"),
        ));
    }
    if !submodules.is_empty() {
        super::submodule::download_missing(&repo, &target.tree()?, &submodules, &|| {
            !control.is_cancelled()
        });
        control.ensure_active()?;
    }
    let current = repo.head()?;
    if current.name() != Some(refname.as_str())
        || current.target() != Some(old)
        || repo.state() != git2::RepositoryState::Clean
    {
        return Ok(result("skipped", "获取期间仓库发生变化，请重试".into()));
    }
    let checkout = control.with_active_result(path, || {
        super::branch::set_orig_head(&repo, old)?;
        let mut checkout = CheckoutBuilder::new();
        checkout.safe();
        if let Err(error) = repo.checkout_tree(target.as_object(), Some(&mut checkout)) {
            if error.code() == git2::ErrorCode::Conflict {
                return Ok(result("skipped", format!("本地更改阻止检出：{error}")));
            }
            return Err(error.into());
        }
        repo.find_reference(&refname)
            .and_then(|mut reference| {
                reference.set_target(new, &format!("pull: fast-forward to {upstream_ref}"))
            })
            .map_err(|error| {
                AppError::other(format!(
                    "检出已完成，但更新分支 {branch_name} 失败：{error}。\
                 工作树位于 {new}，分支可能仍指向 {old}。\
                 重试前请检查 HEAD 与工作树更改。"
                ))
            })?;
        super::submodule::follow_recorded(path, &submodules, false);
        let hook_warnings = super::hooks::run_post_watched(
            &repo,
            &[PostHook::Merge],
            control.skips_hooks(),
            super::hooks::Watch::track_background(&|hook| {
                control.record_background_hook(path, hook);
            }),
        );
        Ok(GroupUpdateResult {
            status: "ok".into(),
            message: format!("已将 {branch_name} 快进 {behind} 个提交"),
            changes: vec![RefMovement {
                name: branch_name,
                old_oid: Some(old.to_string()),
                new_oid: Some(new.to_string()),
                commits: Some(behind),
            }],
            hook_warnings,
        })
    });
    checkout
}

fn group_fetch(
    repo: &Repository,
    path: &str,
    name: &str,
    control: &GroupUpdateControl,
    upstream: Option<(&str, Option<&str>)>,
    progress: Option<&FetchProgress>,
) -> AppResult<Option<git2::Oid>> {
    control.ensure_active()?;
    prime_account_bindings(Some(repo));
    let (mut remote, anonymous) = match repo.find_remote(name) {
        Ok(remote) => (remote, false),
        Err(error)
            if matches!(
                error.code(),
                git2::ErrorCode::NotFound | git2::ErrorCode::InvalidSpec
            ) && upstream.is_some() =>
        {
            (repo.remote_anonymous(name)?, true)
        }
        Err(error) => return Err(error.into()),
    };
    static NEXT_FETCH: AtomicUsize = AtomicUsize::new(0);
    let temporary = upstream
        .is_some_and(|(_, target)| target.is_none())
        .then(|| {
            format!(
                "refs/angkorgit/group-pull/{}-{}",
                std::process::id(),
                NEXT_FETCH.fetch_add(1, Ordering::Relaxed)
            )
        });
    let upstream = upstream.map(|(source, target)| {
        let target = target
            .or(temporary.as_deref())
            .expect("upstream fetch has a destination");
        (source, target)
    });
    let mut callbacks = make_callbacks();
    callbacks.transfer_progress(|_| !control.is_cancelled());
    callbacks.sideband_progress(|_| !control.is_cancelled());
    let mut options = FetchOptions::new();
    options.remote_callbacks(callbacks);
    options.download_tags(AutotagOption::Auto);
    let mut refspecs: Vec<String> = upstream
        .map(|(source, target)| format!("+{source}:{target}"))
        .into_iter()
        .collect();
    if upstream.is_none() {
        refspecs = remote
            .fetch_refspecs()?
            .iter()
            .flatten()
            .map(str::to_owned)
            .collect();
    }
    if !anonymous {
        refspecs.push(format!("+refs/tags/*:{}*", remote_tag_prefix(name)));
        options.download_tags(AutotagOption::None);
    }
    remote.download(&refspecs, Some(&mut options))?;
    remote.disconnect()?;
    let mut apply = || -> AppResult<()> {
        let received = AtomicBool::new(upstream.is_none());
        let prefix = remote_tag_prefix(name);
        let mut tags = HashMap::new();
        let mut updates = RemoteCallbacks::new();
        updates.update_tips(|name, _, oid| {
            if name.starts_with(&prefix) {
                tags.insert(name.to_owned(), oid);
            }
            if upstream.is_some_and(|(_, target)| name == target) {
                received.store(true, Ordering::SeqCst);
            }
            true
        });
        remote.update_tips(
            Some(&mut updates),
            git2::RemoteUpdateFlags::UPDATE_FETCHHEAD | git2::RemoteUpdateFlags::REPORT_UNCHANGED,
            if anonymous {
                AutotagOption::Auto
            } else {
                AutotagOption::None
            },
            None,
        )?;
        drop(updates);
        if !anonymous {
            sync_remote_tags(repo, name, &tags)?;
        }
        if !received.load(Ordering::SeqCst) {
            return Err(git2::Error::new(
                git2::ErrorCode::NotFound,
                git2::ErrorClass::Reference,
                "未从远端收到配置的上游",
            )
            .into());
        }
        if !anonymous {
            let config = repo.config()?;
            let prune = match config.get_bool(&format!("remote.{name}.prune")) {
                Ok(prune) => prune,
                Err(error) if error.code() == git2::ErrorCode::NotFound => {
                    config.get_bool("fetch.prune").unwrap_or(false)
                }
                Err(error) => return Err(error.into()),
            };
            if prune {
                remote.prune(None)?;
            }
        }
        Ok(())
    };
    control.with_active(|| {
        let applied = apply();
        let oid = upstream.and_then(|(_, target)| {
            repo.find_reference(target)
                .ok()
                .and_then(|reference| reference.target())
        });
        if let Some(temporary) = &temporary {
            match repo.find_reference(temporary) {
                Ok(mut reference) => reference.delete()?,
                Err(error) if error.code() == git2::ErrorCode::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
        if let Some(progress) = progress {
            let mut progress = progress.clone();
            match &applied {
                Ok(()) => progress.succeeded += 1,
                Err(error) => progress.failures.push(format!("{name}: {error}")),
            }
            control.record_fetch(path, progress)?;
        }
        applied?;
        Ok(oid)
    })
}

pub(super) fn fetch_progress_result(
    repo: &Repository,
    progress: &FetchProgress,
    cancelled: bool,
) -> AppResult<GroupUpdateResult> {
    let changes = ref_movements(repo, &progress.before)?;
    Ok(fetch_progress_summary(progress, cancelled, changes))
}

pub(super) fn fetch_progress_summary(
    progress: &FetchProgress,
    cancelled: bool,
    changes: Vec<RefMovement>,
) -> GroupUpdateResult {
    let status = if progress.succeeded == progress.total {
        "ok"
    } else if progress.succeeded > 0 || !changes.is_empty() {
        "partial"
    } else if !progress.failures.is_empty() {
        "failed"
    } else if cancelled {
        "cancelled"
    } else {
        "failed"
    };
    let mut message = format!("已获取 {} / {} 个远端", progress.succeeded, progress.total);
    if cancelled && progress.succeeded < progress.total {
        message.push_str("（取消前）");
    }
    if !progress.failures.is_empty() {
        message.push_str(&format!("。失败：{}", progress.failures.join("; ")));
    }
    GroupUpdateResult {
        status: status.into(),
        message,
        changes,
        ..Default::default()
    }
}

fn ref_movements(
    repo: &Repository,
    before: &HashMap<String, git2::Oid>,
) -> AppResult<Vec<RefMovement>> {
    let after = fetched_refs(repo)?;
    let mut keys: Vec<_> = before.keys().chain(after.keys()).cloned().collect();
    keys.sort();
    keys.dedup();
    let changes = keys
        .into_iter()
        .filter_map(|name| {
            let old = before.get(&name).copied();
            let new = after.get(&name).copied();
            if old == new {
                return None;
            }
            Some(RefMovement {
                name,
                old_oid: old.map(|oid| oid.to_string()),
                new_oid: new.map(|oid| oid.to_string()),
                commits: old
                    .zip(new)
                    .and_then(|(old, new)| repo.graph_ahead_behind(new, old).ok())
                    .map(|(ahead, _)| ahead),
            })
        })
        .collect();
    Ok(changes)
}

fn fetched_refs(repo: &Repository) -> AppResult<HashMap<String, git2::Oid>> {
    let mut refs = HashMap::new();
    for reference in repo.references()? {
        let reference = reference?;
        if reference.is_remote()
            || reference.is_tag()
            || reference
                .name()
                .is_some_and(|name| name.starts_with("refs/angkorgit/remote-tags/"))
        {
            if let (Some(name), Some(oid)) = (reference.name(), reference.target()) {
                refs.insert(name.to_string(), oid);
            }
        }
    }
    Ok(refs)
}

pub fn pull(path: &str, remote_name: &str, mode: Option<&str>) -> AppResult<OpOutcome> {
    pull_with_hooks(path, remote_name, mode, &mut PostHooks::off())
}

pub(crate) fn pull_with_hooks(
    path: &str,
    remote_name: &str,
    mode: Option<&str>,
    hooks: &mut PostHooks,
) -> AppResult<OpOutcome> {
    fetch(path, remote_name, false, false)?;

    let repo = super::repo::open(path)?;
    let head = repo.head()?;
    let branch_name = head
        .shorthand()
        .ok_or_else(|| AppError::other("HEAD 处于游离状态；无法拉取"))?
        .to_string();
    let branch = repo.find_branch(&branch_name, git2::BranchType::Local)?;
    let upstream_name = pull_source(&repo, &branch, &branch_name, remote_name)?;
    let upstream = repo.find_branch(&upstream_name, git2::BranchType::Remote)?;
    let local_oid = branch
        .get()
        .target()
        .ok_or_else(|| AppError::other("分支没有目标"))?;
    let upstream_oid = upstream
        .get()
        .target()
        .ok_or_else(|| AppError::other("上游没有目标"))?;
    let (ahead, behind) = repo.graph_ahead_behind(local_oid, upstream_oid)?;
    let rebase = match mode {
        Some("rebase") => true,
        Some(_) => false,
        None => pull_rebase_configured(&repo),
    };
    drop(upstream);
    drop(branch);
    drop(head);
    drop(repo);

    if rebase && ahead > 0 && behind > 0 {
        return super::branch::rebase_with_hooks(path, &upstream_name, hooks);
    }
    let outcome = super::branch::merge(path, &upstream_name, false)?;
    if let Some(hook) = PostHook::merged(&outcome) {
        hooks.later(hook);
    }
    Ok(outcome)
}

pub(super) fn pull_source(
    repo: &Repository,
    branch: &git2::Branch,
    branch_name: &str,
    remote_name: &str,
) -> AppResult<String> {
    if let Ok(upstream) = branch.upstream() {
        let tracked_remote = branch
            .get()
            .name()
            .and_then(|refname| repo.branch_upstream_remote(refname).ok())
            .and_then(|buf| buf.as_str().map(str::to_string));
        if tracked_remote.as_deref() == Some(remote_name) {
            return Ok(upstream
                .name()?
                .ok_or_else(|| AppError::other("无效的上游名称"))?
                .to_string());
        }
    }
    let same_name = format!("{remote_name}/{branch_name}");
    if repo
        .find_branch(&same_name, git2::BranchType::Remote)
        .is_ok()
    {
        return Ok(same_name);
    }
    Err(AppError::other(format!(
        "{remote_name} 上没有分支 {branch_name}"
    )))
}

pub(super) fn pull_rebase_configured(repo: &Repository) -> bool {
    repo.config()
        .ok()
        .and_then(|config| config.get_string("pull.rebase").ok())
        .map(|value| {
            let value = value.trim().to_ascii_lowercase();
            !(value.is_empty() || matches!(value.as_str(), "false" | "no" | "off" | "0"))
        })
        .unwrap_or(false)
}

fn local_tag_names(repo: &Repository) -> AppResult<Vec<String>> {
    let mut names = Vec::new();
    repo.tag_foreach(|_oid, name_bytes| {
        let full = String::from_utf8_lossy(name_bytes);
        if let Some(name) = full.strip_prefix("refs/tags/") {
            if !name.is_empty() && !name.contains(':') && !name.contains('\0') {
                names.push(name.to_string());
            }
        }
        true
    })?;
    Ok(names)
}

pub(crate) fn push_refspecs(branch: &str, force: bool, tags: &[String]) -> Vec<String> {
    let prefix = if force { "+" } else { "" };
    let mut refspecs = vec![format!("{prefix}refs/heads/{branch}:refs/heads/{branch}")];
    for tag in tags {
        refspecs.push(format!("refs/tags/{tag}:refs/tags/{tag}"));
    }
    refspecs
}

pub fn push(
    path: &str,
    remote_name: &str,
    branch: Option<&str>,
    force: bool,
    with_tags: bool,
    set_upstream: bool,
    no_verify: bool,
) -> AppResult<OpOutcome> {
    let repo = super::repo::open(path)?;
    let branch_name = match branch {
        Some(name) => name.to_string(),
        None => repo
            .head()?
            .shorthand()
            .ok_or_else(|| AppError::other("HEAD 处于游离状态；无法推送"))?
            .to_string(),
    };

    let tags = if with_tags {
        local_tag_names(&repo)?
    } else {
        Vec::new()
    };
    let refspecs = push_refspecs(&branch_name, force, &tags);

    let track_upstream = |repo: &Repository| -> AppResult<()> {
        if set_upstream {
            let mut branch = repo.find_branch(&branch_name, git2::BranchType::Local)?;
            branch.set_upstream(Some(&format!("{remote_name}/{branch_name}")))?;
        }
        Ok(())
    };
    let mut remote = repo.find_remote(remote_name)?;
    let pre_push = PrePush::prepare(&repo, &remote, no_verify)?;
    if !with_tags && tracking_ref_matches(&repo, remote_name, &branch_name) {
        pre_push.run(&repo, &[])?;
        track_upstream(&repo)?;
        return Ok(with_hook_warning(
            OpOutcome {
                status: "up_to_date".into(),
                message: format!("{branch_name} 在 {remote_name} 上已是最新"),
            },
            &pre_push,
        ));
    }

    send(&repo, &mut remote, remote_name, &refspecs, &pre_push)?;
    track_upstream(&repo)?;

    Ok(with_hook_warning(
        OpOutcome {
            status: "ok".into(),
            message: format!(
                "已将 {branch_name} 推送到 {remote_name}{}",
                if force { "（强制）" } else { "" }
            ),
        },
        &pre_push,
    ))
}

pub fn push_specs(
    path: &str,
    remote_name: &str,
    refspecs: &[String],
    no_verify: bool,
) -> AppResult<OpOutcome> {
    push_specs_as(
        path,
        remote_name,
        refspecs,
        no_verify,
        format!("已推送到 {remote_name}"),
    )
}

fn push_specs_as(
    path: &str,
    remote_name: &str,
    refspecs: &[String],
    no_verify: bool,
    done: String,
) -> AppResult<OpOutcome> {
    let repo = super::repo::open(path)?;
    let mut remote = repo.find_remote(remote_name)?;
    let pre_push = PrePush::prepare(&repo, &remote, no_verify)?;
    send(&repo, &mut remote, remote_name, refspecs, &pre_push)?;
    Ok(with_hook_warning(
        OpOutcome {
            status: "ok".into(),
            message: done,
        },
        &pre_push,
    ))
}

fn with_hook_warning(outcome: OpOutcome, pre_push: &PrePush) -> OpOutcome {
    match &pre_push.warning {
        Some(warning) => OpOutcome {
            status: "hooks_skipped".into(),
            message: format!("{}。{warning}", outcome.message),
        },
        None => outcome,
    }
}

fn forced_refs(refspecs: &[String]) -> HashSet<String> {
    refspecs
        .iter()
        .filter_map(|spec| spec.strip_prefix('+'))
        .filter_map(|spec| spec.split_once(':').map(|(_, dst)| dst.to_string()))
        .collect()
}

fn send(
    repo: &Repository,
    remote: &mut git2::Remote<'_>,
    remote_name: &str,
    refspecs: &[String],
    pre_push: &PrePush,
) -> AppResult<()> {
    send_with_lease(repo, remote, remote_name, refspecs, pre_push, None)
}

fn send_with_lease(
    repo: &Repository,
    remote: &mut git2::Remote<'_>,
    remote_name: &str,
    refspecs: &[String],
    pre_push: &PrePush,
    lease: Option<(&str, git2::Oid)>,
) -> AppResult<()> {
    prime_account_bindings(Some(repo));
    let hook_failure: RefCell<Option<AppError>> = RefCell::new(None);
    let approved: RefCell<Option<String>> = RefCell::new(None);
    let mut sent = send_once(
        repo,
        remote,
        refspecs,
        pre_push,
        &hook_failure,
        &approved,
        lease,
    );
    if sent.as_ref().is_err_and(connection_broke) && approved.borrow().is_some() {
        sent = send_once(
            repo,
            remote,
            refspecs,
            pre_push,
            &hook_failure,
            &approved,
            lease,
        );
    }
    if let Some(error) = hook_failure.take() {
        return Err(error);
    }
    let (rejected, server_said) = sent?;
    if !rejected.is_empty() {
        return Err(AppError::other(rejection_message(
            remote_name,
            &rejected,
            &server_lines(&server_said),
        )));
    }
    Ok(())
}

fn connection_broke(error: &git2::Error) -> bool {
    matches!(
        error.class(),
        git2::ErrorClass::Net
            | git2::ErrorClass::Os
            | git2::ErrorClass::Ssh
            | git2::ErrorClass::Http
            | git2::ErrorClass::Ssl
    )
}

fn already_approved(approved: &Option<String>, input: &str) -> bool {
    approved
        .as_deref()
        .is_some_and(|seen| input.lines().all(|line| seen.lines().any(|ok| ok == line)))
}

type Sent = (Vec<(String, String)>, Vec<u8>);

fn send_once(
    repo: &Repository,
    remote: &mut git2::Remote<'_>,
    refspecs: &[String],
    pre_push: &PrePush,
    hook_failure: &RefCell<Option<AppError>>,
    approved: &RefCell<Option<String>>,
    lease: Option<(&str, git2::Oid)>,
) -> Result<Sent, git2::Error> {
    let rejected: Arc<Mutex<Vec<(String, String)>>> = Default::default();
    let server_said: Arc<Mutex<Vec<u8>>> = Default::default();
    let forced = forced_refs(refspecs);
    let mut callbacks = make_callbacks();
    {
        let rejected = Arc::clone(&rejected);
        callbacks.push_update_reference(move |refname, status| {
            if let Some(reason) = status {
                rejected
                    .lock()
                    .unwrap()
                    .push((refname.to_string(), reason.to_string()));
            }
            Ok(())
        });
        let server_said = Arc::clone(&server_said);
        callbacks.sideband_progress(move |data| {
            let mut buffer = server_said.lock().unwrap();
            if buffer.len() < SERVER_MESSAGE_CAP {
                buffer.extend_from_slice(data);
            }
            true
        });
    }
    {
        callbacks.push_negotiation(|updates| {
            if let Some((name, expected)) = lease {
                if !updates
                    .iter()
                    .any(|update| update.dst_refname() == Some(name) && update.src() == expected)
                {
                    return Err(git2::Error::from_str("远端标签已变化，已停止删除"));
                }
            }
            if !pre_push.active() {
                return Ok(());
            }
            let refs: Vec<PushedRef> = updates
                .iter()
                .map(|update| {
                    let remote_ref =
                        String::from_utf8_lossy(update.dst_refname_bytes()).into_owned();
                    PushedRef {
                        local_ref: String::from_utf8_lossy(update.src_refname_bytes()).into_owned(),
                        local: update.dst(),
                        force: forced.contains(&remote_ref),
                        remote_ref,
                        remote: update.src(),
                    }
                })
                .collect();
            let input = pre_push_input(repo, &refs);
            if already_approved(&approved.borrow(), &input) {
                return Ok(());
            }
            pre_push.run_input(repo, &input).map_err(|error| {
                *hook_failure.borrow_mut() = Some(error);
                git2::Error::from_str("the pre-push hook stopped the push")
            })?;
            *approved.borrow_mut() = Some(input);
            Ok(())
        });
    }
    let mut opts = PushOptions::new();
    opts.remote_callbacks(callbacks);
    let specs: Vec<&str> = refspecs.iter().map(String::as_str).collect();
    remote.push(&specs, Some(&mut opts))?;
    let rejected = std::mem::take(&mut *rejected.lock().unwrap());
    let server_said = std::mem::take(&mut *server_said.lock().unwrap());
    Ok((rejected, server_said))
}

const SERVER_MESSAGE_CAP: usize = 8 * 1024;
const SERVER_MESSAGE_LINES: usize = 12;

pub(crate) fn server_lines(raw: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(raw);
    let mut lines: Vec<String> = Vec::new();
    for line in text.split(['\n', '\r']) {
        let line = line.trim();
        let line = line.strip_prefix("remote:").map(str::trim).unwrap_or(line);
        let line = line.trim_matches(|c: char| c == '=' || c == '-' || c == '*' || c == '!');
        let line = line.trim();
        if line.is_empty() || lines.last().is_some_and(|last| last == line) {
            continue;
        }
        lines.push(line.to_string());
        if lines.len() == SERVER_MESSAGE_LINES {
            break;
        }
    }
    lines
}

pub(crate) fn rejection_message(
    remote_name: &str,
    rejected: &[(String, String)],
    server_said: &[String],
) -> String {
    let describe = |(refname, reason): &(String, String)| {
        let (kind, name) = if let Some(tag) = refname.strip_prefix("refs/tags/") {
            ("标签", tag)
        } else if let Some(branch) = refname.strip_prefix("refs/heads/") {
            ("分支", branch)
        } else {
            ("引用", refname.as_str())
        };
        format!("{kind} {name} ({reason})")
    };
    let list = rejected.iter().map(describe).collect::<Vec<_>>().join(", ");
    let mut message = format!(
        "{remote_name} 拒绝了 {list}。此次推送的其他内容均未回滚；请修复被拒的引用后重新推送。"
    );
    if !server_said.is_empty() {
        message.push_str("\n服务器返回：\n");
        message.push_str(&server_said.join("\n"));
    }
    message
}

fn tracking_ref_matches(repo: &Repository, remote_name: &str, branch_name: &str) -> bool {
    let tip = |name: String| repo.find_reference(&name).ok().and_then(|r| r.target());
    let local = tip(format!("refs/heads/{branch_name}"));
    local.is_some() && local == tip(format!("refs/remotes/{remote_name}/{branch_name}"))
}

pub(crate) fn pull_branch_with_hooks(
    path: &str,
    branch_name: &str,
    hooks: &mut PostHooks,
) -> AppResult<OpOutcome> {
    let (upstream_name, remote_name) = {
        let repo = super::repo::open(path)?;
        let branch = repo.find_branch(branch_name, git2::BranchType::Local)?;
        let upstream = branch
            .upstream()
            .map_err(|_| AppError::other(format!("分支 {branch_name} 没有可拉取的上游")))?;
        let upstream_name = upstream
            .name()?
            .ok_or_else(|| AppError::other("无效的上游名称"))?
            .to_string();
        let remote_name = upstream_name
            .split('/')
            .next()
            .unwrap_or("origin")
            .to_string();
        (upstream_name, remote_name)
    };

    fetch(path, &remote_name, false, false)?;

    let repo = super::repo::open(path)?;
    let is_head = repo
        .head()
        .ok()
        .and_then(|h| h.shorthand().map(String::from))
        .as_deref()
        == Some(branch_name);
    if is_head {
        let outcome = super::branch::merge(path, &upstream_name, false)?;
        if let Some(hook) = PostHook::merged(&outcome) {
            hooks.later(hook);
        }
        return Ok(outcome);
    }

    let branch = repo.find_branch(branch_name, git2::BranchType::Local)?;
    let upstream = branch.upstream()?;
    let local_oid = branch
        .get()
        .target()
        .ok_or_else(|| AppError::other("分支没有目标"))?;
    let upstream_oid = upstream
        .get()
        .target()
        .ok_or_else(|| AppError::other("上游没有目标"))?;

    if local_oid == upstream_oid {
        return Ok(OpOutcome {
            status: "up_to_date".into(),
            message: format!("{branch_name} 已是最新"),
        });
    }
    let (ahead, behind) = repo.graph_ahead_behind(local_oid, upstream_oid)?;
    if behind == 0 {
        return Ok(OpOutcome {
            status: "up_to_date".into(),
            message: format!("{branch_name} 领先 {upstream_name}——无需拉取"),
        });
    }
    if ahead > 0 {
        return Err(AppError::other(format!(
            "{branch_name} 与 {upstream_name} 已分叉——请将其检出以合并"
        )));
    }
    let mut reference = repo.find_reference(&format!("refs/heads/{branch_name}"))?;
    reference.set_target(upstream_oid, &format!("拉取：快进到 {upstream_name}"))?;
    Ok(OpOutcome {
        status: "fast_forward".into(),
        message: format!("已将 {branch_name} 快进到 {upstream_name}"),
    })
}

const PR_HEAD_TMP_REF: &str = "refs/angkorgit/pr-head";

pub fn checkout_remote_ref(
    path: &str,
    remote_name: &str,
    source_ref: &str,
    local_branch: &str,
    track: bool,
) -> AppResult<()> {
    if !source_ref.starts_with("refs/") {
        return Err(AppError::other("源引用必须是完全限定形式（refs/…）"));
    }
    let branch_ref = format!("refs/heads/{local_branch}");
    if !git2::Reference::is_valid_name(&branch_ref) {
        return Err(AppError::other(format!("“{local_branch}”不是有效的分支名")));
    }

    let repo = super::repo::open(path)?;
    prime_account_bindings(Some(&repo));

    if track {
        let refspec = format!("+{source_ref}:refs/remotes/{remote_name}/{local_branch}");
        let mut remote = repo.find_remote(remote_name)?;
        let mut opts = FetchOptions::new();
        opts.remote_callbacks(make_callbacks());
        opts.download_tags(AutotagOption::Auto);
        remote.fetch(&[refspec.as_str()], Some(&mut opts), None)?;
        drop(remote);
        let target = repo
            .find_reference(&format!("refs/remotes/{remote_name}/{local_branch}"))?
            .peel_to_commit()?
            .id();
        point_branch_and_checkout(&repo, local_branch, target)?;
        let mut branch = repo.find_branch(local_branch, git2::BranchType::Local)?;
        branch.set_upstream(Some(&format!("{remote_name}/{local_branch}")))?;
        return Ok(());
    }

    {
        let refspec = format!("+{source_ref}:{PR_HEAD_TMP_REF}");
        let mut remote = repo.find_remote(remote_name)?;
        let mut opts = FetchOptions::new();
        opts.remote_callbacks(make_callbacks());
        opts.download_tags(AutotagOption::Auto);
        remote.fetch(&[refspec.as_str()], Some(&mut opts), None)?;
    }
    let target = repo.find_reference(PR_HEAD_TMP_REF)?.peel_to_commit()?.id();
    let result = point_branch_and_checkout(&repo, local_branch, target);
    if let Ok(mut tmp) = repo.find_reference(PR_HEAD_TMP_REF) {
        let _ = tmp.delete();
    }
    result
}

fn point_branch_and_checkout(
    repo: &Repository,
    local_branch: &str,
    target: git2::Oid,
) -> AppResult<()> {
    let branch_ref = format!("refs/heads/{local_branch}");
    if let Some(current) = repo
        .find_reference(&branch_ref)
        .ok()
        .and_then(|reference| reference.target())
    {
        if current != target && !repo.graph_descendant_of(target, current)? {
            return Err(AppError::other(format!(
                "本地分支 {local_branch} 有不在该拉取请求上的提交—— \
                 请先将其删除或重命名"
            )));
        }
    }
    let commit = repo.find_commit(target)?;
    let mut builder = CheckoutBuilder::new();
    builder.safe();
    repo.checkout_tree(commit.as_object(), Some(&mut builder))?;
    repo.reference(&branch_ref, target, true, "pull request checkout")?;
    repo.set_head(&branch_ref)?;
    Ok(())
}

pub fn push_tag(path: &str, remote_name: &str, tag: &str, no_verify: bool) -> AppResult<OpOutcome> {
    push_specs_as(
        path,
        remote_name,
        &[format!("refs/tags/{tag}:refs/tags/{tag}")],
        no_verify,
        format!("已将标签 {tag} 推送到 {remote_name}"),
    )
}

pub fn delete_remote_tag(path: &str, remote_name: &str, tag: &str) -> AppResult<OpOutcome> {
    push_specs_as(
        path,
        remote_name,
        &[format!(":refs/tags/{tag}")],
        true,
        format!("已从 {remote_name} 删除标签 {tag}"),
    )
}

pub fn clone(
    url: &str,
    into: &str,
    branch: Option<&str>,
    account: Option<&AccountRef>,
    on_progress: impl Fn(u32) + Send,
) -> AppResult<String> {
    prime_account_bindings(None);
    let saved = account
        .map(|account| {
            let (account, token) = account.with_token()?;
            SavedClone::new(&account, token, url)
        })
        .transpose()?;
    let repo = clone_repository(url, Path::new(into), branch, saved, on_progress)?;
    let root = repo
        .workdir()
        .unwrap_or_else(|| repo.path())
        .to_string_lossy()
        .trim_end_matches('/')
        .to_string();
    Ok(root)
}

struct SavedClone {
    url: reqwest::Url,
    account: AccountRef,
    token: String,
}

impl SavedClone {
    fn new(account: &AccountInfo, token: String, url: &str) -> AppResult<Self> {
        let url = accounts::clone_url(account, url).ok_or_else(|| {
            AppError::other("The clone URL does not match the selected saved account.")
        })?;
        Ok(Self {
            url,
            account: AccountRef {
                host: account.host.clone(),
                username: account.username.clone(),
            },
            token,
        })
    }

    fn callbacks(self) -> RemoteCallbacks<'static> {
        let mut callbacks = RemoteCallbacks::new();
        let mut offered = false;
        callbacks.credentials(move |url, _, allowed| {
            if reqwest::Url::parse(url).is_ok_and(|url| url.origin() == self.url.origin())
                && allowed.contains(CredentialType::USER_PASS_PLAINTEXT)
            {
                if offered {
                    return Err(git2::Error::new(
                        git2::ErrorCode::Auth,
                        git2::ErrorClass::Http,
                        format!(
                            "This repository refused the saved account {} on {}. Check repository access or reconnect the account in Settings → Authentication.",
                            self.account.username, self.account.host
                        ),
                    ));
                }
                let credential = Cred::userpass_plaintext(&self.account.username, &self.token)?;
                offered = true;
                return Ok(credential);
            }
            Err(git2::Error::from_str(&format!(
                "Could not authenticate with {} on {}. Check repository access or reconnect the account in Settings → Authentication.",
                self.account.username, self.account.host
            )))
        });
        callbacks
    }
}

fn clone_repository(
    url: &str,
    into: &Path,
    branch: Option<&str>,
    saved: Option<SavedClone>,
    on_progress: impl Fn(u32) + Send,
) -> AppResult<Repository> {
    let mut builder = git2::build::RepoBuilder::new();
    let mut opts = FetchOptions::new();
    let saved_url = saved.as_ref().map(|saved| saved.url.to_string());
    let mut callbacks = if let Some(saved) = saved {
        let host = accounts::host_of_url(saved.url.as_str()).expect("saved clone URL has a host");
        let binding = format!("{host}={}", saved.account.username);
        builder.remote_create(move |repo, name, url| {
            repo.config()?
                .open_level(git2::ConfigLevel::Local)?
                .set_str("angkorgit.accounts", &binding)?;
            repo.remote(name, url)
        });
        opts.follow_redirects(RemoteRedirect::None);
        saved.callbacks()
    } else {
        make_callbacks()
    };
    let mut last_pct: Option<u32> = None;
    callbacks.transfer_progress(move |stats| {
        let total = stats.total_objects().max(1);
        let pct = (stats.received_objects() * 100 / total) as u32;
        if last_pct != Some(pct) {
            last_pct = Some(pct);
            on_progress(pct);
        }
        true
    });
    opts.remote_callbacks(callbacks);
    builder.fetch_options(opts);
    if let Some(branch) = branch {
        builder.branch(branch);
    }

    Ok(builder.clone(saved_url.as_deref().unwrap_or(url), into)?)
}

#[allow(dead_code)]
pub fn checkout_head_force(repo: &Repository) -> AppResult<()> {
    let mut builder = CheckoutBuilder::new();
    builder.force();
    repo.checkout_head(Some(&mut builder))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn remote_tag_namespaces_follow_remote_lifecycle() {
        let dir = std::env::temp_dir().join(format!(
            "angkorgit-remote-tags-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let repo = git2::Repository::init(&dir).unwrap();
        let oid = repo.blob(b"tag target").unwrap();
        for name in ["origin", "origin/team", "origin-team"] {
            repo.remote(name, "https://example.com/repo.git").unwrap();
            let reference = format!("{}release/v1", super::remote_tag_prefix(name));
            repo.reference(&reference, oid, false, "fixture").unwrap();
            assert_eq!(
                super::remote_tag_source(&repo, &reference),
                Some((name.to_owned(), "release/v1".to_owned()))
            );
        }
        let path = dir.to_str().unwrap();
        super::edit(
            path,
            "origin/team",
            "upstream/team",
            "https://example.com/repo.git",
        )
        .unwrap();
        assert!(repo
            .find_reference(&format!(
                "{}release/v1",
                super::remote_tag_prefix("origin/team")
            ))
            .is_err());
        assert!(repo
            .find_reference(&format!(
                "{}release/v1",
                super::remote_tag_prefix("upstream/team")
            ))
            .is_ok());
        super::remove(path, "upstream/team").unwrap();
        assert!(repo
            .find_reference(&format!(
                "{}release/v1",
                super::remote_tag_prefix("upstream/team")
            ))
            .is_err());
        for name in ["origin", "origin-team"] {
            assert!(repo
                .find_reference(&format!("{}release/v1", super::remote_tag_prefix(name)))
                .is_ok());
        }
        super::edit(
            path,
            "origin",
            "origin",
            "https://example.com/different.git",
        )
        .unwrap();
        assert!(repo
            .find_reference(&format!("{}release/v1", super::remote_tag_prefix("origin")))
            .is_err());
        assert!(repo
            .find_reference(&format!(
                "{}release/v1",
                super::remote_tag_prefix("origin-team")
            ))
            .is_ok());
        drop(repo);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn delete_lease_rejects_remote_change_during_push_negotiation() {
        let dir = std::env::temp_dir().join(format!(
            "angkorgit-tag-lease-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let repo = Repository::init(dir.join("local")).unwrap();
        let bare = Repository::init_bare(dir.join("remote.git")).unwrap();
        let sig = git2::Signature::now("Test", "test@example.com").unwrap();
        let tree = bare
            .find_tree(bare.treebuilder(None).unwrap().write().unwrap())
            .unwrap();
        let commit = bare.commit(None, &sig, &sig, "commit", &tree, &[]).unwrap();
        let object = bare.find_object(commit, None).unwrap();
        let advertised = bare.tag("v1", &object, &sig, "before", false).unwrap();
        let moved = bare
            .tag("v1", &object, &sig, "changed annotation", true)
            .unwrap();
        let mut remote = repo
            .remote("origin", bare.path().to_str().unwrap())
            .unwrap();
        let pre_push = PrePush::prepare(&repo, &remote, true).unwrap();
        let error = send_with_lease(
            &repo,
            &mut remote,
            "origin",
            &[":refs/tags/v1".into()],
            &pre_push,
            Some(("refs/tags/v1", advertised)),
        )
        .unwrap_err();
        assert!(error.to_string().contains("远端标签已变化"), "{error}");
        assert_eq!(
            bare.find_reference("refs/tags/v1").unwrap().target(),
            Some(moved)
        );
        // Accepting the refreshed raw tag OID proves annotated tags use the raw lease.
        send_with_lease(
            &repo,
            &mut remote,
            "origin",
            &[":refs/tags/v1".into()],
            &pre_push,
            Some(("refs/tags/v1", moved)),
        )
        .unwrap();
        assert!(bare.find_reference("refs/tags/v1").is_err());
        drop(remote);
        drop(object);
        drop(tree);
        drop(bare);
        drop(repo);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rejection_message_names_each_ref_like_git_does() {
        let message = super::rejection_message(
            "origin",
            &[
                ("refs/tags/v1.0".to_string(), "already exists".to_string()),
                (
                    "refs/heads/main".to_string(),
                    "non-fast-forward".to_string(),
                ),
            ],
            &[],
        );
        assert!(
            message.starts_with(
                "origin 拒绝了 标签 v1.0 (already exists), 分支 main (non-fast-forward)"
            ),
            "{message}"
        );
        assert!(!message.contains("refs/"));
        assert!(!message.contains("服务器返回"));
    }

    #[test]
    fn rejection_message_quotes_what_the_server_said() {
        let said = super::server_lines(
            b"remote: \nremote: error: GH006: Protected branch update failed for refs/heads/main.\r\n\
              remote: error: GH006: Protected branch update failed for refs/heads/main.\n\
              remote: ----------------------------------------------------------\n\
              remote: error: Changes must be made through a pull request.\n\n",
        );
        assert_eq!(
            said,
            vec![
                "error: GH006: Protected branch update failed for refs/heads/main.".to_string(),
                "error: Changes must be made through a pull request.".to_string(),
            ]
        );
        let message = super::rejection_message(
            "origin",
            &[(
                "refs/heads/main".to_string(),
                "pre-receive hook declined".to_string(),
            )],
            &said,
        );
        assert!(message.starts_with("origin 拒绝了 分支 main (pre-receive hook declined)。"));
        assert!(message.ends_with(
            "服务器返回：\nerror: GH006: Protected branch update failed for refs/heads/main.\n\
             error: Changes must be made through a pull request."
        ));
    }

    #[test]
    fn server_lines_cap_the_quoted_output() {
        let noisy = (0..40).map(|i| format!("line {i}\n")).collect::<String>();
        let said = super::server_lines(noisy.as_bytes());
        assert_eq!(said.len(), super::SERVER_MESSAGE_LINES);
        assert_eq!(said[0], "line 0");
        assert!(super::server_lines(b"\n   \n=====\n").is_empty());
    }

    use super::*;

    fn home() -> PathBuf {
        PathBuf::from("/Users/tester")
    }

    #[test]
    fn parses_account_bindings_from_repo_config() {
        let map = parse_account_bindings("github.com=dara-work, gitlab.com=dara");
        assert_eq!(map.get("github.com"), Some(&"dara-work".to_string()));
        assert_eq!(map.get("gitlab.com"), Some(&"dara".to_string()));
    }

    #[test]
    fn ignores_malformed_account_bindings() {
        let map = parse_account_bindings("nonsense,=user,host=, GitHub.com=Dara ");
        assert_eq!(map.len(), 1);
        assert_eq!(map.get("github.com"), Some(&"Dara".to_string()));
    }

    #[test]
    fn generation_uses_the_base_name_when_it_is_free() {
        let base = PathBuf::from("/Users/tester/.ssh/angkorgit_rsa");
        assert_eq!(free_key_path(&base, |_| false), Some(base.clone()));
    }

    #[test]
    fn generation_never_targets_an_existing_key() {
        let base = PathBuf::from("/Users/tester/.ssh/angkorgit_rsa");
        let taken = |p: &Path| p == base || p.ends_with("angkorgit_rsa_2");
        assert_eq!(
            free_key_path(&base, taken),
            Some(PathBuf::from("/Users/tester/.ssh/angkorgit_rsa_3"))
        );
    }

    #[test]
    fn expands_a_leading_tilde() {
        assert_eq!(
            expand_home("~/.ssh/work_key", Some(&home())),
            PathBuf::from("/Users/tester/.ssh/work_key")
        );
    }

    #[test]
    fn expands_a_leading_tilde_with_repeated_slashes() {
        assert_eq!(
            expand_home("~//src/repo/project.gitconfig", Some(&home())),
            home().join("src/repo/project.gitconfig")
        );
    }

    #[test]
    fn leaves_absolute_paths_alone() {
        assert_eq!(
            expand_home("/etc/keys/deploy", Some(&home())),
            PathBuf::from("/etc/keys/deploy")
        );
    }

    #[test]
    fn configured_key_is_tried_before_the_defaults() {
        let candidates = ssh_key_candidates(Some("~/.ssh/id_ed25519_work"), Some(&home()), &[]);
        assert_eq!(
            candidates[0],
            PathBuf::from("/Users/tester/.ssh/id_ed25519_work")
        );
        assert_eq!(candidates.len(), 3);
    }

    #[test]
    fn defaults_are_used_when_nothing_is_configured() {
        let candidates = ssh_key_candidates(None, Some(&home()), &[]);
        assert_eq!(
            candidates,
            vec![
                PathBuf::from("/Users/tester/.ssh/id_ed25519"),
                PathBuf::from("/Users/tester/.ssh/id_rsa"),
            ]
        );
    }

    #[test]
    fn a_configured_default_is_not_offered_twice() {
        let candidates = ssh_key_candidates(Some("~/.ssh/id_rsa"), Some(&home()), &[]);
        assert_eq!(candidates.len(), 2);
        assert_eq!(candidates[0], PathBuf::from("/Users/tester/.ssh/id_rsa"));
        assert_eq!(
            candidates[1],
            PathBuf::from("/Users/tester/.ssh/id_ed25519")
        );
    }

    #[test]
    fn other_keys_in_dot_ssh_are_tried_after_the_defaults() {
        let discovered = vec![
            PathBuf::from("/Users/tester/.ssh/id_ed25519"),
            PathBuf::from("/Users/tester/.ssh/work_gitlab"),
        ];
        let candidates = ssh_key_candidates(None, Some(&home()), &discovered);
        assert_eq!(
            candidates,
            vec![
                PathBuf::from("/Users/tester/.ssh/id_ed25519"),
                PathBuf::from("/Users/tester/.ssh/id_rsa"),
                PathBuf::from("/Users/tester/.ssh/work_gitlab"),
            ]
        );
    }

    #[test]
    fn the_candidate_list_is_capped() {
        let discovered: Vec<PathBuf> = (0..10)
            .map(|n| PathBuf::from(format!("/Users/tester/.ssh/key_{n}")))
            .collect();
        assert_eq!(
            ssh_key_candidates(Some("~/.ssh/chosen"), Some(&home()), &discovered).len(),
            5
        );
    }

    #[test]
    fn blank_configuration_is_ignored() {
        assert_eq!(ssh_key_candidates(Some("   "), Some(&home()), &[]).len(), 2);
    }

    fn git_auth_server(accepts_token: bool) -> (SavedClone, std::thread::JoinHandle<()>) {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;
        use std::time::Duration;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let host = listener.local_addr().unwrap().to_string();
        let url = format!("http://{host}/origin.git");
        let server = std::thread::spawn(move || {
            for authorized in [false, true] {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let headers: Vec<_> = BufReader::new(&stream)
                    .lines()
                    .map(Result::unwrap)
                    .take_while(|line| !line.is_empty())
                    .collect();
                let authorization = headers.iter().find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("authorization")
                        .then(|| value.trim())
                });
                if authorized {
                    assert_eq!(
                        authorization,
                        Some("Basic cGVyc29uYWw6c2VsZWN0ZWQtdG9rZW4=")
                    );
                } else {
                    assert!(authorization.is_none());
                }
                if authorized && accepts_token {
                    let service = "# service=git-upload-pack\n";
                    let ref_line = format!(
                        "{} capabilities^{{}}\0symref=HEAD:refs/heads/main\n",
                        "0".repeat(40)
                    );
                    let body = format!(
                        "{:04x}{service}0000{:04x}{ref_line}0000",
                        service.len() + 4,
                        ref_line.len() + 4
                    );
                    write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/x-git-upload-pack-advertisement\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
                } else {
                    write!(stream, "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"test\"\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").unwrap();
                }
            }
        });
        let saved = SavedClone {
            url: reqwest::Url::parse(&url).unwrap(),
            account: AccountRef {
                host,
                username: "personal".into(),
            },
            token: "selected-token".into(),
        };
        (saved, server)
    }

    #[test]
    fn saved_account_clone_authenticates_and_records_the_local_binding() {
        let target = tempfile::tempdir().unwrap();
        let (saved, server) = git_auth_server(true);
        let host = saved.account.host.clone();
        let url = saved.url.to_string();
        let repo = clone_repository(
            &url,
            &target.path().join("cloned"),
            None,
            Some(saved),
            |_| {},
        )
        .unwrap();
        server.join().unwrap();
        assert_eq!(
            read_account_bindings(&repo).get(&host).map(String::as_str),
            Some("personal")
        );
        assert_eq!(
            repo.find_remote("origin").unwrap().url(),
            Some(url.as_str())
        );
    }

    #[test]
    fn saved_account_clone_reports_a_refusal_as_a_repository_auth_error() {
        let target = tempfile::tempdir().unwrap();
        let (saved, server) = git_auth_server(false);
        let url = saved.url.to_string();
        let result = clone_repository(
            &url,
            &target.path().join("cloned"),
            None,
            Some(saved),
            |_| {},
        );
        let Err(AppError::Git(error)) = result else {
            panic!("expected clone authentication to fail")
        };
        server.join().unwrap();
        assert_eq!(error.code(), git2::ErrorCode::Auth);
        assert!(error
            .message()
            .contains("This repository refused the saved account"));
    }

    #[test]
    fn plain_push_refspecs_have_no_force_prefix() {
        assert_eq!(
            push_refspecs("main", false, &["v1".into()]),
            vec![
                "refs/heads/main:refs/heads/main".to_string(),
                "refs/tags/v1:refs/tags/v1".to_string(),
            ]
        );
    }

    #[test]
    fn force_push_forces_only_the_branch_refspec() {
        assert_eq!(
            push_refspecs("main", true, &["v1".into()]),
            vec![
                "+refs/heads/main:refs/heads/main".to_string(),
                "refs/tags/v1:refs/tags/v1".to_string(),
            ]
        );
    }

    #[test]
    fn push_without_tags_sends_only_the_branch() {
        assert_eq!(
            push_refspecs("feature/x", true, &[]),
            vec!["+refs/heads/feature/x:refs/heads/feature/x".to_string()]
        );
    }

    #[test]
    fn a_retried_push_skips_only_updates_the_pre_push_hook_already_saw() {
        let seen =
            Some("refs/heads/a 1 refs/heads/a 0\nrefs/tags/v1 1 refs/tags/v1 0\n".to_string());
        assert!(super::already_approved(
            &seen,
            "refs/heads/a 1 refs/heads/a 0\nrefs/tags/v1 1 refs/tags/v1 0\n"
        ));
        assert!(super::already_approved(
            &seen,
            "refs/tags/v1 1 refs/tags/v1 0\n"
        ));
        assert!(super::already_approved(&seen, ""));
        assert!(!super::already_approved(
            &seen,
            "refs/heads/a 1 refs/heads/a 2\n"
        ));
        assert!(!super::already_approved(&None, ""));
    }
}
