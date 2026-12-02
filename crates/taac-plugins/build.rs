//! Builds in the first-party plugins `task plugins` left in `bundled/`.

use std::path::Path;

const BUNDLED: &[&str] = &["transitous"];

fn main() {
    println!("cargo::rerun-if-changed=bundled");
    for name in BUNDLED {
        println!("cargo::rustc-check-cfg=cfg(bundled_{name})");
        if Path::new("bundled").join(format!("{name}.wasm")).is_file() {
            println!("cargo::rustc-cfg=bundled_{name}");
        }
    }
}
