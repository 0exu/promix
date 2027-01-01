use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitEntry {
    pub rel: String,
    pub path: PathBuf,
    pub index_status: char,
    pub worktree_status: char,
}

impl GitEntry {
    pub fn label(&self) -> String {
        format!("{}{} {}", self.index_status, self.worktree_status, self.rel)
    }

    pub fn is_untracked(&self) -> bool {
        self.index_status == '?' && self.worktree_status == '?'
    }

    pub fn has_staged(&self) -> bool {
        self.index_status != ' ' && self.index_status != '?'
    }

    pub fn has_unstaged(&self) -> bool {
        self.worktree_status != ' ' && self.worktree_status != '?'
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitStatus {
    pub repo_root: PathBuf,
    pub branch: String,
    pub entries: Vec<GitEntry>,
}

impl GitStatus {
    pub fn changed_count(&self) -> usize {
        self.entries.len()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitBranch {
    pub name: String,
    pub current: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitCommit {
    pub hash: String,
    pub date: String,
    pub author: String,
    pub subject: String,
}

impl GitCommit {
    pub fn label(&self) -> String {
        format!(
            "{}  {}  {:<12}  {}",
            self.hash,
            self.date,
            self.author.chars().take(12).collect::<String>(),
            self.subject
        )
    }
}

fn git_command(root: &Path) -> Command {
    let mut command = Command::new("git");
    command
        .arg("--no-pager")
        .arg("-C")
        .arg(root)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C");
    command
}

fn run_git(root: &Path, args: &[&OsStr]) -> Result<Vec<u8>, String> {
    let output = git_command(root)
        .args(args)
        .output()
        .map_err(|e| format!("git unavailable: {e}"))?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if stderr.is_empty() {
            Err(format!("git exited with {}", output.status))
        } else {
            Err(stderr)
        }
    }
}

fn run_git_limited(root: &Path, args: &[&OsStr], limit: usize) -> Result<Option<Vec<u8>>, String> {
    let mut child = git_command(root)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("git unavailable: {e}"))?;
    let mut out = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        let mut reader = stdout.take(limit as u64 + 1);
        reader
            .read_to_end(&mut out)
            .map_err(|e| format!("git read failed: {e}"))?;
    }
    if out.len() > limit {
        let _ = child.kill();
        let _ = child.wait();
        return Ok(None);
    }
    let status = child.wait().map_err(|e| format!("git wait failed: {e}"))?;
    if status.success() {
        Ok(Some(out))
    } else {
        Err(format!("git exited with {status}"))
    }
}

fn git_text(root: &Path, args: &[&OsStr]) -> Result<String, String> {
    run_git(root, args).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

pub fn repo_root(workspace: &Path) -> Result<PathBuf, String> {
    let out = git_text(
        workspace,
        &[OsStr::new("rev-parse"), OsStr::new("--show-toplevel")],
    )?;
    let trimmed = out.trim();
    if trimmed.is_empty() {
        return Err("not a git repository".to_string());
    }
    Ok(PathBuf::from(trimmed))
}

/// Index-side baseline used for in-buffer change decorations. The editor's
/// working buffer is compared with the staged version of the file (`git show
/// :<path>`), matching VS Code/gitsigns' default index baseline.
pub enum IndexBaseline {
    Text(String),
    Untracked,
    Ignored,
    Skip,
}

fn git_relative_path(repo_root: &Path, path: &Path) -> Option<OsString> {
    let rel = match path.strip_prefix(repo_root) {
        Ok(rel) => rel.to_path_buf(),
        Err(_) => {
            let resolved_path = fs::canonicalize(path).ok()?;
            let resolved_root = fs::canonicalize(repo_root).ok()?;
            resolved_path
                .strip_prefix(&resolved_root)
                .ok()?
                .to_path_buf()
        }
    };
    let mut out = OsString::new();
    let mut parts = 0usize;
    for component in rel.components() {
        let Component::Normal(part) = component else {
            return None;
        };
        if parts > 0 {
            out.push("/");
        }
        out.push(part);
        parts += 1;
    }
    (parts > 0).then_some(out)
}

fn normalize_baseline_text(mut text: String) -> String {
    if text.starts_with('\u{feff}') {
        text.drain(..'\u{feff}'.len_utf8());
    }
    if text.contains('\r') {
        let mut out = String::with_capacity(text.len());
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\r' {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push('\n');
            } else {
                out.push(c);
            }
        }
        text = out;
    }
    text
}

pub fn index_baseline(repo_root: &Path, path: &Path, max_bytes: usize) -> IndexBaseline {
    let Some(rel) = git_relative_path(repo_root, path) else {
        return IndexBaseline::Skip;
    };
    let mut spec = OsString::from(":");
    spec.push(&rel);
    match run_git_limited(
        repo_root,
        &[OsStr::new("show"), spec.as_os_str()],
        max_bytes,
    ) {
        Ok(Some(bytes)) => {
            if bytes.contains(&0) {
                IndexBaseline::Skip
            } else {
                match String::from_utf8(bytes) {
                    Ok(text) => IndexBaseline::Text(normalize_baseline_text(text)),
                    Err(_) => IndexBaseline::Skip,
                }
            }
        }
        Ok(None) => IndexBaseline::Skip,
        Err(_) => {
            // The path is not in the index as stage 0. It may be an untracked
            // file or a tracked path with unresolved merge stages.
            let tracked = run_git(
                repo_root,
                &[
                    OsStr::new("ls-files"),
                    OsStr::new("--error-unmatch"),
                    OsStr::new("--"),
                    rel.as_os_str(),
                ],
            )
            .is_ok();
            if tracked {
                IndexBaseline::Skip
            } else if run_git(
                repo_root,
                &[
                    OsStr::new("check-ignore"),
                    OsStr::new("-q"),
                    OsStr::new("--"),
                    rel.as_os_str(),
                ],
            )
            .is_ok()
            {
                IndexBaseline::Ignored
            } else {
                IndexBaseline::Untracked
            }
        }
    }
}

pub fn status(workspace: &Path) -> Result<GitStatus, String> {
    let repo_root = repo_root(workspace)?;
    let branch = branch_name(&repo_root)?;
    let raw = run_git(
        &repo_root,
        &[
            OsStr::new("status"),
            OsStr::new("--porcelain=v1"),
            OsStr::new("-z"),
            OsStr::new("--untracked-files=all"),
        ],
    )?;
    let mut fields = raw.split(|b| *b == 0);
    let mut entries = Vec::new();
    while let Some(record) = fields.next() {
        if record.is_empty() {
            continue;
        }
        if record.len() < 4 {
            continue;
        }
        let x = record[0] as char;
        let y = record[1] as char;
        let rel_bytes = &record[3..];
        let rel = String::from_utf8_lossy(rel_bytes).into_owned();
        // Rename/copy entries carry the original path as an extra field.
        if x == 'R' || x == 'C' || y == 'R' || y == 'C' {
            let _ = fields.next();
        }
        let path = repo_root.join(&rel);
        entries.push(GitEntry {
            rel,
            path,
            index_status: x,
            worktree_status: y,
        });
    }
    entries.sort_by(|a, b| a.rel.cmp(&b.rel));
    Ok(GitStatus {
        repo_root,
        branch,
        entries,
    })
}

fn branch_name(repo_root: &Path) -> Result<String, String> {
    if let Ok(name) = git_text(
        repo_root,
        &[
            OsStr::new("symbolic-ref"),
            OsStr::new("--quiet"),
            OsStr::new("--short"),
            OsStr::new("HEAD"),
        ],
    ) {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            return Ok(trimmed.to_string());
        }
    }
    let out = git_text(
        repo_root,
        &[
            OsStr::new("rev-parse"),
            OsStr::new("--short"),
            OsStr::new("HEAD"),
        ],
    )?;
    let trimmed = out.trim();
    if trimmed.is_empty() {
        Ok("(detached)".to_string())
    } else {
        Ok(trimmed.to_string())
    }
}

