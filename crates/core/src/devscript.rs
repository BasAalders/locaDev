//! `composer dev` without `artisan serve` (design §6.3): the commands of a
//! project's `scripts.dev`, each run as its own process.

/// The programs locaDev can run with its own tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Program {
    Php,
    Npm,
    Npx,
    Node,
    Composer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevProc {
    pub name: String,
    pub program: Program,
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DevPlan {
    pub procs: Vec<DevProc>,
    /// Each command not run, with why.
    pub skipped: Vec<String>,
    /// The script could not be used; locaDev's defaults run instead.
    pub fallback: bool,
}

/// Splits a command line into words: `"…"` and `'…'` group, `\"` is a quote.
pub fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_word = false;
    let mut quote: Option<char> = None;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some('\''), '\'') => quote = None,
            (Some('\''), _) => cur.push(c),
            (_, '\\') if matches!(chars.peek(), Some('"' | '\\')) => {
                cur.push(chars.next().unwrap_or('\\'));
                in_word = true;
            }
            (Some('"'), '"') => quote = None,
            (Some(_), _) => cur.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                in_word = true;
            }
            (None, c) if c.is_whitespace() => {
                if in_word {
                    out.push(std::mem::take(&mut cur));
                    in_word = false;
                }
            }
            (None, _) => {
                cur.push(c);
                in_word = true;
            }
        }
    }
    if in_word {
        out.push(cur);
    }
    out
}

/// Tab names the details page uses itself; a process can't take them.
const RESERVED: [&str; 3] = ["all", "logs", "install"];

pub fn dev_plan(composer_json: Option<&str>, has_artisan: bool, has_npm_dev: bool) -> DevPlan {
    let mut plan = DevPlan::default();
    let entry = composer_json
        .and_then(|j| serde_json::from_str::<serde_json::Value>(j).ok())
        .and_then(|v| concurrently_entry(&v["scripts"]["dev"]));
    if let Some(words) = entry {
        let (commands, names) = commands_and_names(&words);
        let mut taken: Vec<String> = RESERVED.map(String::from).to_vec();
        for (i, cmd) in commands.iter().enumerate() {
            let parts = split_args(cmd);
            let Some((first, args)) = parts.split_first() else {
                continue;
            };
            let joined = parts.join(" ");
            if joined.contains("artisan serve") {
                plan.skipped
                    .push("php artisan serve: locaDev serves the site itself".into());
                continue;
            }
            if joined.contains("artisan pail") {
                plan.skipped
                    .push("php artisan pail: shown in the Logs tab instead".into());
                continue;
            }
            let Some(program) = program(first) else {
                plan.skipped
                    .push(format!("{joined}: locaDev can't run {first} yet"));
                continue;
            };
            let derived = derived_name(program, first, args);
            let given = names
                .get(i)
                .map(|n| clean_name(n))
                .filter(|n| !n.is_empty());
            if (derived == "vite" || given.as_deref() == Some("vite") || is_npm_dev(program, args))
                && !has_npm_dev
            {
                plan.skipped
                    .push("npm run dev: package.json has no dev script".into());
                continue;
            }
            let name = unique(given.unwrap_or(derived), &mut taken);
            plan.procs.push(DevProc {
                name,
                program,
                args: args.to_vec(),
            });
        }
    }
    if plan.procs.is_empty() {
        plan.fallback = true;
        if has_artisan {
            plan.procs.push(DevProc {
                name: "queue".into(),
                program: Program::Php,
                args: ["artisan", "queue:listen", "--tries=1"]
                    .map(String::from)
                    .to_vec(),
            });
        }
        if has_npm_dev {
            plan.procs.push(DevProc {
                name: "vite".into(),
                program: Program::Npm,
                args: ["run", "dev"].map(String::from).to_vec(),
            });
        }
    }
    plan
}

/// The words of the first `concurrently` / `npx concurrently` entry, after it.
fn concurrently_entry(dev: &serde_json::Value) -> Option<Vec<String>> {
    let entries: Vec<&str> = match dev {
        serde_json::Value::String(s) => vec![s.as_str()],
        serde_json::Value::Array(a) => a.iter().filter_map(|v| v.as_str()).collect(),
        _ => return None,
    };
    entries.into_iter().find_map(|e| {
        let words = split_args(e);
        match words.first().map(String::as_str) {
            Some("concurrently") => Some(words[1..].to_vec()),
            Some("npx") if words.get(1).map(String::as_str) == Some("concurrently") => {
                Some(words[2..].to_vec())
            }
            _ => None,
        }
    })
}

/// concurrently's commands, and the names given with `-n`/`--names`.
fn commands_and_names(words: &[String]) -> (Vec<String>, Vec<String>) {
    let mut commands = Vec::new();
    let mut names = Vec::new();
    let mut it = words.iter();
    while let Some(w) = it.next() {
        if let Some(v) = w.strip_prefix("--names=") {
            names = v.split(',').map(String::from).collect();
        } else if w == "-n" || w == "--names" {
            if let Some(v) = it.next() {
                names = v.split(',').map(String::from).collect();
            }
        } else if w == "-c" || w == "--prefix-colors" {
            it.next();
        } else if !w.starts_with('-') {
            commands.push(w.clone());
        }
    }
    (commands, names)
}

fn program(word: &str) -> Option<Program> {
    Some(match word {
        "php" => Program::Php,
        "npm" => Program::Npm,
        "npx" => Program::Npx,
        "node" => Program::Node,
        "composer" => Program::Composer,
        _ => return None,
    })
}

fn is_npm_dev(program: Program, args: &[String]) -> bool {
    program == Program::Npm && args.len() == 2 && args[0] == "run" && args[1] == "dev"
}

