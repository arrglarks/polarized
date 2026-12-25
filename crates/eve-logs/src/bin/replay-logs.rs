//! `replay-logs`: runs a whole EVE log folder through the log reader and the
//! jump source, with ESI silent, and prints counts. For developers; the app
//! doesn't include it.
//!
//! ```text
//! replay-logs <folder>
//! ```
//!
//! `<folder>` is EVE's `logs` folder, with `Chatlogs` in it. Nothing in it is
//! changed, and nothing from it is printed, in errors either: no name,
//! system, message or path (#558). The README says what each count means.

use std::env;
use std::io;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

use polarized_eve_logs::Disk;
use polarized_eve_logs::replay::replay;

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [folder] = &args[..] else {
        eprintln!("usage: replay-logs <EVE's logs folder>");
        return ExitCode::FAILURE;
    };
    match replay(Path::new(folder), Arc::new(Disk)) {
        Ok(counts) => {
            print!("{counts}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            // Only the kind: whatever else an error says may name the folder.
            let why = match error.kind() {
                io::ErrorKind::NotFound => "there is no Chatlogs folder in that folder",
                io::ErrorKind::PermissionDenied => "no permission to read that folder",
                _ => "that folder can't be read",
            };
            eprintln!("error: {why}");
            ExitCode::FAILURE
        }
    }
}
