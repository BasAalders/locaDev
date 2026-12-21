//! nginx configuration: the main file, one file per site (on or off), the off page.

use crate::config::SiteKind;
use std::path::{Path, PathBuf};

pub struct SiteCtx {
    pub name: String,
    pub root: PathBuf,
    pub cert: PathBuf,
    pub key: PathBuf,
    pub php_ports: Vec<u16>,
    pub control_port: u16,
    pub token: String,
    /// Where the site's rendered off page is written (served while the site is off).
    pub off_page: PathBuf,
    pub serve: Serve,
    /// Served while a Node site's dev server is not answering yet; for a
    /// Proxy site, the "Nothing answers on port N" page.
    pub starting_page: PathBuf,
    /// PHP's `dump()` goes to locaDev's dump server (M7 design §4).
    pub dumps: bool,
    /// `logs\sites\<name>`: the site's own nginx-error.log and nginx-access.log.
    pub logs: PathBuf,
}

/// VarDumper reads these from `$_SERVER`; with no server listening it
/// falls back to the normal in-page dump.
const DUMP_PARAMS: &str = "        fastcgi_param VAR_DUMPER_FORMAT server;\n        fastcgi_param VAR_DUMPER_SERVER 127.0.0.1:9912;\n";

/// What answers an on site: PHP, WordPress (PHP with its rules), or a
/// Node dev server on `port`, or whatever already runs on `port` (Proxy).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Serve {
    Php,
    WordPress,
    Node { port: u16 },
    Proxy { port: u16 },
}

const MAIN: &str = include_str!("../templates/main.conf");
const SITE_ON: &str = include_str!("../templates/site-on.conf");
const SITE_OFF: &str = include_str!("../templates/site-off.conf");
const OFF_PAGE: &str = include_str!("../templates/off.html");
const SITE_WP: &str = include_str!("../templates/site-wp.conf");
const SITE_NODE: &str = include_str!("../templates/site-node.conf");
const STARTING_PAGE: &str = include_str!("../templates/starting.html");
const SITE_PROXY: &str = include_str!("../templates/site-proxy.conf");
const NOANSWER_PAGE: &str = include_str!("../templates/noanswer.html");

/// A path for nginx: forward slashes, double-quoted.
pub(crate) fn q(p: &Path) -> String {
    format!("\"{}\"", p.to_string_lossy().replace('\\', "/"))
}

