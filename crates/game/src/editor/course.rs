//! A flat world seen from above, where its patches, its obstacles and the start are moved with the mouse.
//! What is drawn is what the files say, and what the mouse does is given back as changes to the files.

use std::sync::Arc;

use bevy::color::{Alpha, Color, ColorToPacked, Mix};
use bevy::math::DVec2;
use bevy_egui::egui;
use toml::Value;
use triphibian_sim::{
    DVec3, FlatConfig, Obstacle, ObstacleConfig, ObstacleShape, PATCHED, Patch, Road, RoadConfig,
    Solid, SurfaceKind,
};

use super::desk::{Flat, points};
use super::view::{View, scale, write};
use crate::fields::paint::colour;
use crate::fields::table::Step;
use crate::style;

/// Metres from side to side when a world is opened, and the least and most there can be.
const ACROSS: f64 = 180.0;
const REACH: std::ops::RangeInclusive<f64> = 5.0..=6_000.0;
/// Things move by this many metres, and turn by this many degrees.
const MOVES: f64 = 0.5;
const TURNS: f64 = 15.0;
/// How near the mouse has to be to something, in points of the screen.
const NEAR: f32 = 7.0;
/// The radius of a new bend, in metres, unless the road is too wide for it.
const BEND: f64 = 30.0;
/// How far a road goes on when a point is added at its end, in metres.
const FURTHER: f64 = 50.0;
/// Obstacles, points of roads and the start stay this near the middle, in metres.
const FARTHEST: f64 = 2500.0;

/// Something that can be chosen, by its number in the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thing {
    Start,
    Road(usize),
    /// A point of a road.
    Bend(usize, usize),
    Patch(usize),
    Obstacle(usize),
}

impl Thing {
    /// Where it is in the file.
    pub fn path(self) -> Vec<Step> {
        let key = |key: &str| Step::Key(key.into());
        match self {
            Self::Start => vec![key("start")],
            Self::Road(at) => vec![key("roads"), Step::At(at)],
            Self::Bend(road, at) => [points(road), vec![Step::At(at)]].concat(),
            Self::Patch(at) => vec![key("patches"), Step::At(at)],
            Self::Obstacle(at) => vec![key("obstacles"), Step::At(at)],
        }
    }

    /// What has a group of fields of its own: of a point, its road.
    pub fn whole(self) -> Self {
        match self {
            Self::Bend(road, _) => Self::Road(road),
            other => other,
        }
    }

    /// What is at a place of the file, if it is one of these.
    pub fn at(path: &[Step]) -> Option<Self> {
        match path {
            [Step::Key(key)] if key == "start" => Some(Self::Start),
            [Step::Key(key), Step::At(at)] if key == "roads" => Some(Self::Road(*at)),
            [Step::Key(key), Step::At(at)] if key == "patches" => Some(Self::Patch(*at)),
            [Step::Key(key), Step::At(at)] if key == "obstacles" => Some(Self::Obstacle(*at)),
            _ => None,
        }
    }

    /// The list of tables that it is in, and where there. The start and the points of roads are in none.
    pub fn place(self) -> Option<(&'static str, usize)> {
        match self {
            Self::Start | Self::Bend(..) => None,
            Self::Road(at) => Some(("roads", at)),
            Self::Patch(at) => Some(("patches", at)),
            Self::Obstacle(at) => Some(("obstacles", at)),
        }
    }

    /// The one after it in its list.
    pub fn next(self) -> Self {
        match self {
            Self::Start => Self::Start,
            Self::Road(at) => Self::Road(at + 1),
            Self::Bend(road, at) => Self::Bend(road, at + 1),
            Self::Patch(at) => Self::Patch(at + 1),
            Self::Obstacle(at) => Self::Obstacle(at + 1),
        }
    }

    /// What the file has to say of a copy, which comes after it, for the two to lie side by side.
    pub fn beside(self, flat: &Arc<Flat>) -> Vec<Change> {
        let by = DVec2::splat(match self {
            Self::Road(_) => 20.0,
            Self::Patch(_) => 5.0,
            _ => 2.0,
        });
        let drag = Drag {
            thing: self,
            grip: Grip::Move,
            from: DVec2::ZERO,
            was: flat.clone(),
            last: Vec::new(),
        };
        let mut changes = drag.changes(by);
        for (path, _) in &mut changes {
            let key = path.split_off(self.path().len());
            *path = [self.next().path(), key].concat();
        }
        changes
    }

    /// Whether there is such a thing.
    pub fn is_in(self, world: &FlatConfig) -> bool {
        match self {
            Self::Start => true,
            Self::Road(at) => at < world.roads.len(),
            Self::Bend(road, at) => {
                let road = world.roads.get(road);
                road.is_some_and(|road| at < road.points.len())
            }
            Self::Patch(at) => at < world.patches.len(),
            Self::Obstacle(at) => at < world.obstacles.len(),
        }
    }
}

/// A value to be written in the file of the world.
pub type Change = (Vec<Step>, Value);

/// What the mouse does with what it has taken.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Grip {
    Move,
    /// Turns it about a point.
    Turn(DVec2),
    /// Moves some edges of a patch: west and east, north and south.
    Edges([[bool; 2]; 2]),
}

/// A drag of the mouse.
struct Drag {
    thing: Thing,
    grip: Grip,
    /// Where the mouse was, and the world as it was.
    from: DVec2,
    was: Arc<Flat>,
    /// What was given back last.
    last: Vec<Change>,
}

fn step(value: f64, by: f64) -> f64 {
    (value / by).round() * by
}

/// A number as somebody would write it.
fn tidy(value: f64) -> f64 {
    (value * 1e4).round() / 1e4
}

/// The angle of the compass from one point towards another, in degrees.
fn heading(from: DVec2, to: DVec2) -> f64 {
    let way = to - from;
    way.x.atan2(-way.y).to_degrees()
}

