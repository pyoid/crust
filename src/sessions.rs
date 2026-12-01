//! Read-only access to pi's session files: where they live, short summaries for
//! the sidebar and pi-gui's single-writer leases. Never writes into pi's data.
//!
//! All functions block on the filesystem; call them from a background task.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, SystemTime};

use serde_json::Value;

/// pi-gui refreshes its leases every minute and treats them as stale after five.
const LEASE_TTL: Duration = Duration::from_secs(5 * 60);
const TITLE_MAX_CHARS: usize = 80;

#[derive(Clone, Debug)]
pub struct SessionSummary {
    pub path: PathBuf,
    pub title: String,
    pub modified: SystemTime,
}

/// The most recently modified sessions whose header `cwd` is `workspace`.
/// Sessions without a user message and without a name are skipped: pi creates
/// them, but there is nothing to resume.
pub fn list_sessions(workspace: &Path, limit: usize) -> Vec<SessionSummary> {
    let mut seen = HashSet::new();
    let mut candidates = Vec::new();
    for directory in session_directories(workspace) {
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path
                .extension()
                .is_none_or(|extension| extension != "jsonl")
            {
                continue;
            }
            let Ok(modified) = entry.metadata().and_then(|metadata| metadata.modified()) else {
                continue;
            };
            if seen.insert(path.clone()) {
                candidates.push((path, modified));
            }
        }
    }
    candidates.sort_by(|left, right| right.1.cmp(&left.1));

    candidates
        .into_iter()
        .filter_map(|(path, modified)| {
            let title = read_title(&path, workspace)?;
            Some(SessionSummary {
                path,
                title,
                modified,
            })
        })
        .take(limit)
        .collect()
}

/// Mirrors pi's lookup order: `PI_CODING_AGENT_SESSION_DIR`, the project and
/// global `sessionDir` settings, then `<agent dir>/sessions`. Sessions are
/// normally grouped in a per-workspace subdirectory; a custom directory may be
/// flat, so both locations are scanned and filtered by the header `cwd`.
pub fn session_directories(workspace: &Path) -> Vec<PathBuf> {
    let base = std::env::var_os("PI_CODING_AGENT_SESSION_DIR")
        .map(PathBuf::from)
        .or_else(|| setting_session_dir(&workspace.join(".pi/settings.json")))
        .or_else(sessions_root);

    let Some(base) = base else {
        return Vec::new();
    };
    let base = if base.is_relative() {
        workspace.join(base)
    } else {
        base
    };
    vec![base.join(encode_workspace(workspace)), base]
}

/// pi's session folder when no project overrides it.
fn sessions_root() -> Option<PathBuf> {
    let agent_directory = std::env::var_os("PI_CODING_AGENT_DIR")
        .map(PathBuf::from)
        .or_else(|| home_directory().map(|home| home.join(".pi/agent")))?;
    std::env::var_os("PI_CODING_AGENT_SESSION_DIR")
        .map(PathBuf::from)
        .or_else(|| setting_session_dir(&agent_directory.join("settings.json")))
        .or_else(|| Some(agent_directory.join("sessions")))
}

/// A folder pi has worked in, found from its session history.
#[derive(Clone, Debug)]
pub struct PastProject {
    pub path: PathBuf,
    pub sessions: usize,
    pub modified: SystemTime,
}

