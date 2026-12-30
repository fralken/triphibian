//! What is particular to the files of vehicles: what holds for the keys of a look that are left out, another
//! size, new parts, and the tables that one vehicle can take from another.

use std::path::Path;

use toml::{Table, Value};
use triphibian_sim::VehicleConfig;

use super::desk::{Shown, laid, ordered, parse};
use super::document::Document;
use super::proportions;
use crate::fields::meaning;
use crate::fields::table::{self, PAINTS, Step};
use crate::files::library::{self, Files};
use crate::files::vehicle_look::VehicleLook;

/// A vehicle as described by its files.
pub struct Built {
    pub vehicle: VehicleConfig,
    pub look: VehicleLook,
}

/// What holds in a look for the keys that it leaves out.
const USUAL: &str = "\
[camera]
behind = 7.5
above = 2.8
follow_slope = true
[sound]
pitch = 1.0
[wake]
width = 0.7
";
const USUAL_PAINT: &str = "\
roughness = 0.5
metallic = 0.0
glow = [0.0, 0.0, 0.0]
lit = \"always\"
";
const USUAL_PART: &str = "\
at = [0.0, 0.0, 0.0]
mount = \"hull\"
mirrored = false
";
/// The order in which the keys of looks are shown.
const ORDER: [&str; 12] = [
    "drawn_for",
    "parts",
    PAINTS,
    "wheels",
    "surfaces",
    "floats",
    "air_brake",
    "helicopter",
    "struts",
    "camera",
    "sound",
    "wake",
];
const ORDER_PAINT: [&str; 5] = ["colour", "roughness", "metallic", "glow", "lit"];
const ORDER_PART: [&str; 3] = ["shape", "paint", "at"];
const LAST_OF_PART: [&str; 5] = ["shift", "wall", "mount", "mirrored", "beam"];

/// The two files of a vehicle as their fields show them, compared with those on the disk.
pub fn tables(files: &Files, saved: &Files) -> [Shown; 2] {
    let physics = parse(Some(files.text()));
    let look = parse(files.look_text());
    let was = parse(saved.look_text());
    let usual = usual_look(&look);
    [
        Shown {
            usual: Table::new(),
            against: comparable(parse(Some(saved.text())), &physics),
            now: physics,
        },
        Shown {
            against: comparable(complete(usual_look(&was), &was), &look),
            now: complete(usual.clone(), &look),
            usual,
        },
    ]
}

/// `usual` with all that a look says, in the order in which it is shown.
fn complete(usual: Table, look: &Table) -> Table {
    let mut all = ordered(laid(usual, look), &ORDER);
    if let Some(Value::Table(paints)) = all.get_mut(PAINTS) {
        for (_, paint) in paints.iter_mut() {
            if let Value::Table(paint) = paint {
                *paint = ordered(std::mem::take(paint), &ORDER_PAINT);
            }
        }
    }
    let parts = all.get_mut("parts").and_then(Value::as_array_mut);
    for part in parts.into_iter().flatten().filter_map(Value::as_table_mut) {
        let mut own = ordered(std::mem::take(part), &ORDER_PART);
        let last: Vec<_> = LAST_OF_PART
            .iter()
            .filter_map(|key| own.remove_entry(*key))
            .collect();
        own.extend(last);
        *part = own;
    }
    all
}

/// What holds for what this look leaves out.
fn usual_look(look: &Table) -> Table {
    let mut usual = parse(Some(USUAL));
    if let Some(Value::Table(paints)) = look.get(PAINTS) {
        let each = paints
            .iter()
            .map(|(name, _)| (name.clone(), Value::Table(parse(Some(USUAL_PAINT)))));
        usual.insert(PAINTS.into(), Value::Table(each.collect()));
    }
    if let Some(Value::Array(parts)) = look.get("parts") {
        let each = parts.iter().map(|part| {
            let mut usual = parse(Some(USUAL_PART));
            let more = match part.get("shape").and_then(Value::as_str) {
                Some("frustum") => Some("shift"),
                Some("slab") => Some("wall"),
                _ => None,
            };
            usual.extend(more.map(|key| (key.to_owned(), Value::Float(0.0))));
            if part.get("beam").is_some() {
                usual.insert("beam".into(), Value::Table(parse(Some("down = 0.0"))));
            }
            Value::Table(usual)
        });
        usual.insert("parts".into(), Value::Array(each.collect()));
    }
    usual
}

/// `was` without the lists that are not as long as they are `now`: which one is which is not known.
fn comparable(mut was: Table, now: &Table) -> Table {
    let long = |value: Option<&Value>| value.and_then(Value::as_array).map(Vec::len);
    was.retain(|key, value| !value.is_array() || long(Some(value)) == long(now.get(key)));
    was
}