impl Drag {
    /// The road that is moved, or of which a point is, when the mouse is at `to`.
    fn road(&self, to: DVec2) -> Option<RoadConfig> {
        let (i, only) = match self.thing {
            Thing::Road(i) => (i, None),
            Thing::Bend(i, k) => (i, Some(k)),
            _ => return None,
        };
        let mut road = self.was.world.config().roads[i].clone();
        let moved = match only {
            Some(k) => &mut road.points[k..=k],
            None => &mut road.points[..],
        };
        for (axis, by) in [to.x - self.from.x, to.y - self.from.y]
            .into_iter()
            .enumerate()
        {
            let all = || moved.iter().map(|point| point[axis]);
            let (least, most) = (
                all().fold(f64::INFINITY, f64::min),
                all().fold(f64::NEG_INFINITY, f64::max),
            );
            // It keeps its shape at the end of the world.
            let by = step(by, MOVES).clamp(-FARTHEST - least, FARTHEST - most);
            moved.iter_mut().for_each(|point| point[axis] += by);
        }
        Some(road)
    }

    /// Why what is dragged cannot be at `to`: a road whose bends do not fit.
    fn refusal(&self, to: DVec2) -> Option<String> {
        Road::new(&self.road(to)?).err()
    }

    /// What the file has to say when the mouse is at `to`.
    fn changes(&self, to: DVec2) -> Vec<Change> {
        let world = self.was.world.config();
        let by = DVec2::new(
            step(to.x - self.from.x, MOVES),
            step(to.y - self.from.y, MOVES),
        );
        let at = |key: &str| [self.thing.path(), vec![Step::Key(key.into())]].concat();
        let near = |value: f64| Value::Float(tidy(value.clamp(-FARTHEST, FARTHEST)));
        let turned = |was: f64, about: DVec2| {
            let by = step(heading(about, to) - heading(about, self.from), TURNS);
            Value::Float(tidy((was + by).rem_euclid(360.0)))
        };
        match (self.thing, self.grip) {
            (Thing::Start, Grip::Turn(about)) => {
                vec![(at("heading"), turned(world.start.heading, about))]
            }
            (Thing::Start, _) => vec![
                (at("x"), near(world.start.x + by.x)),
                (at("z"), near(world.start.z + by.y)),
            ],
            (Thing::Road(i) | Thing::Bend(i, _), _) => {
                let road = self.road(to).expect("it is a road");
                let all = road.points.iter().enumerate();
                let moved = all.filter(|(k, _)| match self.thing {
                    Thing::Bend(_, at) => at == *k,
                    _ => true,
                });
                moved
                    .map(|(k, point)| (Thing::Bend(i, k).path(), written(*point)))
                    .collect()
            }
            (Thing::Obstacle(i), Grip::Turn(about)) => {
                vec![(at("heading"), turned(world.obstacles[i].heading, about))]
            }
            (Thing::Obstacle(i), _) => {
                let was = world.obstacles[i].at;
                let to = [near(was.x + by.x), Value::Float(was.y), near(was.z + by.y)];
                vec![(at("at"), Value::Array(to.to_vec()))]
            }
            (Thing::Patch(i), grip) => {
                let edges = match grip {
                    Grip::Edges(edges) => edges,
                    _ => [[true; 2]; 2],
                };
                let patch = &world.patches[i];
                let sides = [("x", patch.x, by.x), ("z", patch.z, by.y)];
                let sides = sides.into_iter().zip(&PATCHED).zip(edges);
                sides
                    .map(|(((key, was, by), range), edges)| {
                        let new = slid(was, by, edges, [*range.start(), *range.end()]);
                        (
                            at(key),
                            Value::Array(new.map(|v| Value::Float(tidy(v))).to_vec()),
                        )
                    })
                    .collect()
            }
        }
    }
}

/// A point of a road for the file.
fn written(point: [f64; 3]) -> Value {
    Value::Array(point.map(|number| Value::Float(tidy(number))).to_vec())
}

/// What has to be done for a road to have one more point after `k`: the point, and what else changes. The
/// road goes the same way as before until the point is moved.
pub fn another(world: &FlatConfig, i: usize, k: usize) -> Option<(Value, Vec<Change>)> {
    let config = world.roads.get(i)?;
    let road = Road::new(config).ok()?;
    let radius = BEND.max(config.width / 2.0);
    let mut changes = Vec::new();
    let at = if let Some([from, to]) = road.straights().nth(k) {
        // Where there is the most room for it.
        (from + to) / 2.0
    } else {
        let [from, to] = road.straights().last()?;
        let [x, z, was] = *config.points.get(k)?;
        // No longer the end, it needs a radius.
        let point = [x, z, if was < radius { radius } else { was }];
        changes.push((Thing::Bend(i, k).path(), written(point)));
        to + (to - from).normalize_or_zero() * FURTHER
    };
    Some((written([at.x, at.y, radius]), changes))
}

/// Two opposite edges of which some are moved, between the first and the last place there is.
fn slid([low, high]: [f64; 2], by: f64, edges: [bool; 2], [first, last]: [f64; 2]) -> [f64; 2] {
    match edges {
        [true, true] => {
            let by = by.clamp(first - low, last - high);
            [low + by, high + by]
        }
        // One stops before the other.
        [true, false] => [(low + by).clamp(first, (high - MOVES).max(first)), high],
        [false, true] => [low, (high + by).clamp((low + MOVES).min(last), last)],
        [false, false] => [low, high],
    }
}

/// The corners of what is round.
const ROUND: u32 = 24;

