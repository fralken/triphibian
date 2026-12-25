//! Draws the world of a seed seen from above, as a PPM image.
//!
//! ```text
//! cargo run -p triphibian-environment --example map -- 42 map.ppm [side in km] [world file]
//! ```
//!
//! North (-z) is up. Airstrips are black and the start is marked in red.

use std::io::Write;

use triphibian_environment::{EndlessWorld, Environment, SurfaceKind, WorldConfig};

const PIXELS: usize = 1000;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let seed: u64 = args.next().as_deref().unwrap_or("42").parse()?;
    let path = args.next().unwrap_or_else(|| "map.ppm".into());
    let side: f64 = args.next().as_deref().unwrap_or("20").parse::<f64>()? * 1000.0;

    let config = match args.next() {
        Some(file) => WorldConfig::from_toml(&std::fs::read_to_string(&file)?)
            .map_err(|error| format!("{file}: {error}"))?,
        None => WorldConfig::default(),
    };

    let world = EndlessWorld::from_config(seed, &config);
    let start = world.start();
    let pixel = side / PIXELS as f64;
    let mut out = std::io::BufWriter::new(std::fs::File::create(&path)?);
    writeln!(out, "P6 {PIXELS} {PIXELS} 255")?;
    for row in 0..PIXELS {
        for column in 0..PIXELS {
            let x = start.x + (column as f64 - PIXELS as f64 / 2.0) * pixel;
            let z = start.z + (row as f64 - PIXELS as f64 / 2.0) * pixel;
            let height = world.height(x, z);
            // Light from the north-west shows the relief.
            let lean = height - world.height(x - pixel, z - pixel);
            let shade = (1.0 + 0.7 * lean / pixel).clamp(0.55, 1.45);
            let mut colour = match world.surface(x, z).kind {
                _ if height < 0.0 => [30.0, 80.0 + height, 150.0 + 1.5 * height],
                SurfaceKind::Asphalt => [0.0, 0.0, 0.0],
                SurfaceKind::Sand => [205.0, 185.0, 130.0],
                SurfaceKind::Gravel => [145.0, 135.0, 115.0],
                SurfaceKind::Rock => [120.0, 115.0, 110.0],
                SurfaceKind::Snow => [240.0, 242.0, 248.0],
                _ => [80.0, 125.0 + 0.2 * height, 55.0],
            };
            if height >= 0.0 {
                colour = colour.map(|c| c * shade);
            }
            if (x - start.x).hypot(z - start.z) < 8.0 * pixel.max(6.0) {
                colour = [230.0, 30.0, 30.0];
            }
            out.write_all(&colour.map(|c| c.clamp(0.0, 255.0) as u8))?;
        }
    }
    println!("{path}: {} km a side, seed {seed}", side / 1000.0);
    println!(
        "the start, at the centre, is at {:.0},{:.0}; each pixel is {pixel} m",
        start.x, start.z
    );
    Ok(())
}