/// What the file of a vehicle says for one like it with other half sizes and another mass.
pub fn resized(text: &str, from: &str, half: [f64; 3], mass: f64) -> Result<String, String> {
    let mut document = Document::new(text).map_err(|e| e.to_string())?;
    let was = parse(Some(text));
    let mut now = was.clone();
    proportions::resize(&mut now, half, mass);
    for row in table::groups(&now).iter().flat_map(|group| &group.rows) {
        let Some(value) = table::value(&now, &row.path) else {
            continue;
        };
        if table::value(&was, &row.path) != Some(value) {
            document.set(&row.path, value);
        }
    }
    // What was asked for, to the centimetre.
    let half = half.map(short);
    let body = |key: &str| ["body", key].map(|key| Step::Key(key.into()));
    document.set(&body("half_extents"), &Value::from(half.to_vec()));
    document.set(&body("mass"), &Value::Float(short(mass)));
    let [width, height, length] = half.map(|half| short(2.0 * half));
    Ok(format!(
        "# Made from {from}.toml: {width} m wide, {height} m tall and {length} m long, {} kg. What is said below\n# was \
         written for that one.\n#\n{}",
        short(mass),
        document.text().trim_start_matches('\n'),
    ))
}

/// Four digits: more would say more than is known.
fn short(number: f64) -> f64 {
    if number == 0.0 || !number.is_finite() {
        return number;
    }
    let digits = 3 - number.abs().log10().floor() as i32;
    if digits >= 0 {
        let by = 10_f64.powi(digits);
        (number * by).round() / by
    } else {
        number.round()
    }
}

/// A new paint.
pub fn grey() -> Table {
    parse(Some("colour = [0.6, 0.6, 0.6]\nroughness = 0.5\n"))
}

/// The shapes that a new part can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewPart {
    Box,
    Frustum,
    Loft,
    Cone,
    Blades,
    Slab,
    Keel,
}

impl NewPart {
    const ALL: [Self; 7] = [
        Self::Box,
        Self::Frustum,
        Self::Loft,
        Self::Cone,
        Self::Blades,
        Self::Slab,
        Self::Keel,
    ];

    /// Those that a vehicle can have.
    pub fn of(vehicle: &VehicleConfig) -> impl Iterator<Item = Self> {
        let boat = vehicle.outboard().is_some();
        let jet = matches!(vehicle, VehicleConfig::Plane(plane) if plane.engine.is_none());
        Self::ALL.into_iter().filter(move |new| match new {
            Self::Slab | Self::Keel => boat,
            Self::Blades => !jet,
            _ => true,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Box => "Box",
            Self::Frustum => "Box that leans in",
            Self::Loft => "Body of sections",
            Self::Cone => "Cone",
            Self::Blades => "Blades",
            Self::Slab => "Piece of the hull",
            Self::Keel => "Bottom of the hull",
        }
    }

    /// What the look says of it. It stands over a hull of these half sizes, where it can be seen.
    pub fn text(self, paint: &str, [_, y, z]: [f64; 3]) -> String {
        let over = |up: f64| format!("at = [0.0, {:?}, 0.0]\n", short(y + up));
        let (y, z) = (short(y), short(z));
        let own = match self {
            Self::Box => format!("shape = \"box\"\nsize = [0.4, 0.4, 0.4]\n{}", over(0.2)),
            Self::Frustum => format!(
                "shape = \"frustum\"\nbottom = [0.6, 0.8]\ntop = [0.4, 0.4]\nheight = 0.4\n{}",
                over(0.2)
            ),
            Self::Loft => format!(
                "shape = \"loft\"\nroundness = 1.0\nsides = 16\nsections = [\n    [-0.8, 0.02, 0.02, 0.0],\n    [-0.4, \
                 0.2, 0.2, 0.0],\n    [0.4, 0.2, 0.2, 0.0],\n    [0.8, 0.05, 0.05, 0.0],\n]\n{}",
                over(0.3)
            ),
            Self::Cone => format!(
                "shape = \"cone\"\nradius = 0.2\nlength = 0.5\n{}",
                over(0.2)
            ),
            Self::Blades => format!(
                "shape = \"blades\"\ncount = 3\nradius = 0.5\nhub = 0.05\nchord = 0.1\npitch = 25.0\nthickness = \
                 0.12\ncamber = 0.04\n{}",
                over(0.6)
            ),
            Self::Slab => format!(
                "shape = \"slab\"\nfrom = {:?}\nto = {:?}\nlow = {y:?}\nhigh = {:?}\nacross = \"whole\"\n",
                short(-0.3 * z),
                short(0.3 * z),
                short(y + 0.1)
            ),
            Self::Keel => format!(
                "shape = \"keel\"\nfloor = {:?}\nrise = 0.1\n",
                short(-0.5 * y)
            ),
        };
        format!("{own}paint = \"{paint}\"\n")
    }
}

/// Something that another vehicle has: tables of its two files.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub name: String,
    pub keys: Vec<String>,
    pub from: String,
}

