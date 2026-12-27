//! Measures how long the routes to 300 destinations take on a map with 500
//! connections: both searches and every path. The limit is 10 ms in a release
//! build (spec #614).
//!
//! `cargo run --release -p polarized-sde --example route_time`

use std::hint::black_box;
use std::time::{Duration, Instant};

use polarized_core::{
    ActorId, Connection, HoleType, MapDocument, MapId, MapName, MapState, MassState, Preference,
    Report, RouteSettings, Routes, Size, Space, SystemId, Timestamp, classify,
};
use polarized_sde::Sde;

const DESTINATIONS: usize = 300;
const CONNECTIONS: usize = 500;
const STARTS: usize = 200;
const LIMIT: Duration = Duration::from_millis(10);
const NOW: Timestamp = Timestamp(1_800_000_000_000);

/// Made-up numbers that are the same on every run.
struct Numbers(u64);

impl Numbers {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }
}

fn main() {
    let sde = Sde::embedded();
    let in_space = |space| {
        let systems = sde.systems().iter().map(|s| s.id);
        systems
            .filter(|&s| classify(s) == space)
            .collect::<Vec<_>>()
    };
    let (known, wormhole) = (in_space(Space::KSpace), in_space(Space::JSpace));

    println!(
        "{DESTINATIONS} destinations, {CONNECTIONS} connections, {STARTS} starts, \
         {} systems; median and worst",
        sde.systems().len()
    );
    let mut within = true;
    for (what, typed, smallest_hole) in [
        ("hole types entered", true, None),
        ("no hole type entered", false, None),
        (
            "no hole type entered, smallest hole L",
            false,
            Some(Size::L),
        ),
    ] {
        let numbers = &mut Numbers(614);
        let state = map(&known, &wormhole, typed, numbers);
        let destinations: Vec<SystemId> = (0..DESTINATIONS)
            .map(|_| sde.systems()[numbers.below(sde.systems().len())].id)
            .collect();
        for preference in [
            Preference::Shorter,
            Preference::Safer,
            Preference::LessSecure,
        ] {
            let settings = RouteSettings {
                preference,
                smallest_hole,
                ..RouteSettings::default()
            };
            let mut found = [0, 0];
            let mut times: Vec<Duration> = (0..STARTS)
                .map(|i| {
                    // From the map as often as from outside it.
                    let from = if i % 2 == 0 { &wormhole } else { &known };
                    let start = from[numbers.below(from.len().min(CONNECTIONS / 2))];
                    let began = Instant::now();
                    let routes = Routes::find(&state, sde, &settings, start, NOW);
                    let all: Vec<_> = destinations.iter().map(|&d| routes.to(d)).collect();
                    let took = began.elapsed();
                    for to in black_box(&all) {
                        found[0] += usize::from(to.main.is_some());
                        found[1] += usize::from(to.doubtful.is_some());
                    }
                    took
                })
                .collect();
            times.sort_unstable();
            let worst = times[STARTS - 1];
            within &= worst <= LIMIT;
            println!(
                "{what}, {preference:?}: {:.1} ms, {:.1} ms ({} main and {} doubtful routes a start)",
                times[STARTS / 2].as_secs_f64() * 1000.0,
                worst.as_secs_f64() * 1000.0,
                found[0] / STARTS,
                found[1] / STARTS,
            );
        }
    }
    println!(
        "{} the limit of {} ms",
        if within { "within" } else { "OVER" },
        LIMIT.as_millis()
    );
}

/// A map of one big chain: every connection leads from a system on it to
/// another J-space system, or for one in three out to known space. One in
/// ten is doubtful.
fn map(known: &[SystemId], wormhole: &[SystemId], typed: bool, numbers: &mut Numbers) -> MapState {
    let by = ActorId(vec![1; 16]);
    let name = MapName::new("Chain".into()).unwrap();
    let mut state = MapDocument::create(MapId([1; 16]), name, by.clone())
        .state()
        .unwrap();
    let mut chain = vec![wormhole[0]];
    while state.connections.len() < CONNECTIONS {
        let from = chain[numbers.below(chain.len())];
        let out = numbers.below(3) == 0;
        let to = if out {
            known[numbers.below(known.len())]
        } else {
            wormhole[numbers.below(wormhole.len())]
        };
        let Ok(mut connection) = Connection::new(from, to, NOW) else {
            continue;
        };
        if typed {
            connection.low_wormhole.hole_type = Some(HoleType::parse("H296").unwrap());
        }
        if numbers.below(10) == 0 {
            connection.mass = Some(Report {
                value: MassState::Critical,
                at: NOW,
                by: by.clone(),
            });
        }
        state.connections.insert(connection.id, connection);
        if !out {
            chain.push(to);
        }
    }
    state
}
