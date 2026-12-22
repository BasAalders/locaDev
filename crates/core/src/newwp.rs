//! New WordPress site (M6 design, "New WordPress site"): WP-CLI downloads
//! WordPress, makes its database and `wp-config.php`, and installs it with a
//! generated admin password. Flags checked with WP-CLI 2.12.0
//! (`wp help config create`, `wp help core install`).

use crate::config::SiteKind;
use crate::devscript::Program;
use crate::newsite::{Cmd, NewSiteEffects, Step, Target, fail, run_steps};
use crate::services::DbNeed;
use crate::spawn::RunError;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewWpOptions {
    pub name: String,
    pub php: String,
    pub title: String,
    pub admin_user: String,
    pub admin_email: String,
}

/// The dialog's fields, checked before the job starts.
pub fn validate(o: &NewWpOptions) -> Result<(), String> {
    if o.title.trim().is_empty() {
        return Err("Give the site a title.".into());
    }
    if o.admin_user.trim().is_empty() {
        return Err("Give the admin user a name.".into());
    }
    let email = o.admin_email.trim();
    let ok = email
        .split_once('@')
        .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty());
    if !ok {
        return Err(format!("\"{}\" is not an email address.", o.admin_email));
    }
    Ok(())
}

/// 20 characters from A–Z a–z 0–9.
pub fn generate_password() -> String {
    use rand::Rng;
    use rand::distr::Alphanumeric;
    rand::rng()
        .sample_iter(&Alphanumeric)
        .take(20)
        .map(char::from)
        .collect()
}

/// Download WordPress · Database · Config · Install · Add site.
pub fn steps() -> Vec<Step> {
    vec![
        Step::Download,
        Step::Database,
        Step::Config,
        Step::Install,
        Step::AddSite,
    ]
}

fn wp(args: Vec<String>, cwd: &Path) -> Cmd {
    Cmd {
        program: Program::Wp,
        args,
        cwd: cwd.to_path_buf(),
        env: Vec::new(),
        log_args: None,
    }
}

fn words(v: &[&str]) -> Vec<String> {
    v.iter().map(|a| a.to_string()).collect()
}

const PASSWORD_FLAG: &str = "--admin_password=";

/// Each step's WP-CLI commands. Every value the owner typed is one
/// `--key=value` argument, so none can be read as a flag.
pub fn cmds(
    step: Step,
    o: &NewWpOptions,
    t: &Target,
    projects_dir: &Path,
    password: &str,
) -> Vec<Cmd> {
    let folder = t.folder.as_path();
    match step {
        Step::Download => vec![wp(
            vec![
                "core".into(),
                "download".into(),
                format!("--path={}", folder.to_string_lossy()),
            ],
            projects_dir,
        )],
        Step::Config => vec![
            wp(
                vec![
                    "config".into(),
                    "create".into(),
                    format!("--dbname={}", t.database),
                    "--dbuser=root".into(),
                    "--dbpass=".into(),
                    "--dbhost=127.0.0.1".into(),
                    "--skip-check".into(),
                ],
                folder,
            ),
            wp(words(&["config", "set", "WP_HOME", &t.url]), folder),
            wp(words(&["config", "set", "WP_SITEURL", &t.url]), folder),
            wp(
                words(&["config", "set", "WP_DEBUG", "true", "--raw"]),
                folder,
            ),
        ],
        Step::Install => {
            let args = vec![
                "core".to_string(),
                "install".into(),
                format!("--url={}", t.url),
                format!("--title={}", o.title),
                format!("--admin_user={}", o.admin_user),
                format!("--admin_email={}", o.admin_email.trim()),
                format!("{PASSWORD_FLAG}{password}"),
                "--skip-email".into(),
            ];
            let log = args
                .iter()
                .map(|a| {
                    if a.starts_with(PASSWORD_FLAG) {
                        format!("{PASSWORD_FLAG}••••••••")
                    } else {
                        a.clone()
                    }
                })
                .collect();
            let mut c = wp(args, folder);
            c.log_args = Some(log);
            vec![c]
        }
        _ => Vec::new(),
    }
}

/// Runs the steps in order; stops at the first that fails or is cancelled.
/// MariaDB is held from Database on and let go at the end.
pub fn run(
    o: &NewWpOptions,
    t: &Target,
    password: &str,
    projects_dir: &Path,
    fx: &mut impl NewSiteEffects,
) -> Result<(), (Step, RunError)> {
    let mut held = false;
    let result = run_steps(&steps(), fx, |fx, step| match step {
        Step::Download => {
            if t.folder.exists() {
                return Err(fail(
                    fx,
                    step,
                    format!("{} already exists", t.folder.display()),
                ));
            }
            std::fs::create_dir_all(projects_dir).map_err(|e| {
                fail(
                    fx,
                    step,
                    format!("cannot make {}: {e}", projects_dir.display()),
                )
            })?;
            run_all(fx, step, &cmds(step, o, t, projects_dir, password))?;
            if !t.folder.is_dir() {
                return Err(fail(
                    fx,
                    step,
                    format!("WP-CLI did not make {}", t.folder.display()),
                ));
            }
            Ok(())
        }
        Step::Database => {
            fx.hold_mariadb().map_err(|e| fail(fx, step, e))?;
            held = true;
            let db = DbNeed {
                database: t.database.clone(),
                user: "root".into(),
                password: String::new(),
                from_wp_config: false,
            };
            fx.ensure_database(&db).map_err(|e| {
                fail(
                    fx,
                    step,
                    format!("the database {} could not be made: {e}", db.database),
                )
            })
        }
        Step::Config | Step::Install => {
            run_all(fx, step, &cmds(step, o, t, projects_dir, password))
        }
        Step::AddSite => fx
            .add_site(t, &o.php, SiteKind::WordPress)
            .map_err(|e| fail(fx, step, e)),
        other => Err(fail(
            fx,
            other,
            format!("{} is not a WordPress step", other.label()),
        )),
    });
    if held {
        fx.release_mariadb();
    }
    result
}