/// Tables that are only of use together, and what they are called. How strong the wheels are is
/// in a table that every vehicle has.
pub const TOGETHER: [(&str, &[&str]); 2] = [
    (
        "wheels",
        &["gear", "steering", "wheel", "tyre", "wheels", "struts"],
    ),
    ("outboard engine", &["outboard", "buoyancy"]),
];

/// Where the strength of the wheels is.
fn wheels() -> [Step; 2] {
    ["attachments", "wheels"].map(|key| Step::Key(key.into()))
}

/// Takes tables out of both files. The legs stay: floats have them too.
pub fn strip(from: [&mut Document; 2], keys: &[&str]) {
    let [physics, look] = from;
    for key in keys.iter().filter(|key| **key != "struts") {
        physics.take_out(&[Step::Key((*key).into())]);
        look.take_out(&[Step::Key((*key).into())]);
    }
    if keys.contains(&"gear") {
        physics.take_out(&wheels());
    }
}

/// The two files, to be changed or taken from.
pub fn documents(files: &Files) -> Result<[Document; 2], String> {
    let document = |text: &str| Document::new(text).map_err(|e| e.to_string());
    Ok([
        document(files.text())?,
        document(files.look_text().unwrap_or_default())?,
    ])
}

/// Copies what the files `to` lack of the tables `keys`, and the paints that these ask for.
pub fn graft(to: [&mut Document; 2], from: &[Document; 2], keys: &[String]) {
    let mut asked = Vec::new();
    let paints = |look: &Document| match parse(Some(&look.text())).remove(PAINTS) {
        Some(Value::Table(paints)) => paints,
        _ => Table::new(),
    };
    let [physics, look] = to;
    let lacked = parse(Some(&physics.text())).get("gear").is_none();
    let known = paints(look);
    let theirs = paints(&from[1]);
    for (to, from) in [(&mut *physics, &from[0]), (&mut *look, &from[1])] {
        let (has, there) = (parse(Some(&to.text())), parse(Some(&from.text())));
        for key in keys.iter().filter(|key| !has.contains_key(*key)) {
            if let Some(table) = there.get(key) {
                to.graft(&[key], from);
                words(table, &mut asked);
            }
        }
    }
    let there = parse(Some(&from[0].text()));
    if lacked && there.contains_key("gear") && keys.iter().any(|key| key == "gear") {
        let path = wheels();
        if let Some(strength) = table::value(&there, &path) {
            physics.set(&path, strength);
        }
    }
    for paint in theirs.keys().filter(|name| asked.contains(name)) {
        if !known.contains_key(paint) {
            look.graft(&[PAINTS, paint], &from[1]);
        }
    }
}

fn words(value: &Value, all: &mut Vec<String>) {
    match value {
        Value::String(word) => all.push(word.clone()),
        Value::Array(list) => list.iter().for_each(|value| words(value, all)),
        Value::Table(table) => table.iter().for_each(|(_, value)| words(value, all)),
        _ => {}
    }
}

