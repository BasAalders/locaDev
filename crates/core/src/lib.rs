//! OS-neutral logic for locaDev: everything here is tested on any platform.
//! Windows-only code lives in `src-tauri/src/sys`.

pub mod config;
pub mod control;
pub mod db;
pub mod dbclient;
pub mod devscript;
pub mod env;
pub mod envfile;
pub mod envswitch;
pub mod gate;
pub mod hosts;
pub mod hosts_file;
pub mod inside;
pub mod logtail;
pub mod names;
pub mod newsite;
pub mod nginx;
pub mod paths;
pub mod pathswitch;
pub mod php;
pub mod phpini;
pub mod phpmgr;
pub mod plan;
pub mod ports;
pub mod project;
pub mod services;
pub mod setup;
pub mod share;
pub mod shims;
pub mod shortcuts;
pub mod sites;
pub mod spawn;
pub mod supervisor;
pub mod tools;
pub mod update;
pub mod usage;