/// An obstacle from above, corner after corner: the top of a box, or what is round where it is widest.
fn outline(obstacle: &Obstacle) -> Vec<DVec2> {
    let half = obstacle.shape.half_extents();
    let corners: Vec<DVec3> = match obstacle.shape {
        Solid::Box(_) => [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .map(|(x, z)| half * DVec3::new(x, 1.0, z))
            .to_vec(),
        Solid::Cylinder { radius, .. } | Solid::Cone { radius, .. } | Solid::Ball(radius) => {
            let part = std::f64::consts::TAU / f64::from(ROUND);
            let corner = |k| DVec2::from_angle(f64::from(k) * part) * radius;
            let corners = (0..ROUND).map(corner);
            corners.map(|c| DVec3::new(c.x, 0.0, c.y)).collect()
        }
    };
    let seen = corners.into_iter().map(|corner| {
        let corner = obstacle.position + obstacle.rotation * corner;
        DVec2::new(corner.x, corner.z)
    });
    seen.collect()
}

/// How far a point is from a shape with these corners; 0 inside it.
fn distance(corners: &[DVec2], point: DVec2) -> f64 {
    let next = corners.iter().cycle().skip(1);
    let sides = corners.iter().copied().zip(next.copied());
    let turns = sides.clone().map(|(a, b)| (b - a).perp_dot(point - a));
    if turns.clone().all(|t| t >= 0.0) || turns.clone().all(|t| t <= 0.0) {
        return 0.0;
    }
    let far = sides.map(|(a, b)| {
        let along = (point - a).dot(b - a) / (b - a).length_squared().max(1e-12);
        point.distance(a + (b - a) * along.clamp(0.0, 1.0))
    });
    far.fold(f64::INFINITY, f64::min)
}

/// The least that an obstacle is wide or long in the picture, in points of the screen.
const SEEN: f32 = 7.0;

/// The outline of an obstacle in the picture: larger than it is if it would be too small for its colour to
/// be seen, but of the same shape.
fn enlarged(corners: Vec<egui::Pos2>) -> Vec<egui::Pos2> {
    let place = egui::Rect::from_points(&corners);
    let by = SEEN / place.width().max(place.height()).max(1e-3);
    if by <= 1.0 {
        return corners;
    }
    let middle = place.center();
    let away = |corner| middle + (corner - middle) * by;
    corners.into_iter().map(away).collect()
}

/// The solid things of an entry of the file, as the physics has them.
fn row<'a>(flat: &'a Flat, one: &'a ObstacleConfig) -> impl Iterator<Item = Obstacle> + 'a {
    Obstacle::row(one, flat.world.surface_of(one))
}

/// How high the top of an obstacle is.
fn height(obstacle: &Obstacle) -> f64 {
    let up = |axis: DVec3| (obstacle.rotation * axis).y.abs();
    let reach = DVec3::new(up(DVec3::X), up(DVec3::Y), up(DVec3::Z));
    obstacle.position.y + obstacle.shape.half_extents().dot(reach)
}

/// What there is at a point, with the point it turns about: the highest obstacle, or the nearest one if
/// it is not farther than `near` metres, the start, or the road or the patch that is seen.
fn found(flat: &Flat, point: DVec2, near: f64) -> Option<(Thing, DVec2)> {
    let world = flat.world.config();
    let obstacles = world.obstacles.iter().enumerate().flat_map(|(i, one)| {
        row(flat, one).enumerate().map(move |(k, solid)| {
            let foot = one.at + one.step * k as f64;
            let away = distance(&outline(&solid), point);
            let place = (Thing::Obstacle(i), DVec2::new(foot.x, foot.z));
            (away, -height(&solid), place)
        })
    });
    let start = DVec2::new(world.start.x, world.start.z);
    let start = (start.distance(point) - near, 0.0, (Thing::Start, start));
    let start = (start.0.max(0.0), start.1, start.2);
    let solid = obstacles
        .chain([start])
        .filter(|(away, ..)| *away <= near)
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let road = || {
        let roads = flat.world.roads();
        let exactly = roads.iter().position(|road| on_road(road, point, 0.0));
        let at = exactly.or_else(|| roads.iter().position(|road| on_road(road, point, near)))?;
        Some((Thing::Road(at), point))
    };
    let within = |[from, to]: [f64; 2], at: f64| (from..to).contains(&at);
    let patch = || {
        let holds = |p: &Patch| within(p.x, point.x) && within(p.z, point.y);
        let at = world.patches.iter().position(holds)?;
        Some((Thing::Patch(at), point))
    };
    solid.map(|(.., place)| place).or_else(road).or_else(patch)
}

/// Whether a point is on a road, or not farther than `near` metres from one that is thinner than that in the
/// picture.
fn on_road(road: &Road, point: DVec2, near: f64) -> bool {
    let holds = |by: DVec2| road.holds(point.x + by.x, point.y + by.y);
    holds(DVec2::ZERO)
        || road.half_width() < near
            && DVec2::AXES
                .iter()
                .any(|way| holds(way * near) || holds(way * -near))
}

/// Which edges of a patch are at a point: all of them when it is well inside, none when it is
/// outside.
fn edges(patch: &Patch, point: DVec2, near: f64) -> Option<[[bool; 2]; 2]> {
    let sides = [(patch.x, point.x), (patch.z, point.y)];
    let inside = |([from, to], at): ([f64; 2], f64)| (from - near..=to + near).contains(&at);
    if !sides.into_iter().all(inside) {
        return None;
    }
    let at = sides.map(|([from, to], at)| {
        let away = [(at - from).abs(), (at - to).abs()];
        // Only the nearer of the two when both are near.
        [
            away[0] <= near && away[0] <= away[1],
            away[1] <= near && away[1] < away[0],
        ]
    });
    Some(if at == [[false; 2]; 2] {
        [[true; 2]; 2]
    } else {
        at
    })
}

#[derive(Default)]
pub struct Course {
    view: Option<View>,
    drag: Option<Drag>,
    pub chosen: Option<Thing>,
}

/// What is seen of a world that has just been opened: all of its roads, or what lies ahead of the start.
/// `shape` is the height of the picture as a share of its width.
fn whole(world: &FlatConfig, shape: f64) -> View {
    let start = DVec2::new(world.start.x, world.start.z);
    let view = |centre, across| View {
        centre,
        across,
        shape,
    };
    if world.roads.is_empty() {
        // The start low in the picture.
        return view(start - DVec2::Y * (ACROSS / 4.0), ACROSS);
    }
    let points = world.roads.iter().flat_map(|road| {
        let room = DVec2::splat(road.width / 2.0);
        let at = road.points.iter().map(|[x, z, _]| DVec2::new(*x, *z));
        at.flat_map(move |at| [at - room, at + room])
    });
    let (least, most) = points.fold((start, start), |(least, most), at| {
        (least.min(at), most.max(at))
    });
    let size = most - least;
    let across = size.x.max(size.y / shape) * 1.1;
    let across = across.clamp(ACROSS, *REACH.end());
    view((least + most) / 2.0, across)
}

impl Course {
    /// Goes back to the start of a world that has just been opened.
    pub fn home(&mut self) {
        *self = Self::default();
    }

    /// Where something new goes: the middle of what is seen.
    pub fn middle(&self) -> DVec2 {
        let at = self.view.map_or(DVec2::ZERO, |view| view.centre);
        DVec2::new(step(at.x, MOVES), step(at.y, MOVES))
    }

    /// Draws the world over all the room there is, and gives what the mouse changes in it.
    pub fn show(&mut self, ui: &mut egui::Ui, flat: &Arc<Flat>) -> Vec<Change> {
        let world = flat.world.config();
        self.chosen = self.chosen.filter(|thing| thing.is_in(world));
        let (on, mouse) =
            ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
        if on.width() < 50.0 || on.height() < 50.0 {
            return Vec::new();
        }
        let shape = f64::from(on.height() / on.width());
        let mut view = self.view.unwrap_or_else(|| whole(world, shape));
        let near = f64::from(NEAR) * view.metres(on);
        let shift = ui.input(|input| input.modifiers.shift);

        if mouse.drag_started_by(egui::PointerButton::Primary)
            && let Some(at) = ui.input(|input| input.pointer.press_origin())
        {
            self.drag = self.take(flat, view.point(on, at), near, shift);
        }
        view.follow(ui, on, &mouse, self.drag.is_none(), REACH);
        self.view = Some(view);
        let mut changes = Vec::new();
        let mut refused = None;
        if let (Some(drag), Some(at)) = (&mut self.drag, mouse.interact_pointer_pos()) {
            let to = view.point(on, at);
            let new = drag.changes(to);
            refused = drag.refusal(to);
            // Until it fits again everything stays as it was last.
            if refused.is_none() && new != drag.last {
                drag.last.clone_from(&new);
                changes = new;
            }
        }
        if !mouse.dragged() {
            self.drag = None;
        }
        if let Some(at) = mouse.interact_pointer_pos().filter(|_| mouse.clicked()) {
            self.chosen = self
                .under(flat, view.point(on, at), near)
                .map(|(thing, _)| thing);
        }
        if let Some(at) = mouse.hover_pos() {
            ui.set_cursor_icon(self.cursor(flat, view.point(on, at), near));
        }

        let painter = ui.painter_at(on);
        draw(&painter, on, &view, flat, self.chosen);
        if let Some(at) = mouse.hover_pos() {
            let point = view.point(on, at);
            let mut said = format!("x {:.1}   z {:.1}", point.x, point.y);
            if let Some((thing, _)) = self.under(flat, point, near) {
                said += &format!("   {}", name(world, thing));
            }
            write(&painter, on.left_bottom() + egui::vec2(12.0, -26.0), &said);
        }
        if let Some(why) = refused {
            let said = format!("It does not fit there: {why}.");
            write(&painter, on.left_bottom() + egui::vec2(12.0, -52.0), &said);
        }
        scale(&painter, on, &view);
        changes
    }

    /// What there is at a point: first of all the points of the road that is chosen, which are shown over
    /// everything.
    fn under(&self, flat: &Flat, point: DVec2, near: f64) -> Option<(Thing, DVec2)> {
        let bend = || {
            let Thing::Road(road) = self.chosen?.whole() else {
                return None;
            };
            let all = flat.world.config().roads[road].points.iter().enumerate();
            let all = all.map(|(k, [x, z, _])| (Thing::Bend(road, k), DVec2::new(*x, *z)));
            all.filter(|(_, at)| at.distance(point) <= near)
                .min_by(|a, b| a.1.distance(point).total_cmp(&b.1.distance(point)))
        };
        bend().or_else(|| found(flat, point, near))
    }

    /// Takes what is at a point. A road or a patch has to be chosen first: until then a drag moves the
    /// picture.
    fn take(&mut self, flat: &Arc<Flat>, point: DVec2, near: f64, shift: bool) -> Option<Drag> {
        let world = flat.world.config();
        let thing = match self.under(flat, point, near) {
            Some((thing @ Thing::Bend(..), _)) => Some((thing, Grip::Move)),
            Some((thing @ (Thing::Start | Thing::Obstacle(_)), about)) => {
                let grip = if shift { Grip::Turn(about) } else { Grip::Move };
                Some((thing, grip))
            }
            _ => match self.chosen.map(Thing::whole) {
                Some(thing @ Thing::Road(at)) => {
                    let on = on_road(&flat.world.roads()[at], point, near);
                    on.then_some((thing, Grip::Move))
                }
                Some(Thing::Patch(at)) => {
                    let edges = edges(&world.patches[at], point, near)?;
                    Some((Thing::Patch(at), Grip::Edges(edges)))
                }
                _ => None,
            },
        };
        let (thing, grip) = thing?;
        self.chosen = Some(thing);
        let mut drag = Drag {
            thing,
            grip,
            from: point,
            was: flat.clone(),
            last: Vec::new(),
        };
        // Until it has gone somewhere nothing is written.
        drag.last = drag.changes(point);
        Some(drag)
    }

    fn cursor(&self, flat: &Flat, point: DVec2, near: f64) -> egui::CursorIcon {
        use egui::CursorIcon as Icon;
        if self.drag.is_some() {
            return Icon::Grabbing;
        }
        match (self.under(flat, point, near), self.chosen.map(Thing::whole)) {
            (Some((Thing::Start | Thing::Obstacle(_) | Thing::Bend(..), _)), _) => Icon::Grab,
            (_, Some(Thing::Road(at))) if on_road(&flat.world.roads()[at], point, near) => {
                Icon::Grab
            }
            (_, Some(Thing::Patch(at))) => {
                match edges(&flat.world.config().patches[at], point, near) {
                    None => Icon::Default,
                    Some([[true, true], _]) => Icon::Grab,
                    Some([[false, false], _]) => Icon::ResizeVertical,
                    Some([_, [false, false]]) => Icon::ResizeHorizontal,
                    Some([[west, _], [north, _]]) if west == north => Icon::ResizeNwSe,
                    Some(_) => Icon::ResizeNeSw,
                }
            }
            _ => Icon::Default,
        }
    }
}

fn name(world: &FlatConfig, thing: Thing) -> String {
    let kind = |kind: SurfaceKind| format!("{kind:?}").to_lowercase();
    match thing {
        Thing::Start => "start".into(),
        Thing::Road(at) => format!("road {}, {}", at + 1, kind(world.roads[at].surface)),
        Thing::Bend(road, at) => {
            let RoadConfig { closed, points, .. } = &world.roads[road];
            let end = !closed && (at == 0 || at + 1 == points.len());
            match end {
                true => format!("point {}, an end", at + 1),
                false => format!("point {}, radius {} m", at + 1, points[at][2]),
            }
        }
        Thing::Patch(at) => kind(world.patches[at].surface),
        Thing::Obstacle(at) => {
            let ObstacleConfig { name, mass, .. } = &world.obstacles[at];
            match *mass > 0.0 {
                true => format!("{name}, moves, {mass} kg"),
                false => name.clone(),
            }
        }
    }
}

fn paint(colour: Color) -> egui::Color32 {
    let [red, green, blue, _] = colour.to_srgba().to_u8_array();
    egui::Color32::from_rgb(red, green, blue)
}

/// The two edges of a road in the picture, point by point side by side.
fn sides(road: &Road, shown: impl Fn(DVec2) -> egui::Pos2) -> [Vec<egui::Pos2>; 2] {
    let along = road.line(10.0);
    [-1.0, 1.0].map(|side| {
        let edge = along.iter();
        edge.map(|place| shown(place.at + place.way.perp() * side * road.half_width()))
            .collect()
    })
}

fn draw(painter: &egui::Painter, on: egui::Rect, view: &View, flat: &Flat, chosen: Option<Thing>) {
    let world = flat.world.config();
    let ground = |kind: SurfaceKind| {
        let [light, dark] = flat.look.pair(kind, 0.0).map(Color::srgb_from_array);
        let mixed = light.mix(&dark, 0.5);
        match world.water {
            // Half seen through the water.
            Some(_) => paint(Color::srgb_from_array(flat.look.sea.colour).mix(&mixed, 0.15)),
            None => paint(mixed),
        }
    };
    painter.rect_filled(on, 0.0, ground(world.base));
    let rect = |[x, z]: [[f64; 2]; 2]| {
        let corner = |k: usize| view.shown(on, DVec2::new(x[k], z[k]));
        egui::Rect::from_min_max(corner(0), corner(1))
    };
    // The first that holds a point wins, so it is painted last.
    for patch in world.patches.iter().rev() {
        painter.rect_filled(rect([patch.x, patch.z]), 0.0, ground(patch.surface));
    }
    for road in flat.world.roads().iter().rev() {
        let fill = ground(road.kind());
        let sides = sides(road, |at| view.shown(on, at));
        // One surface, as separate pieces would show where they meet.
        let mut ribbon = egui::Mesh::default();
        for (k, (left, right)) in (0..).zip(sides[0].iter().zip(&sides[1])) {
            ribbon.colored_vertex(*left, fill);
            ribbon.colored_vertex(*right, fill);
            if k > 0 {
                let at = 2 * k;
                ribbon.add_triangle(at - 2, at - 1, at);
                ribbon.add_triangle(at - 1, at + 1, at);
            }
        }
        painter.add(ribbon);
        // Smooth edges, which a surface does not have.
        for side in sides {
            painter.add(egui::Shape::line(side, egui::Stroke::new(1.0, fill)));
        }
    }
    let faint = |strength| egui::Stroke::new(1.0, egui::Color32::from_white_alpha(strength));
    grid(painter, on, view, faint(45));
    let whole = rect(PATCHED.map(|range| [*range.start(), *range.end()]));
    painter.rect_stroke(whole, 0.0, faint(90), egui::StrokeKind::Middle);

    let line = egui::Stroke::new(2.0, colour(style::HEAD));
    let mut solids: Vec<_> = (world.obstacles.iter().enumerate())
        .flat_map(|(i, one)| row(flat, one).map(move |solid| (i, one, solid)))
        .collect();
    solids.sort_by(|a, b| height(&a.2).total_cmp(&height(&b.2)));
    for (i, one, solid) in &solids {
        let corners = outline(solid).into_iter();
        let corners = enlarged(corners.map(|corner| view.shown(on, corner)).collect());
        // What moves has a light edge, which is seen however small it is.
        let edge = match one.mass > 0.0 {
            _ if chosen == Some(Thing::Obstacle(*i)) => line,
            true => egui::Stroke::new(1.5, egui::Color32::from_white_alpha(230)),
            false => egui::Stroke::new(1.0, egui::Color32::from_black_alpha(170)),
        };
        let fill = paint(flat.look.obstacle(&one.name));
        let place = egui::Rect::from_points(&corners);
        painter.add(egui::Shape::convex_polygon(corners.clone(), fill, edge));
        if let ObstacleShape::Cone { .. } = one.shape {
            // Its point.
            let dark = egui::Color32::from_black_alpha(170);
            painter.circle_filled(place.center(), place.width() * 0.08, dark);
        }
        if let ObstacleShape::Ramp { .. } = one.shape {
            // It rises along its x.
            let middle = |a: usize, b: usize| corners[a].lerp(corners[b], 0.5);
            let (foot, high) = (middle(0, 3), middle(1, 2));
            let way = high - foot;
            let dark = egui::Stroke::new(1.5, egui::Color32::from_black_alpha(170));
            painter.arrow(foot + way * 0.25, way * 0.5, dark);
        }
    }

    let start = view.shown(on, DVec2::new(world.start.x, world.start.z));
    let turn = egui::emath::Rot2::from_angle(world.start.heading.to_radians() as f32);
    let arrow = [(0.0, -13.0), (8.0, 9.0), (0.0, 4.0), (-8.0, 9.0)];
    let arrow = arrow.map(|(x, y)| start + turn * egui::vec2(x, y));
    let edge = match chosen {
        Some(Thing::Start) => line,
        _ => egui::Stroke::new(1.5, egui::Color32::BLACK),
    };
    let red = egui::Color32::from_rgb(235, 60, 40);
    // In two halves, as it is hollow behind.
    for half in [[0, 1, 2], [0, 2, 3]] {
        let corners = half.map(|k| arrow[k]).to_vec();
        painter.add(egui::Shape::convex_polygon(
            corners,
            red,
            egui::Stroke::NONE,
        ));
    }
    painter.add(egui::Shape::closed_line(arrow.to_vec(), edge));

    if let Some(Thing::Road(at)) = chosen.map(Thing::whole) {
        let road = &flat.world.roads()[at];
        for side in sides(road, |at| view.shown(on, at)) {
            painter.add(egui::Shape::line(side, line));
        }
        let config = &world.roads[at];
        let points = config.points.iter();
        let mut points: Vec<_> = points
            .map(|[x, z, _]| view.shown(on, DVec2::new(*x, *z)))
            .collect();
        let count = points.len();
        if config.closed {
            points.push(points[0]);
        }
        let thin = egui::Stroke::new(1.0, colour(style::HEAD.with_alpha(0.7)));
        painter.add(egui::Shape::line(points.clone(), thin));
        for (k, point) in points.into_iter().take(count).enumerate() {
            let taken = chosen == Some(Thing::Bend(at, k));
            let (size, fill) = match taken {
                true => (7.0, egui::Color32::WHITE),
                false => (5.0, colour(style::HEAD)),
            };
            painter.circle(
                point,
                size,
                fill,
                egui::Stroke::new(1.5, egui::Color32::BLACK),
            );
        }
    }
    if let Some(Thing::Patch(at)) = chosen {
        let patch = &world.patches[at];
        let place = rect([patch.x, patch.z]);
        painter.rect_stroke(place, 0.0, line, egui::StrokeKind::Middle);
        for corner in [
            place.left_top(),
            place.right_top(),
            place.left_bottom(),
            place.right_bottom(),
        ] {
            let handle = egui::Rect::from_center_size(corner, egui::Vec2::splat(7.0));
            painter.rect_filled(handle, 1.0, colour(style::HEAD));
        }
    }
}

/// Lines every ten metres, as on the asphalt of the game, or every hundred from far away.
fn grid(painter: &egui::Painter, on: egui::Rect, view: &View, stroke: egui::Stroke) {
    let points = |metres: f64| metres / view.metres(on);
    let Some(every) = [10.0, 100.0, 1000.0]
        .into_iter()
        .find(|m| points(*m) > 12.0)
    else {
        return;
    };
    let from = view.point(on, on.min);
    let to = view.point(on, on.max);
    let lines = |from: f64, to: f64| {
        let first = (from / every).ceil() as i64;
        (first..=(to / every).floor() as i64).map(move |k| k as f64 * every)
    };
    for x in lines(from.x, to.x) {
        let at = view.shown(on, DVec2::new(x, from.y)).x;
        painter.vline(at, on.y_range(), stroke);
    }
    for z in lines(from.y, to.y) {
        let at = view.shown(on, DVec2::new(from.x, z)).y;
        painter.hline(on.x_range(), at, stroke);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::world_look::WorldLook;
    use triphibian_sim::FlatWorld;

    const WORLD: &str = "
        kind = \"flat\"
        [[patches]]
        surface = \"sand\"
        x = [0.0, 20.0]
        z = [0.0, 10.0]
        [[patches]]
        surface = \"asphalt\"
        x = [-50.0, 50.0]
        z = [-50.0, 50.0]
        [[obstacles]]
        name = \"plank\"
        kind = \"box\"
        size = [10.0, 1.0, 1.0]
        at = [-20.0, 0.0, 30.0]
        heading = 45.0
        surface = \"metal\"
        [[obstacles]]
        name = \"post\"
        kind = \"box\"
        size = [0.5, 2.0, 0.5]
        at = [30.3, 0.0, 0.0]
        surface = \"metal\"
        count = 3
        step = [0.0, 0.0, -20.0]
        [[obstacles]]
        name = \"ramp\"
        kind = \"ramp\"
        length = 10.0
        width = 4.0
        angle = 12.0
        at = [-30.0, 0.0, -30.0]
        heading = 90.0
        surface = \"metal\"
        [[obstacles]]
        name = \"barrel\"
        kind = \"cylinder\"
        radius = 2.0
        height = 1.0
        mass = 20.0
        at = [-30.0, 0.0, 0.0]
        surface = \"metal\"";

    fn flat() -> Arc<Flat> {
        let world = FlatWorld::new(FlatConfig::from_toml(WORLD).unwrap());
        let look = WorldLook::default();
        Arc::new(Flat { world, look })
    }

    fn at(x: f64, z: f64) -> DVec2 {
        DVec2::new(x, z)
    }

    #[test]
    fn what_is_under_the_mouse_is_found_turned_in_a_row_or_covered() {
        let flat = flat();
        let found = |x, z| found(&flat, at(x, z), 0.5).map(|(thing, _)| thing);
        // North-west of its middle; the other way is only asphalt.
        assert_eq!(found(-22.8, 27.2), Some(Thing::Obstacle(0)));
        assert_eq!(found(-22.8, 32.8), Some(Thing::Patch(1)));
        assert_eq!(
            found(30.0, -40.3),
            Some(Thing::Obstacle(1)),
            "the last of the row"
        );
        assert_eq!(
            found(-22.0, -30.0),
            Some(Thing::Obstacle(2)),
            "it rises to the east"
        );
        assert_eq!(found(-32.0, -30.0), Some(Thing::Patch(1)));
        assert_eq!(found(10.0, 5.0), Some(Thing::Patch(0)), "the first wins");
        assert_eq!(found(0.2, 0.2), Some(Thing::Start));
        assert_eq!(found(200.0, 0.0), None);
    }

    #[test]
    fn what_is_round_is_taken_by_its_round_part_and_what_moves_says_so() {
        let flat = flat();
        let found = |x, z| found(&flat, at(x, z), 0.1).map(|(thing, _)| thing);
        let barrel = Thing::Obstacle(3);
        assert_eq!(found(-28.1, 0.0), Some(barrel));
        assert_eq!(found(-28.7, 1.3), Some(barrel));
        // In the corner of the square round it.
        assert_eq!(found(-28.2, 1.8), Some(Thing::Patch(1)));
        let world = flat.world.config();
        assert_eq!(name(world, barrel), "barrel, moves, 20 kg");
        assert_eq!(name(world, Thing::Obstacle(1)), "post");
    }

    #[test]
    fn what_is_small_is_shown_larger_in_its_own_shape() {
        let square = [(0.0, 0.0), (2.0, 0.0), (2.0, 1.0), (0.0, 1.0)];
        let square = square.map(|(x, y)| egui::pos2(100.0 + x, y)).to_vec();
        let shown = enlarged(square.clone());
        assert_eq!(shown.len(), 4);
        let place = egui::Rect::from_points(&shown);
        assert_eq!((place.width(), place.height()), (SEEN, SEEN / 2.0));
        assert_eq!(place.center(), egui::Rect::from_points(&square).center());
        let large: Vec<_> = square.iter().map(|at| *at * 10.0).collect();
        assert_eq!(enlarged(large.clone()), large);
    }

    /// What a drag writes, as text.
    fn drag(chosen: Option<Thing>, from: DVec2, to: DVec2, shift: bool) -> Vec<String> {
        let mut course = Course {
            chosen,
            ..Course::default()
        };
        let Some(drag) = course.take(&flat(), from, 0.5, shift) else {
            return Vec::new();
        };
        assert_eq!(course.chosen, Some(drag.thing));
        let said = |(path, value): Change| {
            format!(
                "{} = {value}",
                crate::fields::meaning::keys(&path).join(".")
            )
        };
        drag.changes(to).into_iter().map(said).collect()
    }

    #[test]
    fn a_drag_moves_by_half_metres_and_turns_with_shift() {
        let post = at(30.3, -20.0);
        let moved = drag(None, post, post + at(2.2, -0.9), false);
        assert_eq!(moved, ["obstacles.at = [32.3, 0.0, -1.0]"]);
        let far = drag(None, post, at(9e5, 0.0), false);
        assert_eq!(far, ["obstacles.at = [2500.0, 0.0, 20.0]"]);
        // From its east to its south: a quarter to the right.
        let ramp = at(-22.0, -30.0);
        let turned = drag(None, ramp, at(-30.5, -10.0), true);
        assert_eq!(turned, ["obstacles.heading = 180.0"]);
        let start = drag(None, at(0.0, -0.4), at(-9.0, 0.0), true);
        assert_eq!(start, ["start.heading = 270.0"]);
        let start = drag(None, at(0.0, 0.0), at(1.0, 2.0), false);
        assert_eq!(start, ["start.x = 1.0", "start.z = 2.0"]);
    }

    #[test]
    fn a_patch_is_moved_and_stretched_once_it_is_chosen() {
        let sand = Some(Thing::Patch(0));
        let inside = at(10.0, 5.0);
        assert!(drag(None, inside, inside + at(5.0, 0.0), false).is_empty());
        assert!(
            drag(sand, at(40.0, 40.0), inside, false).is_empty(),
            "beside it"
        );
        let moved = drag(sand, inside, inside + at(5.0, 1.0), false);
        assert_eq!(
            moved,
            ["patches.x = [5.0, 25.0]", "patches.z = [1.0, 11.0]"]
        );
        // It keeps its size at the end of the part drawn in detail.
        let far = drag(sand, inside, at(900.0, 5.0), false);
        assert_eq!(
            far,
            ["patches.x = [235.0, 255.0]", "patches.z = [0.0, 10.0]"]
        );
        let east = drag(sand, at(20.2, 5.0), at(30.0, 9.0), false);
        assert_eq!(east, ["patches.x = [0.0, 30.0]", "patches.z = [0.0, 10.0]"]);
        let corner = drag(sand, at(0.1, 9.9), at(90.0, -90.0), false);
        assert_eq!(
            corner,
            ["patches.x = [19.5, 20.0]", "patches.z = [0.0, 0.5]"]
        );
    }

    const ROADS: &str = "
        kind = \"flat\"
        [[roads]]
        surface = \"asphalt\"
        width = 10.0
        closed = true
        points = [[0.0, 0.0, 20.0], [100.0, 0.0, 20.0], [100.0, 80.0, 30.0], [0.0, 80.0, 20.0]]
        [[roads]]
        surface = \"gravel\"
        width = 8.0
        points = [[-300.0, 0.0, 0.0], [-200.0, 0.0, 20.0], [-200.0, 100.0, 0.0]]";

    fn roads() -> Arc<Flat> {
        let world = FlatWorld::new(FlatConfig::from_toml(ROADS).unwrap());
        let look = WorldLook::default();
        Arc::new(Flat { world, look })
    }

    #[test]
    fn a_road_is_chosen_where_it_is_and_then_its_points() {
        let flat = roads();
        let mut course = Course::default();
        let under = |course: &Course, x, z| {
            let there = course.under(&flat, at(x, z), 2.0);
            there.map(|(thing, _)| thing)
        };
        assert_eq!(under(&course, 50.0, 4.0), Some(Thing::Road(0)));
        assert_eq!(under(&course, -250.0, 1.0), Some(Thing::Road(1)));
        // Beside the edge, 4 m from the middle: from far away a thin road is taken more easily.
        assert_eq!(under(&course, -250.0, 5.0), None);
        let far = course.under(&flat, at(-250.0, 9.0), 6.0);
        assert_eq!(far.map(|(thing, _)| thing), Some(Thing::Road(1)));
        // In the corner that the bend cuts.
        assert_eq!(under(&course, 100.0, 80.0), None);
        course.chosen = Some(Thing::Road(0));
        assert_eq!(under(&course, 100.0, 80.0), Some(Thing::Bend(0, 2)));
        assert_eq!(under(&course, -200.0, 0.0), None, "that of the other");
        course.chosen = Some(Thing::Bend(1, 0));
        assert_eq!(under(&course, -200.0, 1.0), Some(Thing::Bend(1, 1)));

        let world = flat.world.config();
        assert_eq!(name(world, Thing::Road(1)), "road 2, gravel");
        assert_eq!(name(world, Thing::Bend(1, 0)), "point 1, an end");
        assert_eq!(name(world, Thing::Bend(0, 2)), "point 3, radius 30 m");
        for thing in [Thing::Road(1), Thing::Bend(1, 2)] {
            assert!(thing.is_in(world));
            assert_eq!(Thing::at(&thing.whole().path()), Some(Thing::Road(1)));
        }
        assert!(!Thing::Bend(1, 3).is_in(world) && !Thing::Road(2).is_in(world));
    }

    #[test]
    fn a_bend_is_dragged_as_far_as_it_fits() {
        let mut course = Course::default();
        let flat = roads();
        assert!(course.take(&flat, at(50.0, 0.0), 2.0, false).is_none());
        course.chosen = Some(Thing::Road(0));
        let from = at(100.5, 80.0);
        let drag = course.take(&flat, from, 2.0, false).expect("a point");
        assert_eq!(course.chosen, Some(Thing::Bend(0, 2)));
        let to = from + at(20.2, 9.9);
        let new = written([120.0, 90.0, 30.0]);
        assert_eq!(drag.changes(to), [(Thing::Bend(0, 2).path(), new)]);
        assert_eq!(drag.refusal(to), None);
        // Too near the bend before it.
        let why = drag.refusal(at(100.0, 30.0)).expect("no room");
        assert!(why.contains("between them"), "{why}");

        // All of it, by its asphalt, up to the end of the world.
        let drag = course.take(&flat, at(50.0, 2.0), 2.0, false).unwrap();
        assert_eq!(drag.thing, Thing::Road(0));
        assert_eq!(drag.refusal(at(9000.0, 12.0)), None);
        let all = drag.changes(at(9000.0, 12.0));
        assert_eq!(all.len(), 4);
        assert_eq!(all[0].1, written([2400.0, 10.0, 20.0]));
        assert_eq!(all[2].1, written([2500.0, 90.0, 30.0]));
    }

    #[test]
    fn the_mouse_moves_a_bend_and_nothing_is_written_where_it_does_not_fit() {
        let ctx = egui::Context::default();
        let flat = roads();
        let mut course = Course::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 700.0));
        let frame = |course: &mut Course, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let mut changes = Vec::new();
            ctx.run_ui(input, |ui| changes = course.show(ui, &flat))
                .textures_delta
                .clear();
            changes
        };
        frame(&mut course, Vec::new());
        // It fills the window but for a margin, which does not matter over these distances.
        let view = course.view.unwrap();
        let shown = |x, z| view.shown(screen, at(x, z));
        let to = |pos| vec![egui::Event::PointerMoved(pos)];
        let button = |pos, pressed| {
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }]
        };
        for (place, thing) in [
            (shown(50.0, 0.0), Thing::Road(0)),
            (shown(100.0, 80.0), Thing::Bend(0, 2)),
        ] {
            frame(&mut course, to(place));
            frame(&mut course, button(place, true));
            assert!(frame(&mut course, button(place, false)).is_empty());
            assert_eq!(course.chosen, Some(thing));
        }
        let point = shown(100.0, 80.0);
        frame(&mut course, button(point, true));
        let moved = frame(&mut course, to(shown(130.0, 110.0)));
        assert_eq!(moved.len(), 1);
        assert_eq!(moved[0].0, Thing::Bend(0, 2).path());
        assert!(frame(&mut course, to(shown(100.0, 20.0))).is_empty());
        frame(&mut course, button(shown(100.0, 20.0), false));
        assert_eq!(course.chosen, Some(Thing::Bend(0, 2)));
    }

    #[test]
    fn a_new_point_leaves_the_road_as_it_was() {
        let flat = roads();
        let world = flat.world.config();
        for (i, old) in world.roads.iter().enumerate() {
            for k in 0..old.points.len() {
                let (point, changes) = another(world, i, k).expect("there is room");
                let numbers = |value: &Value| -> [f64; 3] {
                    let list = value.as_array().unwrap();
                    std::array::from_fn(|n| list[n].as_float().unwrap())
                };
                let mut new = old.clone();
                for (path, value) in &changes {
                    assert_eq!(*path, Thing::Bend(i, k).path());
                    new.points[k] = numbers(value);
                }
                new.points.insert(k + 1, numbers(&point));
                let [was, now] = [old, &new].map(|road| Road::new(road).unwrap().length());
                let end = !old.closed && k + 1 == old.points.len();
                let longer = if end { FURTHER } else { 0.0 };
                assert!((now - was - longer).abs() < 1e-3, "{i} {k}: {was} {now}");
                // It can be moved at once.
                new.points[k + 1][0] += 5.0;
                new.points[k + 1][1] += 5.0;
                Road::new(&new).unwrap();
            }
        }
    }

    #[test]
    fn all_the_roads_are_seen_when_a_world_is_opened() {
        let without = whole(flat().world.config(), 0.8);
        assert_eq!((without.across, without.centre), (ACROSS, at(0.0, -45.0)));
        for shape in [0.3, 0.8, 2.0] {
            let view = whole(roads().world.config(), shape);
            let half = at(view.across, view.across * shape) / 2.0;
            for corner in [at(-304.0, 0.0), at(105.0, 105.0), at(0.0, -5.0)] {
                assert!(
                    (corner - view.centre).abs().cmple(half).all(),
                    "{corner} {view:?}"
                );
            }
        }
    }
}