pub fn stage(repo_root: &Path, path: &Path) -> Result<String, String> {
    run_git(
        repo_root,
        &[OsStr::new("add"), OsStr::new("--"), path.as_os_str()],
    )?;
    let shown = path.strip_prefix(repo_root).unwrap_or(path);
    Ok(format!("[GIT][➤ Staged {}]", shown.display()))
}

pub fn unstage(repo_root: &Path, entry: &GitEntry) -> Result<String, String> {
    let result = run_git(
        repo_root,
        &[
            OsStr::new("reset"),
            OsStr::new("-q"),
            OsStr::new("HEAD"),
            OsStr::new("--"),
            OsStr::new(&entry.rel),
        ],
    );
    if let Err(reset_error) = result {
        // Unborn branch (no HEAD yet): remove the staged entry from the index.
        run_git(
            repo_root,
            &[
                OsStr::new("rm"),
                OsStr::new("--cached"),
                OsStr::new("-q"),
                OsStr::new("--"),
                OsStr::new(&entry.rel),
            ],
        )
        .map_err(|_| reset_error)?;
    }
    Ok(format!("[GIT][➤ Unstaged {}]", entry.rel))
}

pub fn commit(repo_root: &Path, message: &str) -> Result<String, String> {
    if message.trim().is_empty() {
        return Err("commit message can't be empty".to_string());
    }
    let output = git_text(
        repo_root,
        &[OsStr::new("commit"), OsStr::new("-m"), OsStr::new(message)],
    )?;
    let summary = output
        .lines()
        .next()
        .unwrap_or("committed")
        .trim()
        .to_string();
    Ok(format!("[GIT][➤ {summary}]"))
}

