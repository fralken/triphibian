//! Engine, squeal, gravel, wind and the stall warning, synthesised as they play: there are no
//! sound files.

use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, Ordering},
};

use bevy::{
    audio::{AddAudioSource, ChannelCount, Decodable, SampleRate, Source},
    prelude::*,
    reflect::TypePath,
};
use triphibian_sim::VehicleConfig;

use crate::effects::is_loose;
use crate::physics::Physics;

const RATE: u32 = 44_100;
/// How long the engine note drops when the gearbox changes, in seconds.
const SHIFT: f32 = 0.14;
/// Notes a sliding tyre rings at, in Hz. Each wanders about its own pitch.
const SCREECH: [f32; 3] = [640.0, 930.0, 1410.0];
/// Where the exhaust rings, as pitch in Hz, sharpness and loudness. These are pitches that small
/// loudspeakers can play, unlike the firing rate of an idling engine.
const EXHAUST: [(f32, f32, f32); 3] = [(190.0, 3.0, 1.0), (430.0, 4.0, 0.8), (1050.0, 2.0, 0.4)];
/// The cylinders do not all fire alike, which gives an engine its burble.
const CYLINDERS: [f32; 4] = [1.0, 0.7, 0.9, 0.6];
/// What is left of the bang of a cylinder after one sample: it dies in a few milliseconds.
const DECAY: f32 = 0.992;
/// How hard the exhaust is driven at low revs, where the firings are few and far between.
const EXHAUST_GAIN: f32 = 32.0;
/// Pitch of the stall warning, in Hz, and how many times a second it sounds.
const WARNING_PITCH: f32 = 780.0;
const WARNING_RATE: f32 = 5.0;
/// Airspeed, in m/s, at which the wind is loudest.
const GALE: f32 = 70.0;
/// An aircraft engine turns slower than a car's, so its firings are brought up to a pitch that
/// small loudspeakers can play.
const AIRCRAFT_PITCH: f32 = 2.2;
/// An outboard turns a little faster than the engine of a car.
const BOAT_PITCH: f32 = 1.2;

pub struct VehicleAudioPlugin;

impl Plugin for VehicleAudioPlugin {
    fn build(&self, app: &mut App) {
        app.add_audio_source::<CarSound>()
            .add_systems(Startup, start)
            .add_systems(Update, listen);
    }
}

/// A number shared with the audio thread.
#[derive(Default)]
struct Shared(AtomicU32);

impl Shared {
    fn set(&self, value: f32) {
        self.0.store(value.to_bits(), Ordering::Relaxed);
    }

    fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
}

#[derive(Default)]
struct Dials {
    rpm: Shared,
    throttle: Shared,
    squeal: Shared,
    gravel: Shared,
    gear: Shared,
    /// Speed of the air past the aircraft, in m/s.
    airspeed: Shared,
    /// 1 while the stall warning sounds.
    warning: Shared,
    muted: AtomicBool,
}

#[derive(Asset, TypePath)]
struct CarSound {
    dials: Arc<Dials>,
}

#[derive(Resource)]
struct Sound(Arc<Dials>);

impl Decodable for CarSound {
    type Decoder = Synth;

    fn decoder(&self) -> Synth {
        Synth::new(self.dials.clone())
    }
}

/// A band-pass filter that rings at one pitch, with unit gain there (a state variable filter).
#[derive(Clone, Copy, Default)]
struct Resonator {
    ic1: f32,
    ic2: f32,
}

impl Resonator {
    /// Filters one sample. The higher `q`, the narrower the band and the clearer the note.
    fn run(&mut self, input: f32, frequency: f32, q: f32) -> f32 {
        let g = (std::f32::consts::PI * frequency / RATE as f32).tan();
        let k = 1.0 / q;
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let v3 = input - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + g * a2 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        k * v1
    }
}

struct Synth {
    dials: Arc<Dials>,
    /// Engine cycle in firings, from 0 to 4: once through every cylinder.
    engine: f32,
    /// The bang of the last firing, dying away, and the exhaust it sets ringing.
    bang: f32,
    exhaust: [Resonator; 3],
    noise: u32,
    rumble: f32,
    /// Gear last heard, and what is left of the drop in the note after a change.
    gear: f32,
    shift: f32,
    /// The notes of the tyres, their slow wandering, the scrubbing and its chatter.
    screech: [Resonator; 3],
    wander: [f32; 3],
    scrub: Resonator,
    chatter: f32,
    /// The wind, filtered to a rush, and the phase of the stall warning.
    rush: f32,
    beep: f32,
    /// Smoothed rpm, throttle, squeal, gravel, volume, airspeed and warning.
    now: [f32; 7],
}

