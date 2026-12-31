//! What the menu is about to choose: the values of its rows, how they are changed and written.

use std::path::{Path, PathBuf};

use triphibian_sim::WorldFile;

use crate::files::library;
use crate::session::{Choice, Place};

/// The rows of the menu, from the top.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Row {
    Resume,
    Parameters,
    #[default]
    Vehicle,
    Damage,
    World,
    Seed,
    Place,
    Height,
    Hour,
    Wind,
    Waves,
    NewSession,
    Quit,
}

pub const ROWS: [Row; 13] = [
    Row::Resume,
    Row::Parameters,
    Row::Vehicle,
    Row::Damage,
    Row::World,
    Row::Seed,
    Row::Place,
    Row::Height,
    Row::Hour,
    Row::Wind,
    Row::Waves,
    Row::NewSession,
    Row::Quit,
];

/// Heights to start at, in metres above the ground or the sea.
const HEIGHTS: [f64; 4] = [100.0, 300.0, 800.0, 2000.0];
/// The largest seed that can be typed.
const LARGEST_SEED: u64 = 999_999_999;

impl Row {
    /// The largest value of a row that has a bar, and by how much a step changes it.
    pub fn scale(self) -> Option<(f32, f32)> {
        match self {
            Row::Hour => Some((24.0, 0.5)),
            Row::Wind => Some((20.0, 1.0)),
            Row::Waves => Some((2.0, 0.1)),
            _ => None,
        }
    }
}

/// Where to start.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Start {
    /// The usual place of the world.
    Usual,
    /// Where the vehicle is now.
    Here,
    /// The place this session began at, if it was asked for.
    Given,
}

/// What the file of the chosen world says.
#[derive(Clone, Copy, Debug)]
struct Said {
    flat: bool,
    /// Whether there may be waves.
    sea: bool,
    hour: f32,
    wind: f64,
    waves: f64,
}

impl Said {
    fn by(world: &str, assets: &Path) -> Result<Self, String> {
        let (file, look) = library::world(world, assets).map_err(|e| e.to_string())?;
        let (flat, wind, waves) = match file {
            WorldFile::Generated(config) => {
                let conditions = config.conditions;
                (false, conditions.wind, Some(conditions.waves))
            }
            WorldFile::Flat(config) => (true, 0.0, config.water.map(|water| water.waves)),
        };
        Ok(Self {
            flat,
            sea: waves.is_some(),
            hour: look.hour,
            wind,
            waves: waves.unwrap_or(0.0),
        })
    }
}

/// The choices of the menu, before they take effect.
#[derive(Debug)]
pub struct Draft {
    assets: PathBuf,
    /// The session that is running.
    running: Choice,
    vehicles: Vec<String>,
    vehicle: usize,
    /// Whether the vehicle dents and bends.
    damage: bool,
    worlds: Vec<String>,
    world: usize,
    said: Said,
    seed: u64,
    start: Start,
    here: Place,
    height: Option<f64>,
    /// `None` until touched: as the file of the world says.
    hour: Option<f32>,
    wind: Option<f64>,
    waves: Option<f64>,
}

/// The names that can be chosen and which of them is `asked`, which may also be the path of a file.
fn listed(mut names: Vec<String>, asked: &str) -> (Vec<String>, usize) {
    let index = names
        .iter()
        .position(|name| name == asked)
        .unwrap_or_else(|| {
            names.insert(0, asked.to_owned());
            0
        });
    (names, index)
}

/// The neighbour of `index` in a list that goes round.
fn turned(index: usize, by: i32, count: usize) -> usize {
    (index as i64 + i64::from(by)).rem_euclid(count as i64) as usize
}

/// Hour and minutes of a time of day in hours.
pub fn clock(hour: f32) -> String {
    let minutes = (hour * 60.0).round() as i32;
    format!("{:02}:{:02}", minutes / 60 % 24, minutes % 60)
}

/// A place as the menu writes it. Zero is added so that nothing reads "-0".
fn written(place: Place) -> String {
    let (x, z) = (place.x.round() + 0.0, place.z.round() + 0.0);
    let heading = place.heading.map(|h| h.round().rem_euclid(360.0) + 0.0);
    heading.map_or(format!("x {x}  z {z}"), |h| {
        format!("x {x}  z {z}  {h} deg")
    })
}

