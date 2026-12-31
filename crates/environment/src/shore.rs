//! The nearest place that will do: dry land for a vehicle on wheels, open water for a boat.
//!
//! The world has no map to look things up in, so the search tries places on rings around the
//! point asked about, closest ring first. It reads nothing but the world, so the same question
//! always gets the same answer.

use std::f64::consts::{PI, TAU};

use crate::{Environment, Start};

/// The first ring and the closest spacing of places, in metres.
const SPACING: f64 = 8.0;
/// Far rings are spaced by this share of their radius, and places along them likewise.
const COARSENING: f64 = 0.05;
/// The search gives up beyond this distance, in metres.
const REACH: f64 = 30_000.0;

/// Dry land stands this high above the highest water, in metres.
const DRY_HEIGHT: f64 = 1.5;
/// Dry land is also dry this far around, in metres.
const DRY_MARGIN: f64 = 5.0;
/// The steepest dry land: the tangent of 10 degrees.
const DRY_SLOPE: f64 = 0.176;

/// Open water is this deep, in metres.
pub(crate) const OPEN_DEPTH: f64 = 4.0;
/// Open water is also that deep this far around, in metres.
const OPEN_MARGIN: f64 = 15.0;

/// The place nearest to (x, z) that `accept` takes: the point itself, or else the first one found
/// on the rings around it. `None` if there is none within 30 km.
pub fn nearest(x: f64, z: f64, accept: impl Fn(f64, f64) -> bool) -> Option<(f64, f64)> {
    if accept(x, z) {
        return Some((x, z));
    }
    let mut radius = SPACING;
    while radius <= REACH {
        let spacing = (radius * COARSENING).max(SPACING);
        let count = (TAU * radius / spacing).ceil();
        for i in 0..count as u32 {
            let angle = TAU * f64::from(i) / count;
            let place = (x + radius * libm::cos(angle), z + radius * libm::sin(angle));
            if accept(place.0, place.1) {
                return Some(place);
            }
        }
        radius += spacing;
    }
    None
}

/// The four places `distance` metres to the east, west, south and north of (x, z).
fn around(x: f64, z: f64, distance: f64) -> [(f64, f64); 4] {
    [
        (x + distance, z),
        (x - distance, z),
        (x, z + distance),
        (x, z - distance),
    ]
}

/// Whether a vehicle on wheels can be put down at (x, z).
fn is_dry_land(world: &(impl Environment + ?Sized), x: f64, z: f64) -> bool {
    let lowest = world.highest_water() + DRY_HEIGHT;
    if world.height(x, z) <= lowest
        || around(x, z, DRY_MARGIN)
            .iter()
            .any(|&(x, z)| world.height(x, z) <= lowest)
    {
        return false;
    }
    let [east, west, south, north] = around(x, z, 2.0).map(|(x, z)| world.height(x, z));
    let (across, down) = ((east - west) / 4.0, (south - north) / 4.0);
    across * across + down * down < DRY_SLOPE * DRY_SLOPE
}

/// Whether a boat can be put down at (x, z).
fn is_open_water(world: &(impl Environment + ?Sized), x: f64, z: f64) -> bool {
    let highest_bed = world.highest_water() - OPEN_DEPTH;
    world.height(x, z) <= highest_bed
        && around(x, z, OPEN_MARGIN)
            .iter()
            .all(|&(x, z)| world.height(x, z) <= highest_bed)
}

/// The heading that points away from the places around (x, z) that `avoid` picks, in radians to
/// the left of -z. With none of them near, or as many on every side, it is the way from `from` to
/// (x, z).
fn heading_away(x: f64, z: f64, from: (f64, f64), avoid: impl Fn(f64, f64) -> bool) -> f64 {
    const DIRECTIONS: u32 = 16;
    let (mut towards_x, mut towards_z) = (0.0, 0.0);
    for distance in [20.0, 50.0, 100.0] {
        for i in 0..DIRECTIONS {
            let angle = PI * 2.0 * f64::from(i) / f64::from(DIRECTIONS);
            let (dx, dz) = (libm::cos(angle), libm::sin(angle));
            if avoid(x + distance * dx, z + distance * dz) {
                towards_x += dx;
                towards_z += dz;
            }
        }
    }
    let (mut ahead_x, mut ahead_z) = (-towards_x, -towards_z);
    if ahead_x.abs() + ahead_z.abs() < 1e-6 {
        (ahead_x, ahead_z) = (x - from.0, z - from.1);
    }
    if ahead_x == 0.0 && ahead_z == 0.0 {
        return 0.0;
    }
    libm::atan2(-ahead_x, -ahead_z)
}

