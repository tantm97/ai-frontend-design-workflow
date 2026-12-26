//! Shared foundations: errors, JSON io, paths, globs, argument parsing, configuration, hosts.

pub mod config;
pub mod copilot;
pub mod encoding;
pub mod error;
pub mod fixture;
pub mod git;
#[cfg(test)]
pub mod growth;
pub mod host;
pub mod host_settings;
pub mod http;
pub mod js;
pub mod level;
pub mod link;
pub mod lock;
pub mod marketplace;
pub mod paths;
pub mod platform;
pub mod presence;
pub mod process;
pub mod project;
pub mod shown;
pub mod state;
pub mod test_dir;
pub mod util;
pub mod word;