pub(crate) fn fill(template: &str, vars: &[(&str, &str)]) -> String {
    let mut out = template.to_string();
    for (k, v) in vars {
        out = out.replace(&format!("{{{{{k}}}}}"), v);
    }
    out
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// `<folder>\public` if it is a folder (Laravel), else the folder.
/// WordPress is always served from its folder.
pub fn web_root(site_path: &Path, kind: SiteKind) -> PathBuf {
    let public = site_path.join("public");
    if kind != SiteKind::WordPress && public.is_dir() {
        public
    } else {
        site_path.to_path_buf()
    }
}

pub fn render_main(mime_types: &Path, sites_dir: &Path) -> String {
    fill(
        MAIN,
        &[
            ("mime_types", &q(mime_types)),
            ("sites", &q(&sites_dir.join("*.conf"))),
        ],
    )
}

/// The site's own log lines, in every site template.
fn log_vars(s: &SiteCtx) -> [(&'static str, String); 2] {
    [
        ("access_log", q(&s.logs.join("nginx-access.log"))),
        ("error_log", q(&s.logs.join("nginx-error.log"))),
    ]
}

fn fill_site(template: &str, s: &SiteCtx, vars: &[(&str, &str)]) -> String {
    let logs = log_vars(s);
    let mut all: Vec<(&str, &str)> = logs.iter().map(|(k, v)| (*k, v.as_str())).collect();
    all.extend_from_slice(vars);
    fill(template, &all)
}

pub fn render_site_on(s: &SiteCtx) -> String {
    if let Serve::Node { port } = s.serve {
        return fill_site(
            SITE_NODE,
            s,
            &[
                ("cert", &q(&s.cert)),
                ("key", &q(&s.key)),
                ("port", &port.to_string()),
                ("starting_page", &q(&s.starting_page)),
                ("name", &s.name),
            ],
        );
    }
    if let Serve::Proxy { port } = s.serve {
        return fill_site(
            SITE_PROXY,
            s,
            &[
                ("cert", &q(&s.cert)),
                ("key", &q(&s.key)),
                ("port", &port.to_string()),
                ("noanswer_page", &q(&s.starting_page)),
                ("name", &s.name),
            ],
        );
    }
    let servers: String = s
        .php_ports
        .iter()
        .map(|p| format!("    server 127.0.0.1:{p};\n"))
        .collect();
    let template = if s.serve == Serve::WordPress {
        SITE_WP
    } else {
        SITE_ON
    };
    fill_site(
        template,
        s,
        &[
            ("upstream_servers", &servers),
            ("cert", &q(&s.cert)),
            ("key", &q(&s.key)),
            ("root", &q(&s.root)),
            ("name", &s.name),
            ("dumps", if s.dumps { DUMP_PARAMS } else { "" }),
        ],
    )
}

pub fn render_site_off(s: &SiteCtx) -> String {
    fill_site(
        SITE_OFF,
        s,
        &[
            ("cert", &q(&s.cert)),
            ("key", &q(&s.key)),
            ("off_page", &q(&s.off_page)),
            ("control_port", &s.control_port.to_string()),
            ("name", &s.name),
        ],
    )
}

pub fn render_off_page(name: &str, token: &str) -> String {
    fill(
        OFF_PAGE,
        &[("name", &html_escape(name)), ("token", &html_escape(token))],
    )
}

pub fn render_starting_page(name: &str) -> String {
    fill(STARTING_PAGE, &[("name", &html_escape(name))])
}

/// A Proxy site's page while nothing listens on its port.
pub fn render_noanswer_page(name: &str, port: u16) -> String {
    fill(
        NOANSWER_PAGE,
        &[("name", &html_escape(name)), ("port", &port.to_string())],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> SiteCtx {
        SiteCtx {
            name: "shop".into(),
            root: PathBuf::from(r"C:\My Projects\shop\public"),
            cert: PathBuf::from(r"C:\Users\b\AppData\Local\locaDev\certs\shop.pem"),
            key: PathBuf::from(r"C:\Users\b\AppData\Local\locaDev\certs\shop-key.pem"),
            php_ports: vec![9840, 9841, 9842, 9843],
            control_port: 47801,
            token: "0123456789abcdef0123456789abcdef".into(),
            off_page: PathBuf::from(r"C:\Users\b\AppData\Local\locaDev\nginx\sites\shop.off.html"),
            serve: Serve::Php,
            starting_page: PathBuf::from(
                r"C:\Users\b\AppData\Local\locaDev\nginx\sites\shop.starting.html",
            ),
            dumps: false,
            logs: PathBuf::from(r"C:\Users\b\AppData\Local\locaDev\logs\sites\shop"),
        }
    }

    const DUMP_PARAMS: [&str; 2] = [
        "fastcgi_param VAR_DUMPER_FORMAT server;",
        "fastcgi_param VAR_DUMPER_SERVER 127.0.0.1:9912;",
    ];

    #[test]
    fn dumps_go_to_locadev_only_when_asked() {
        for serve in [Serve::Php, Serve::WordPress] {
            let off = render_site_on(&SiteCtx { serve, ..ctx() });
            let on = render_site_on(&SiteCtx {
                serve,
                dumps: true,
                ..ctx()
            });
            for p in DUMP_PARAMS {
                assert!(!off.contains(p), "{serve:?} without dumps:\n{off}");
                assert!(on.contains(p), "{serve:?} with dumps:\n{on}");
            }
            // Inside the PHP block, after fastcgi_params so they win.
            let php = on.find("location ~ \\.php$").unwrap();
            let params = on.find("include fastcgi_params;").unwrap();
            let fmt = on.find(DUMP_PARAMS[0]).unwrap();
            assert!(php < params && params < fmt, "{on}");
            assert!(!on.contains("{{") && !off.contains("{{"));
            // ...next to the site's own logs (M7b).
            for c in [&on, &off] {
                assert!(c.contains("logs/sites/shop/nginx-access.log"), "{c}");
                assert!(c.contains("logs/sites/shop/nginx-error.log"), "{c}");
            }
        }
        // Node and Proxy have no PHP block: no dump params even when asked.
        for serve in [Serve::Node { port: 3100 }, Serve::Proxy { port: 8080 }] {
            let c = render_site_on(&SiteCtx {
                serve,
                dumps: true,
                ..ctx()
            });
            assert!(!c.contains("VAR_DUMPER"), "{serve:?}:\n{c}");
        }
    }

    #[test]
    fn site_node_proxies_with_websockets() {
        let c = render_site_on(&SiteCtx {
            serve: Serve::Node { port: 3100 },
            ..ctx()
        });
        for want in [
            "listen 127.0.0.1:443 ssl;",
            "server_name shop.bas;",
            "return 301 https://$host$request_uri;",
            "proxy_pass http://127.0.0.1:3100;",
            "proxy_set_header Host $host;",
            "proxy_set_header X-Forwarded-Proto https;",
            "proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;",
            "proxy_http_version 1.1;",
            "proxy_set_header Upgrade $http_upgrade;",
            "proxy_set_header Connection $connection_upgrade;",
            "proxy_read_timeout 3600;",
            "error_page 502 504 =503 /__locadev/starting;",
            r#"alias "C:/Users/b/AppData/Local/locaDev/nginx/sites/shop.starting.html";"#,
        ] {
            assert!(c.contains(want), "missing {want}:\n{c}");
        }
        assert!(!c.contains("fastcgi_pass"));
        assert!(!c.contains("upstream php_"));
        assert!(!c.contains("{{"));
    }

    #[test]
    fn site_proxy_passes_to_the_port_with_websockets_and_no_starting_page() {
        let c = render_site_on(&SiteCtx {
            serve: Serve::Proxy { port: 8080 },
            ..ctx()
        });
        for want in [
            "listen 127.0.0.1:443 ssl;",
            "server_name shop.bas;",
            "proxy_pass http://127.0.0.1:8080;",
            "proxy_set_header Upgrade $http_upgrade;",
            "proxy_set_header Connection $connection_upgrade;",
            "error_page 502 504 /__locadev/noanswer;",
            r#"alias "C:/Users/b/AppData/Local/locaDev/nginx/sites/shop.starting.html";"#,
        ] {
            assert!(c.contains(want), "missing {want}:\n{c}");
        }
        assert!(c.contains("(Proxy to port 8080)"));
        assert!(!c.contains("/__locadev/starting"));
        assert!(!c.contains("=503"), "a dead upstream stays a 502");
        assert!(!c.contains("{{"));
    }

    #[test]
    fn noanswer_page_names_the_port_and_escapes() {
        let p = render_noanswer_page("a<b", 8080);
        assert!(p.contains("Nothing answers on port 8080"), "{p}");
        assert!(p.contains("a&lt;b"));
        assert!(!p.contains("a<b"));
        assert!(!p.contains("http-equiv"), "no reload loop");
        assert!(!p.contains("{{"));
    }

    #[test]
    fn every_site_template_writes_its_own_logs() {
        let off = render_site_off(&ctx());
        let mut all = vec![off];
        for serve in [
            Serve::Php,
            Serve::WordPress,
            Serve::Node { port: 3100 },
            Serve::Proxy { port: 8080 },
        ] {
            all.push(render_site_on(&SiteCtx { serve, ..ctx() }));
            // Send dumps on (M7a) keeps the log lines (M7b).
            all.push(render_site_on(&SiteCtx {
                serve,
                dumps: true,
                ..ctx()
            }));
        }
        for c in all {
            for want in [
                r#"access_log "C:/Users/b/AppData/Local/locaDev/logs/sites/shop/nginx-access.log";"#,
                r#"error_log "C:/Users/b/AppData/Local/locaDev/logs/sites/shop/nginx-error.log";"#,
            ] {
                assert_eq!(c.matches(want).count(), 1, "missing {want}:\n{c}");
            }
        }
    }

    #[test]
    fn main_maps_connection_upgrade() {
        let m = render_main(Path::new("m"), Path::new("s"));
        assert_eq!(
            m.matches("map $http_upgrade $connection_upgrade {").count(),
            1
        );
    }

    #[test]
    fn starting_page_refreshes_and_escapes() {
        let p = render_starting_page("a<b");
        assert!(p.contains("a&lt;b"));
        assert!(!p.contains("a<b"));
        assert!(p.contains(r#"http-equiv="refresh" content="2""#));
        assert!(!p.contains("{{"));
        assert!(p.contains("--accent:#E7B54A"));
    }

    #[test]
    fn site_wp_has_wordpress_rules() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("public")).unwrap();
        let root = web_root(dir.path(), SiteKind::WordPress);
        assert_eq!(root, dir.path());
        let c = render_site_on(&SiteCtx {
            name: "blog".into(),
            root: PathBuf::from(r"C:\Sites\blog"),
            serve: Serve::WordPress,
            ..ctx()
        });
        for want in [
            "try_files $uri $uri/ /index.php?$args;",
            "location = /wp-config.php { deny all; }",
            r"location ~ /\.ht { deny all; }",
            r"location ~* ^/wp-content/uploads/.*\.php$ { deny all; }",
            "fastcgi_pass php_blog;",
            "try_files $fastcgi_script_name =404;",
            r"location ~ /\.(?!well-known).* {",
            r#"root "C:/Sites/blog";"#,
            "server 127.0.0.1:9840;",
        ] {
            assert!(c.contains(want), "missing {want}:\n{c}");
        }
        assert!(!c.contains("$query_string"));
        assert!(!c.contains("{{"));
    }

    #[test]
    fn web_root_prefers_public() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(web_root(dir.path(), SiteKind::Laravel), dir.path());
        std::fs::create_dir(dir.path().join("public")).unwrap();
        assert_eq!(
            web_root(dir.path(), SiteKind::Laravel),
            dir.path().join("public")
        );
        assert_eq!(
            web_root(dir.path(), SiteKind::Php),
            dir.path().join("public")
        );
    }

    #[test]
    fn main_includes_sites_and_limits() {
        let m = render_main(
            Path::new(r"C:\data\tools\nginx\conf\mime.types"),
            Path::new(r"C:\data\nginx\sites"),
        );
        assert!(m.contains(r#"include "C:/data/tools/nginx/conf/mime.types";"#));
        assert!(m.contains(r#"include "C:/data/nginx/sites/*.conf";"#));
        assert!(m.contains("server_names_hash_bucket_size 128;"));
        assert!(m.contains("client_max_body_size 128m;"));
        assert!(
            !m.contains("listen 80") && !m.contains("listen 443"),
            "only 127.0.0.1"
        );
    }

    #[test]
    fn site_on_has_https_and_upstream() {
        let c = render_site_on(&ctx());
        assert!(c.contains("server_name shop.bas;"));
        assert!(c.contains("listen 127.0.0.1:443 ssl;"));
        assert!(c.contains("http2 on;"));
        assert!(c.contains("return 301 https://$host$request_uri;"));
        assert!(c.contains("upstream php_shop {"));
        for p in 9840..=9843 {
            assert!(c.contains(&format!("server 127.0.0.1:{p};")));
        }
        assert!(c.contains("fastcgi_pass php_shop;"));
        assert!(c.contains("try_files $uri $uri/ /index.php?$query_string;"));
        assert!(c.contains("fastcgi_read_timeout 300;"));
    }

    #[test]
    fn site_off_proxies_only_turn_on() {
        let c = render_site_off(&ctx());
        assert!(c.contains("server_name shop.bas;"));
        assert!(c.contains("location = /__locadev/turn-on"));
        assert!(c.contains("proxy_pass http://127.0.0.1:47801;"));
        assert!(c.contains("proxy_set_header X-Locadev-Site shop;"));
        assert!(
            c.contains(r#"alias "C:/Users/b/AppData/Local/locaDev/nginx/sites/shop.off.html";"#)
        );
        assert!(!c.contains("fastcgi_pass"));
        assert!(!c.contains("upstream"));
    }

    #[test]
    fn paths_with_spaces_are_quoted() {
        let c = render_site_on(&ctx());
        assert!(c.contains(r#"root "C:/My Projects/shop/public";"#));
        assert!(
            c.contains(r#"ssl_certificate "C:/Users/b/AppData/Local/locaDev/certs/shop.pem";"#)
        );
        assert!(c.contains(
            r#"ssl_certificate_key "C:/Users/b/AppData/Local/locaDev/certs/shop-key.pem";"#
        ));
        assert!(!c.contains(r"C:\"), "no backslash paths");
    }

    #[test]
    fn off_page_waits_for_the_site_before_reloading() {
        let p = render_off_page("shop", "0123456789abcdef0123456789abcdef");
        // nginx reloads after the POST answers; reloading at once can show the off page again.
        assert!(p.contains("await waitUntilOn()"), "{p}");
        assert!(p.contains("r.status !== 503"));
    }

    #[test]
    fn off_page_escapes_name() {
        let p = render_off_page("a<b", "0123456789abcdef0123456789abcdef");
        assert!(!p.contains("a<b"));
        assert!(p.contains("a&lt;b"));
        assert!(p.contains("0123456789abcdef0123456789abcdef"));
        assert!(p.contains("/__locadev/turn-on"));
        assert!(p.contains("X-Locadev-Token"));
        assert!(p.contains("--accent:#E7B54A"), "Pilot theme tokens");
        assert!(!p.contains("{{"), "every placeholder filled");
    }
}
