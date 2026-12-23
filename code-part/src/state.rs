use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;

pub const MAX_RECENT_FILES: usize = 20;

pub fn state_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("PROMIX_STATE_DIR") {
        return PathBuf::from(dir);
    }
    #[cfg(windows)]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            return PathBuf::from(local).join("Promix");
        }
        if let Some(app) = std::env::var_os("APPDATA") {
            return PathBuf::from(app).join("Promix");
        }
    }
    if let Some(xdg) = std::env::var_os("XDG_STATE_HOME") {
        return PathBuf::from(xdg).join("promix");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home)
            .join(".local")
            .join("state")
            .join("promix");
    }
    std::env::temp_dir().join("promix-state")
}

pub fn workspace_key(root: &Path) -> String {
    let bytes = root.to_string_lossy();
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in bytes.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

pub fn session_path(root: &Path) -> PathBuf {
    state_dir()
        .join("sessions")
        .join(format!("{}.session", workspace_key(root)))
}

pub fn load_session(root: &Path) -> Option<String> {
    fs::read_to_string(session_path(root)).ok()
}

pub fn save_session(root: &Path, contents: &str) -> Result<(), String> {
    let path = session_path(root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(&path, contents).map_err(|e| e.to_string())
}

pub fn clear_session(root: &Path) {
    let _ = fs::remove_file(session_path(root));
}

#[derive(Clone, Debug)]
pub struct SessionInfo {
    pub path: PathBuf,
    pub root: Option<PathBuf>,
    pub saved_at: Option<u64>,
    pub tab_count: usize,
}

pub fn list_sessions() -> Vec<SessionInfo> {
    list_sessions_from(&state_dir().join("sessions"))
}

fn list_sessions_from(dir: &Path) -> Vec<SessionInfo> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut sessions = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("session") {
            continue;
        }
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        let mut root = None;
        let mut saved_at = None;
        let mut tab_count = 0usize;
        for line in content.lines().skip(1) {
            let mut parts = line.split('\t');
            match parts.next() {
                Some("meta") => {
                    if let Some(encoded) = parts.next()
                        && let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(encoded)
                        && let Ok(text) = String::from_utf8(bytes)
                    {
                        root = Some(PathBuf::from(text));
                    }
                    saved_at = parts.next().and_then(|v| v.parse().ok());
                }
                Some("tab") => tab_count += 1,
                _ => {}
            }
        }
        if saved_at.is_none() {
            saved_at = fs::metadata(&path)
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs());
        }
        sessions.push(SessionInfo {
            path,
            root,
            saved_at,
            tab_count,
        });
    }
    sessions.sort_by(|a, b| {
        b.saved_at
            .cmp(&a.saved_at)
            .then_with(|| a.path.cmp(&b.path))
    });
    sessions
}

pub fn load_session_file(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

pub fn remove_session_file(path: &Path) {
    let _ = fs::remove_file(path);
}

pub fn session_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn recent_path() -> PathBuf {
    state_dir().join("recent")
}

fn load_recent_from(path: &Path) -> Vec<PathBuf> {
    let Ok(content) = fs::read_to_string(path) else {
        return Vec::new();
    };
    content
        .lines()
        .filter_map(|line| {
            base64::engine::general_purpose::STANDARD
                .decode(line.trim())
                .ok()
                .and_then(|bytes| String::from_utf8(bytes).ok())
                .map(PathBuf::from)
        })
        .collect()
}

fn save_recent_to(path: &Path, files: &[PathBuf]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut out = String::new();
    for file in files.iter().take(MAX_RECENT_FILES) {
        let encoded =
            base64::engine::general_purpose::STANDARD.encode(file.to_string_lossy().as_bytes());
        out.push_str(&encoded);
        out.push('\n');
    }
    fs::write(path, out).map_err(|e| e.to_string())
}

pub fn load_recent() -> Vec<PathBuf> {
    load_recent_from(&recent_path())
}

pub fn save_recent(files: &[PathBuf]) -> Result<(), String> {
    save_recent_to(&recent_path(), files)
}

pub fn add_recent(recent: &mut Vec<PathBuf>, path: &Path) {
    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    recent.retain(|p| {
        let existing = fs::canonicalize(p).unwrap_or_else(|_| p.clone());
        existing != canonical
    });
    recent.insert(0, canonical);
    recent.truncate(MAX_RECENT_FILES);
}

/// Update the in-memory recent list and persist it alongside other state.
pub fn remember_recent(recent: &mut Vec<PathBuf>, path: &Path) {
    add_recent(recent, path);
    let _ = save_recent(recent);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::test_dir;

    #[test]
    fn recent_files_roundtrip() {
        let dir = test_dir("recent");
        let recent_file = dir.join("recent");
        let mut files = Vec::new();
        add_recent(&mut files, &dir.join("a.txt"));
        add_recent(&mut files, &dir.join("b.txt"));
        add_recent(&mut files, &dir.join("a.txt"));
        assert_eq!(files.len(), 2);
        assert!(files[0].ends_with("a.txt"));
        save_recent_to(&recent_file, &files).unwrap();
        let loaded = load_recent_from(&recent_file);
        assert_eq!(loaded, files);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_sessions_reads_metadata() {
        let dir = test_dir("sessions-list");
        let root = dir.join("workspace");
        fs::create_dir_all(&root).unwrap();
        let session_dir = dir.join("sessions");
        fs::create_dir_all(&session_dir).unwrap();
        let encoded_root =
            base64::engine::general_purpose::STANDARD.encode(root.to_string_lossy().as_bytes());
        let content = format!(
            "PROMIX_SESSION_V1\nprefs\t0\t1\nmeta\t{}\t1700000000\t1\nactive\t0\ntab\teA==\t0\t0\t0\n",
            encoded_root
        );
        let path = session_dir.join("abc.session");
        fs::write(&path, content).unwrap();
        let infos = list_sessions_from(&session_dir);
        let info = infos.iter().find(|s| s.path == path).unwrap();
        assert_eq!(info.root.as_deref(), Some(root.as_path()));
        assert_eq!(info.saved_at, Some(1_700_000_000));
        assert_eq!(info.tab_count, 1);
        remove_session_file(&path);
        assert!(!path.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn workspace_keys_are_stable() {
        let a = workspace_key(Path::new("/tmp/opencode/example"));
        let b = workspace_key(Path::new("/tmp/opencode/example"));
        let c = workspace_key(Path::new("/tmp/opencode/other"));
        assert_eq!(a, b);
        assert_ne!(a, c);
    }
}