impl Synth {
    fn new(dials: Arc<Dials>) -> Self {
        Self {
            dials,
            engine: 0.0,
            bang: 0.0,
            exhaust: [Resonator::default(); 3],
            noise: 0x1234_5678,
            rumble: 0.0,
            gear: 1.0,
            shift: 0.0,
            screech: [Resonator::default(); 3],
            wander: [0.0; 3],
            scrub: Resonator::default(),
            chatter: 0.0,
            rush: 0.0,
            beep: 0.0,
            now: [900.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        }
    }

    /// White noise from -1 to 1.
    fn hiss(&mut self) -> f32 {
        // Xorshift.
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        self.noise as f32 / (u32::MAX as f32 / 2.0) - 1.0
    }

    /// A four cylinder engine: it fires twice per revolution. Each firing sets the exhaust
    /// ringing, so the pitch follows the revs; opening the throttle makes the note louder,
    /// brighter and rougher.
    fn engine(&mut self, rpm: f32, throttle: f32, hiss: f32) -> f32 {
        let turn = std::f32::consts::TAU;
        let before = self.engine;
        self.engine = (before + rpm / 30.0 / RATE as f32) % 4.0;
        if self.engine as usize != before as usize {
            self.bang = CYLINDERS[self.engine as usize % 4];
        }
        self.bang *= DECAY;

        let revs = (rpm / 7000.0).min(1.0);
        let excitation = self.bang * (1.0 + 0.6 * hiss);
        let mut ring = 0.0;
        for (resonator, (pitch, q, loudness)) in self.exhaust.iter_mut().zip(EXHAUST) {
            ring += loudness * resonator.run(excitation, pitch * (0.9 + 0.4 * revs), q);
        }
        let harmonic = |order: f32| (turn * order * self.engine).sin();
        let drone = harmonic(1.0) + 0.6 * harmonic(2.0) + 0.5 * harmonic(0.5);
        let edge = 0.55 * harmonic(3.0) + 0.4 * harmonic(4.0) + 0.25 * harmonic(6.0);
        // Driving the low note into its limits gives the growl.
        let low =
            (0.35 * (drone + (0.25 + 0.75 * throttle) * edge) * (0.6 + 0.8 * throttle)).tanh();
        // The exhaust is added on its own, so that the low note does not drown it: at idle it is
        // most of what a small loudspeaker plays.
        let exhaust = (ring * (EXHAUST_GAIN - (EXHAUST_GAIN - 2.0) * revs)).tanh();
        (low * (0.1 + 0.08 * throttle) + exhaust * (0.13 + 0.09 * throttle)) * (0.8 + 0.2 * revs)
    }

    /// A tyre scrubbing over the road and, the harder it slides, screeching: the tread sticks
    /// and slips, ringing at several unsteady pitches rather than one.
    fn squeal(&mut self, amount: f32) -> f32 {
        let mut screech = 0.0;
        for (i, note) in SCREECH.into_iter().enumerate() {
            let shake = self.hiss();
            self.wander[i] += (shake - self.wander[i]) * 0.001;
            let pitch = note * (1.0 + 6.0 * self.wander[i]).clamp(0.8, 1.2);
            let excitation = self.hiss();
            let loudness = [1.0, 0.8, 0.5][i];
            screech += loudness * self.screech[i].run(excitation, pitch, 18.0);
        }
        let grain = self.hiss();
        let scrub = self.scrub.run(grain, 1100.0, 0.7);
        let shake = self.hiss();
        self.chatter += (shake - self.chatter) * 0.006;
        let chatter = (1.0 + 8.0 * self.chatter).max(0.0);
        amount * chatter * (2.2 * amount * screech + 0.3 * scrub)
    }
}

impl Synth {
    /// The air going past: a rush that grows with the square of the speed.
    fn wind(&mut self, airspeed: f32, hiss: f32) -> f32 {
        self.rush += (hiss - self.rush) * 0.12;
        let speed = (airspeed / GALE).min(1.0);
        self.rush * speed * speed * 2.0
    }