/// What the vehicles in the assets have that this one lacks and that the game would accept in it, each
/// from the first that has it.
pub fn offers(files: &Files, assets: &Path) -> Vec<Offer> {
    let Ok((vehicle, _)) = files.vehicle() else {
        return Vec::new();
    };
    let Ok(own) = documents(files) else {
        return Vec::new();
    };
    let has = [files.text(), files.look_text().unwrap_or_default()].map(|text| parse(Some(text)));
    let mut offers: Vec<Offer> = Vec::new();
    for from in library::vehicles(assets) {
        let Ok(theirs) = library::vehicle_files(&from, assets) else {
            continue;
        };
        let Ok((their, _)) = theirs.vehicle() else {
            continue;
        };
        if std::mem::discriminant(&their) != std::mem::discriminant(&vehicle) {
            continue;
        }
        let Ok(there) = documents(&theirs) else {
            continue;
        };
        let texts = [theirs.text(), theirs.look_text().unwrap_or_default()];
        let mut single: Vec<String> = Vec::new();
        for (text, has) in texts.iter().zip(&has) {
            let keys = parse(Some(text)).into_iter().map(|(key, _)| key);
            single.extend(keys.filter(|key| !has.contains_key(key)));
        }
        let shown = |key: &String| key != "parts" && parse(Some(USUAL)).get(key).is_none();
        let named = |key: String| {
            let path = [Step::Key(key.clone())];
            let about = meaning::VEHICLE
                .of(&path)
                .or_else(|| meaning::VEHICLE_LOOK.of(&path));
            let name = about.map_or_else(|| key.clone(), |about| about.name.clone());
            (name, vec![key])
        };
        let mut sets: Vec<(String, Vec<String>)> =
            single.into_iter().filter(shown).map(named).collect();
        sets.extend(TOGETHER.map(|(name, set)| {
            (
                name.to_owned(),
                set.iter().map(|key| (*key).to_owned()).collect(),
            )
        }));
        for (name, keys) in sets {
            if offers.iter().any(|offer| offer.keys[0] == keys[0]) {
                continue;
            }
            let mut mine = own.clone();
            let [physics, look] = &mut mine;
            graft([physics, look], &there, &keys);
            let [text, look] = mine.map(|file| file.text());
            let new = files.with(text, Some(look));
            if new != *files && new.vehicle().is_ok() {
                offers.push(Offer {
                    name,
                    keys,
                    from: from.clone(),
                });
            }
        }
    }
    offers
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::editor::desk::{Desk, Made, Side};
    use crate::editor::pair::Kind;

    fn assets() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
    }

    fn open(name: &str) -> Desk {
        Desk::open(Kind::Vehicle, name, 42, &assets()).unwrap()
    }

    #[test]
    fn what_a_look_leaves_out_is_what_holds_then() {
        for name in library::vehicles(&assets()) {
            let files = library::vehicle_files(&name, &assets()).unwrap();
            let [_, look] = tables(&files, &files);
            let said = files.with(
                files.text().into(),
                Some(toml::to_string(&look.now).unwrap()),
            );
            let (was, now) = (files.vehicle().unwrap().1, said.vehicle().unwrap().1);
            let plain = |look: &VehicleLook| {
                let paints = look.paints.iter().map(|(name, paint)| {
                    let glow = paint.glow.unwrap_or_default();
                    format!("{name} {paint:?}").replace("None", &format!("Some({glow:?})"))
                });
                let paints: Vec<_> = paints.collect();
                format!(
                    "{paints:?} {:?} {:?} {:?} {:?}",
                    look.parts, look.camera, look.sound, look.wake
                )
            };
            assert_eq!(plain(&was), plain(&now), "{name}");
        }
    }

    #[test]
    fn a_new_vehicle_of_the_same_size_has_the_same_numbers() {
        for name in library::vehicles(&assets()) {
            let files = library::vehicle_files(&name, &assets()).unwrap();
            let was = parse(Some(files.text()));
            let (half, mass) = proportions::measures(&was).unwrap();
            let text = resized(files.text(), &name, half, mass).unwrap();
            assert_eq!(parse(Some(&text)), was, "{name}");
            assert!(text.contains(files.text()), "{name}: {text}");
        }
    }

    #[test]
    fn a_larger_vehicle_keeps_the_comments_and_is_accepted() {
        for name in library::vehicles(&assets()) {
            let files = library::vehicle_files(&name, &assets()).unwrap();
            let was = parse(Some(files.text()));
            let (half, mass) = proportions::measures(&was).unwrap();
            let text = resized(files.text(), &name, half.map(|h| h * 1.23), mass * 1.7).unwrap();
            let comments = |text: &str| text.matches('#').count();
            assert_eq!(comments(&text), comments(files.text()) + 3, "{name}");
            let new = files.with(text.clone(), files.look_text().map(str::to_owned));
            let (config, look) = new.vehicle().unwrap();
            let ratio = config.half_extents()[0] / half[0];
            assert!((ratio - 1.23).abs() < 2e-3, "{name}: {ratio}");
            assert!((look.scale - 1.23).abs().max_element() < 2e-3, "{name}");
            assert!(!text.contains("00000"), "{name}: {text}");
        }
    }

    #[test]
    fn every_new_part_is_accepted_and_copied() {
        for name in library::vehicles(&assets()) {
            let mut desk = open(&name);
            let Made::Vehicle(built) = desk.made().clone() else {
                panic!("it is a vehicle");
            };
            let paint = built.look.paints.keys().next().unwrap().clone();
            for new in NewPart::of(&built.vehicle) {
                let text = new.text(&paint, built.vehicle.half_extents());
                let at = desk.add(Side::Look, "parts", &text, false);
                let at = at.unwrap_or_else(|why| panic!("{name}, {new:?}: {why}"));
                desk.copy(Side::Look, "parts", at, &[]).unwrap();
            }
        }
    }

    #[test]
    fn whatever_is_offered_is_accepted_and_can_be_taken_out_again() {
        let mut all = Vec::new();
        for name in library::vehicles(&assets()) {
            let mut desk = open(&name);
            for offer in desk.offers() {
                let was = desk.pair.files();
                desk.accept(&offer)
                    .unwrap_or_else(|why| panic!("{name}, {offer:?}: {why}"));
                assert_ne!(desk.pair.files(), was);
                assert!(desk.wrong.is_none());
                all.push(format!("{name}: {} of {}", offer.name, offer.from));
                desk.undo();
                assert_eq!(desk.pair.files(), was, "one step");
            }
        }
        println!("{all:#?}");
        let offered = |what: &str| assert!(all.iter().any(|one| one == what), "{what}: {all:#?}");
        offered("biplane: air brake of jet");
        offered("plane: floats of seaplane");
        offered("seaplane: wheels of biplane");
    }

    #[test]
    fn what_goes_together_is_taken_out_together() {
        let key = |key: &str| [Step::Key(key.into())];
        // Wheels and floats, and then no wheels any more.
        let mut desk = open("seaplane");
        let was = desk.pair.files();
        let gear = desk.offers().into_iter().find(|o| o.keys[0] == "gear");
        desk.accept(&gear.unwrap()).unwrap();
        desk.take_out(Side::Look, &key("wheels")).unwrap();
        let parsed = |files: &Files| parse(Some(files.text()));
        assert_eq!(parsed(&desk.pair.files()), parsed(&was));

        let mut desk = open("jet");
        desk.take_out(Side::Physics, &key("air_brake")).unwrap();
        let files = desk.pair.files();
        assert!(!files.text().contains("[air_brake]"));
        assert!(!files.look_text().unwrap().contains("[air_brake]"));
        let was = desk.pair.files();
        assert!(desk.take_out(Side::Physics, &key("body")).is_err());
        let paint = [PAINTS, "body"].map(|key| Step::Key(key.into()));
        let why = desk.take_out(Side::Look, &paint).unwrap_err();
        assert!(why.contains("there is no paint"), "{why}");
        assert_eq!(desk.pair.files(), was, "it stays as it was");
        assert!(desk.wrong.is_none());
    }

    #[test]
    fn a_paint_is_added_like_another() {
        let mut desk = open("car");
        desk.add_paint("mine", Some("brake_light")).unwrap();
        desk.add_paint("plain", None).unwrap();
        for bad in ["mine", "", "a b"] {
            assert!(desk.add_paint(bad, None).is_err(), "{bad}");
        }
        let Made::Vehicle(built) = desk.made() else {
            panic!("it is a vehicle");
        };
        let paints = &built.look.paints;
        assert_eq!(
            format!("{:?}", paints["mine"]),
            format!("{:?}", paints["brake_light"])
        );
        assert!(
            desk.pair
                .files()
                .look_text()
                .unwrap()
                .contains("[paints.plain]\ncolour = [0.6, 0.6, 0.6]\nroughness = 0.5\n")
        );
    }

    #[test]
    fn rows_are_compared_with_the_file_on_the_disk() {
        let mut desk = open("van");
        let row = |desk: &mut Desk, key: &str| {
            let fields = desk.fields(Side::Look);
            let group = fields
                .groups
                .iter()
                .position(|g| g.name == "parts 2")
                .unwrap();
            let row = fields.groups[group].rows.iter().position(|r| r.name == key);
            let path = fields.groups[group].rows[row.unwrap()].path.clone();
            ((group, row.unwrap()), path)
        };
        let was = desk.pair.files();
        let (place, path) = row(&mut desk, "mirrored");
        for (on, said) in [(true, true), (false, false)] {
            *table::value_mut(&mut desk.fields(Side::Look).now, &path).unwrap() = on.into();
            desk.change(Side::Look, place, false);
            let now = desk.pair.files();
            assert_eq!(now != was, said, "{:?}", now.look_text());
        }
        let has = |desk: &mut Desk| table::value(&desk.fields(Side::Look).file, &path).is_some();
        assert!(has(&mut desk));
        desk.copy(Side::Look, "parts", 0, &[]).unwrap();
        assert!(!has(&mut desk), "which part was which is not known");
        desk.remove(Side::Look, "parts", 0).unwrap();
        assert!(has(&mut desk));
    }
}
