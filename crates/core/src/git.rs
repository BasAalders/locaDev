//! Git on sites (M7 §10): what `git status --porcelain=v1 --branch` says,
//! read in one call. locaDev reads and pulls; it never commits or pushes.

use serde::Serialize;
use std::ffi::OsString;
use std::path::Path;

/// The changed files the details page lists.
pub const MAX_FILES: usize = 50;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct GitFile {
    /// The two status letters, e.g. ` M`, `??`, `R `.
    pub code: String,
    pub path: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct GitStatus {
    /// `None`: detached HEAD.
    pub branch: Option<String>,
    pub upstream: Option<String>,
    /// The upstream branch was deleted on the remote.
    pub upstream_gone: bool,
    pub ahead: u32,
    pub behind: u32,
    /// A new repo with no commits yet.
    pub no_commits: bool,
    pub changed: usize,
    /// The first `MAX_FILES` changed files.
    pub files: Vec<GitFile>,
}

/// Reads `git status --porcelain=v1 --branch`'s output.
pub fn parse_status(out: &str) -> GitStatus {
    let mut s = GitStatus::default();
    for line in out.lines() {
        let line = line.trim_end_matches('\r');
        if let Some(head) = line.strip_prefix("## ") {
            branch_line(head, &mut s);
        } else if let (Some(code), Some(rest)) = (line.get(..2), line.get(3..)) {
            s.changed += 1;
            if s.files.len() < MAX_FILES {
                let code = code.to_string();
                let (first, after) = take_path(rest);
                let path = match after.strip_prefix(" -> ") {
                    Some(new) => take_path(new).0,
                    None => first,
                };
                s.files.push(GitFile { code, path });
            }
        }
    }
    s
}

fn branch_line(head: &str, s: &mut GitStatus) {
    for prefix in ["No commits yet on ", "Initial commit on "] {
        if let Some(b) = head.strip_prefix(prefix) {
            s.no_commits = true;
            s.branch = Some(b.to_string());
            return;
        }
    }
    if head.starts_with("HEAD (no branch)") {
        return;
    }
    let (names, track) = match head.split_once(" [") {
        Some((n, t)) => (n, Some(t.trim_end_matches(']'))),
        None => (head, None),
    };
    match names.split_once("...") {
        Some((b, up)) => {
            s.branch = Some(b.to_string());
            s.upstream = Some(up.to_string());
        }
        None => s.branch = Some(names.to_string()),
    }
    for part in track.into_iter().flat_map(|t| t.split(", ")) {
        if part == "gone" {
            s.upstream_gone = true;
        } else if let Some(n) = part.strip_prefix("ahead ") {
            s.ahead = n.parse().unwrap_or(0);
        } else if let Some(n) = part.strip_prefix("behind ") {
            s.behind = n.parse().unwrap_or(0);
        }
    }
}

/// One path from the start of `s` (git quotes unusual names C-style, with
/// octal bytes for non-ASCII), and what follows it.
fn take_path(s: &str) -> (String, &str) {
    let Some(quoted) = s.strip_prefix('"') else {
        return match s.find(" -> ") {
            Some(i) => (s[..i].to_string(), &s[i..]),
            None => (s.to_string(), ""),
        };
    };
    let mut bytes = Vec::new();
    let mut it = quoted.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        match c {
            '"' => {
                return (
                    String::from_utf8_lossy(&bytes).into_owned(),
                    &quoted[i + 1..],
                );
            }
            '\\' => match it.next() {
                Some((_, d)) if d.is_digit(8) => {
                    let mut v = d.to_digit(8).unwrap_or(0);
                    for _ in 0..2 {
                        if let Some((_, e)) = it.peek().filter(|(_, e)| e.is_digit(8)) {
                            v = v * 8 + e.to_digit(8).unwrap_or(0);
                            it.next();
                        }
                    }
                    bytes.push(v as u8);
                }
                Some((_, 'n')) => bytes.push(b'\n'),
                Some((_, 't')) => bytes.push(b'\t'),
                Some((_, e)) => {
                    let mut buf = [0; 4];
                    bytes.extend_from_slice(e.encode_utf8(&mut buf).as_bytes());
                }
                None => {}
            },
            _ => {
                let mut buf = [0; 4];
                bytes.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            }
        }
    }
    (String::from_utf8_lossy(&bytes).into_owned(), "")
}

fn on_folder(folder: &Path, rest: &[&str]) -> Vec<OsString> {
    // No fsmonitor: a repo's own config could make git run a program on every poll.
    let mut v: Vec<OsString> = vec![
        "-c".into(),
        "core.fsmonitor=false".into(),
        "-C".into(),
        folder.as_os_str().to_owned(),
    ];
    v.extend(rest.iter().map(OsString::from));
    v
}