    /// The warning of a stall: short beeps, loud enough to be heard over the engine.
    fn warning(&mut self, amount: f32) -> f32 {
        // The phase runs through one second, and the pitch and the beats are whole numbers per
        // second, so that the tone is continuous when it starts again.
        self.beep = (self.beep + 1.0 / RATE as f32) % 1.0;
        let turn = std::f32::consts::TAU;
        // Square pulses with soft edges, so that they do not click.
        let gate = (6.0 * (turn * WARNING_RATE * self.beep).sin()).clamp(0.0, 1.0);
        amount * gate * (turn * WARNING_PITCH * self.beep).sin() * 0.3
    }
}

impl Iterator for Synth {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let d = &self.dials;
        let volume = if d.muted.load(Ordering::Relaxed) {
            0.0
        } else {
            1.0
        };
        let wanted = [
            d.rpm.get(),
            d.throttle.get(),
            d.squeal.get(),
            d.gravel.get(),
            volume,
            d.airspeed.get(),
            d.warning.get(),
        ];
        let gear = d.gear.get();
        if gear != self.gear {
            self.gear = gear;
            self.shift = 1.0;
        }
        self.shift = (self.shift - 1.0 / (SHIFT * RATE as f32)).max(0.0);
        // Changes arrive once a frame: gliding to them avoids clicks.
        for (now, wanted) in self.now.iter_mut().zip(wanted) {
            *now += (wanted - *now) * 0.002;
        }
        let [rpm, throttle, squeal, gravel, volume, airspeed, warning] = self.now;
        let hiss = self.hiss();
        // The drive is cut for a moment during a change of gear.
        let engine = self.engine(rpm, throttle, hiss) * (1.0 - 0.6 * (2.0 * self.shift).min(1.0));
        let squeal = self.squeal(squeal);

        // Low noise for stones under the tyres.
        self.rumble += (hiss - self.rumble) * 0.04;
        let gravel = gravel * self.rumble * 1.2;

        let wind = self.wind(airspeed, hiss);
        let warning = self.warning(warning);

        Some(((engine + squeal + gravel + wind + warning) * volume).clamp(-1.0, 1.0))
    }
}

impl Source for Synth {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        ChannelCount::new(1).expect("one channel")
    }

    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(RATE).expect("a positive rate")
    }

    fn total_duration(&self) -> Option<std::time::Duration> {
        None
    }
}

fn start(mut commands: Commands, mut sounds: ResMut<Assets<CarSound>>) {
    let dials = Arc::new(Dials::default());
    commands.spawn(AudioPlayer(sounds.add(CarSound {
        dials: dials.clone(),
    })));
    commands.insert_resource(Sound(dials));
}