fn run_all(fx: &mut impl NewSiteEffects, step: Step, cmds: &[Cmd]) -> Result<(), RunError> {
    cmds.iter().try_for_each(|c| fx.run(step, c))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::newsite::StepState;
    use std::path::PathBuf;

    fn o() -> NewWpOptions {
        NewWpOptions {
            name: "blog".into(),
            php: "8.4".into(),
            title: "My Blog".into(),
            admin_user: "admin".into(),
            admin_email: "admin@blog.bas".into(),
        }
    }

    fn target(projects: &Path) -> Target {
        Target {
            name: "blog".into(),
            url: "https://blog.bas".into(),
            folder: projects.join("blog"),
            database: "blog".into(),
        }
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|a| a.to_string()).collect()
    }

    #[test]
    fn wp_commands_per_step() {
        let projects = PathBuf::from("C:/Sites");
        let t = target(&projects);
        let folder = PathBuf::from("C:/Sites/blog");
        let d = cmds(Step::Download, &o(), &t, &projects, "pw");
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].program, Program::Wp);
        assert_eq!(d[0].args, s(&["core", "download", "--path=C:/Sites/blog"]));
        assert_eq!(d[0].cwd, projects);
        let c = cmds(Step::Config, &o(), &t, &projects, "pw");
        let args: Vec<Vec<String>> = c.iter().map(|c| c.args.clone()).collect();
        assert_eq!(
            args,
            [
                s(&[
                    "config",
                    "create",
                    "--dbname=blog",
                    "--dbuser=root",
                    "--dbpass=",
                    "--dbhost=127.0.0.1",
                    "--skip-check"
                ]),
                s(&["config", "set", "WP_HOME", "https://blog.bas"]),
                s(&["config", "set", "WP_SITEURL", "https://blog.bas"]),
                s(&["config", "set", "WP_DEBUG", "true", "--raw"]),
            ]
        );
        let i = cmds(Step::Install, &o(), &t, &projects, "pw");
        assert_eq!(
            i[0].args,
            s(&[
                "core",
                "install",
                "--url=https://blog.bas",
                "--title=My Blog",
                "--admin_user=admin",
                "--admin_email=admin@blog.bas",
                "--admin_password=pw",
                "--skip-email"
            ])
        );
        for c in c.iter().chain(&i) {
            assert_eq!(c.program, Program::Wp);
            assert_eq!(c.cwd, folder);
        }
        assert!(cmds(Step::Database, &o(), &t, &projects, "pw").is_empty());
        assert_eq!(
            steps(),
            [
                Step::Download,
                Step::Database,
                Step::Config,
                Step::Install,
                Step::AddSite
            ]
        );
    }

    #[test]
    fn install_args_are_single_and_password_is_masked() {
        let projects = PathBuf::from("C:/Sites");
        let t = target(&projects);
        let opts = NewWpOptions {
            title: r#"-x "q" y"#.into(),
            ..o()
        };
        let i = &cmds(Step::Install, &opts, &t, &projects, "Secret123")[0];
        assert_eq!(
            i.args.iter().filter(|a| a.starts_with("--title=")).count(),
            1
        );
        assert!(i.args.contains(&r#"--title=-x "q" y"#.to_string()));
        let logged = i.log_args.as_ref().unwrap();
        assert_eq!(logged.len(), i.args.len());
        for (a, l) in i.args.iter().zip(logged) {
            if a.starts_with("--admin_password=") {
                assert_eq!(l, "--admin_password=••••••••");
            } else {
                assert_eq!(a, l);
            }
        }
        assert!(!logged.iter().any(|l| l.contains("Secret123")));
        for step in [Step::Download, Step::Database, Step::Config, Step::AddSite] {
            for c in cmds(step, &opts, &t, &projects, "Secret123") {
                assert!(c.log_args.is_none(), "{step:?}");
            }
        }
    }

    #[test]
    fn generated_password_is_20_alphanumerics_and_differs() {
        let a = generate_password();
        let b = generate_password();
        assert_eq!(a.len(), 20);
        assert!(a.chars().all(|c| c.is_ascii_alphanumeric()), "{a}");
        assert_ne!(a, b);
    }

    #[test]
    fn validate_names_each_problem() {
        assert_eq!(validate(&o()), Ok(()));
        let bad = |f: fn(&mut NewWpOptions)| {
            let mut x = o();
            f(&mut x);
            validate(&x).unwrap_err()
        };
        assert_eq!(bad(|x| x.title = "  ".into()), "Give the site a title.");
        assert_eq!(
            bad(|x| x.admin_user = "".into()),
            "Give the admin user a name."
        );
        assert_eq!(
            bad(|x| x.admin_email = "admin".into()),
            r#""admin" is not an email address."#
        );
        assert_eq!(
            bad(|x| x.admin_email = "@blog.bas".into()),
            r#""@blog.bas" is not an email address."#
        );
        assert_eq!(
            bad(|x| x.admin_email = "admin@".into()),
            r#""admin@" is not an email address."#
        );
    }

    #[derive(Default)]
    struct Fake {
        calls: Vec<String>,
        fail_on: Option<&'static str>,
    }

    impl NewSiteEffects for Fake {
        fn step(&mut self, step: Step, state: StepState) {
            self.calls.push(format!("{} {state:?}", step.id()));
        }
        fn run(&mut self, step: Step, cmd: &Cmd) -> Result<(), RunError> {
            let words = cmd.args.join(" ");
            self.calls.push(format!("run {words}"));
            if self.fail_on.is_some_and(|w| words.contains(w)) {
                return Err(RunError::Failed("Error: no".into()));
            }
            if step == Step::Download {
                std::fs::create_dir_all(cmd.cwd.join("blog")).unwrap();
            }
            Ok(())
        }
        fn note(&mut self, step: Step, text: &str) {
            self.calls.push(format!("note {} {text}", step.id()));
        }
        fn hold_mariadb(&mut self) -> Result<(), String> {
            self.calls.push("hold".into());
            Ok(())
        }
        fn release_mariadb(&mut self) {
            self.calls.push("release".into());
        }
        fn ensure_database(&mut self, db: &DbNeed) -> Result<(), String> {
            self.calls
                .push(format!("db {} {} {:?}", db.database, db.user, db.password));
            Ok(())
        }
        fn add_site(&mut self, t: &Target, php: &str, kind: SiteKind) -> Result<(), String> {
            self.calls.push(format!("add {} {php} {kind:?}", t.name));
            Ok(())
        }
        fn cancelled(&self) -> bool {
            false
        }
    }

    #[test]
    fn wp_run_holds_mariadb_from_database_and_adds_a_wordpress_site() {
        let dir = tempfile::tempdir().unwrap();
        let projects = dir.path().join("Sites");
        let t = target(&projects);
        let mut fx = Fake::default();
        run(&o(), &t, "pw", &projects, &mut fx).unwrap();
        let c = &fx.calls;
        let at = |w: &str| {
            c.iter()
                .position(|x| x == w)
                .unwrap_or_else(|| panic!("{w}: {c:?}"))
        };
        assert!(at("download Done") < at("hold"));
        assert!(at("hold") < at(r#"db blog root """#));
        assert!(at(r#"db blog root """#) < at("config Running"));
        assert!(at("add blog 8.4 WordPress") < at("release"));
        assert_eq!(c.last().unwrap(), "release");
        assert!(c.contains(&"add-site Done".to_string()));

        let dir = tempfile::tempdir().unwrap();
        let projects = dir.path().join("Sites");
        let t = target(&projects);
        let mut fx = Fake {
            fail_on: Some("core install"),
            ..Fake::default()
        };
        let e = run(&o(), &t, "pw", &projects, &mut fx).unwrap_err();
        assert_eq!(e.0, Step::Install);
        assert_eq!(fx.calls.last().unwrap(), "release");
        assert!(!fx.calls.iter().any(|x| x.starts_with("add ")));
    }

    #[test]
    fn download_refuses_a_folder_that_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let projects = dir.path().join("Sites");
        let t = target(&projects);
        std::fs::create_dir_all(&t.folder).unwrap();
        let mut fx = Fake::default();
        let e = run(&o(), &t, "pw", &projects, &mut fx).unwrap_err();
        assert_eq!(e.0, Step::Download);
        assert!(!fx.calls.iter().any(|c| c.starts_with("run ")));
        assert!(!fx.calls.contains(&"hold".to_string()));
    }

    #[test]
    fn wp_needs_mariadb_and_wp_cli() {
        use crate::newsite::{NewRequest, needs_setup};
        use crate::setup::Part;
        let r = NewRequest::WordPress(o());
        assert_eq!(r.wanted_parts(), [Part::MariaDb, Part::WpCli]);
        assert_eq!(r.kind(), SiteKind::WordPress);
        assert_eq!(r.name(), "blog");
        assert_eq!(r.steps(), steps());
        assert_eq!(
            needs_setup(&[Part::WpCli, Part::Composer], &r.wanted_parts()).as_deref(),
            Some("WP-CLI is not installed yet. Run Setup from the Sites page first.")
        );
        assert_eq!(Step::Download.label(), "Download WordPress");
        assert_eq!(Step::Config.id(), "config");
        assert_eq!(Step::Install.label(), "Install");
    }
}
