//! Measures how long the embedded static data takes to load on first use.
//!
//! `cargo run --release -p polarized-sde --example load_time`

use std::time::Instant;

use polarized_sde::Sde;

fn main() {
    let start = Instant::now();
    let sde = Sde::embedded();
    let elapsed = start.elapsed();
    println!(
        "loaded {} systems in {:.2} ms (SDE build {})",
        sde.systems().len(),
        elapsed.as_secs_f64() * 1000.0,
        sde.sources().sde_build
    );
}
