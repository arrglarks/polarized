use std::path::PathBuf;

fn main() {
    let mut attributes = tauri_build::Attributes::new();

    // Tauri needs Common Controls v6 on Windows. tauri-build only embeds that
    // manifest into the app binary, so test binaries that link Tauri fail to
    // start (STATUS_ENTRYPOINT_NOT_FOUND). Embed it through the linker instead,
    // which covers the app, tests and examples alike.
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os == "windows" && target_env == "msvc" {
        attributes = attributes
            .windows_attributes(tauri_build::WindowsAttributes::new_without_app_manifest());
        let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap())
            .join("windows-app-manifest.xml");
        println!("cargo:rerun-if-changed=windows-app-manifest.xml");
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", manifest.display());
    }

    tauri_build::try_build(attributes).expect("failed to run tauri-build");
}
