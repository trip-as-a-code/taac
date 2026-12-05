//! Native Extism WebAssembly plugin host for `taac-cli`.
//!
//! Keeps `taac-core` and `taac-wasm` completely offline while letting the CLI
//! load sandboxed plugins, call them by capability, and keep to the request
//! limits and attribution they declare.

pub mod bundled;
pub mod cache;
pub mod host;
pub mod verify;
pub mod yaml;

pub use host::{Plugin, PluginLoadOptions, PluginWasm};
pub use verify::{
    CheckSummary, check_site, check_site_with_filter, is_mismatch_code, item_kind_to_route_mode,
};
