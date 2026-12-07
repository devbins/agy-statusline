use std::process::{Command, Stdio};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitInfo {
    pub branch: String,
    pub dirty: bool,
}

pub fn detect_git_info(dir: &str) -> Option<GitInfo> {
    if dir.trim().is_empty() {
        return None;
    }

    let branch = run_git(dir, &["rev-parse", "--abbrev-ref", "HEAD"])
        .and_then(|out| {
            if out == "HEAD" {
                run_git(dir, &["rev-parse", "--short", "HEAD"])
            } else {
                Some(out)
            }
        })
        .or_else(|| run_git(dir, &["symbolic-ref", "--short", "HEAD"]))?;

    let dirty = run_git_raw(dir, &["status", "--porcelain", "-uno"])
        .map(|out| !out.trim().is_empty())
        .unwrap_or(false);

    Some(GitInfo { branch, dirty })
}

fn run_git(dir: &str, args: &[&str]) -> Option<String> {
    let stdout = run_git_raw(dir, args)?;
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn run_git_raw(dir: &str, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_git_directory_returns_none() {
        assert_eq!(detect_git_info("/tmp"), None);
        assert_eq!(detect_git_info(""), None);
    }

    #[test]
    fn current_workspace_detects_git_repo() {
        let info = detect_git_info(env!("CARGO_MANIFEST_DIR"));
        assert!(info.is_some());
        assert!(!info.unwrap().branch.is_empty());
    }
}
