use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};

use regex::Regex;

pub const MAX_SCAN_FILES: usize = 50_000;
pub const MAX_SCAN_ENTRIES: usize = 250_000;
pub const MAX_SEARCH_FILE_BYTES: u64 = 2 * 1024 * 1024;
pub const MAX_SEARCH_MATCHES: usize = 5_000;

pub const FINDER_SKIP_DIRS: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    "target",
    "node_modules",
    ".venv",
    "dist",
    "build",
    "__pycache__",
];

#[derive(Clone, Debug)]
struct IgnorePattern {
    pattern: String,
    negated: bool,
    dir_only: bool,
    anchored: bool,
}

#[derive(Clone, Debug, Default)]
pub struct IgnoreRules {
    patterns: Vec<IgnorePattern>,
}

impl IgnoreRules {
    pub fn from_root(root: &Path) -> Self {
        let mut rules = Self::default();
        let Ok(content) = fs::read_to_string(root.join(".gitignore")) else {
            return rules;
        };
        for raw in content.lines() {
            let mut line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut negated = false;
            if let Some(rest) = line.strip_prefix('!') {
                negated = true;
                line = rest.trim();
            }
            if line.is_empty() {
                continue;
            }
            let dir_only = line.ends_with('/');
            if dir_only {
                line = line.trim_end_matches('/');
            }
            let anchored = line.starts_with('/');
            if anchored {
                line = line.trim_start_matches('/');
            }
            if line.is_empty() {
                continue;
            }
            rules.patterns.push(IgnorePattern {
                pattern: line.to_string(),
                negated,
                dir_only,
                anchored,
            });
        }
        rules
    }

    pub fn is_ignored(&self, rel: &Path, is_dir: bool) -> bool {
        if self.patterns.is_empty() {
            return false;
        }
        let rel_slash = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        if rel_slash.is_empty() {
            return false;
        }
        let name = rel
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut ignored = false;
        for rule in &self.patterns {
            if rule.dir_only && !is_dir {
                // `foo/` also ignores files beneath foo; those are normally
                // pruned when descending into the directory.
                let prefix = format!("{}/", rule.pattern);
                if !rel_slash.starts_with(&prefix) && !rel_slash.contains(&format!("/{prefix}")) {
                    continue;
                }
            }
            let matched = if rule.anchored || rule.pattern.contains('/') {
                glob_match(&rule.pattern, &rel_slash)
                    || rel_slash
                        .strip_prefix(&rule.pattern)
                        .is_some_and(|rest| rest.starts_with('/'))
            } else {
                rel_slash
                    .split('/')
                    .any(|part| glob_match(&rule.pattern, part))
                    || glob_match(&rule.pattern, &name)
            };
            if matched {
                ignored = !rule.negated;
            }
        }
        ignored
    }
}

fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let mut dp = vec![vec![false; t.len() + 1]; p.len() + 1];
    dp[0][0] = true;
    for i in 0..p.len() {
        match p[i] {
            '*' => {
                for j in 0..=t.len() {
                    if dp[i][j] {
                        dp[i + 1][j] = true;
                        if j < t.len() {
                            dp[i][j + 1] = true;
                        }
                    }
                }
            }
            '?' => {
                for j in 0..t.len() {
                    if dp[i][j] {
                        dp[i + 1][j + 1] = true;
                    }
                }
            }
            ch => {
                for j in 0..t.len() {
                    if dp[i][j] && t[j] == ch {
                        dp[i + 1][j + 1] = true;
                    }
                }
            }
        }
        // A '*' can consume a character and stay on the same pattern row.
        if p[i] == '*' {
            for j in 0..t.len() {
                if dp[i][j] {
                    dp[i][j + 1] = true;
                }
            }
        }
    }
    dp[p.len()][t.len()]
}

#[derive(Clone, Copy, Debug)]
pub struct WalkOptions {
    pub show_hidden: bool,
    pub respect_gitignore: bool,
    pub max_files: usize,
    pub max_entries: usize,
}

impl Default for WalkOptions {
    fn default() -> Self {
        Self {
            show_hidden: false,
            respect_gitignore: true,
            max_files: MAX_SCAN_FILES,
            max_entries: MAX_SCAN_ENTRIES,
        }
    }
}

pub struct WalkOutcome {
    pub scanned_entries: usize,
    pub returned_files: usize,
    pub truncated: bool,
    pub canceled: bool,
}

