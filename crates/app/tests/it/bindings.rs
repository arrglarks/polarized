//! `ui/src/lib/bindings.ts` must match what the commands and events generate.
//! CI runs this, so a stale file fails the build.

use std::fs;
use std::path::Path;

#[test]
fn committed_bindings_match_the_commands_and_events() {
    let committed = Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/src/lib/bindings.ts");
    let tmp = tempfile::tempdir().unwrap();
    let generated = tmp.path().join("bindings.ts");
    polarized_app::export_bindings(&generated).unwrap();
    let generated = fs::read_to_string(&generated)
        .unwrap()
        .replace("\r\n", "\n");

    if std::env::var_os("POLARIZED_UPDATE_BINDINGS").is_some() {
        fs::write(&committed, &generated).unwrap();
        return;
    }
    let current = fs::read_to_string(&committed)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        current == generated,
        "{} is out of date. Regenerate it with\n\n    \
         POLARIZED_UPDATE_BINDINGS=1 cargo test -p polarized-app --test it bindings::\n",
        committed.display()
    );
}
