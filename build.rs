//! Embeds the application manifest so the settings window gets the current
//! (visual-styles) look of the standard controls.

fn main() {
    println!("cargo:rerun-if-changed=manifest/potatouch.manifest");
    println!("cargo:rerun-if-changed=build.rs");

    let is_msvc = std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc");
    if !is_msvc {
        return;
    }
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{dir}/manifest/potatouch.manifest");
}