/// Safe workspace traversal: skips special/ignored directories, does not loop
/// through symlinked directories, and refuses symlink targets outside the root.
pub fn walk_files(
    root: &Path,
    options: WalkOptions,
    cancel: &AtomicBool,
    mut on_file: impl FnMut(PathBuf) -> bool,
) -> WalkOutcome {
    let canonical_root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let rules = if options.respect_gitignore {
        IgnoreRules::from_root(&canonical_root)
    } else {
        IgnoreRules::default()
    };
    let mut visited_dirs: HashSet<PathBuf> = HashSet::new();
    visited_dirs.insert(canonical_root.clone());
    let mut stack: Vec<(PathBuf, usize)> = vec![(canonical_root.clone(), 0)];
    let mut outcome = WalkOutcome {
        scanned_entries: 0,
        returned_files: 0,
        truncated: false,
        canceled: false,
    };

    while let Some((dir, depth)) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            outcome.canceled = true;
            break;
        }
        if depth > 128 {
            outcome.truncated = true;
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let mut children = Vec::new();
        for entry in entries.flatten() {
            if cancel.load(Ordering::Relaxed) {
                outcome.canceled = true;
                break;
            }
            outcome.scanned_entries += 1;
            if outcome.scanned_entries > options.max_entries {
                outcome.truncated = true;
                break;
            }
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if !options.show_hidden && name.starts_with('.') {
                continue;
            }
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            let rel = path
                .strip_prefix(&canonical_root)
                .unwrap_or(&path)
                .to_path_buf();
            if file_type.is_dir() {
                if FINDER_SKIP_DIRS.iter().any(|skip| *skip == name) {
                    continue;
                }
                if !options.show_hidden && name.starts_with('.') {
                    continue;
                }
                if rules.is_ignored(&rel, true) {
                    continue;
                }
                let resolved = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
                if !resolved.starts_with(&canonical_root) {
                    continue;
                }
                if visited_dirs.insert(resolved) {
                    children.push((path, rel));
                }
            } else if file_type.is_file() {
                if rules.is_ignored(&rel, false) {
                    continue;
                }
                if outcome.returned_files >= options.max_files {
                    outcome.truncated = true;
                    break;
                }
                outcome.returned_files += 1;
                if !on_file(path) {
                    outcome.canceled = true;
                    break;
                }
            } else if file_type.is_symlink() {
                let Ok(meta) = fs::metadata(&path) else {
                    continue;
                };
                let resolved = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
                if !resolved.starts_with(&canonical_root) {
                    continue;
                }
                if meta.is_dir() {
                    if FINDER_SKIP_DIRS.iter().any(|skip| *skip == name) {
                        continue;
                    }
                    if rules.is_ignored(&rel, true) {
                        continue;
                    }
                    if visited_dirs.insert(resolved) {
                        children.push((path, rel));
                    }
                } else if meta.is_file() {
                    if rules.is_ignored(&rel, false) {
                        continue;
                    }
                    if outcome.returned_files >= options.max_files {
                        outcome.truncated = true;
                        break;
                    }
                    outcome.returned_files += 1;
                    if !on_file(path) {
                        outcome.canceled = true;
                        break;
                    }
                }
            }
        }
        for (path, rel) in children.into_iter().rev() {
            let _ = rel;
            stack.push((path, depth + 1));
        }
        if outcome.truncated || outcome.canceled {
            break;
        }
    }
    outcome
}

#[cfg(test)]
pub fn scan_files(root: &Path, show_hidden: bool, respect_gitignore: bool) -> Vec<PathBuf> {
    let cancel = AtomicBool::new(false);
    let mut files = Vec::new();
    walk_files(
        root,
        WalkOptions {
            show_hidden,
            respect_gitignore,
            ..WalkOptions::default()
        },
        &cancel,
        |path| {
            files.push(path);
            true
        },
    );
    files.sort();
    files
}

pub enum ScanMessage {
    Batch(Vec<PathBuf>),
    Done { truncated: bool },
}

pub struct ScanHandle {
    pub rx: Receiver<ScanMessage>,
    cancel: Arc<AtomicBool>,
}

