use std::path::PathBuf;
use std::process::Command;

fn main() {
    set_commit();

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

/// Sets `POLARIZED_COMMIT` to the short commit being built, for the About
/// dialog (`src/about.rs`). Left unset when there is no git or no repo.
fn set_commit() {
    // A source archive unpacked inside some other repo isn't that repo's
    // commit: this crate must be where it is in ours.
    if git(&["rev-parse", "--show-prefix"]).as_deref() != Some("crates/app/") {
        return;
    }
    let Some(commit) = git(&["rev-parse", "--short", "HEAD"]) else {
        return;
    };
    println!("cargo:rustc-env=POLARIZED_COMMIT={commit}");
    // HEAD changes on a checkout, and its log on a commit too. If git keeps
    // no log, the missing file makes cargo run this every time.
    for file in ["HEAD", "logs/HEAD"] {
        if let Some(path) = git(&["rev-parse", "--git-path", file]) {
            println!("cargo:rerun-if-changed={path}");
        }
    }
}

/// What `git` prints, or `None` if it isn't there or fails.
fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    let printed = String::from_utf8(output.stdout).ok()?;
    output.status.success().then(|| printed.trim().to_owned())
}
