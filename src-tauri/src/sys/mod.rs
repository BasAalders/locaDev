//! Windows-only parts. Elsewhere they compile to stubs so the workspace
//! builds and tests on Linux.

pub mod autostart;
pub mod clock;
pub mod elevate;
pub mod env_path;
pub mod job;
pub mod message;
