//! Every scenario is run again and compared with the result kept in `reference/`.
//!
//! A change to the physics that moves any vehicle by more than the tolerance fails here, and says
//! where. If the change is meant, regenerate the files and read the difference before committing:
//!
//! ```sh
//! TRIPHIBIAN_UPDATE_REFERENCE=1 cargo test -p triphibian-lab --test reference
//! git diff crates/lab/reference
//! ```
//!
//! See `docs/testing.md`.

use std::fs;
use std::path::PathBuf;

use clap::ValueEnum;
use triphibian_lab::csv;
use triphibian_lab::scenario::{self, Engine, Scenario};

/// One sample in this many is kept: a quarter of a second at 240 steps per second.
const EVERY: usize = 60;
/// A value may differ from its reference by this much, plus this fraction of the reference. A
/// deliberate change to a tuning constant moves results by far more; this only absorbs the last
/// digits that another compiler or processor may change.
const ABSOLUTE: f64 = 1e-6;
const RELATIVE: f64 = 1e-6;
/// Set to anything to write the reference files instead of checking them.
const UPDATE: &str = "TRIPHIBIAN_UPDATE_REFERENCE";

fn directory() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("reference")
}

fn name(scenario: Scenario, engine: Engine) -> String {
    let word = |v: Option<clap::builder::PossibleValue>| v.unwrap().get_name().to_owned();
    format!(
        "{}-{}",
        word(scenario.to_possible_value()),
        word(engine.to_possible_value())
    )
}

/// Every scenario on every engine that can run it.
fn cases() -> Vec<(Scenario, Engine)> {
    let mut cases = Vec::new();
    for &scenario in Scenario::value_variants() {
        for &engine in Engine::value_variants() {
            if scenario::run(scenario, engine, 0.0, None).is_ok() {
                cases.push((scenario, engine));
            }
        }
    }
    cases
}

/// The CSV of a scenario as kept in the reference files.
fn record(scenario: Scenario, engine: Engine) -> String {
    let seconds = scenario.reference_seconds();
    let samples = scenario::run(scenario, engine, seconds, None).unwrap();
    let kept: Vec<_> = samples.into_iter().step_by(EVERY).collect();
    let mut out = Vec::new();
    csv::write(&mut out, &kept).unwrap();
    String::from_utf8(out).unwrap()
}

/// Where `got` leaves the tolerance of `want`, or `None` if it does not.
fn first_difference(got: &str, want: &str) -> Option<String> {
    let (mut got, mut want) = (got.lines(), want.lines());
    let (header, expected) = (got.next(), want.next());
    if header != expected {
        return Some(format!(
            "the columns changed:\n  now  {}\n  was  {}",
            header.unwrap_or(""),
            expected.unwrap_or("")
        ));
    }
    let columns: Vec<&str> = header.unwrap_or("").split(',').collect();
    let (got, want): (Vec<_>, Vec<_>) = (got.collect(), want.collect());
    if got.len() != want.len() {
        return Some(format!("{} rows now, {} before", got.len(), want.len()));
    }
    for (row, (now, was)) in got.iter().zip(&want).enumerate() {
        let (now, was): (Vec<f64>, Vec<f64>) = (parse(now), parse(was));
        if now.len() != was.len() {
            return Some(format!(
                "row {row} has {} values, was {}",
                now.len(),
                was.len()
            ));
        }
        for (column, (&a, &b)) in now.iter().zip(&was).enumerate() {
            let allowed = ABSOLUTE + RELATIVE * b.abs();
            // Written so that a NaN, which compares with nothing, counts as a difference.
            let close = (a - b).abs() <= allowed;
            if !close {
                return Some(format!(
                    "t = {}: {} is {a}, was {b} (allowed difference {allowed:e})",
                    was[0], columns[column]
                ));
            }
        }
    }
    None
}

fn parse(row: &str) -> Vec<f64> {
    row.split(',').map(|v| v.parse().unwrap()).collect()
}

#[test]
fn every_scenario_gives_the_recorded_result() {
    let update = std::env::var_os(UPDATE).is_some();
    fs::create_dir_all(directory()).unwrap();
    let mut failures = Vec::new();
    for (scenario, engine) in cases() {
        let case = name(scenario, engine);
        let path = directory().join(format!("{case}.csv"));
        let got = record(scenario, engine);
        if update {
            fs::write(&path, got).unwrap();
            continue;
        }
        match fs::read_to_string(&path) {
            Err(_) => failures.push(format!("{case}: there is no reference file")),
            Ok(want) => {
                if let Some(why) = first_difference(&got, &want) {
                    failures.push(format!("{case}: {why}"));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "the physics no longer gives the recorded results. If the change is meant, run with \
         {UPDATE}=1 and read the difference:\n{}",
        failures.join("\n")
    );
}

#[test]
fn no_reference_file_is_left_without_a_scenario() {
    let wanted: Vec<String> = cases()
        .into_iter()
        .map(|(s, e)| format!("{}.csv", name(s, e)))
        .collect();
    for entry in fs::read_dir(directory()).unwrap() {
        let file = entry.unwrap().file_name().into_string().unwrap();
        assert!(wanted.contains(&file), "{file} belongs to no scenario");
    }
}

#[test]
fn a_run_twice_gives_the_same_bits() {
    for scenario in [Scenario::CarSkid, Scenario::PlaneTakeoff, Scenario::Tumble] {
        assert_eq!(
            record(scenario, Engine::Rapier),
            record(scenario, Engine::Rapier),
            "{scenario:?}"
        );
    }
}

#[test]
fn the_comparison_accepts_the_last_digits_and_catches_a_real_change() {
    let was = "t,x,y\n0,1,2\n0.25,3,4\n";
    assert_eq!(first_difference(was, was), None);
    // The last digits of a double.
    assert_eq!(
        first_difference("t,x,y\n0,1.0000000001,2\n0.25,3,4\n", was),
        None
    );
    // A millimetre.
    let why = first_difference("t,x,y\n0,1,2\n0.25,3,4.001\n", was).unwrap();
    assert!(
        why.contains("t = 0.25") && why.contains("y is 4.001"),
        "{why}"
    );
    assert!(
        first_difference("t,x\n0,1\n0.25,3\n", was)
            .unwrap()
            .contains("columns")
    );
    assert!(
        first_difference("t,x,y\n0,1,2\n", was)
            .unwrap()
            .contains("rows")
    );
}

#[test]
fn our_core_and_the_simulator_are_told_apart() {
    // The slope gives different paths in the two engines, closer than the tolerance of a physical
    // check but not than that of this one: the comparison would notice if one replaced the other.
    let rapier = record(Scenario::Slope, Engine::Rapier);
    let mini = record(Scenario::Slope, Engine::Mini);
    assert!(first_difference(&rapier, &mini).is_some());
}
