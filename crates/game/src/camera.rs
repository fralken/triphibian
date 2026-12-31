//! A camera that follows behind the vehicle: low and close for a car, higher and farther for an
//! aircraft, which also turns and climbs.

use std::f32::consts::TAU;

use bevy::ecs::system::SystemParam;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::{pbr::DistanceFog, pbr::FogFalloff, prelude::*};
use triphibian_sim::DVec3;

use crate::files::vehicle_look::{CameraLook, VehicleLook};
use crate::menu::menu_closed;
use crate::physics::{Physics, gather_events};
use crate::scene::{Origin, OriginMoved, Scene};
use crate::session::{Kept, NewSession};
use crate::world::terrain::reach;

/// How quickly the camera catches up, per second.
const STIFFNESS: f32 = 6.0;
/// How quickly the camera turns to the nose of an aircraft, and levels its horizon, per second.
const SWING: f32 = 2.5;
const LEVEL: f32 = 1.5;
/// How quickly the camera of a car follows the slope the car is on, per second, and the steepest
/// slope it follows, in radians. A car bounces on its springs: the camera does not.
const INCLINE: f32 = 3.0;
const STEEPEST: f32 = 0.7;
/// Looking round: radians turned for each pixel of the mouse and each second of a full stick, the
/// zoom for each line of the wheel and each second of the D-pad (as a power of e), how quickly the
/// view follows, and how far in and out it goes.
const DRAG: f32 = 0.006;
const STICK: f32 = 2.2;
const WHEEL: f32 = 0.1;
const PAD_ZOOM: f32 = 1.2;
const CATCH_UP: f32 = 12.0;
const ZOOM: (f32, f32) = (0.35, 5.0);
/// Lowest and highest angle of the camera over the horizon of the vehicle, in radians.
const ELEVATION: (f32, f32) = (-0.25, 1.45);
/// Shaking of the view, as the angle it swings through in radians: with the wing fully stalled, and
/// at the hardest blow.
const BUFFET: f32 = 0.012;
const BLOW: f32 = 0.025;
/// The jolt from which a blow shakes the view and the one that shakes it most, in g. Waves
/// under a boat and a pull on the stick stay below the first; a wall at 3 m/s gives about 6.
const FELT: f64 = 2.0;
const HARDEST: f64 = 20.0;
/// How long the shaking of a blow takes to die, in seconds.
const DYING: f32 = 0.25;

/// Height above the sea that hardly any ground rises above, in metres.
const HIGHEST: f64 = 1000.0;
/// The haze ends within this distance, in metres, however high the camera is: before the dome of the
/// sky.
const THICK: f64 = 17_000.0;

/// The camera is in place for this frame: whatever is drawn around it runs after this.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CameraPlaced;

/// Back to the chase view, for another session.
pub fn forget(world: &mut World) {
    world.insert_resource(Orbit::default());
}

pub struct CameraPlugin {
    /// Smoothing of the edges.
    pub msaa: Msaa,
}

#[derive(Resource)]
struct Smoothing(Msaa);

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Smoothing(self.msaa))
            .init_resource::<Orbit>()
            .add_systems(NewSession, spawn)
            .add_systems(Update, look_round.run_if(menu_closed).before(CameraPlaced))
            .add_systems(Update, clear_up.after(CameraPlaced))
            .add_systems(
                Update,
                (
                    follow.run_if(|physics: Res<Physics>| !physics.is_plane()),
                    follow_plane.run_if(|physics: Res<Physics>| physics.is_plane()),
                    shake.after(follow).after(follow_plane),
                )
                    .in_set(CameraPlaced)
                    .after(gather_events),
            );
    }
}

/// Where the camera is relative to the chase view, as the user looks round: turned about the
/// vehicle, raised or lowered, and nearer or farther. `shown` follows `wanted`.
#[derive(Resource)]
struct Orbit {
    wanted: Vec3,
    shown: Vec3,
}

impl Default for Orbit {
    fn default() -> Self {
        Self {
            wanted: Orbit::HOME,
            shown: Orbit::HOME,
        }
    }
}

