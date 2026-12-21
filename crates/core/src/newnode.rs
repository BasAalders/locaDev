//! New Node app (M6 design, "New Node app"): a Next.js, Nuxt or Vite project
//! made with the framework's own create command, then `npm install`, then
//! added as an off site. Create flags checked 2026-12-19: create-next-app
//! 16.5.3, nuxi 4.2.0, create-vite 9.4.1.

use crate::config::SiteKind;
use crate::devscript::Program;
use crate::newsite::{Cmd, NewSiteEffects, Step, Target, fail, node_cmds, run_steps};
use crate::spawn::RunError;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NodeTemplate {
    Next,
    Nuxt,
    ViteReact,
    ViteVue,
    ViteSvelte,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewNodeOptions {
    pub name: String,
    pub template: NodeTemplate,
}

/// Create project · npm install · Add site.
pub fn steps() -> Vec<Step> {
    vec![Step::Create, Step::NpmInstall, Step::AddSite]
}

/// The framework's own create command, run in the projects folder with the
/// folder's name as one argument. No questions (`CI=1`, the flags), no
/// install (the npm install step does it), no git.
pub fn create_cmd(o: &NewNodeOptions, t: &Target, projects_dir: &Path) -> Cmd {
    let name = t.name.as_str();
    let (program, args): (Program, Vec<&str>) = match o.template {
        NodeTemplate::Next => (
            Program::Npx,
            vec![
                "--yes",
                "create-next-app@latest",
                name,
                "--yes",
                "--ts",
                "--use-npm",
                "--skip-install",
                "--disable-git",
            ],
        ),
        NodeTemplate::Nuxt => (
            Program::Npx,
            vec![
                "--yes",
                "nuxi@latest",
                "init",
                name,
                "--packageManager",
                "npm",
                "--no-gitInit",
                "--no-install",
                "--template",
                "minimal",
            ],
        ),
        NodeTemplate::ViteReact | NodeTemplate::ViteVue | NodeTemplate::ViteSvelte => {
            let template = match o.template {
                NodeTemplate::ViteReact => "react-ts",
                NodeTemplate::ViteVue => "vue-ts",
                _ => "svelte-ts",
            };
            (
                Program::Npm,
                vec![
                    "create",
                    "vite@latest",
                    name,
                    "--",
                    "--template",
                    template,
                    "--no-interactive",
                    "--no-immediate",
                ],
            )
        }
    };
    Cmd {
        program,
        args: args.into_iter().map(String::from).collect(),
        cwd: projects_dir.to_path_buf(),
        env: vec![("CI", "1")],
        log_args: None,
    }
}

/// Runs the steps in order; stops at the first that fails or is cancelled.
/// `php` is the PHP the site gets (the default: a Node site's terminal uses it).
pub fn run(
    o: &NewNodeOptions,
    t: &Target,
    projects_dir: &Path,
    php: &str,
    fx: &mut impl NewSiteEffects,
) -> Result<(), (Step, RunError)> {
    run_steps(&steps(), fx, |fx, step| match step {
        Step::Create => {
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
            fx.run(step, &create_cmd(o, t, projects_dir))?;
            if !t.folder.is_dir() {
                return Err(fail(
                    fx,
                    step,
                    format!("the create command did not make {}", t.folder.display()),
                ));
            }
            Ok(())
        }
        Step::NpmInstall => node_cmds(step, &t.folder)
            .iter()
            .try_for_each(|c| fx.run(step, c)),
        Step::AddSite => fx
            .add_site(t, php, SiteKind::Node)
            .map_err(|e| fail(fx, step, e)),
        other => Err(fail(
            fx,
            other,
            format!("{} is not a Node app step", other.label()),
        )),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::DbNeed;
    use std::path::PathBuf;

    fn target(dir: &Path) -> Target {
        Target {
            name: "shop".into(),
            url: "https://shop.bas".into(),
            folder: dir.join("shop"),
            database: "shop".into(),
        }
    }

    fn o(template: NodeTemplate) -> NewNodeOptions {
        NewNodeOptions {
            name: "shop".into(),
            template,
        }
    }

    #[test]
    fn create_commands_per_template() {
        let p = PathBuf::from("/p");
        let t = target(&p);
        let args = |tpl| create_cmd(&o(tpl), &t, &p).args;
        assert_eq!(
            args(NodeTemplate::Next),
            [
                "--yes",
                "create-next-app@latest",
                "shop",
                "--yes",
                "--ts",
                "--use-npm",
                "--skip-install",
                "--disable-git"
            ]
        );
        assert_eq!(
            args(NodeTemplate::Nuxt),
            [
                "--yes",
                "nuxi@latest",
                "init",
                "shop",
                "--packageManager",
                "npm",
                "--no-gitInit",
                "--no-install",
                "--template",
                "minimal"
            ]
        );
        for (tpl, name) in [
            (NodeTemplate::ViteReact, "react-ts"),
            (NodeTemplate::ViteVue, "vue-ts"),
            (NodeTemplate::ViteSvelte, "svelte-ts"),
        ] {
            assert_eq!(
                args(tpl),
                [
                    "create",
                    "vite@latest",
                    "shop",
                    "--",
                    "--template",
                    name,
                    "--no-interactive",
                    "--no-immediate"
                ]
            );
            assert_eq!(create_cmd(&o(tpl), &t, &p).program, Program::Npm);
        }
        for tpl in [NodeTemplate::Next, NodeTemplate::Nuxt] {
            assert_eq!(create_cmd(&o(tpl), &t, &p).program, Program::Npx);
        }
        for tpl in [
            NodeTemplate::Next,
            NodeTemplate::Nuxt,
            NodeTemplate::ViteVue,
        ] {
            let c = create_cmd(&o(tpl), &t, &p);
            assert_eq!(c.cwd, p);
            assert!(c.env.contains(&("CI", "1")), "{tpl:?}");
        }
    }

    #[test]
    fn node_create_runs_with_closed_stdin_and_folder_as_one_arg() {
        let p = PathBuf::from("C:/My Sites");
        let t = Target {
            name: "my-shop".into(),
            folder: p.join("my-shop"),
            ..target(&p)
        };
        let c = create_cmd(&o(NodeTemplate::Next), &t, &p);
        assert_eq!(c.cwd, PathBuf::from("C:/My Sites"));
        assert_eq!(c.args.iter().filter(|a| *a == "my-shop").count(), 1);
        assert!(!c.args.iter().any(|a| a.contains(' ')), "{:?}", c.args);
        // A program and its words: no shell.
        assert_eq!(c.program, Program::Npx);
    }

    #[derive(Default)]
    struct Fake {
        calls: Vec<String>,
        fail_on: Option<&'static str>,
    }

    impl NewSiteEffects for Fake {
        fn step(&mut self, step: Step, state: crate::newsite::StepState) {
            self.calls.push(format!("{} {state:?}", step.id()));
        }
        fn run(&mut self, step: Step, cmd: &Cmd) -> Result<(), RunError> {
            let words = cmd.args.join(" ");
            self.calls.push(format!(
                "run {} {words} in {}",
                step.id(),
                cmd.cwd.file_name().unwrap().to_string_lossy()
            ));
            if self.fail_on.is_some_and(|w| words.contains(w)) {
                return Err(RunError::Failed("Need to answer a question".into()));
            }
            if step == Step::Create {
                std::fs::create_dir_all(cmd.cwd.join("shop")).unwrap();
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
        fn ensure_database(&mut self, _: &DbNeed) -> Result<(), String> {
            self.calls.push("db".into());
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
    fn node_run_goes_create_install_add() {
        let dir = tempfile::tempdir().unwrap();
        let projects = dir.path().join("Sites");
        let t = target(&projects);
        let mut fx = Fake::default();
        run(&o(NodeTemplate::ViteReact), &t, &projects, "8.4", &mut fx).unwrap();
        assert_eq!(
            fx.calls,
            [
                "create Running",
                "run create create vite@latest shop -- --template react-ts --no-interactive --no-immediate in Sites",
                "create Done",
                "npm-install Running",
                "run npm-install install in shop",
                "npm-install Done",
                "add-site Running",
                "add shop 8.4 Node",
                "add-site Done",
            ]
        );
        assert_eq!(steps(), [Step::Create, Step::NpmInstall, Step::AddSite]);
    }

    #[test]
    fn a_create_that_fails_stops_and_keeps_the_output() {
        let dir = tempfile::tempdir().unwrap();
        let projects = dir.path().join("Sites");
        let t = target(&projects);
        let mut fx = Fake {
            fail_on: Some("create-next-app"),
            ..Fake::default()
        };
        let e = run(&o(NodeTemplate::Next), &t, &projects, "8.4", &mut fx).unwrap_err();
        assert_eq!(e.0, Step::Create);
        assert!(fx.calls.contains(&"create Failed".to_string()));
        assert!(!fx.calls.iter().any(|c| c.starts_with("add ")));
    }

    #[test]
    fn create_refuses_a_folder_that_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let projects = dir.path().join("Sites");
        let t = target(&projects);
        std::fs::create_dir_all(&t.folder).unwrap();
        let mut fx = Fake::default();
        let e = run(&o(NodeTemplate::Nuxt), &t, &projects, "8.4", &mut fx).unwrap_err();
        assert_eq!(e.0, Step::Create);
        assert!(!fx.calls.iter().any(|c| c.starts_with("run ")));
    }

    #[test]
    fn node_needs_only_node() {
        use crate::newsite::{NewRequest, needs_setup};
        use crate::setup::Part;
        let r = NewRequest::Node(o(NodeTemplate::Next));
        assert_eq!(r.wanted_parts(), [Part::Node]);
        assert_eq!(
            needs_setup(&[Part::Composer, Part::MariaDb], &r.wanted_parts()),
            None
        );
        assert_eq!(
            needs_setup(&[Part::Node], &r.wanted_parts()).as_deref(),
            Some("Node is not installed yet. Run Setup from the Sites page first.")
        );
        assert_eq!(r.name(), "shop");
        assert_eq!(r.kind(), SiteKind::Node);
    }
}
