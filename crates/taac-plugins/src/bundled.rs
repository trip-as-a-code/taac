//! First-party plugins built into `taac`, so a site can use them by name
//! without a `path`. Release builds always have them; a build from source
//! has them after `task plugins`.

use crate::host::PluginWasm;

/// The bundled plugin called `name`, if this build has it.
pub fn bundled(name: &str) -> Option<PluginWasm> {
    match name {
        #[cfg(bundled_transitous)]
        "transitous" => Some(PluginWasm::Bundled(
            "transitous",
            include_bytes!("../bundled/transitous.wasm"),
        )),
        _ => None,
    }
}

/// Every bundled plugin this build has.
pub fn all() -> Vec<PluginWasm> {
    ["transitous"].into_iter().filter_map(bundled).collect()
}
