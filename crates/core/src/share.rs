//! Share to phone (design §6.8): the parts that can be tested on any OS.
//!
//! A share is a cloudflared quick tunnel to a per-share nginx server on
//! `127.0.0.1`. That server serves only the shared site's `public/` and PHP,
//! plus Vite's asset paths when the site runs Vite. Nothing else is
//! reachable through the tunnel (§7).

use crate::nginx::{fill, q};
use crate::paths::DataDirs;
use crate::setup::exe_name;
use crate::supervisor::ProcSpec;
use std::path::PathBuf;

/// The ports a share's nginx server may listen on (the first free one).
pub const SHARE_PORTS: std::ops::RangeInclusive<u16> = 47900..=47999;

/// Asset extensions Vite may serve from `/resources/` and `/node_modules/`.
pub const VITE_ASSET_EXTENSIONS: &str = "js|mjs|cjs|ts|mts|cts|tsx|jsx|vue|svelte|json|css|scss|sass|less|png|jpg|jpeg|gif|svg|webp|avif|ico|woff|woff2|ttf|otf|eot|mp4|webm";

/// Everything the share's nginx server needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareCtx {
    /// The site's name, already limited to `[a-z0-9-]` by `names.rs`.
    pub name: String,
    /// The site's web root (`public/` for Laravel).
    pub root: PathBuf,
    pub php_ports: Vec<u16>,
    /// Where the share server listens, on `127.0.0.1`.
    pub port: u16,
    /// The link's host, e.g. `brave-lion-x7.trycloudflare.com`.
    pub host: String,
    /// The site's Vite port, from `public/hot`; `None` serves no Vite paths.
    pub vite_port: Option<u16>,
}

const SHARE: &str = include_str!("../templates/share.conf");

