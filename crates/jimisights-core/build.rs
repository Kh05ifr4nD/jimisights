//! Cargo build script declaring Verus conditional compilation flags.

fn main() {
	println!("cargo::rerun-if-changed=build.rs");
	println!("cargo::rustc-check-cfg=cfg(verus_keep_ghost)");
	println!("cargo::rustc-check-cfg=cfg(verus_only)");
}