impl Orbit {
    /// The chase view: no turn, no tilt, the usual distance.
    const HOME: Vec3 = Vec3::new(0.0, 0.0, 1.0);

    fn yaw(&self) -> f32 {
        self.shown.x
    }
    fn pitch(&self) -> f32 {
        self.shown.y
    }
    fn zoom(&self) -> f32 {
        self.shown.z
    }

    /// How far the view is from the chase view, from 0 to 1: how much of the view is looking at
    /// the vehicle and how much ahead of it.
    fn away(&self) -> f32 {
        ((1.0 - self.yaw().cos()) * 2.0 + self.pitch().abs() * 3.0 + (self.zoom() - 1.0).abs())
            .clamp(0.0, 1.0)
    }
}

/// The mouse (a button held, left or right, and the wheel), and the right stick of a gamepad while
/// its right bumper is held, turn the camera round the vehicle. The wheel, which a touchpad gives
/// with two fingers, and the D-pad zoom. `C`, or a click of the right stick, brings it back to the
/// chase view.
fn look_round(
    mut orbit: ResMut<Orbit>,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    gamepads: Query<&Gamepad>,
) {
    let dt = time.delta_secs();
    let mut turn = Vec2::ZERO;
    // Either button, so that a touchpad, where the right one is awkward to hold, can do it too.
    if buttons.any_pressed([MouseButton::Left, MouseButton::Right]) {
        // Dragging right moves the view round to the left, as if the scene were held.
        turn += Vec2::new(-motion.delta.x, motion.delta.y) * DRAG;
    }
    let lines = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / 40.0,
    };
    let mut zoom = (-lines * WHEEL).exp();
    let mut home = keys.just_pressed(KeyCode::KeyC);
    for pad in &gamepads {
        if pad.pressed(GamepadButton::RightTrigger) {
            let axis = |input: GamepadAxis| pad.get(input).unwrap_or(0.0);
            turn += Vec2::new(
                -axis(GamepadAxis::RightStickX),
                -axis(GamepadAxis::RightStickY),
            ) * STICK
                * dt;
        }
        // Up brings the camera closer, down takes it away.
        let back = f32::from(pad.pressed(GamepadButton::DPadDown))
            - f32::from(pad.pressed(GamepadButton::DPadUp));
        zoom *= (back * PAD_ZOOM * dt).exp();
        home |= pad.just_pressed(GamepadButton::RightThumb);
    }
    let was = orbit.wanted;
    orbit.wanted = if home {
        // The nearest way round to the chase view.
        Vec3::new((was.x / TAU).round() * TAU, 0.0, 1.0)
    } else {
        orbit.wanted + Vec3::new(turn.x, turn.y, 0.0) + Vec3::Z * (orbit.wanted.z * (zoom - 1.0))
    };
    zoom = orbit.wanted.z;
    orbit.wanted.z = zoom.clamp(ZOOM.0, ZOOM.1);
    orbit.wanted.y = orbit.wanted.y.clamp(-1.0, 1.5);
    let blend = 1.0 - (-CATCH_UP * dt).exp();
    let (wanted, shown) = (orbit.wanted, orbit.shown);
    orbit.shown = shown + (wanted - shown) * blend;
}

/// The offset of the camera from the vehicle, `offset` in the chase view, as it is after looking
/// round: turned by `yaw` about `up`, tilted by `pitch` over the horizon of the vehicle (which
/// `up` is the pole of) but never below or above `ELEVATION`, and `zoom` times as far.
fn orbited(offset: Vec3, up: Vec3, yaw: f32, pitch: f32, zoom: f32) -> Vec3 {
    let up = up.normalize_or(Vec3::Y);
    let (high, flat) = (offset.dot(up), offset - up * offset.dot(up));
    let length = offset.length();
    if length < 1e-4 {
        return offset;
    }
    let level = Quat::from_axis_angle(up, yaw) * flat.normalize_or_zero();
    let elevation = ((high / length).asin() + pitch).clamp(ELEVATION.0, ELEVATION.1);
    (level * elevation.cos() + up * elevation.sin()) * length * zoom
}

