//! Windows-only parts. Elsewhere they compile to stubs so the workspace
//! builds and tests on Linux.

pub mod elevate;
pub mod job;
pub mod message;
