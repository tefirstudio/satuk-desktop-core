#![forbid(unsafe_code)]

pub mod bindings;
pub mod cli;
pub mod config;
pub mod desktop;
pub mod diagnostic;
pub mod effect;
pub mod event;
pub mod geometry;
pub mod ipc;
pub mod layout;
pub mod locale;
pub mod output;
pub mod protocol;
pub mod schema;
pub mod trace;
pub mod window;
pub mod workspace;

pub const NAME: &str = "satuk-desktop-core";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const SCHEMA_VERSION: u32 = 1;
pub const PROTOCOL_VERSION: u32 = 1;