/// Where the camera looks: ahead of the vehicle in the chase view, at the vehicle itself as it is
/// looked at from round it.
fn aim(chase: Vec3, centre: Vec3, orbit: &Orbit) -> Vec3 {
    chase.lerp(centre, orbit.away())
}

/// The frame a car is chased in: along its heading tilted up or down by the slope it is on,
/// with the matching up. Returns (ahead, up).
fn tilted(heading: Vec3, slope: f32) -> (Vec3, Vec3) {
    let (sin, cos) = slope.sin_cos();
    (heading * cos + Vec3::Y * sin, Vec3::Y * cos - heading * sin)
}

/// The haze, which hides where the drawn ground ends, for an eye at a height above the sea. Its
/// colour follows the sky. High up it is thinner, as more ground is drawn, and looking down one
/// still sees it.
fn haze(scene: &Scene, flies: bool, height: f64) -> FogFalloff {
    let (start, end) = match scene {
        Scene::Endless(_) => {
            let ground = reach(height);
            // The ground at the end of what is drawn is this far below, or more.
            let end = ground.hypot((height - HIGHEST).max(0.0)).min(THICK);
            let start = if flies { 1500.0 } else { 400.0 };
            (start * end / reach(0.0), end)
        }
        Scene::Flat(world) if world.waves().is_some() => (300.0, 2500.0),
        Scene::Flat(_) => (150.0, 900.0),
    };
    FogFalloff::Linear {
        start: start as f32,
        end: end as f32,
    }
}

/// Keeps the haze right for the height of the camera.
fn clear_up(
    scene: Res<Scene>,
    physics: Res<Physics>,
    origin: Res<Origin>,
    camera: Single<(&Transform, &mut DistanceFog)>,
) {
    let (eye, mut fog) = camera.into_inner();
    let height = origin.0.y + f64::from(eye.translation.y);
    fog.falloff = haze(&scene, physics.flies(), height);
}

fn spawn(
    mut commands: Commands,
    scene: Res<Scene>,
    physics: Res<Physics>,
    origin: Res<Origin>,
    smoothing: Res<Smoothing>,
    look: Res<VehicleLook>,
) {
    let (car, rotation) = physics.drawn_pose(&origin, 1.0);
    let height = origin.0.y + f64::from(car.y);
    let CameraLook { behind, above, .. } = look.camera;
    commands.spawn((
        Camera3d::default(),
        smoothing.0,
        Projection::Perspective(PerspectiveProjection {
            far: 20_000.0,
            ..default()
        }),
        DistanceFog {
            falloff: haze(&scene, physics.flies(), height),
            ..default()
        },
        Transform::from_translation(car + rotation * Vec3::new(0.0, above, behind)),
    ));
}

/// What both chase cameras read: the vehicle's pose and where the viewer has turned the camera.
#[derive(SystemParam)]
struct Watched<'w> {
    physics: Res<'w, Physics>,
    fixed: Res<'w, Time<Fixed>>,
    origin: Res<'w, Origin>,
    orbit: Res<'w, Orbit>,
    look: Res<'w, VehicleLook>,
}

/// Keeps the camera above the ground, however steep it is behind the vehicle.
fn above_ground(camera: &mut Transform, physics: &Physics, origin: &Origin) {
    let eye = origin.0 + camera.translation.as_dvec3();
    let world = physics.sim.environment();
    let ground = world.height(eye.x, eye.z);
    // Over water the floor is the surface of the waves.
    let level = world.water_level(eye.x, eye.z, physics.sim.time());
    let ground = level.map_or(ground, |level| ground.max(level));
    let floor = origin.drawn(DVec3::new(eye.x, ground + 0.8, eye.z)).y;
    camera.translation.y = camera.translation.y.max(floor);
}

