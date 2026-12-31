//! Vehicle files with a wrong value are refused, and in the same way whatever the vehicle.

use triphibian_sim::{ConfigError, VehicleConfig};

fn file(name: &str) -> String {
    let path = format!("../../assets/vehicles/{name}.toml");
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

/// The file with the first `key` in it set to `value`.
fn with(name: &str, key: &str, value: &str) -> String {
    let text = file(name);
    let mut left = 1;
    let lines: Vec<String> = text
        .lines()
        .map(|line| {
            let is_it = line.split('=').next().is_some_and(|k| k.trim() == key);
            if is_it && line.contains('=') && left > 0 {
                left -= 1;
                format!("{key} = {value}")
            } else {
                line.to_owned()
            }
        })
        .collect();
    assert_eq!(left, 0, "{name} has no {key}");
    lines.join("\n")
}

fn refused(text: &str) -> &'static str {
    match VehicleConfig::from_toml(text) {
        Err(ConfigError::Invalid(what)) => what,
        other => panic!("not refused for its values: {other:?}"),
    }
}

#[test]
fn every_shipped_vehicle_is_accepted() {
    for name in [
        "car",
        "van",
        "offroader",
        "amphibian",
        "plane",
        "biplane",
        "seaplane",
        "jet",
        "boat",
        "trawler",
        "helicopter",
        "seacopter",
    ] {
        if let Err(error) = VehicleConfig::from_toml(&file(name)) {
            panic!("{name}: {error}");
        }
    }
}

#[test]
fn the_same_mistake_is_refused_with_the_same_words_in_every_vehicle_that_can_make_it() {
    let (all, wheeled) = (
        ["car", "plane", "boat", "helicopter"].as_slice(),
        ["car", "plane"].as_slice(),
    );
    for (vehicles, key, value) in [
        (all, "mass", "0.0"),
        (all, "centre_of_mass", "[0.0, nan, 0.0]"),
        (all, "drag_area", "-1.0"),
        (all, "share", "1.5"),
        (&["boat"], "skin", "0.5"),
        (&["car", "jet"], "radius", "0.0"),
        (&["plane", "seaplane"], "radius", "-1.0"),
        (wheeled, "rest_length", "0.0"),
        (wheeled, "damping_bump", "-1.0"),
        (wheeled, "shape_long", "5.0"),
        (wheeled, "shape_lat", "0.2"),
        (wheeled, "rolling_resistance", "-0.1"),
        (&["plane", "boat", "helicopter"], "chord", "0.0"),
        (&["amphibian", "boat"], "static_thrust", "0.0"),
        // Of one vehicle only.
        (&["car"], "aid_slip", "-5.0"),
        (&["car"], "limit", "-1.0"),
        (&["car"], "anti_lock_slip", "-1.0"),
        (&["car"], "anti_roll", "-1.0"),
        (&["car"], "shift_up_rpm", "90000.0"),
        (&["plane", "helicopter"], "inertia", "[0.0, 1.0, 1.0]"),
        (&["plane"], "aileron", "nan"),
        (&["plane"], "fade_speed", "0.0"),
        (&["jet"], "exhaust_speed", "0.0"),
        (&["jet"], "idle_thrust", "1.0"),
        (&["jet"], "load", "[2.0, 7.0]"),
        (&["jet"], "roll_full_to", "0.0"),
        (&["jet"], "angle", "120.0"),
        (&["helicopter"], "solidity", "1.5"),
        (&["helicopter"], "collective", "[16.0, 0.0]"),
        (&["helicopter"], "thrust", "0.0"),
        (&["helicopter"], "track", "0.0"),
        (&["helicopter"], "bottom", "-0.5"),
        (&["helicopter"], "depth", "-0.1"),
        (&["helicopter"], "tilt", "[25.0, 80.0]"),
        (&["helicopter"], "strength", "0.0"),
    ] {
        let said: Vec<&str> = vehicles
            .iter()
            .map(|vehicle| refused(&with(vehicle, key, value)))
            .collect();
        println!("{key} = {value}: {}", said[0]);
        assert!(said.iter().all(|what| *what == said[0]), "{key}: {said:?}");
    }
}