/// The nearest dry, gently sloping land to (x, z), heading away from the water. A point that
/// already is such land is returned as it is.
pub fn dry_land(world: &(impl Environment + ?Sized), x: f64, z: f64) -> Option<Start> {
    let (px, pz) = nearest(x, z, |x, z| is_dry_land(world, x, z))?;
    let water = world.highest_water();
    let yaw = heading_away(px, pz, (x, z), |x, z| world.height(x, z) < water);
    Some(Start { x: px, z: pz, yaw })
}

/// The nearest water deep enough for a boat to (x, z), heading away from the land. A point that
/// already is such water is returned as it is.
pub fn open_water(world: &(impl Environment + ?Sized), x: f64, z: f64) -> Option<Start> {
    let (px, pz) = nearest(x, z, |x, z| is_open_water(world, x, z))?;
    let water = world.highest_water();
    let yaw = heading_away(px, pz, (x, z), |x, z| world.height(x, z) >= water);
    Some(Start { x: px, z: pz, yaw })
}

#[cfg(test)]
mod tests {
    use glam::DVec3;

    use super::*;
    use crate::{EndlessWorld, Fluid, PlaneWorld, Surface, SurfaceKind};

    /// A straight coast along z: the ground rises towards +x, with the sea below zero.
    struct Coast {
        gradient: f64,
    }

    impl Environment for Coast {
        fn height(&self, x: f64, _z: f64) -> f64 {
            self.gradient * x
        }

        fn surface(&self, _x: f64, _z: f64) -> Surface {
            Surface {
                friction: 0.6,
                kind: SurfaceKind::Sand,
            }
        }

        fn water_level(&self, x: f64, z: f64, _time: f64) -> Option<f64> {
            (self.height(x, z) < 0.0).then_some(0.0)
        }

        fn highest_water(&self) -> f64 {
            0.0
        }

        fn fluid(&self, _point: DVec3, _time: f64) -> Fluid {
            Fluid::STILL_AIR
        }
    }

    #[test]
    fn land_is_the_first_dry_ground_and_faces_inland() {
        // 1.5 m above the sea 5 m short of the point: from x = 20 on.
        let found = dry_land(&Coast { gradient: 0.1 }, -100.0, 30.0).unwrap();
        assert!(found.x > 20.0 && found.x < 35.0, "{found:?}");
        // Inland is +x, which is a quarter turn to the right of -z.
        assert!((found.yaw + PI / 2.0).abs() < 0.1, "{found:?}");
    }

    #[test]
    fn open_water_is_deep_and_faces_out_to_sea() {
        // 4 m deep 15 m short of the point: from x = -55 on.
        let found = open_water(&Coast { gradient: 0.1 }, 100.0, 30.0).unwrap();
        assert!(found.x <= -55.0 && found.x > -70.0, "{found:?}");
        assert!((found.yaw - PI / 2.0).abs() < 0.1, "{found:?}");
    }

    #[test]
    fn a_place_that_already_does_is_kept() {
        let coast = Coast { gradient: 0.1 };
        let land = dry_land(&coast, 500.0, -7.0).unwrap();
        assert_eq!((land.x, land.z, land.yaw), (500.0, -7.0, 0.0));
        let water = open_water(&coast, -500.0, -7.0).unwrap();
        assert_eq!((water.x, water.z), (-500.0, -7.0));
    }

    #[test]
    fn too_steep_a_coast_is_no_place_to_land() {
        assert_eq!(dry_land(&Coast { gradient: 0.3 }, -100.0, 0.0), None);
    }

    #[test]
    fn a_world_without_water_is_all_land() {
        let world = PlaneWorld::flat(Coast { gradient: 0.0 }.surface(0.0, 0.0));
        assert!(dry_land(&world, 3.0, 4.0).is_some_and(|at| (at.x, at.z) == (3.0, 4.0)));
        assert_eq!(open_water(&world, 3.0, 4.0), None);
    }

    #[test]
    fn a_boat_and_a_car_find_their_places_in_the_worlds_of_several_seeds() {
        for seed in [1, 2, 3, 42, 77, 1000, 31_415, u64::MAX] {
            let world = EndlessWorld::new(seed);
            let start = world.start();
            let sea = open_water(&world, start.x, start.z).expect("a sea");
            assert!(is_open_water(&world, sea.x, sea.z), "seed {seed}: {sea:?}");
            assert_eq!(open_water(&world, start.x, start.z), Some(sea));

            let land = dry_land(&world, sea.x, sea.z).expect("a shore");
            assert!(is_dry_land(&world, land.x, land.z), "seed {seed}: {land:?}");
            assert_eq!(dry_land(&world, sea.x, sea.z), Some(land));
            println!(
                "seed {seed}: sea {:.0} m from the start, land {:.0} m from there",
                libm::hypot(sea.x - start.x, sea.z - start.z),
                libm::hypot(land.x - sea.x, land.z - sea.z),
            );
        }
    }
}