/// `https://<label>.trycloudflare.com` and nothing else: the only shape of
/// link locaDev ever uses, shows or hands to nginx.
pub fn is_tunnel_link(s: &str) -> bool {
    let Some(rest) = s.strip_prefix("https://") else {
        return false;
    };
    let Some(label) = rest.strip_suffix(".trycloudflare.com") else {
        return false;
    };
    !label.is_empty()
        && label
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The link's host (`<label>.trycloudflare.com`), if `url` is a tunnel link.
pub fn link_host(url: &str) -> Option<&str> {
    if is_tunnel_link(url) {
        url.strip_prefix("https://")
    } else {
        None
    }
}

/// The link cloudflared logged inside its ASCII box: the first whole token
/// on a line with `|` that is exactly a tunnel link.
pub fn tunnel_url(log: &str) -> Option<String> {
    log.lines()
        .filter(|l| l.contains('|'))
        .flat_map(str::split_whitespace)
        .find(|t| is_tunnel_link(t))
        .map(str::to_string)
}

/// The port of this site's Vite, only when `public/hot` holds exactly
/// `https://<name>.bas:<port>`.
pub fn vite_origin(hot: &str, name: &str) -> Option<u16> {
    let port = hot
        .trim()
        .strip_prefix("https://")?
        .strip_prefix(name)?
        .strip_prefix(".bas:")?;
    if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    port.parse::<u16>().ok().filter(|p| *p != 0)
}

pub fn render_share(c: &ShareCtx) -> String {
    let servers: String = c
        .php_ports
        .iter()
        .map(|p| format!("    server 127.0.0.1:{p};\n"))
        .collect();
    let (filter, locations) = match c.vite_port {
        Some(vp) => (vite_filter(&c.name, vp), vite_locations(&c.name, vp)),
        None => (String::new(), String::new()),
    };
    fill(
        SHARE,
        &[
            ("upstream_servers", &servers),
            ("root", &q(&c.root)),
            ("port", &c.port.to_string()),
            ("host", &c.host),
            ("vite_filter", &filter),
            ("vite_locations", &locations),
            ("name", &c.name),
        ],
    )
}

/// Server-wide: the site's Vite origin is removed from HTML, JS and CSS, so
/// the phone asks the share's own address for Vite's files.
fn vite_filter(name: &str, vite_port: u16) -> String {
    format!(
        "
    # Vite's address is <name>.bas, which the phone can't reach.
    sub_filter 'https://{name}.bas:{vite_port}' '';
    sub_filter_once off;
    sub_filter_types application/javascript text/javascript text/css;

    # Vite's access to files outside the project.
    location ^~ /@fs/ {{
        return 403;
    }}
"
    )
}

/// The only paths handed to Vite. Everything else goes to PHP as usual.
/// Not `/@id/<path>`: Vite reads any project file through it (`/@id/./
/// storage/logs/laravel.log?raw`), so only its virtual modules pass.
fn vite_locations(name: &str, vite_port: u16) -> String {
    let proxy = format!(
        "        proxy_pass https://127.0.0.1:{vite_port};
        proxy_http_version 1.1;
        proxy_set_header Host {name}.bas:{vite_port};
        proxy_set_header Accept-Encoding \"\";
"
    );
    let block = |head: &str| format!("\n    {head} {{\n{proxy}    }}\n");
    let mut out: String = [
        "location ^~ /@vite/".to_string(),
        "location ^~ /@id/__x00__".to_string(),
        "location = /@react-refresh".to_string(),
        "location ^~ /node_modules/.vite/".to_string(),
        format!("location ~ ^/(resources|node_modules)/.+\\.({VITE_ASSET_EXTENSIONS})$"),
        // Translations laravel-vue-i18n imports; lang/*.php stays with PHP.
        "location ~ ^/lang/.+\\.json$".to_string(),
    ]
    .iter()
    .map(|h| block(h))
    .collect();
    // A package's own scripts (Ziggy from vendor/tightenco/ziggy). Files
    // published to public/vendor are served first.
    out.push_str(
        "
    location ~ ^/vendor/.+\\.(js|mjs|css)$ {
        try_files $uri @vite;
    }
",
    );
    out.push_str(&block("location @vite"));
    out
}

/// `cloudflared tunnel …` for one share: its own empty config, metrics on
/// `127.0.0.1` only, no self-update.
pub fn tunnel_spec(dirs: &DataDirs, name: &str, port: u16) -> ProcSpec {
    let tool = dirs.tool("cloudflared");
    ProcSpec {
        name: format!("share:{name}"),
        exe: tool.join(exe_name("cloudflared")),
        args: vec![
            "tunnel".into(),
            "--no-autoupdate".into(),
            "--config".into(),
            dirs.cloudflared_config().to_string_lossy().into_owned(),
            "--metrics".into(),
            "127.0.0.1:0".into(),
            "--loglevel".into(),
            "info".into(),
            "--url".into(),
            format!("http://127.0.0.1:{port}"),
        ],
        cwd: tool,
        env: vec![],
        env_drop_prefixes: vec!["TUNNEL_".into()],
        log: dirs.site_logs(name).join("share.log"),
        graceful: None,
    }
}

/// The link as a QR code, an SVG.
pub fn qr_svg(url: &str) -> String {
    use qrcode::render::svg;
    match qrcode::QrCode::new(url.as_bytes()) {
        Ok(code) => code
            .render::<svg::Color>()
            .min_dimensions(240, 240)
            .quiet_zone(true)
            .build(),
        // A link is far below QR's size limit; this never happens.
        Err(_) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "\
2026-12-18T10:00:00Z INF Thank you for trying Cloudflare Tunnel. Doing so, without a Cloudflare account, is a quick way to experiment and try it out.
2026-12-18T10:00:00Z INF Requesting new quick Tunnel on trycloudflare.com...
2026-12-18T10:00:01Z INF +--------------------------------------------------------------------------------------------+
2026-12-18T10:00:01Z INF |  Your quick Tunnel has been created! Visit it at (it may take some time to be reachable):  |
2026-12-18T10:00:01Z INF |  https://brave-lion-x7.trycloudflare.com                                                   |
2026-12-18T10:00:01Z INF +--------------------------------------------------------------------------------------------+
2026-12-18T10:00:01Z INF Version 2026.12.2
";

    fn ctx(vite: Option<u16>) -> ShareCtx {
        ShareCtx {
            name: "shop".into(),
            root: PathBuf::from("C:/Sites/shop/public"),
            php_ports: vec![9001, 9002],
            port: 47900,
            host: "brave-lion-x7.trycloudflare.com".into(),
            vite_port: vite,
        }
    }

    #[test]
    fn tunnel_url_finds_the_link_in_the_box() {
        assert_eq!(
            tunnel_url(LOG).as_deref(),
            Some("https://brave-lion-x7.trycloudflare.com")
        );
        let err = "2026-12-18T10:00:01Z ERR failed to request quick Tunnel: Post \"https://api.trycloudflare.com/tunnel\": dial tcp: lookup api.trycloudflare.com: no such host\n";
        assert_eq!(tunnel_url(err), None);
        // Only a line of the box counts.
        assert_eq!(
            tunnel_url("INF see https://brave-lion-x7.trycloudflare.com\n"),
            None
        );
        assert_eq!(
            tunnel_url("INF |  https://x.trycloudflare.com.evil.com  |\n"),
            None
        );
        assert_eq!(tunnel_url("INF |  https://X.trycloudflare.com  |\n"), None);
        assert_eq!(tunnel_url(""), None);
    }

    #[test]
    fn vite_origin_accepts_only_this_sites_vite() {
        assert_eq!(vite_origin("https://shop.bas:5174\n", "shop"), Some(5174));
        assert_eq!(vite_origin("https://shop.bas:5173", "shop"), Some(5173));
        for bad in [
            "https://blog.bas:5173",
            "http://shop.bas:5173",
            "https://127.0.0.1:5173",
            "https://shop.bas:5173/base",
            "https://shop.bas",
            "https://shop.bas:99999",
            "https://shop.bas:+5173",
            "https://shop.bas:0",
            "https://shop.bas:5173 https://evil.com:1",
            "",
        ] {
            assert_eq!(vite_origin(bad, "shop"), None, "{bad:?}");
        }
        assert_eq!(vite_origin("https://myshop.bas:5173", "shop"), None);
    }

    #[test]
    fn share_conf_listens_locally_and_passes_the_link_to_php() {
        let c = render_share(&ctx(None));
        let listens: Vec<_> = c
            .lines()
            .filter(|l| l.trim_start().starts_with("listen"))
            .collect();
        assert_eq!(listens, vec!["    listen 127.0.0.1:47900;"]);
        assert!(c.contains("fastcgi_param HTTPS on;"));
        assert!(c.contains("fastcgi_param SERVER_PORT 443;"));
        assert!(c.contains("fastcgi_param HTTP_HOST brave-lion-x7.trycloudflare.com;"));
        assert!(c.contains("fastcgi_param SERVER_NAME brave-lion-x7.trycloudflare.com;"));
        assert!(c.contains("upstream share_shop {"));
        assert!(c.contains("server 127.0.0.1:9001;"));
        assert!(c.contains("server 127.0.0.1:9002;"));
        assert!(c.contains("fastcgi_pass share_shop;"));
        assert!(c.contains("location ~ /\\.(?!well-known).* {"));
        assert!(c.contains("root \"C:/Sites/shop/public\";"));
        assert!(!c.contains("47801"));
        assert!(!c.contains("ssl"));
        assert!(!c.contains("{{"), "every placeholder is filled");
    }

    #[test]
    fn the_raw_path_guard_ignores_the_query_and_refuses_dot_and_double_slash() {
        for c in [render_share(&ctx(None)), render_share(&ctx(Some(5174)))] {
            assert!(
                c.contains(
                    "if ($request_uri ~* \"^[^?]*(\\.\\.|%2e|%2f|%5c|\\x5c|/\\./|//)\") {\n        return 403;"
                ),
                "{c}"
            );
        }
    }

    #[test]
    fn share_conf_without_vite_proxies_nothing() {
        let c = render_share(&ctx(None));
        assert!(!c.contains("proxy_pass"));
        assert!(!c.contains("sub_filter"));
    }

    #[test]
    fn share_conf_with_vite_proxies_only_asset_paths() {
        let c = render_share(&ctx(Some(5174)));
        assert!(c.contains("sub_filter 'https://shop.bas:5174' '';"));
        assert!(c.contains("sub_filter_once off;"));
        assert!(c.contains("sub_filter_types application/javascript text/javascript text/css;"));
        assert!(c.contains("proxy_set_header Accept-Encoding \"\";"));
        assert!(c.contains("proxy_pass https://127.0.0.1:5174;"));
        assert!(c.contains("proxy_set_header Host shop.bas:5174;"));
        assert!(c.contains("location ^~ /@fs/ {\n        return 403;"));
        assert!(c.contains("location ^~ /@vite/ {"));
        // Only Vite's virtual modules: /@id/./<any project file> is Vite's
        // file access by another name.
        assert!(c.contains("location ^~ /@id/__x00__ {"));
        assert!(!c.contains("location ^~ /@id/ {"));
        assert!(c.contains("location = /@react-refresh {"));
        assert!(c.contains("location ^~ /node_modules/.vite/ {"));
        let assets =
            format!("location ~ ^/(resources|node_modules)/.+\\.({VITE_ASSET_EXTENSIONS})$ {{");
        assert!(c.contains(&assets), "{c}");
        assert_eq!(
            VITE_ASSET_EXTENSIONS,
            "js|mjs|cjs|ts|mts|cts|tsx|jsx|vue|svelte|json|css|scss|sass|less|png|jpg|jpeg|gif|svg|webp|avif|ico|woff|woff2|ttf|otf|eot|mp4|webm"
        );
        // Published files in public/vendor win; else Vite serves the package's file.
        assert!(
            c.contains("location ~ ^/vendor/.+\\.(js|mjs|css)$ {\n        try_files $uri @vite;")
        );
        assert!(c.contains("location @vite {"));
        // laravel-vue-i18n imports lang/*.json; never lang/*.php.
        assert!(c.contains("location ~ ^/lang/.+\\.json$ {"));
        // Each proxied location goes to this site's Vite and nowhere else.
        assert_eq!(c.matches("proxy_pass").count(), 7);
        assert_eq!(c.matches("proxy_pass https://127.0.0.1:5174;").count(), 7);
        // The dotfile guard comes before the asset regex (first regex wins).
        let dot = c.find("location ~ /\\.(?!well-known)").unwrap();
        let asset = c.find("location ~ ^/(resources").unwrap();
        assert!(dot < asset);
    }

    #[test]
    fn tunnel_spec_uses_its_own_config_and_local_metrics() {
        let d = DataDirs::new("/data".into());
        let s = tunnel_spec(&d, "shop", 47900);
        assert_eq!(s.name, "share:shop");
        assert_eq!(s.exe, d.tool("cloudflared").join(exe_name("cloudflared")));
        assert_eq!(
            s.args,
            vec![
                "tunnel".to_string(),
                "--no-autoupdate".into(),
                "--config".into(),
                d.cloudflared_config().to_string_lossy().into_owned(),
                "--metrics".into(),
                "127.0.0.1:0".into(),
                // The link is logged at info: TUNNEL_LOGLEVEL must not hide it.
                "--loglevel".into(),
                "info".into(),
                "--url".into(),
                "http://127.0.0.1:47900".into(),
            ]
        );
        assert_eq!(s.log, d.site_logs("shop").join("share.log"));
        // The owner's own TUNNEL_HOSTNAME, TUNNEL_LOGLEVEL… never reach it.
        assert_eq!(s.env_drop_prefixes, vec!["TUNNEL_".to_string()]);
        assert!(s.graceful.is_none());
    }

    #[test]
    fn qr_svg_is_an_svg_of_the_link() {
        let a = qr_svg("https://brave-lion-x7.trycloudflare.com");
        let b = qr_svg("https://calm-otter-2.trycloudflare.com");
        assert!(a.starts_with("<?xml") || a.starts_with("<svg"), "{a}");
        assert!(a.contains("</svg>"));
        assert_ne!(a, b);
    }

    #[test]
    fn link_host_only_for_tunnel_links() {
        assert_eq!(
            link_host("https://brave-lion-x7.trycloudflare.com"),
            Some("brave-lion-x7.trycloudflare.com")
        );
        for bad in [
            "https://evil.com",
            "http://a.trycloudflare.com",
            "https://.trycloudflare.com",
            "https://a.b.trycloudflare.com",
            "https://a.trycloudflare.com/",
            "https://a;b.trycloudflare.com",
        ] {
            assert_eq!(link_host(bad), None, "{bad}");
        }
    }

    /// For the real-nginx check (plan Task 6): `ROOT=… OUT=… VITE=5174 cargo
    /// test -p locadev-core render_for_real_nginx_check -- --ignored`.
    #[test]
    #[ignore]
    fn render_for_real_nginx_check() {
        let mut c = ctx(std::env::var("VITE").ok().and_then(|v| v.parse().ok()));
        c.root = std::env::var("ROOT").unwrap().into();
        std::fs::write(std::env::var("OUT").unwrap(), render_share(&c)).unwrap();
    }
}