pub fn diff(repo_root: &Path, entry: &GitEntry) -> Result<String, String> {
    let mut sections = Vec::new();
    if entry.has_staged() {
        let staged = git_text(
            repo_root,
            &[
                OsStr::new("diff"),
                OsStr::new("--cached"),
                OsStr::new("--no-color"),
                OsStr::new("--"),
                OsStr::new(&entry.rel),
            ],
        )?;
        if !staged.trim().is_empty() {
            sections.push(format!("=== staged: {} ===\n{}", entry.rel, staged));
        }
    }
    if entry.has_unstaged() {
        let unstaged = git_text(
            repo_root,
            &[
                OsStr::new("diff"),
                OsStr::new("--no-color"),
                OsStr::new("--"),
                OsStr::new(&entry.rel),
            ],
        )?;
        if !unstaged.trim().is_empty() {
            sections.push(format!("=== unstaged: {} ===\n{}", entry.rel, unstaged));
        }
    }
    if entry.is_untracked() {
        let path = repo_root.join(&entry.rel);
        let content = fs::read(&path)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .unwrap_or_else(|e| format!("(could not read untracked file: {e})"));
        let mut lines = String::from("=== untracked: ");
        lines.push_str(&entry.rel);
        lines.push_str(" ===\n");
        for line in content.lines().take(5000) {
            lines.push('+');
            lines.push_str(line);
            lines.push('\n');
        }
        sections.push(lines);
    }
    if sections.is_empty() {
        Ok(format!("No diff available for {}", entry.rel))
    } else {
        Ok(sections.join("\n"))
    }
}

pub fn stage_all(repo_root: &Path) -> Result<String, String> {
    run_git(
        repo_root,
        &[
            OsStr::new("add"),
            OsStr::new("-A"),
            OsStr::new("--"),
            OsStr::new("."),
        ],
    )?;
    Ok("[GIT][➤ Staged all changes]".to_string())
}

pub fn unstage_all(repo_root: &Path) -> Result<String, String> {
    let result = run_git(
        repo_root,
        &[
            OsStr::new("reset"),
            OsStr::new("-q"),
            OsStr::new("HEAD"),
            OsStr::new("--"),
            OsStr::new("."),
        ],
    );
    if result.is_err() {
        let fallback = run_git(
            repo_root,
            &[
                OsStr::new("rm"),
                OsStr::new("--cached"),
                OsStr::new("-r"),
                OsStr::new("-q"),
                OsStr::new("--"),
                OsStr::new("."),
            ],
        );
        if let Err(error) = fallback {
            let cached = git_text(repo_root, &[OsStr::new("ls-files"), OsStr::new("--cached")])?;
            if !cached.trim().is_empty() {
                return Err(error);
            }
        }
    }
    Ok("[GIT][➤ Unstaged all changes]".to_string())
}

pub fn discard(repo_root: &Path, entry: &GitEntry) -> Result<String, String> {
    let path = repo_root.join(&entry.rel);
    if !path.starts_with(repo_root) {
        return Err("refusing to discard a path outside the repository".to_string());
    }
    if entry.is_untracked() {
        fs::remove_file(&path).map_err(|e| e.to_string())?;
    } else {
        let restored = run_git(
            repo_root,
            &[
                OsStr::new("restore"),
                OsStr::new("--source=HEAD"),
                OsStr::new("--staged"),
                OsStr::new("--worktree"),
                OsStr::new("--"),
                OsStr::new(&entry.rel),
            ],
        )
        .is_ok()
            || run_git(
                repo_root,
                &[
                    OsStr::new("checkout"),
                    OsStr::new("HEAD"),
                    OsStr::new("--"),
                    OsStr::new(&entry.rel),
                ],
            )
            .is_ok();
        if !restored {
            if entry.index_status == 'A' {
                run_git(
                    repo_root,
                    &[
                        OsStr::new("rm"),
                        OsStr::new("--cached"),
                        OsStr::new("-q"),
                        OsStr::new("--"),
                        OsStr::new(&entry.rel),
                    ],
                )?;
                if path.exists() {
                    fs::remove_file(&path).map_err(|e| e.to_string())?;
                }
            } else {
                run_git(
                    repo_root,
                    &[
                        OsStr::new("checkout"),
                        OsStr::new("--"),
                        OsStr::new(&entry.rel),
                    ],
                )?;
            }
        }
    }
    Ok(format!("[GIT][➤ Discarded changes to {}]", entry.rel))
}