/// Chases an aircraft along its nose, whatever the pitch. The horizon stays level, except in a
/// loop, where the camera goes over the top with the aircraft.
fn follow_plane(
    watched: Watched,
    time: Res<Time>,
    mut moved: MessageReader<OriginMoved>,
    mut camera: Single<&mut Transform, With<Camera3d>>,
    mut chase: Kept<Option<(Vec3, Vec3)>>,
) {
    let Watched {
        physics,
        fixed,
        origin,
        orbit,
        look,
    } = watched;
    for shift in moved.read() {
        camera.translation += shift.0;
    }
    let (position, rotation) = physics.drawn_pose(&origin, fixed.overstep_fraction());
    let nose = rotation * Vec3::NEG_Z;
    let top = rotation * Vec3::Y;
    let (mut ahead, mut up) = chase.get().unwrap_or((nose, top));
    let dt = time.delta_secs();
    ahead = ahead.rotate_towards(
        nose,
        ahead.angle_between(nose) * (1.0 - (-SWING * dt).exp()),
    );
    // Carried along with the direction, so that it does not flip when the nose goes through the
    // vertical.
    up = (up - ahead * up.dot(ahead)).normalize_or(top);
    let level = Vec3::Y - ahead * ahead.y;
    if level.length() > 0.25 && (up.y > 0.0 || top.y > 0.3) {
        let level = level.normalize();
        let angle = up.cross(level).dot(ahead).atan2(up.dot(level));
        up = Quat::from_axis_angle(ahead, angle * (1.0 - (-LEVEL * dt).exp())) * up;
    }
    *chase.get() = Some((ahead, up));

    let offset = orbited(
        up * look.camera.above - ahead * look.camera.behind,
        up,
        orbit.yaw(),
        orbit.pitch(),
        orbit.zoom(),
    );
    camera.translation = position + offset;
    above_ground(&mut camera, &physics, &origin);
    let target = aim(
        position + ahead * 2.0 + up * 0.3,
        position + up * 0.3,
        &orbit,
    );
    camera.look_at(target, up);
}

/// How hard a jolt of so many g shakes the view, from 0 to 1. The root keeps a light blow from
/// going unseen next to a crash.
fn blow(jolt: f64) -> f32 {
    ((jolt - FELT) / (HARDEST - FELT)).clamp(0.0, 1.0).sqrt() as f32
}

/// Shakes the view while the wing is stalled, and for a moment after a blow, whatever the vehicle.
/// Only the direction changes: the camera is placed anew from the vehicle in every frame, so
/// nothing of this is left in the next.
fn shake(
    physics: Res<Physics>,
    time: Res<Time>,
    mut camera: Single<&mut Transform, With<Camera3d>>,
    mut blown: Kept<f32>,
) {
    let blown = blown.get();
    *blown = (*blown * (-time.delta_secs() / DYING).exp()).max(blow(physics.jolt));
    let stall = if physics.is_plane() {
        physics.flight().stall as f32
    } else {
        0.0
    };
    let amount = (BUFFET * stall).max(BLOW * *blown);
    let t = time.elapsed_secs();
    camera.rotate_local(Quat::from_euler(
        EulerRot::YXZ,
        amount * (t * 61.0).sin(),
        amount * (t * 83.0 + 1.0).sin(),
        0.0,
    ));
}