impl Draft {
    /// The choices of the session that is running, where it is `hour` and the vehicle is `here`.
    pub fn new(running: Choice, hour: f32, here: Place, assets: PathBuf) -> Result<Self, String> {
        let said = Said::by(&running.world, &assets)?;
        let (vehicles, vehicle) = listed(library::vehicles(&assets), &running.vehicle);
        let (worlds, world) = listed(library::worlds(&assets), &running.world);
        // It may have become later since the session began.
        let later = hour != running.hour.unwrap_or(said.hour);
        Ok(Self {
            assets,
            vehicles,
            vehicle,
            damage: !running.rigid,
            worlds,
            world,
            said,
            seed: running.seed,
            start: if running.at.is_some() {
                Start::Given
            } else {
                Start::Usual
            },
            here,
            height: running.altitude,
            hour: if later { Some(hour) } else { running.hour },
            wind: running.wind,
            waves: running.waves,
            running,
        })
    }

    /// The session asked for.
    pub fn choice(&self) -> Choice {
        Choice {
            vehicle: self.vehicles[self.vehicle].clone(),
            world: self.worlds[self.world].clone(),
            seed: self.seed,
            at: match self.start {
                Start::Usual => None,
                Start::Here => Some(self.here),
                Start::Given => self.running.at,
            },
            altitude: self.height,
            hour: self.hour,
            wind: self.wind,
            waves: self.waves,
            rigid: !self.damage,
        }
    }

    /// Whether a row means anything with the other choices.
    pub fn counts(&self, row: Row) -> bool {
        match row {
            Row::Seed | Row::Wind => !self.said.flat,
            Row::Waves => self.said.sea,
            _ => true,
        }
    }

    /// Whether the chosen world is the one that is running, so that its places are known.
    fn same_world(&self) -> bool {
        self.worlds[self.world] == self.running.world
            && (self.said.flat || self.seed == self.running.seed)
    }

    /// The same coordinates in another world are another place.
    fn forget_places(&mut self) {
        if !self.same_world() {
            self.start = Start::Usual;
        }
    }

    /// The value of a row with a bar.
    pub fn amount(&self, row: Row) -> f32 {
        match row {
            Row::Hour => self.hour.unwrap_or(self.said.hour),
            Row::Wind => self.wind.unwrap_or(self.said.wind) as f32,
            Row::Waves => self.waves.unwrap_or(self.said.waves) as f32,
            _ => 0.0,
        }
    }

    /// Gives a row with a bar the step nearest to `amount`.
    pub fn set(&mut self, row: Row, amount: f32) {
        let Some((most, step)) = row.scale() else {
            return;
        };
        if !self.counts(row) {
            return;
        }
        let steps = (amount.clamp(0.0, most) / step).round();
        // Worked out in `f64`: a tenth in `f32` would be 0.10000000149 in the waves.
        let exact = f64::from(steps) * (f64::from(step) * 10.0).round() / 10.0;
        match row {
            // The end of the day is its beginning.
            Row::Hour => self.hour = Some(exact as f32 % 24.0),
            Row::Wind => self.wind = Some(exact),
            Row::Waves => self.waves = Some(exact),
            _ => {}
        }
    }

    /// Changes a row by one step, forwards or backwards.
    pub fn step(&mut self, row: Row, by: i32) -> Result<(), String> {
        if !self.counts(row) {
            return Ok(());
        }
        match row {
            Row::Vehicle => self.vehicle = turned(self.vehicle, by, self.vehicles.len()),
            Row::Damage => self.damage = !self.damage,
            Row::World => {
                self.world = turned(self.world, by, self.worlds.len());
                self.said = Said::by(&self.worlds[self.world], &self.assets)?;
                self.forget_places();
            }
            Row::Seed => {
                self.seed = self.seed.saturating_add_signed(by.into()).min(LARGEST_SEED);
                self.forget_places();
            }
            Row::Place if self.same_world() => {
                let mut starts = vec![Start::Usual, Start::Here];
                if self.running.at.is_some() {
                    starts.push(Start::Given);
                }
                let now = starts.iter().position(|s| *s == self.start).unwrap_or(0);
                self.start = starts[turned(now, by, starts.len())];
            }
            Row::Height => {
                let mut heights: Vec<_> = std::iter::once(None)
                    .chain(HEIGHTS.map(Some))
                    .chain([self.running.altitude])
                    .collect();
                heights.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                heights.dedup();
                let now = heights.iter().position(|h| *h == self.height).unwrap_or(0);
                self.height = heights[turned(now, by, heights.len())];
            }
            Row::Hour => {
                let next = self.amount(row) + by as f32 * 0.5;
                self.set(row, next.rem_euclid(24.0));
            }
            Row::Wind | Row::Waves => {
                let step = row.scale().map_or(0.0, |(_, step)| step);
                self.set(row, self.amount(row) + by as f32 * step);
            }
            Row::Place | Row::Resume | Row::Parameters | Row::NewSession | Row::Quit => {}
        }
        Ok(())
    }