#[test]
fn a_bow_longer_than_the_hull_is_refused_in_every_vehicle() {
    for vehicle in ["car", "plane", "boat", "helicopter"] {
        let mut table: toml::Table = file(vehicle).parse().expect("valid TOML");
        let bow = "length = 90.0\nwidth = 0.5".parse::<toml::Table>().unwrap();
        table["buoyancy"]
            .as_table_mut()
            .expect("it floats")
            .insert("bow".to_owned(), toml::Value::Table(bow));
        let what = refused(&table.to_string());
        assert!(what.contains("longer than the hull"), "{vehicle}: {what}");
    }
}

#[test]
fn an_aircraft_has_a_propeller_or_a_jet_and_not_both() {
    let table = |name: &str| file(name).parse::<toml::Table>().expect("valid TOML");
    let (jet, plane) = (table("jet"), table("plane"));
    let mut neither = jet.clone();
    neither.remove("jet");
    let mut both = jet;
    both.insert("engine".to_owned(), plane["engine"].clone());
    for wrong in [neither, both] {
        let what = refused(&wrong.to_string());
        assert!(what.contains("one engine"), "{what}");
    }
}

#[test]
fn steering_that_turns_the_wrong_way_is_refused() {
    for vehicle in ["car", "plane"] {
        for (key, value) in [("max_angle", "-30.0"), ("rate", "-5.0")] {
            refused(&with(vehicle, key, value));
        }
    }
}

#[test]
fn a_helicopter_has_skids_or_floats_and_not_both() {
    let table = |name: &str| file(name).parse::<toml::Table>().expect("valid TOML");
    let (land, sea) = (table("helicopter"), table("seacopter"));
    let mut neither = land.clone();
    neither.remove("skids");
    let mut both = land;
    both.insert("floats".to_owned(), sea["floats"].clone());
    for wrong in [neither, both] {
        let what = refused(&wrong.to_string());
        assert!(what.contains("[skids] or on [floats]"), "{what}");
    }
    for vehicle in ["seacopter", "seaplane"] {
        let what = refused(&with(vehicle, "mass", "9000.0"));
        assert!(what.contains("too heavy for its floats"), "{what}");
    }
}

#[test]
fn the_attachments_are_those_that_the_vehicle_has() {
    let with_table = |name: &str, text: &str| {
        let mut table: toml::Table = file(name).parse().expect("valid TOML");
        let attachments = text.parse::<toml::Table>().expect("valid TOML");
        table.insert("attachments".to_owned(), toml::Value::Table(attachments));
        table.to_string()
    };
    for (vehicle, text) in [
        ("car", "wing = 9e4"),
        ("car", "wheels = 1e4\ntail = 1e4"),
        ("plane", "wheels = 9e3\nwing = 9e4"),
        ("seaplane", "wheels = 9e3\nwing = 9e4\ntail = 9e3"),
        ("helicopter", "wheels = 9e3\ntail = 9e3"),
        ("helicopter", ""),
    ] {
        let what = refused(&with_table(vehicle, text));
        assert!(
            what.contains("all that the vehicle has"),
            "{vehicle}: {what}"
        );
    }
    let what = refused(&with_table("car", "wheels = 0.0"));
    assert!(what.contains("positive strength"), "{what}");
}

#[test]
fn an_outline_goes_from_nose_to_tail() {
    for wrong in [
        "[]",
        "[[-1.0, 1.0]]",
        "[[-0.9, 1.0], [1.0, 1.0]]",
        "[[-1.0, 1.0], [0.9, 1.0]]",
        "[[-1.0, 1.0], [0.5, 1.0], [0.5, 0.4], [1.0, 1.0]]",
        "[[-1.0, 1.0], [nan, 1.0], [1.0, 1.0]]",
        "[[-1.0, 1.0], [1.0, -1.0]]",
        "[[-1.0, 1.0], [1.0, inf]]",
    ] {
        for vehicle in ["car", "plane", "boat", "helicopter"] {
            let what = refused(&with(vehicle, "top", wrong));
            assert!(what.contains("top"), "{wrong}: {what}");
        }
    }
    // More bends than rows of nodes to put there.
    let bends = "[[-1.0, 1.0], [-0.5, 0.9], [0.0, 1.0], [0.2, 0.9], [0.5, 1.0], [1.0, 0.9]]";
    let text = with("car", "top", bends);
    assert!(refused(&text.replace("[3, 2, 7]", "[3, 2, 5]")).contains("nodes along"));
}