fn follow(
    watched: Watched,
    time: Res<Time>,
    mut moved: MessageReader<OriginMoved>,
    mut camera: Single<&mut Transform, With<Camera3d>>,
    mut heading: Kept<Option<(Vec3, f32)>>,
) {
    let Watched {
        physics,
        fixed,
        origin,
        orbit,
        look,
    } = watched;
    for shift in moved.read() {
        camera.translation += shift.0;
    }
    let (position, rotation) = physics.drawn_pose(&origin, fixed.overstep_fraction());
    let nose = (rotation * Vec3::NEG_Z).with_y(0.0).normalize_or_zero();
    let blend = 1.0 - (-STIFFNESS * time.delta_secs()).exp();
    // The direction is smoothed by itself, so that the camera swings round a spinning car
    // instead of cutting through it.
    let (previous, slope) = heading.get().unwrap_or((
        if nose == Vec3::ZERO {
            Vec3::NEG_Z
        } else {
            nose
        },
        0.0,
    ));
    let turned = previous.rotate_towards(
        if nose == Vec3::ZERO { previous } else { nose },
        previous.angle_between(nose) * blend,
    );
    // The camera takes the slope the car is on, so that on a hill it looks down on the car as it
    // does on the flat, and not up at it or along the road. Roll is not followed.
    let incline = (rotation * Vec3::NEG_Z).y.clamp(-1.0, 1.0).asin();
    // Afloat it does not, or the view would nod with every wave.
    let CameraLook {
        behind,
        above,
        follow_slope,
    } = look.camera;
    let incline = if follow_slope && !physics.by_outboard() {
        incline
    } else {
        0.0
    };
    let slope = slope
        + (incline.clamp(-STEEPEST, STEEPEST) - slope)
            * (1.0 - (-INCLINE * time.delta_secs()).exp());
    *heading.get() = Some((turned, slope));
    let (ahead, up) = tilted(turned, slope);

    let offset = orbited(
        up * above - ahead * behind,
        up,
        orbit.yaw(),
        orbit.pitch(),
        orbit.zoom(),
    );
    let wanted = position + offset;
    let jumped = camera.translation.distance(wanted) > 30.0;
    camera.translation = if jumped {
        wanted
    } else {
        // Along the ground the camera keeps up exactly; only height and direction lag.
        let height = camera.translation.y + (wanted.y - camera.translation.y) * blend;
        wanted.with_y(height)
    };
    above_ground(&mut camera, &physics, &origin);
    let target = aim(
        position + ahead * 1.5 + up * 0.6,
        position + up * 0.3,
        &orbit,
    );
    camera.look_at(target, Vec3::Y);
}

#[cfg(test)]
mod tests {
    use triphibian_sim::EndlessWorld;

    use super::*;

    const OFFSET: Vec3 = Vec3::new(0.0, 2.8, 7.5);

