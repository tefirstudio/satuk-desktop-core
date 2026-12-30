mod support;

use satuk::config::Config;
use satuk::desktop::Desktop;
use satuk::geometry::Rect;
use support::{Rng, check, output, request};

fn run(seed: u64, verbose: bool) -> Vec<String> {
    let mut rng = Rng::new(seed);
    let (mut desktop, _) = Desktop::new(
        Config::default(),
        vec![output(0, "DP-1", Rect::new(0, 0, 1366, 768), 1.0)],
    );
    let mut next_id = 1u64;
    let mut trace = Vec::new();
    for step in 0..400 {
        let Some(event) = request(&mut rng, &desktop, &mut next_id) else {
            continue;
        };
        let name = format!("seed {seed} step {step} event {event:?}");
        let effects = desktop.apply(event);
        let windows = desktop.windows().count();
        assert!(
            effects.len() <= 4 * windows + 32,
            "{name}: {} effects for {windows} windows",
            effects.len()
        );
        check(&desktop, &name);
        if verbose {
            trace.push(format!("{:?}", desktop.snapshot()));
        }
    }
    trace
}

#[test]
fn seeded_sequences_keep_every_invariant() {
    for seed in 0..96 {
        run(seed, false);
    }
}

#[test]
fn the_same_seed_replays_identically() {
    for seed in 0..16 {
        assert_eq!(run(seed, true), run(seed, true), "seed {seed}");
    }
}

#[test]
fn events_are_replayed_from_a_recorded_trace() {
    let mut rng = Rng::new(99);
    let (mut desktop, _) = Desktop::new(
        Config::default(),
        vec![output(0, "DP-1", Rect::new(0, 0, 1366, 768), 1.0)],
    );
    let mut next_id = 1u64;
    let mut events = Vec::new();
    for _ in 0..200 {
        if let Some(event) = request(&mut rng, &desktop, &mut next_id) {
            events.push(event);
        }
    }
    let (mut again, _) = Desktop::new(
        Config::default(),
        vec![output(0, "DP-1", Rect::new(0, 0, 1366, 768), 1.0)],
    );
    for event in events {
        desktop.apply(event.clone());
        again.apply(event);
        assert_eq!(desktop.snapshot(), again.snapshot());
    }
}
