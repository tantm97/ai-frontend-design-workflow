//! Shared foundations: errors, JSON io, paths, globs, argument parsing, configuration, hosts.

pub mod config;
pub mod copilot;
pub mod encoding;
pub mod error;
#[cfg(test)]
pub mod fixture;
pub mod git;
#[cfg(test)]
pub mod growth;
pub mod host;
pub mod http;
pub mod js;
pub mod level;
pub mod lock;
pub mod marketplace;
pub mod paths;
pub mod platform;
pub mod presence;
pub mod process;
pub mod state;
#[cfg(test)]
pub mod test_dir;
pub mod util;
pub mod word;