    /// Runs `look_round` for one frame of a tenth of a second, after `setup` has put inputs in the
    /// world, and returns where the view wants to be.
    fn looked_round(setup: impl FnOnce(&mut World)) -> Vec3 {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_millis(100),
            ))
            .init_resource::<Orbit>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<AccumulatedMouseMotion>()
            .init_resource::<AccumulatedMouseScroll>()
            .add_systems(Update, look_round);
        // The first frame has no length of its own.
        app.update();
        setup(app.world_mut());
        app.update();
        app.world().resource::<Orbit>().wanted
    }

    #[test]
    fn a_blow_shakes_the_view_only_when_it_is_felt_and_no_more_than_so_much() {
        assert_eq!(blow(0.0), 0.0);
        assert_eq!(blow(FELT), 0.0);
        assert!(blow(4.0) > 0.2 && blow(4.0) < blow(8.0));
        assert_eq!(blow(100.0), 1.0);
    }

    fn dragged(button: Option<MouseButton>) -> Vec3 {
        looked_round(|world| {
            if let Some(button) = button {
                world
                    .resource_mut::<ButtonInput<MouseButton>>()
                    .press(button);
            }
            world.resource_mut::<AccumulatedMouseMotion>().delta = Vec2::new(-100.0, 0.0);
        })
    }

    #[test]
    fn dragging_with_the_left_or_the_right_button_turns_the_view_but_moving_alone_does_not() {
        let expected = 100.0 * DRAG;
        for button in [MouseButton::Left, MouseButton::Right] {
            let wanted = dragged(Some(button));
            assert!((wanted.x - expected).abs() < 1e-4, "{button:?}: {wanted}");
        }
        assert_eq!(dragged(None), Orbit::HOME);
        assert_eq!(dragged(Some(MouseButton::Middle)), Orbit::HOME);
    }

    #[test]
    fn the_dpad_zooms_in_when_pushed_up_and_out_when_pushed_down() {
        let pushed = |button: Option<GamepadButton>| {
            looked_round(|world| {
                let mut pad = Gamepad::default();
                if let Some(button) = button {
                    pad.digital_mut().press(button);
                }
                world.spawn(pad);
            })
        };
        let step = (PAD_ZOOM * 0.1).exp();
        let closer = pushed(Some(GamepadButton::DPadUp));
        let farther = pushed(Some(GamepadButton::DPadDown));
        assert!((closer.z - 1.0 / step).abs() < 1e-4, "{closer}");
        assert!((farther.z - step).abs() < 1e-4, "{farther}");
        assert_eq!(pushed(None), Orbit::HOME);
        // Zooming does not turn the view.
        assert_eq!((closer.x, closer.y), (0.0, 0.0));
    }

    #[test]
    fn without_looking_round_the_camera_stays_where_the_chase_puts_it() {
        let moved = orbited(OFFSET, Vec3::Y, 0.0, 0.0, 1.0);
        assert!(moved.distance(OFFSET) < 1e-5, "{moved}");
    }

    #[test]
    fn a_quarter_turn_puts_the_camera_beside_the_vehicle_at_the_same_height_and_distance() {
        let moved = orbited(OFFSET, Vec3::Y, std::f32::consts::FRAC_PI_2, 0.0, 1.0);
        assert!((moved.y - OFFSET.y).abs() < 1e-4);
        assert!((moved.length() - OFFSET.length()).abs() < 1e-4);
        // Behind is +z, and a positive turn takes it to the right of the vehicle, +x.
        assert!(moved.x > 7.0 && moved.z.abs() < 1e-4, "{moved}");
    }

    #[test]
    fn tilting_goes_over_the_top_but_stops_short_of_it_and_never_goes_far_below() {
        let high = orbited(OFFSET, Vec3::Y, 0.0, 5.0, 1.0);
        assert!(high.y > 0.95 * OFFSET.length() && high.y < OFFSET.length());
        let low = orbited(OFFSET, Vec3::Y, 0.0, -5.0, 1.0);
        assert!(low.y < 0.0 && low.y > -0.3 * OFFSET.length());
    }

    #[test]
    fn the_wheel_changes_only_the_distance() {
        let moved = orbited(OFFSET, Vec3::Y, 0.0, 0.0, 2.0);
        assert!(moved.distance(OFFSET * 2.0) < 1e-4);
    }

    #[test]
    fn looking_round_works_about_the_up_of_an_aircraft_too() {
        // An aircraft rolled on its side: its up is horizontal.
        let up = Vec3::X;
        let offset = up * 4.5 + Vec3::Z * 17.0;
        let moved = orbited(offset, up, 1.0, 0.3, 1.0);
        assert!((moved.length() - offset.length()).abs() < 1e-3);
    }

    #[test]
    fn on_a_slope_the_car_is_chased_along_it_and_from_above_it() {
        let heading = Vec3::NEG_Z;
        let (ahead, up) = tilted(heading, 0.0);
        assert!(ahead.distance(heading) < 1e-6 && up.distance(Vec3::Y) < 1e-6);
        let (ahead, up) = tilted(heading, 0.3);
        assert!((ahead.length() - 1.0).abs() < 1e-5 && ahead.dot(up).abs() < 1e-5);
        // Uphill, ahead rises and up leans back, towards the camera.
        assert!(ahead.y > 0.29 && up.z > 0.0);
        let CameraLook { behind, above, .. } = CameraLook::default();
        let offset = up * above - ahead * behind;
        // Over the slope: its height above the plane of the road is the same as on the flat.
        assert!((offset.dot(up) - above).abs() < 1e-4);
    }

    #[test]
    fn the_haze_hides_the_end_of_the_ground_and_shows_what_is_below() {
        let world = Scene::Endless(std::sync::Arc::new(EndlessWorld::new(42)));
        let ends = |height: f64| match haze(&world, true, height) {
            FogFalloff::Linear { start, end } => (f64::from(start), f64::from(end)),
            _ => panic!("another haze"),
        };
        // Low down nothing depends on the height.
        assert_eq!(ends(0.0), (1500.0, 3500.0));
        assert_eq!(ends(700.0), (1500.0, 3500.0));
        let mut before = 0.0;
        for height in (0..12).map(|k| 1000.0 * f64::from(k)) {
            let (_, end) = ends(height);
            assert!(end >= before, "thicker at {height} m");
            before = end;
            // Ground as high as it gets, where the drawing stops.
            let edge = reach(height).hypot(height - HIGHEST);
            assert!(edge >= end - 1.0, "its end shows from {height} m");
            assert!(height < 0.95 * end, "nothing to see from {height} m");
        }
    }
}