impl Drop for ScanHandle {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

pub fn spawn_scan(root: PathBuf, show_hidden: bool, respect_gitignore: bool) -> ScanHandle {
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let thread_cancel = Arc::clone(&cancel);
    std::thread::spawn(move || {
        let mut batch = Vec::with_capacity(512);
        let mut send_failed = false;
        let outcome = walk_files(
            &root,
            WalkOptions {
                show_hidden,
                respect_gitignore,
                ..WalkOptions::default()
            },
            &thread_cancel,
            |path| {
                batch.push(path);
                if batch.len() >= 512 {
                    let to_send = std::mem::take(&mut batch);
                    if tx.send(ScanMessage::Batch(to_send)).is_err() {
                        send_failed = true;
                        return false;
                    }
                }
                true
            },
        );
        if send_failed {
            return;
        }
        if !batch.is_empty() {
            let _ = tx.send(ScanMessage::Batch(batch));
        }
        let _ = tx.send(ScanMessage::Done {
            truncated: outcome.truncated,
        });
    });
    ScanHandle { rx, cancel }
}

/// Resolve user-entered path inside the workspace root.
/// Rejects absolute paths, `..`, and symlink escapes.
pub fn resolve_workspace_path(root: &Path, input: &str) -> Result<PathBuf, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Name can't be empty".to_string());
    }
    let requested = Path::new(trimmed);
    let mut parts: Vec<std::ffi::OsString> = Vec::new();
    for component in requested.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_os_string()),
            Component::CurDir => {}
            Component::ParentDir => {
                return Err("path must stay inside the workspace root (no '..')".to_string());
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err("absolute paths are not allowed inside the workspace".to_string());
            }
        }
    }
    if parts.is_empty() {
        return Err("Name can't be empty".to_string());
    }
    let canonical_root =
        fs::canonicalize(root).map_err(|e| format!("workspace root unavailable: {e}"))?;
    let mut current = canonical_root.clone();
    for part in parts {
        current.push(part);
        if current.exists() || fs::symlink_metadata(&current).is_ok() {
            let resolved = fs::canonicalize(&current)
                .map_err(|e| format!("can't resolve {}: {e}", current.display()))?;
            if !resolved.starts_with(&canonical_root) {
                return Err("path escapes the workspace root".to_string());
            }
            current = resolved;
        }
    }
    Ok(current)
}

