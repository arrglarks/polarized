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
use std::process::ExitCode;

use polarized_eve_logs::replay::run;

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    match run(&args) {
        Ok(counts) => {
            print!("{counts}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