pub fn branches(repo_root: &Path) -> Result<Vec<GitBranch>, String> {
    let out = git_text(
        repo_root,
        &[
            OsStr::new("branch"),
            OsStr::new("--format=%(HEAD)\t%(refname:short)"),
        ],
    )?;
    let mut branches = Vec::new();
    for line in out.lines() {
        let mut parts = line.splitn(2, '\t');
        let marker = parts.next().unwrap_or("");
        let name = parts.next().unwrap_or("").trim();
        if name.is_empty() {
            continue;
        }
        branches.push(GitBranch {
            name: name.to_string(),
            current: marker == "*",
        });
    }
    branches.sort_by(|a, b| {
        b.current
            .cmp(&a.current)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(branches)
}

pub fn switch_branch(repo_root: &Path, name: &str) -> Result<String, String> {
    let result = run_git(
        repo_root,
        &[
            OsStr::new("switch"),
            OsStr::new("--quiet"),
            OsStr::new(name),
        ],
    );
    if result.is_err() {
        run_git(
            repo_root,
            &[
                OsStr::new("checkout"),
                OsStr::new("--quiet"),
                OsStr::new(name),
            ],
        )?;
    }
    Ok(format!("[GIT][➤ Switched to branch {name}]"))
}

fn validate_branch_name(name: &str) -> Result<(), String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("branch name can't be empty".to_string());
    }
    if trimmed.starts_with('-') {
        return Err(format!("invalid branch name: {trimmed}"));
    }
    let mut command = Command::new("git");
    command
        .arg("check-ref-format")
        .arg("--branch")
        .arg(trimmed)
        .env("LC_ALL", "C");
    match command.output() {
        Ok(output) if output.status.success() => Ok(()),
        Ok(_) => Err(format!("invalid branch name: {trimmed}")),
        Err(e) => Err(format!("git unavailable: {e}")),
    }
}

pub fn create_branch(repo_root: &Path, name: &str) -> Result<String, String> {
    let name = name.trim();
    validate_branch_name(name)?;
    let result = run_git(
        repo_root,
        &[OsStr::new("switch"), OsStr::new("-c"), OsStr::new(name)],
    );
    if result.is_err() {
        run_git(
            repo_root,
            &[OsStr::new("checkout"), OsStr::new("-b"), OsStr::new(name)],
        )?;
    }
    Ok(format!("[GIT][➤ Created and switched to branch {name}]"))
}

pub fn history(repo_root: &Path) -> Result<Vec<GitCommit>, String> {
    let out = match git_text(
        repo_root,
        &[
            OsStr::new("log"),
            OsStr::new("--date=short"),
            OsStr::new("--pretty=format:%h%x09%ad%x09%an%x09%s"),
            OsStr::new("-n"),
            OsStr::new("100"),
        ],
    ) {
        Ok(text) => text,
        Err(error) => {
            let lower = error.to_lowercase();
            if lower.contains("does not have any commits")
                || lower.contains("unknown revision")
                || lower.contains("bad default revision")
            {
                return Ok(Vec::new());
            }
            return Err(error);
        }
    };
    let mut commits = Vec::new();
    for line in out.lines() {
        let mut parts = line.splitn(4, '\t');
        let hash = parts.next().unwrap_or("").trim();
        if hash.is_empty() {
            continue;
        }
        let date = parts.next().unwrap_or("").trim();
        let author = parts.next().unwrap_or("").trim();
        let subject = parts.next().unwrap_or("").trim();
        commits.push(GitCommit {
            hash: hash.to_string(),
            date: date.to_string(),
            author: author.to_string(),
            subject: subject.to_string(),
        });
    }
    Ok(commits)
}

pub fn show_commit(repo_root: &Path, hash: &str) -> Result<String, String> {
    git_text(
        repo_root,
        &[
            OsStr::new("show"),
            OsStr::new("--no-color"),
            OsStr::new("--stat"),
            OsStr::new("--patch"),
            OsStr::new("--format=fuller"),
            OsStr::new(hash),
        ],
    )
}