/// Folders that still exist and have pi sessions, most recent first.
/// pi groups sessions by folder, so one header per group names it.
pub fn past_projects(limit: usize) -> Vec<PastProject> {
    let Some(root) = sessions_root() else {
        return Vec::new();
    };
    let Ok(groups) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut projects: Vec<PastProject> = Vec::new();
    for group in groups.flatten().filter(|entry| entry.path().is_dir()) {
        let Ok(files) = fs::read_dir(group.path()) else {
            continue;
        };
        let mut newest: Option<(SystemTime, PathBuf)> = None;
        let mut sessions = 0;
        for file in files.flatten() {
            let path = file.path();
            if path.extension().is_none_or(|extension| extension != "jsonl") {
                continue;
            }
            sessions += 1;
            let modified = file.metadata().and_then(|meta| meta.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
            if newest.as_ref().is_none_or(|(time, _)| modified > *time) {
                newest = Some((modified, path));
            }
        }
        let Some((modified, file)) = newest else {
            continue;
        };
        let Some(cwd) = File::open(&file).ok().and_then(|file| {
            let mut line = Vec::new();
            BufReader::new(file).read_until(b'\n', &mut line).ok()?;
            let header: Value = serde_json::from_slice(trim_line(&line)).ok()?;
            Some(PathBuf::from(header["cwd"].as_str()?))
        }) else {
            continue;
        };
        if cwd.is_dir() && !projects.iter().any(|project| project.path == cwd) {
            projects.push(PastProject { path: cwd, sessions, modified });
        }
    }
    projects.sort_by(|left, right| right.modified.cmp(&left.modified));
    projects.truncate(limit);
    projects
}

fn setting_session_dir(settings_path: &Path) -> Option<PathBuf> {
    let settings: Value = serde_json::from_slice(&fs::read(settings_path).ok()?).ok()?;
    settings["sessionDir"].as_str().map(PathBuf::from)
}

/// `/Users/me/project` → `--Users-me-project--`, as documented in pi's session format.
fn encode_workspace(workspace: &Path) -> String {
    let path = workspace.to_string_lossy();
    let trimmed = path.trim_start_matches(['/', '\\']);
    format!("--{}--", trimmed.replace(['/', '\\', ':'], "-"))
}

/// Session name if one was set, otherwise the first user message. Only lines
/// that can matter are parsed as JSON, so large sessions stay cheap to scan.
fn read_title(path: &Path, workspace: &Path) -> Option<String> {
    let mut reader = BufReader::new(File::open(path).ok()?);
    let mut line = Vec::new();

    reader.read_until(b'\n', &mut line).ok()?;
    let header: Value = serde_json::from_slice(trim_line(&line)).ok()?;
    if header["type"] != "session" || !same_directory(header["cwd"].as_str()?, workspace) {
        return None;
    }

    let mut first_user_text: Option<String> = None;
    let mut session_name: Option<String> = None;
    loop {
        line.clear();
        match reader.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let text = trim_line(&line);
        let is_session_info = contains(text, br#""type":"session_info""#);
        let is_user_message = first_user_text.is_none() && contains(text, br#""role":"user""#);
        if !is_session_info && !is_user_message {
            continue;
        }
        let Ok(entry) = serde_json::from_slice::<Value>(text) else {
            continue;
        };
        if entry["type"] == "session_info" {
            // The latest entry wins; an absent name clears an earlier one.
            session_name = entry["name"]
                .as_str()
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_string);
        } else if entry["type"] == "message" && entry["message"]["role"] == "user" {
            first_user_text = Some(message_text(&entry["message"]));
        }
    }

    let title = session_name.or(first_user_text)?;
    Some(one_line(
        &crate::attachments::display_text(&title),
        TITLE_MAX_CHARS,
    ))
}

/// The sidebar title of a session file whose header `cwd` is `workspace`.
pub fn session_title(path: &Path, workspace: &Path) -> Option<String> {
    read_title(path, workspace)
}

/// Who else holds `session` open, according to pi-gui's lease convention.
/// pi itself does not prevent two writers, so this is the only signal we get.
pub fn foreign_lease_holder(session: &Path) -> Option<String> {
    let lease_path = PathBuf::from(format!("{}.lease", session.display()));
    let age = fs::metadata(&lease_path)
        .and_then(|metadata| metadata.modified())
        .ok()?
        .elapsed()
        .unwrap_or_default();
    if age > LEASE_TTL {
        return None;
    }
    let lease: Value = serde_json::from_slice(&fs::read(&lease_path).ok()?).ok()?;
    if let Some(pid) = lease["pid"].as_u64()
        && !process_is_alive(pid)
    {
        return None;
    }
    Some(
        lease["surface"]
            .as_str()
            .unwrap_or("another app")
            .to_string(),
    )
}

#[cfg(windows)]
fn process_is_alive(pid: u64) -> bool {
    crate::platform::command("tasklist")
        .args(["/NH", "/FO", "CSV", "/FI", &format!("PID eq {pid}")])
        .stderr(Stdio::null())
        .output()
        .is_ok_and(|output| String::from_utf8_lossy(&output.stdout).contains(&format!("\"{pid}\"")))
}

#[cfg(not(windows))]
fn process_is_alive(pid: u64) -> bool {
    crate::platform::command("kill")
        .args(["-0", &pid.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

pub fn message_text(message: &Value) -> String {
    if let Some(text) = message["content"].as_str() {
        return text.to_string();
    }
    message["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|block| block["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn one_line(text: &str, limit: usize) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    match line.char_indices().nth(limit) {
        Some((index, _)) => format!("{}…", &line[..index]),
        None => line.to_string(),
    }
}

/// "now", "5m", "3h", "2d".
pub fn relative_age(modified: SystemTime) -> String {
    let seconds = modified.elapsed().map_or(0, |elapsed| elapsed.as_secs());
    match seconds {
        0..60 => "now".to_string(),
        60..3_600 => format!("{}min", seconds / 60),
        3_600..86_400 => format!("{}h", seconds / 3_600),
        _ => format!("{}d", seconds / 86_400),
    }
}

/// `/Users/me/project` → `~/project`.
pub fn display_path(path: &Path) -> String {
    match home_directory() {
        Some(home) => match path.strip_prefix(&home) {
            Ok(relative_path) => format!("~/{}", relative_path.display()),
            Err(_) => path.display().to_string(),
        },
        None => path.display().to_string(),
    }
}

pub fn home_directory() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// The app's own files (settings, projects, plugins): `~/Library/Application
/// Support/crust` on macOS, `$XDG_CONFIG_HOME/crust` (`~/.config/crust`)
/// elsewhere.
pub fn app_data_directory() -> Option<PathBuf> {
    let base = if cfg!(target_os = "macos") {
        home_directory()?.join("Library/Application Support")
    } else {
        xdg_directory("XDG_CONFIG_HOME", ".config")?
    };
    Some(data_directory_in(&base))
}

/// `crust`, unless only the folder from when the app was called Windowpane
/// exists: pi records chats by their folder's full path, so moving it would
/// orphan them. That folder simply keeps being used.
fn data_directory_in(base: &Path) -> PathBuf {
    let current = base.join("crust");
    let legacy = base.join("windowpane");
    if !current.exists() && legacy.is_dir() { legacy } else { current }
}

/// Downloads that can be thrown away: `~/Library/Caches/pi-gpui` on macOS,
/// `$XDG_CACHE_HOME/pi-gpui` (`~/.cache/pi-gpui`) elsewhere.
pub fn app_cache_directory() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        return Some(home_directory()?.join("Library/Caches/crust"));
    }
    Some(xdg_directory("XDG_CACHE_HOME", ".cache")?.join("crust"))
}

/// An XDG base directory; relative values are ignored, as the spec says.
fn xdg_directory(variable: &str, fallback: &str) -> Option<PathBuf> {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| Some(home_directory()?.join(fallback)))
}

/// Windows canonical paths come back verbatim (`\\?\C:\...`), but pi and
/// its session folders use the plain form; turn them back.
pub fn plain_path(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        let text = path.to_string_lossy();
        if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{rest}"));
        }
        if let Some(rest) = text.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
    }
    path
}

pub(crate) fn same_directory(cwd: &str, workspace: &Path) -> bool {
    let cwd = Path::new(cwd);
    cwd == workspace || cwd.canonicalize().map(plain_path).is_ok_and(|cwd| cwd == workspace)
}

pub(crate) fn trim_line(line: &[u8]) -> &[u8] {
    let mut end = line.len();
    while end > 0 && matches!(line[end - 1], b'\n' | b'\r') {
        end -= 1;
    }
    &line[..end]
}

pub(crate) fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    #[cfg(windows)]
    #[test]
    fn verbatim_paths_become_plain() {
        assert_eq!(plain_path(PathBuf::from(r"\\?\C:\a\b")), PathBuf::from(r"C:\a\b"));
        assert_eq!(plain_path(PathBuf::from(r"\\?\UNC\srv\x")), PathBuf::from(r"\\srv\x"));
        assert_eq!(plain_path(PathBuf::from(r"C:\a")), PathBuf::from(r"C:\a"));
    }

    #[test]
    fn workspace_encoding_matches_pi() {
        assert_eq!(
            encode_workspace(Path::new("/Users/me/projects/pi-gpui")),
            "--Users-me-projects-pi-gpui--"
        );
    }

    #[test]
    fn title_prefers_latest_session_name() {
        let directory = std::env::temp_dir().join(format!("pi-gpui-test-{}", std::process::id()));
        fs::create_dir_all(&directory).expect("temp dir");
        let workspace = directory.canonicalize().map(plain_path).expect("canonical");
        let session = workspace.join("session.jsonl");
        let mut file = File::create(&session).expect("session file");
        writeln!(
            file,
            // JSON-encoded: Windows paths carry backslashes.
            r#"{{"type":"session","version":3,"id":"x","cwd":{}}}"#,
            serde_json::Value::from(workspace.display().to_string())
        )
        .expect("write");
        writeln!(file, r#"{{"type":"message","id":"a","message":{{"role":"user","content":"  \nFirst question\nsecond line"}}}}"#).expect("write");
        drop(file);
        assert_eq!(
            read_title(&session, &workspace).as_deref(),
            Some("First question")
        );

        let mut file = fs::OpenOptions::new()
            .append(true)
            .open(&session)
            .expect("append");
        writeln!(
            file,
            r#"{{"type":"session_info","id":"b","name":"Refactoring"}}"#
        )
        .expect("write");
        drop(file);
        assert_eq!(
            read_title(&session, &workspace).as_deref(),
            Some("Refactoring")
        );

        assert_eq!(read_title(&session, Path::new("/elsewhere")), None);
        fs::remove_dir_all(&directory).ok();
    }
}

#[cfg(test)]
mod data_directory_tests {
    #[test]
    fn a_windowpane_folder_keeps_being_used() {
        let base = std::env::temp_dir().join(format!("crust-dir-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("windowpane")).unwrap();
        assert_eq!(super::data_directory_in(&base), base.join("windowpane"));
        std::fs::create_dir_all(base.join("crust")).unwrap();
        assert_eq!(super::data_directory_in(&base), base.join("crust"));
        let _ = std::fs::remove_dir_all(&base);
    }
}
