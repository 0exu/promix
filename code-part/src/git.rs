use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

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

fn run_git(root: &Path, args: &[&OsStr]) -> Result<Vec<u8>, String> {
    let mut command = Command::new("git");
    command
        .arg("--no-pager")
        .arg("-C")
        .arg(root)
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C");
    let output = command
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::test_dir;

    fn git_ok(dir: &Path, args: &[&str]) {
        let out = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .expect("git");
        assert!(
            out.status.success(),
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    fn status_stage_unstage_commit_flow() {
        if Command::new("git").arg("--version").output().is_err() {
            return;
        }
        let dir = test_dir("git");
        git_ok(&dir, &["init", "-q"]);
        git_ok(&dir, &["config", "user.email", "test@example.com"]);
        git_ok(&dir, &["config", "user.name", "Test"]);
        fs::write(dir.join("a.txt"), "one\n").unwrap();
        let st = status(&dir).unwrap();
        assert_eq!(st.entries.len(), 1);
        assert!(st.entries[0].is_untracked());
        let entry = st.entries[0].clone();
        stage(&st.repo_root, &entry.path).unwrap();
        let st = status(&dir).unwrap();
        assert!(st.entries[0].has_staged());
        unstage(&st.repo_root, &st.entries[0]).unwrap();
        let st = status(&dir).unwrap();
        assert!(st.entries[0].is_untracked());
        stage(&st.repo_root, &st.entries[0].path).unwrap();
        commit(&st.repo_root, "first commit").unwrap();
        assert!(status(&dir).unwrap().entries.is_empty());
        fs::write(dir.join("a.txt"), "two\n").unwrap();
        let st = status(&dir).unwrap();
        assert_eq!(st.entries[0].worktree_status, 'M');
        let diff_text = diff(&st.repo_root, &st.entries[0]).unwrap();
        assert!(diff_text.contains("-one"));
        assert!(diff_text.contains("+two"));
        let hist = history(&st.repo_root).unwrap();
        assert_eq!(hist.len(), 1);
        let shown = show_commit(&st.repo_root, &hist[0].hash).unwrap();
        assert!(shown.contains("first commit"));
        assert!(create_branch(&st.repo_root, "-bad").is_err());
        let created = create_branch(&st.repo_root, "feature").unwrap();
        assert!(created.contains("feature"));
        let brs = branches(&st.repo_root).unwrap();
        assert!(brs.iter().any(|b| b.name == "feature" && b.current));
        let main_branch = if brs.iter().any(|b| b.name == "master") {
            "master"
        } else {
            "main"
        };
        switch_branch(&st.repo_root, main_branch).unwrap();
        let brs = branches(&st.repo_root).unwrap();
        assert!(brs.iter().any(|b| b.name == main_branch && b.current));
        // stage-all / unstage-all and discard
        fs::write(dir.join("b.txt"), "untracked\n").unwrap();
        let st = status(&dir).unwrap();
        stage_all(&st.repo_root).unwrap();
        let st = status(&dir).unwrap();
        assert!(
            st.entries
                .iter()
                .all(|e| e.has_staged() && !e.has_unstaged())
        );
        unstage_all(&st.repo_root).unwrap();
        let st = status(&dir).unwrap();
        assert!(
            st.entries
                .iter()
                .any(|e| e.rel == "b.txt" && e.is_untracked())
        );
        let b_entry = st
            .entries
            .iter()
            .find(|e| e.rel == "b.txt")
            .unwrap()
            .clone();
        discard(&st.repo_root, &b_entry).unwrap();
        assert!(!dir.join("b.txt").exists());
        // Discard restores both staged and unstaged changes to HEAD.
        fs::write(dir.join("a.txt"), "staged again\n").unwrap();
        stage_all(&dir).unwrap();
        let st = status(&dir).unwrap();
        let a_entry = st
            .entries
            .iter()
            .find(|e| e.rel == "a.txt")
            .unwrap()
            .clone();
        discard(&st.repo_root, &a_entry).unwrap();
        assert_eq!(fs::read_to_string(dir.join("a.txt")).unwrap(), "one\n");
        assert!(status(&dir).unwrap().entries.is_empty());
        // Discard a newly staged file removes it from index and worktree.
        fs::write(dir.join("new.txt"), "new\n").unwrap();
        stage_all(&dir).unwrap();
        let st = status(&dir).unwrap();
        let new_entry = st
            .entries
            .iter()
            .find(|e| e.rel == "new.txt")
            .unwrap()
            .clone();
        assert_eq!(new_entry.index_status, 'A');
        discard(&st.repo_root, &new_entry).unwrap();
        assert!(!dir.join("new.txt").exists());
        assert!(status(&dir).unwrap().entries.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