fn listen(
    physics: Res<Physics>,
    time: Res<Time<Virtual>>,
    keys: Res<ButtonInput<KeyCode>>,
    sound: Res<Sound>,
    mut muted: Local<bool>,
) {
    if keys.just_pressed(KeyCode::KeyM) {
        *muted = !*muted;
    }
    let dials = &sound.0;
    dials
        .muted
        .store(*muted || time.is_paused(), Ordering::Relaxed);

    let telemetry = physics.telemetry();
    let pitch = match physics.config {
        VehicleConfig::Car(_) => 1.0,
        VehicleConfig::Plane(_) => AIRCRAFT_PITCH,
        VehicleConfig::Boat(_) => BOAT_PITCH,
    };
    if physics.is_plane() {
        let flight = physics.flight();
        dials.airspeed.set(flight.airspeed as f32);
        dials.warning.set(f32::from(u8::from(flight.warning)));
    }
    if let Some(engine) = telemetry.engines.first() {
        dials
            .rpm
            .set(pitch * (engine.speed * 60.0 / std::f64::consts::TAU) as f32);
        dials.throttle.set(engine.throttle as f32);
        dials.gear.set(f32::from(engine.gear));
    }
    let speed = physics.state().velocity.length() as f32;
    let (mut squeal, mut gravel) = (0.0_f32, 0.0_f32);
    for wheel in &telemetry.wheels {
        let Some(contact) = wheel.contact else {
            continue;
        };
        if is_loose(contact.surface.kind) {
            gravel =
                gravel.max((speed / 20.0).min(1.0) * 0.4 + 0.6 * wheel.skid_intensity() as f32);
        } else {
            squeal = squeal.max(wheel.skid_intensity() as f32);
        }
    }
    dials.squeal.set(squeal);
    dials.gravel.set(gravel);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Loudest sample of a second of sound, after half a second to settle.
    fn peak(synth: &mut Synth) -> f32 {
        let half = RATE as usize / 2;
        synth.by_ref().take(half).for_each(drop);
        synth
            .take(2 * half)
            .map(|sample| {
                assert!(sample.is_finite() && sample.abs() <= 1.0);
                sample.abs()
            })
            .fold(0.0, f32::max)
    }

    #[test]
    fn the_engine_is_heard_the_squeal_adds_to_it_and_mute_silences_both() {
        let dials = Arc::new(Dials::default());
        dials.rpm.set(3000.0);
        dials.throttle.set(0.5);
        let mut synth = Synth::new(dials.clone());
        let engine = peak(&mut synth);
        dials.squeal.set(1.0);
        let both = peak(&mut synth);
        dials.muted.store(true, Ordering::Relaxed);
        peak(&mut synth);
        let muted = peak(&mut synth);
        assert!(engine > 0.05 && engine < 0.6, "{engine}");
        assert!(both > engine);
        assert!(muted < 0.001, "{muted}");
    }

    #[test]
    fn the_wind_rises_with_the_speed_and_the_stall_warning_beeps() {
        let dials = Arc::new(Dials::default());
        dials.rpm.set(900.0);
        let mut synth = Synth::new(dials.clone());
        let still = peak(&mut synth);
        dials.airspeed.set(60.0);
        let windy = peak(&mut synth);
        assert!(windy > still + 0.1, "{still} {windy}");
        // At the speed of a stall, with the engine and the wind going: silent between the beeps
        // and clearly louder during them.
        dials.airspeed.set(30.0);
        dials.warning.set(1.0);
        synth.by_ref().take(RATE as usize / 2).for_each(drop);
        let tenth = RATE as usize / 10;
        let loudness: Vec<f32> = (0..10)
            .map(|_| {
                let chunk: Vec<f32> = synth.by_ref().take(tenth / 2).collect();
                chunk.iter().map(|s| s * s).sum::<f32>() / chunk.len() as f32
            })
            .collect();
        let (low, high) = loudness
            .iter()
            .fold((f32::MAX, 0.0_f32), |(l, h), &v| (l.min(v), h.max(v)));
        assert!(high > 2.0 * low, "{loudness:?}");
    }

    /// What a small loudspeaker plays of the engine: the loudness above about 150 Hz.
    fn small_speaker(rpm: f32, throttle: f32) -> f32 {
        let dials = Arc::new(Dials::default());
        dials.rpm.set(rpm);
        dials.throttle.set(throttle);
        let keep = 1.0 / (1.0 + std::f32::consts::TAU * 150.0 / RATE as f32);
        let (mut samples, mut power) = ([0.0_f32; 2], 0.0);
        let mut filtered = [0.0_f32; 2];
        for (i, sample) in Synth::new(dials).take(2 * RATE as usize).enumerate() {
            // Two gentle high-pass filters in a row.
            let mut input = sample;
            for (last, out) in samples.iter_mut().zip(&mut filtered) {
                *out = keep * (*out + input - *last);
                *last = input;
                input = *out;
            }
            if i >= RATE as usize {
                power += input * input;
            }
        }
        (power / RATE as f32).sqrt()
    }

    #[test]
    fn the_engine_is_heard_at_idle_on_small_speakers_and_grows_with_the_revs() {
        let idle = small_speaker(900.0, 0.0);
        let revving = small_speaker(3500.0, 1.0);
        let flat_out = small_speaker(6500.0, 1.0);
        println!("above 150 Hz: idle {idle:.4}, revving {revving:.4}, flat out {flat_out:.4}");
        assert!(idle > 0.03, "idle cannot be heard: {idle}");
        assert!(revving > 1.5 * idle && flat_out > 1.5 * idle);
    }

    /// The squeal alone: what the sound gains when the tyres slide.
    fn squeal_samples(amount: f32, count: usize) -> Vec<f32> {
        let play = |squeal: f32| {
            let dials = Arc::new(Dials::default());
            dials.rpm.set(3000.0);
            dials.squeal.set(squeal);
            Synth::new(dials)
                .skip(RATE as usize)
                .take(count)
                .collect::<Vec<_>>()
        };
        let quiet = play(0.0);
        play(amount).iter().zip(quiet).map(|(a, b)| a - b).collect()
    }

    /// Power of `samples` at one frequency (Goertzel).
    fn power(samples: &[f32], frequency: f32) -> f32 {
        let turn = std::f32::consts::TAU * frequency / RATE as f32;
        let factor = 2.0 * turn.cos();
        let (mut last, mut before) = (0.0, 0.0);
        for sample in samples {
            (last, before) = (sample + factor * last - before, last);
        }
        last * last + before * before - factor * last * before
    }

    #[test]
    fn the_squeal_is_a_screech_and_not_a_single_note() {
        // Ten windows of a tenth of a second, searched every 10 Hz up to 4 kHz.
        let window = RATE as usize / 10;
        let samples = squeal_samples(1.0, 10 * window);
        let bins: Vec<f32> = (1..400)
            .map(|bin| {
                samples
                    .chunks(window)
                    .map(|chunk| power(chunk, bin as f32 * 10.0))
                    .sum()
            })
            .collect();
        let total: f32 = bins.iter().sum();
        let strongest = bins.iter().copied().fold(0.0, f32::max);
        let loudness = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt();
        println!(
            "squeal: loudness {loudness:.3}, strongest 10 Hz band {:.1}%",
            100.0 * strongest / total
        );
        assert!(loudness > 0.05 && loudness < 0.3, "{loudness}");
        assert!(strongest < 0.1 * total, "{}", strongest / total);
    }
}