pub fn build_search_regex(
    query: &str,
    exact_case: bool,
    regex_mode: bool,
    whole_word: bool,
) -> Result<Option<Regex>, String> {
    if query.is_empty() {
        return Ok(None);
    }
    let base = if regex_mode {
        query.to_string()
    } else {
        regex::escape(query)
    };
    let mut pattern = if whole_word {
        format!(r"\b(?:{base})\b")
    } else {
        format!("(?:{base})")
    };
    if !exact_case {
        pattern = format!("(?i:{pattern})");
    }
    Regex::new(&pattern)
        .map(Some)
        .map_err(|e| format!("invalid regex: {e}"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectMatch {
    pub path: PathBuf,
    pub line: usize,
    pub preview: String,
}

pub enum ProjectSearchMessage {
    Batch(Vec<ProjectMatch>),
    Done {
        files_scanned: usize,
        matches: usize,
        truncated: bool,
        canceled: bool,
        error: Option<String>,
    },
}

pub struct ProjectSearchHandle {
    pub rx: Receiver<ProjectSearchMessage>,
    cancel: Arc<AtomicBool>,
}

impl Drop for ProjectSearchHandle {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

pub struct ProjectSearchRequest {
    pub root: PathBuf,
    pub query: String,
    pub exact_case: bool,
    pub regex_mode: bool,
    pub whole_word: bool,
    pub show_hidden: bool,
    pub respect_gitignore: bool,
}

pub fn spawn_project_search(request: ProjectSearchRequest) -> ProjectSearchHandle {
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let thread_cancel = Arc::clone(&cancel);
    std::thread::spawn(move || {
        let regex = match build_search_regex(
            &request.query,
            request.exact_case,
            request.regex_mode,
            request.whole_word,
        ) {
            Ok(Some(re)) => re,
            Ok(None) => return,
            Err(error) => {
                let _ = tx.send(ProjectSearchMessage::Done {
                    files_scanned: 0,
                    matches: 0,
                    truncated: false,
                    canceled: false,
                    error: Some(error),
                });
                return;
            }
        };
        let mut files_scanned = 0usize;
        let mut matches = 0usize;
        let mut truncated = false;
        let mut batch = Vec::new();
        let mut send_failed = false;
        let options = WalkOptions {
            show_hidden: request.show_hidden,
            respect_gitignore: request.respect_gitignore,
            ..WalkOptions::default()
        };
        let outcome = walk_files(&request.root, options, &thread_cancel, |path| {
            let Ok(meta) = fs::metadata(&path) else {
                return true;
            };
            if meta.len() > MAX_SEARCH_FILE_BYTES {
                return true;
            }
            let Ok(bytes) = fs::read(&path) else {
                return true;
            };
            let Ok((_, raw_text)) = crate::storage::detect_encoding(&bytes) else {
                return true;
            };
            let line_ending = crate::storage::LineEnding::detect(&raw_text);
            let text = line_ending.normalize(&raw_text);
            files_scanned += 1;
            for (line_idx, line) in text.lines().enumerate() {
                if thread_cancel.load(Ordering::Relaxed) {
                    return false;
                }
                if regex.is_match(line) {
                    matches += 1;
                    let preview: String = line.chars().take(160).collect();
                    batch.push(ProjectMatch {
                        path: path.clone(),
                        line: line_idx,
                        preview,
                    });
                    if batch.len() >= 64 {
                        let to_send = std::mem::take(&mut batch);
                        if tx.send(ProjectSearchMessage::Batch(to_send)).is_err() {
                            send_failed = true;
                            return false;
                        }
                    }
                }
                if matches >= MAX_SEARCH_MATCHES {
                    truncated = true;
                    return false;
                }
            }
            true
        });
        if send_failed {
            return;
        }
        if !batch.is_empty() {
            let _ = tx.send(ProjectSearchMessage::Batch(batch));
        }
        let _ = tx.send(ProjectSearchMessage::Done {
            files_scanned,
            matches,
            truncated: outcome.truncated || truncated,
            canceled: outcome.canceled,
            error: None,
        });
    });
    ProjectSearchHandle { rx, cancel }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::test_dir;

    #[test]
    fn containment_rejects_escape_and_symlink_escape() {
        let dir = test_dir("containment");
        let root = dir.join("root");
        let outside = dir.join("outside");
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::create_dir_all(&outside).unwrap();
        let ok = resolve_workspace_path(&root, "sub/new.txt").unwrap();
        assert!(ok.starts_with(fs::canonicalize(&root).unwrap()));
        assert!(resolve_workspace_path(&root, "../escape.txt").is_err());
        assert!(resolve_workspace_path(&root, "/etc/passwd").is_err());
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            symlink(&outside, root.join("link")).unwrap();
            assert!(resolve_workspace_path(&root, "link/file.txt").is_err());
            symlink(&outside, root.join("linked.txt")).unwrap();
            assert!(resolve_workspace_path(&root, "linked.txt").is_err());
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ignore_rules_match_basic_gitignore() {
        let rules = IgnoreRules {
            patterns: vec![
                IgnorePattern {
                    pattern: "*.log".into(),
                    negated: false,
                    dir_only: false,
                    anchored: false,
                },
                IgnorePattern {
                    pattern: "build".into(),
                    negated: false,
                    dir_only: true,
                    anchored: false,
                },
                IgnorePattern {
                    pattern: "keep.log".into(),
                    negated: true,
                    dir_only: false,
                    anchored: false,
                },
            ],
        };
        assert!(rules.is_ignored(Path::new("a.log"), false));
        assert!(!rules.is_ignored(Path::new("keep.log"), false));
        assert!(rules.is_ignored(Path::new("src/build"), true));
        assert!(!rules.is_ignored(Path::new("src/main.rs"), false));
    }

    #[test]
    fn scanner_respects_hidden_and_limits() {
        let dir = test_dir("scan");
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::write(dir.join("src/a.rs"), "x").unwrap();
        fs::write(dir.join(".hidden"), "x").unwrap();
        fs::write(dir.join(".gitignore"), "ignored.txt\n").unwrap();
        fs::write(dir.join("ignored.txt"), "x").unwrap();
        let mut files = scan_files(&dir, false, true);
        files.sort();
        assert_eq!(files, vec![dir.join("src/a.rs")]);
        let handle = spawn_scan(dir.clone(), false, true);
        let mut got = Vec::new();
        while let Ok(msg) = handle.rx.recv() {
            match msg {
                ScanMessage::Batch(batch) => got.extend(batch),
                ScanMessage::Done { .. } => break,
            }
        }
        got.sort();
        assert_eq!(got, vec![dir.join("src/a.rs")]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn project_search_finds_matches() {
        let dir = test_dir("search");
        fs::write(dir.join("a.txt"), "Hello world\nhello there\n").unwrap();
        let handle = spawn_project_search(ProjectSearchRequest {
            root: dir.clone(),
            query: "hello".into(),
            exact_case: false,
            regex_mode: false,
            whole_word: false,
            show_hidden: false,
            respect_gitignore: false,
        });
        let mut found = Vec::new();
        while let Ok(msg) = handle.rx.recv() {
            match msg {
                ProjectSearchMessage::Batch(batch) => found.extend(batch),
                ProjectSearchMessage::Done { .. } => break,
            }
        }
        assert_eq!(found.len(), 2);
        let _ = fs::remove_dir_all(&dir);
    }
}