    /// Writes a digit after the seed, or takes the last one away.
    pub fn type_seed(&mut self, digit: Option<u64>) {
        if !self.counts(Row::Seed) {
            return;
        }
        let next = digit.map_or(self.seed / 10, |digit| self.seed * 10 + digit);
        if next <= LARGEST_SEED {
            self.seed = next;
        }
        self.forget_places();
    }

    /// The value of a row as text.
    pub fn text(&self, row: Row) -> String {
        if !self.counts(row) {
            return "-".into();
        }
        match row {
            Row::Vehicle => self.vehicles[self.vehicle].clone(),
            Row::Damage => if self.damage { "on" } else { "off" }.into(),
            Row::World => self.worlds[self.world].clone(),
            Row::Seed => self.seed.to_string(),
            Row::Place => match self.start {
                Start::Usual => "usual place".into(),
                Start::Here => format!("here: {}", written(self.here)),
                Start::Given => self.running.at.map(written).unwrap_or_default(),
            },
            Row::Height => self
                .height
                .map_or("on the ground".into(), |height| format!("{height} m up")),
            Row::Hour => clock(self.amount(row)),
            Row::Wind => format!("{:.0} m/s", self.amount(row)),
            Row::Waves => format!("{:.1} m", self.amount(row)),
            Row::Resume | Row::Parameters | Row::NewSession | Row::Quit => String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: Place = Place {
        x: 120.4,
        z: -0.3,
        heading: Some(359.8),
    };

    fn draft(at: Option<Place>) -> Draft {
        let running = Choice {
            vehicle: "car".into(),
            world: "endless".into(),
            seed: 42,
            at,
            altitude: Some(50.0),
            hour: None,
            wind: None,
            waves: None,
            rigid: true,
        };
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let hour = Said::by("endless", &assets).unwrap().hour;
        Draft::new(running, hour, HERE, assets).unwrap()
    }

    fn turn_to(draft: &mut Draft, row: Row, text: &str) {
        for _ in 0..30 {
            if draft.text(row) == text {
                return;
            }
            draft.step(row, 1).unwrap();
        }
        panic!("{row:?} never reads {text:?}");
    }

    #[test]
    fn an_untouched_menu_asks_for_the_session_that_runs() {
        for at in [None, Some(HERE)] {
            let draft = draft(at);
            assert_eq!(draft.choice(), draft.running);
        }
    }

    #[test]
    fn what_is_not_touched_follows_the_file_of_the_world() {
        let mut draft = draft(None);
        turn_to(&mut draft, Row::World, "alps");
        let alps = Said::by("alps", &draft.assets).unwrap();
        assert!(alps.wind > 0.0);
        assert_eq!(draft.amount(Row::Wind), alps.wind as f32);
        assert_eq!(draft.choice().wind, None);
        draft.step(Row::Wind, 1).unwrap();
        let wind = draft.choice().wind.unwrap();
        assert_eq!(wind, alps.wind.round() + 1.0);
        turn_to(&mut draft, Row::World, "endless");
        assert_eq!(draft.choice().wind, Some(wind));
    }

    #[test]
    fn an_hour_that_went_by_in_the_game_is_kept() {
        let old = draft(None);
        let later = Draft::new(old.running.clone(), 14.0, HERE, old.assets).unwrap();
        assert_eq!(later.text(Row::Hour), "14:00");
        assert_eq!(later.choice().hour, Some(14.0));
    }

    #[test]
    fn here_is_a_place_of_this_world_and_seed_only() {
        let mut draft = draft(None);
        assert_eq!(draft.text(Row::Place), "usual place");
        draft.step(Row::Place, 1).unwrap();
        assert_eq!(draft.text(Row::Place), "here: x 120  z 0  0 deg");
        assert_eq!(draft.choice().at, Some(HERE));
        draft.step(Row::Seed, 1).unwrap();
        assert_eq!(draft.choice().at, None);
        draft.step(Row::Place, 1).unwrap();
        assert_eq!(draft.text(Row::Place), "usual place");

        draft.step(Row::Seed, -1).unwrap();
        draft.step(Row::Place, 1).unwrap();
        turn_to(&mut draft, Row::World, "desert");
        assert_eq!(draft.choice().at, None);
    }

    #[test]
    fn a_flat_world_has_no_seed_wind_or_waves() {
        let mut draft = draft(None);
        turn_to(&mut draft, Row::World, "proving");
        for row in [Row::Seed, Row::Wind, Row::Waves] {
            assert!(!draft.counts(row));
            draft.step(row, 1).unwrap();
            assert_eq!(draft.text(row), "-");
        }
        draft.type_seed(Some(7));
        assert_eq!((draft.seed, draft.wind, draft.waves), (42, None, None));
        // But for the waves of one with water.
        turn_to(&mut draft, Row::World, "regatta");
        assert!(!draft.counts(Row::Wind));
        assert_eq!(draft.text(Row::Waves), "0.3 m");
        draft.step(Row::Waves, 1).unwrap();
        assert_eq!(draft.choice().waves, Some(0.4));
    }

    #[test]
    fn numbers_stay_within_their_ends_and_the_day_goes_round() {
        let mut draft = draft(None);
        for _ in 0..40 {
            draft.step(Row::Waves, 1).unwrap();
        }
        assert_eq!(draft.choice().waves, Some(2.0));
        for _ in 0..40 {
            draft.step(Row::Waves, -1).unwrap();
        }
        assert_eq!(draft.choice().waves, Some(0.0));
        draft.set(Row::Waves, 0.31);
        assert_eq!(draft.choice().waves, Some(0.3));
        draft.set(Row::Hour, 23.6);
        draft.step(Row::Hour, 1).unwrap();
        assert_eq!(draft.text(Row::Hour), "00:00");
        draft.step(Row::Hour, -1).unwrap();
        assert_eq!(draft.text(Row::Hour), "23:30");
        assert_eq!(clock(23.999), "00:00");
    }

    #[test]
    fn damage_can_be_turned_on_and_off() {
        // The session that runs was started with `--rigid`.
        let mut draft = draft(None);
        assert_eq!(draft.text(Row::Damage), "off");
        for (by, text) in [(1, "on"), (1, "off"), (-1, "on")] {
            draft.step(Row::Damage, by).unwrap();
            assert_eq!(draft.text(Row::Damage), text);
            assert_eq!(draft.choice().rigid, text == "off");
        }
    }

    #[test]
    fn a_seed_can_be_typed() {
        let mut draft = draft(None);
        for digit in [None, None, None, Some(1), Some(7), Some(0)] {
            draft.type_seed(digit);
        }
        assert_eq!(draft.choice().seed, 170);
        for _ in 0..12 {
            draft.type_seed(Some(9));
        }
        assert_eq!(draft.choice().seed, 170_999_999);
    }

    #[test]
    fn a_height_that_was_asked_for_can_be_found_again() {
        let mut draft = draft(None);
        assert_eq!(draft.text(Row::Height), "50 m up");
        turn_to(&mut draft, Row::Height, "on the ground");
        assert_eq!(draft.choice().altitude, None);
        turn_to(&mut draft, Row::Height, "50 m up");
    }

    #[test]
    fn a_vehicle_of_the_users_own_is_in_the_list() {
        let (names, index) = listed(vec!["car".into(), "van".into()], "my/truck.toml");
        assert_eq!((names.len(), names[index].as_str()), (3, "my/truck.toml"));
    }
}