pub fn status_args(folder: &Path) -> Vec<OsString> {
    on_folder(folder, &["status", "--porcelain=v1", "--branch"])
}

/// Pull only when it is a fast-forward: locaDev never makes a merge.
pub fn pull_args(folder: &Path) -> Vec<OsString> {
    on_folder(folder, &["pull", "--ff-only"])
}

pub fn fetch_args(folder: &Path) -> Vec<OsString> {
    on_folder(folder, &["fetch"])
}

/// The folder has its own `.git` (a folder, or a file for a worktree).
pub fn is_repo(folder: &Path) -> bool {
    folder.join(".git").exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clean_branch_with_an_upstream() {
        let s = parse_status("## main...origin/main\n");
        assert_eq!(s.branch.as_deref(), Some("main"));
        assert_eq!(s.upstream.as_deref(), Some("origin/main"));
        assert_eq!((s.ahead, s.behind, s.changed), (0, 0, 0));
        assert!(!s.no_commits && !s.upstream_gone);
    }

    #[test]
    fn ahead_and_behind() {
        let s = parse_status("## main...origin/main [ahead 1, behind 12]\n M a.php\n");
        assert_eq!((s.ahead, s.behind), (1, 12));
        let s = parse_status("## dev...origin/dev [behind 3]\n");
        assert_eq!((s.ahead, s.behind), (0, 3));
        let s = parse_status("## dev...origin/dev [gone]\n");
        assert!(s.upstream_gone);
        assert_eq!((s.ahead, s.behind), (0, 0));
    }

    #[test]
    fn no_upstream() {
        let s = parse_status("## feature/login\n?? new.txt\n");
        assert_eq!(s.branch.as_deref(), Some("feature/login"));
        assert_eq!(s.upstream, None);
        assert_eq!(s.changed, 1);
        assert_eq!(
            s.files,
            [GitFile {
                code: "??".into(),
                path: "new.txt".into()
            }]
        );
    }

    #[test]
    fn detached_head() {
        let s = parse_status("## HEAD (no branch)\n M x\n");
        assert_eq!(s.branch, None);
        assert_eq!(s.upstream, None);
        assert_eq!(s.changed, 1);
    }

    #[test]
    fn a_new_repo_with_no_commits() {
        let s = parse_status("## No commits yet on main\n?? a\n");
        assert!(s.no_commits);
        assert_eq!(s.branch.as_deref(), Some("main"));
        assert_eq!(s.changed, 1);
        // Older git says "Initial commit on".
        let s = parse_status("## Initial commit on master\n");
        assert!(s.no_commits);
        assert_eq!(s.branch.as_deref(), Some("master"));
    }

    #[test]
    fn renames_show_the_new_name_and_quoted_names_are_unquoted() {
        let s = parse_status(
            "## main\nR  a -> \"b c\"\nR  old.php -> new.php\n?? \"q r\"\n?? \"\\303\\274.txt\"\n?? d/\n",
        );
        let paths: Vec<_> = s.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["b c", "new.php", "q r", "ü.txt", "d/"]);
        assert_eq!(s.files[0].code, "R ");
        assert_eq!(s.changed, 5);
    }

    #[test]
    fn the_list_stops_at_fifty_but_the_count_does_not() {
        let mut out = String::from("## main\n");
        for i in 0..60 {
            out.push_str(&format!(" M f{i}\n"));
        }
        let s = parse_status(&out);
        assert_eq!(s.changed, 60);
        assert_eq!(s.files.len(), MAX_FILES);
        // Windows line ends too.
        let s = parse_status("## main\r\n M a\r\n");
        assert_eq!(s.files[0].path, "a");
    }

    #[test]
    fn the_commands_are_argument_lists_on_the_folder() {
        let f = Path::new("/sites/shop");
        let s = |v: Vec<OsString>| {
            v.into_iter()
                .map(|a| a.into_string().unwrap())
                .collect::<Vec<_>>()
        };
        // A repo's own config could name an fsmonitor program: git would
        // run it on every status poll. Turned off on the command line.
        let pre = ["-c", "core.fsmonitor=false", "-C", "/sites/shop"];
        let with = |rest: &[&'static str]| -> Vec<&'static str> { [&pre[..], rest].concat() };
        assert_eq!(
            s(status_args(f)),
            with(&["status", "--porcelain=v1", "--branch"])
        );
        assert_eq!(s(pull_args(f)), with(&["pull", "--ff-only"]));
        assert_eq!(s(fetch_args(f)), with(&["fetch"]));
    }

    #[test]
    fn a_repo_is_a_folder_with_its_own_git() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!is_repo(dir.path()));
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        assert!(is_repo(dir.path()));
        let wt = tempfile::tempdir().unwrap();
        std::fs::write(wt.path().join(".git"), "gitdir: /x/.git/worktrees/a").unwrap();
        assert!(is_repo(wt.path()));
    }
}
