//! Add folder on a folder that holds projects (design
//! `2026-12-18-add-projects-inside-design.md`): which of its direct
//! subfolders are projects. Reads folder names and checks for marker files
//! only; writes nothing.

use serde::Serialize;
use std::path::{Path, PathBuf};

/// A project subfolder, and whether it is already a site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inner {
    pub path: PathBuf,
    pub name: String,
    pub added: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inside {
    /// The folder itself is a project: Add folder adds it, no question.
    pub is_project: bool,
    /// Its project subfolders, sorted by name. Empty when `is_project`.
    pub projects: Vec<Inner>,
}

const MARKER_FILES: [&str; 4] = ["composer.json", "artisan", "package.json", "index.php"];
const SKIPPED: [&str; 2] = ["node_modules", "vendor"];

/// A folder with `composer.json`, `artisan`, `package.json`, `index.php` or
/// a `public` folder.
pub fn is_project(dir: &Path) -> bool {
    MARKER_FILES.iter().any(|f| dir.join(f).is_file()) || dir.join("public").is_dir()
}

/// Lists the project subfolders of `folder` (one level, no hidden folders,
/// no `node_modules` / `vendor`), each marked when it is in `added`.
pub fn look_inside(folder: &Path, added: &[PathBuf]) -> Result<Inside, String> {
    let entries = std::fs::read_dir(folder)
        .map_err(|e| format!("{} can't be read: {e}", folder.display()))?;
    if is_project(folder) {
        return Ok(Inside {
            is_project: true,
            projects: vec![],
        });
    }
    let mut projects: Vec<Inner> = entries
        .filter_map(Result::ok)
        // file_type() does not follow links: links and junctions are skipped.
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = e.path();
            if name.starts_with('.') || SKIPPED.contains(&name.as_str()) || !is_project(&path) {
                return None;
            }
            let added = added.iter().any(|a| same_folder(a, &path));
            Some(Inner { path, name, added })
        })
        .collect();
    projects.sort_by_key(|p| p.name.to_lowercase());
    Ok(Inside {
        is_project: false,
        projects,
    })
}

/// Windows paths: case does not matter, a trailing slash does not matter.
pub(crate) fn same_folder(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        p.to_string_lossy()
            .trim_end_matches(['\\', '/'])
            .to_lowercase()
    };
    norm(a) == norm(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn dir_with(root: &Path, name: &str, marker: &str) -> PathBuf {
        let d = root.join(name);
        fs::create_dir_all(&d).unwrap();
        if marker == "public" {
            fs::create_dir(d.join("public")).unwrap();
        } else if !marker.is_empty() {
            fs::write(d.join(marker), "").unwrap();
        }
        d
    }

    fn names(i: &Inside) -> Vec<&str> {
        i.projects.iter().map(|p| p.name.as_str()).collect()
    }

    #[test]
    fn project_folder_is_not_scanned() {
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join("composer.json"), "{}").unwrap();
        dir_with(t.path(), "pkg", "artisan");
        let got = look_inside(t.path(), &[]).unwrap();
        assert_eq!(
            got,
            Inside {
                is_project: true,
                projects: vec![]
            }
        );
    }

    #[test]
    fn each_marker_counts() {
        let t = tempfile::tempdir().unwrap();
        for (n, m) in [
            ("a", "composer.json"),
            ("b", "artisan"),
            ("c", "package.json"),
            ("d", "index.php"),
            ("e", "public"),
        ] {
            dir_with(t.path(), n, m);
        }
        let got = look_inside(t.path(), &[]).unwrap();
        assert!(!got.is_project);
        assert_eq!(names(&got), ["a", "b", "c", "d", "e"]);
    }

    #[test]
    fn lists_only_projects_sorted() {
        let t = tempfile::tempdir().unwrap();
        dir_with(t.path(), "Shop", "composer.json");
        dir_with(t.path(), "api", "artisan");
        dir_with(t.path(), "notes", "");
        dir_with(t.path(), ".git", "package.json");
        dir_with(t.path(), "node_modules", "package.json");
        dir_with(t.path(), "vendor", "composer.json");
        let got = look_inside(t.path(), &[]).unwrap();
        assert!(!got.is_project);
        assert_eq!(names(&got), ["api", "Shop"]);
        assert_eq!(got.projects[1].path, t.path().join("Shop"));
    }

    #[test]
    fn files_are_not_projects() {
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join("blog"), "").unwrap();
        dir_with(t.path(), "docs", "public");
        let got = look_inside(t.path(), &[]).unwrap();
        assert_eq!(names(&got), ["docs"]);
    }

    #[test]
    fn added_match_ignores_case_and_trailing_slash() {
        let t = tempfile::tempdir().unwrap();
        let shop = dir_with(t.path(), "shop", "composer.json");
        dir_with(t.path(), "blog", "composer.json");
        let added = PathBuf::from(format!("{}/", shop.display()).to_uppercase());
        let got = look_inside(t.path(), &[added]).unwrap();
        let flags: Vec<(&str, bool)> = got
            .projects
            .iter()
            .map(|p| (p.name.as_str(), p.added))
            .collect();
        assert_eq!(flags, [("blog", false), ("shop", true)]);
    }

    #[test]
    fn missing_folder_is_error() {
        let t = tempfile::tempdir().unwrap();
        assert!(look_inside(&t.path().join("gone"), &[]).is_err());
    }

    #[test]
    fn empty_folder() {
        let t = tempfile::tempdir().unwrap();
        let got = look_inside(t.path(), &[]).unwrap();
        assert_eq!(
            got,
            Inside {
                is_project: false,
                projects: vec![]
            }
        );
    }
}
