//! `polarized-sde-import`: regenerates `crates/sde/data/static.tsv`.
//!
//! ```text
//! polarized-sde-import --sde <dir> --wanderer <wormholeSystems.json>
//!                      [--tripwire <statics.json>] [--out <file>]
//! ```
//!
//! - `--sde`: the extracted JSONL SDE, from
//!   <https://developers.eveonline.com/static-data/eve-online-static-data-latest-jsonl.zip>.
//! - `--wanderer`: Wanderer's `wormholeSystems.json` at the pinned commit
//!   (the tool prints the URL when run without arguments).
//! - `--tripwire`: optional; Tripwire's `tools/statics.json`, only to print
//!   where it disagrees with Wanderer. It is never shipped.
//! - `--out`: where to write; standard output if left out.

use std::path::PathBuf;
use std::process::ExitCode;

use polarized_sde_import::{generate, tripwire_disagreements, wanderer_url};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut sde = None;
    let mut wanderer = None;
    let mut tripwire = None;
    let mut out = None;
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let mut value = || {
            args.next()
                .map(PathBuf::from)
                .ok_or(format!("{flag} needs a value"))
        };
        match flag.as_str() {
            "--sde" => sde = Some(value()?),
            "--wanderer" => wanderer = Some(value()?),
            "--tripwire" => tripwire = Some(value()?),
            "--out" => out = Some(value()?),
            _ => return Err(format!("unknown argument {flag:?}\n{}", usage())),
        }
    }
    let (Some(sde), Some(wanderer)) = (sde, wanderer) else {
        return Err(usage());
    };

    let read = |path: &PathBuf| {
        std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
    };
    let wanderer = read(&wanderer)?;
    let generated = generate(&sde, &wanderer).map_err(|e| e.to_string())?;
    for warning in &generated.warnings {
        eprintln!("warning: {warning}");
    }
    if let Some(tripwire) = tripwire {
        let diffs =
            tripwire_disagreements(&wanderer, &read(&tripwire)?).map_err(|e| e.to_string())?;
        eprintln!("Tripwire cross-check: {} system(s) differ", diffs.len());
        for diff in diffs {
            eprintln!("  {diff}");
        }
    }
    match out {
        Some(path) => std::fs::write(&path, &generated.text)
            .map_err(|e| format!("{}: {e}", path.display()))?,
        None => print!("{}", generated.text),
    }
    Ok(())
}

fn usage() -> String {
    format!(
        "usage: polarized-sde-import --sde <dir> --wanderer <wormholeSystems.json> \
         [--tripwire <statics.json>] [--out <file>]\n\
         SDE (JSONL, extracted): https://developers.eveonline.com/static-data/eve-online-static-data-latest-jsonl.zip\n\
         Wanderer: {}",
        wanderer_url()
    )
}