fn derived_name(program: Program, first: &str, args: &[String]) -> String {
    if program == Program::Php
        && args.first().map(String::as_str) == Some("artisan")
        && args.get(1).is_some_and(|a| a.starts_with("queue:"))
    {
        "queue".into()
    } else if is_npm_dev(program, args) {
        "vite".into()
    } else {
        first.to_string()
    }
}

/// Names become log file names and tab ids: lower-case letters, digits, `-`, `_`.
fn clean_name(n: &str) -> String {
    n.trim()
        .chars()
        .map(|c| c.to_ascii_lowercase())
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .chars()
        .take(32)
        .collect()
}

fn unique(name: String, taken: &mut Vec<String>) -> String {
    let mut out = name.clone();
    let mut n = 2;
    while taken.contains(&out) {
        out = format!("{name}-{n}");
        n += 1;
    }
    taken.push(out.clone());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const LARAVEL: &str = r##"{"scripts":{"dev":["Composer\\Config::disableProcessTimeout",
 "npx concurrently -c \"#93c5fd,#c4b5fd,#fb7185,#fdba74\" \"php artisan serve\" \"php artisan queue:listen --tries=1 --timeout=0\" \"php artisan pail --timeout=0\" \"npm run dev\" --names=server,queue,logs,vite --kill-others"]}}"##;

    fn names(p: &DevPlan) -> Vec<&str> {
        p.procs.iter().map(|p| p.name.as_str()).collect()
    }

    #[test]
    fn laravel_default_runs_queue_and_vite() {
        let p = dev_plan(Some(LARAVEL), true, true);
        assert_eq!(
            p.procs,
            vec![
                DevProc {
                    name: "queue".into(),
                    program: Program::Php,
                    args: vec![
                        "artisan".into(),
                        "queue:listen".into(),
                        "--tries=1".into(),
                        "--timeout=0".into()
                    ]
                },
                DevProc {
                    name: "vite".into(),
                    program: Program::Npm,
                    args: vec!["run".into(), "dev".into()]
                }
            ]
        );
        assert_eq!(p.skipped.len(), 2, "{:?}", p.skipped);
        assert!(p.skipped.iter().any(|s| s.contains("artisan serve")));
        assert!(p.skipped.iter().any(|s| s.contains("Logs tab")));
        assert!(!p.fallback);
    }

    #[test]
    fn no_dev_script_uses_defaults() {
        for json in [Some(r#"{"scripts":{}}"#), None, Some("not json")] {
            let p = dev_plan(json, true, true);
            assert!(p.fallback);
            assert_eq!(names(&p), ["queue", "vite"]);
            assert_eq!(
                p.procs[0].args,
                ["artisan", "queue:listen", "--tries=1"].map(String::from)
            );
            assert_eq!(p.procs[1].program, Program::Npm);
        }
        let p = dev_plan(None, true, false);
        assert_eq!(names(&p), ["queue"]);
        let p = dev_plan(None, false, false);
        assert!(p.procs.is_empty() && p.fallback);
    }

    #[test]
    fn string_script_and_unknown_programs() {
        let json = r#"{"scripts":{"dev":"concurrently \"php artisan horizon\" \"bun run dev\""}}"#;
        let p = dev_plan(Some(json), true, true);
        assert_eq!(p.procs.len(), 1);
        assert_eq!(p.procs[0].program, Program::Php);
        assert_eq!(p.procs[0].args, ["artisan", "horizon"].map(String::from));
        assert!(
            p.skipped.iter().any(|s| s.contains("can't run bun")),
            "{:?}",
            p.skipped
        );
        assert!(!p.fallback);
    }

    #[test]
    fn names_without_names_flag() {
        let json = r#"{"scripts":{"dev":"npx concurrently \"php artisan queue:listen\" \"npm run dev\" \"php artisan horizon\" \"php artisan reverb:start\""}}"#;
        let p = dev_plan(Some(json), true, true);
        assert_eq!(names(&p), ["queue", "vite", "php", "php-2"]);
    }

    #[test]
    fn names_flag_with_separate_value() {
        let json = r#"{"scripts":{"dev":"concurrently -n web,q \"npm run dev\" \"php artisan queue:work\" -k"}}"#;
        let p = dev_plan(Some(json), true, true);
        assert_eq!(names(&p), ["web", "q"]);
    }

    #[test]
    fn vite_without_npm_dev_is_skipped() {
        let p = dev_plan(Some(LARAVEL), true, false);
        assert_eq!(names(&p), ["queue"]);
        assert!(
            p.skipped
                .iter()
                .any(|s| s == "npm run dev: package.json has no dev script"),
            "{:?}",
            p.skipped
        );
    }

    #[test]
    fn only_dropped_commands_fall_back() {
        let json = r#"{"scripts":{"dev":"concurrently \"php artisan serve\""}}"#;
        let p = dev_plan(Some(json), true, true);
        assert!(p.fallback);
        assert_eq!(names(&p), ["queue", "vite"]);
        assert!(p.skipped.iter().any(|s| s.contains("artisan serve")));
    }

    #[test]
    fn given_names_are_made_safe_and_never_a_tab_name() {
        let json = r#"{"scripts":{"dev":"concurrently --names=../../etc,logs,Web \"php artisan horizon\" \"php artisan reverb:start\" \"node server.js\""}}"#;
        let p = dev_plan(Some(json), true, true);
        assert_eq!(names(&p), ["etc", "logs-2", "web"]);
    }

    #[test]
    fn split_args_handles_quotes() {
        assert_eq!(
            split_args(r#"a "b c" 'd e' f\"g"#),
            ["a", "b c", "d e", "f\"g"].map(String::from)
        );
        assert_eq!(split_args("  x   y "), ["x", "y"].map(String::from));
        assert_eq!(split_args(r#""" a"#), ["", "a"].map(String::from));
    }
}
