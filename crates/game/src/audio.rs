//! Engine, rotor, squeal, gravel, wind, water, crashing metal and the stall warning, synthesised as they
//! play: there are no sound files.

use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, Ordering},
};

use bevy::{
    audio::{AddAudioSource, ChannelCount, Decodable, SampleRate, Source},
    prelude::*,
    reflect::TypePath,
};
use triphibian_sim::{GRAVITY, Impact, SurfaceKind};

use crate::effects::is_loose;
use crate::files::vehicle_look::VehicleLook;
use crate::menu::menu_closed;
use crate::physics::{self, Physics};
use crate::session::NewSession;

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
/// Blades of two rows of the compressor of a jet: each row whistles as its blades go by.
const BLADES: [f32; 2] = [12.0, 10.0];
/// Up to which pitch the exhaust of a jet roars, in Hz, with no thrust and at full thrust.
const ROAR: [f32; 2] = [200.0, 700.0];
/// Revolutions of the engine of a helicopter with its rotor at the usual speed, and how loud it is
/// under the blades.
const ROTOR_ENGINE_RPM: f64 = 2600.0;
const ROTOR_ENGINE: f32 = 0.45;
/// Where the beat of the blades of a rotor rings, in Hz, and its sharpness: a thud, and the slap that
/// a small loudspeaker plays.
const BEAT: [(f32, f32); 2] = [(95.0, 1.2), (240.0, 1.0)];
/// Airspeed, in m/s, at which the wind is loudest, and how loud it then is. A jet is made for more
/// speed and shuts more of the wind out.
const GALE: [f32; 2] = [70.0, 2.0];
const JET_GALE: [f32; 2] = [210.0, 1.0];
/// Samples louder than this are pressed together, so that many sounds at once do not clip.
const KNEE: f32 = 0.7;
/// Speed through the water, in m/s, at which its rush is loudest.
const TORRENT: f32 = 15.0;
/// The strongest push of the water on a part of the hull, as a share of the weight of the vehicle,
/// from which a blow is heard and at which it is loudest. A planing boat stays below the first.
const THUMP_FROM: f64 = 0.15;
const THUMP_FULL: f64 = 0.75;
/// What is left of a thump after one sample: it dies in about a tenth of a second.
const THUMP_DECAY: f32 = 0.99975;
/// The strongest push of what the hull hits, in weights of the vehicle, from which a crunch is
/// heard and at which it is loudest. A hull that lies or slides on the ground stays below the first
/// but for its bounces, a wall at 3 m/s gives 12, one at 15 m/s 38.
const CRUNCH_FROM: f64 = 4.0;
const CRUNCH_FULL: f64 = 40.0;
/// The same for the dull knock of wood and rubber, which begins at a lighter blow: a cone gives 2 at
/// 5 m/s and 6 at 15 m/s, a crate of 30 kg 2 and 7, a ball of 5 kg 1 at 15 m/s.
const KNOCK_FROM: f64 = 0.4;
const KNOCK_FULL: f64 = 8.0;
/// The same as for a crunch, for a part that bends, from the work done on it in a second, for each newton of weight of
/// the vehicle: a speed, in m/s. It gives way with less force than makes a crunch by itself. A pole
/// bends the wing of the plane with 7 at 5 m/s, 30 at 15 m/s and 70 at 30 m/s.
const BENDING_FROM: f64 = 2.0;
const BENDING_FULL: f64 = 60.0;
/// What is left of a crunch after one sample: it dies in about a sixth of a second.
const CRUNCH_DECAY: f32 = 0.99986;
/// Notes that crushed sheet metal rings at, in Hz: no simple ratios, so that it is no chord.
const SHEET: [f32; 4] = [310.0, 730.0, 1370.0, 2590.0];
/// Speeds in m/s between which a scrape grows to its loudest.
const SCRAPE_FROM: f64 = 0.5;
const SCRAPE_FULL: f64 = 15.0;

pub struct VehicleAudioPlugin;

impl Plugin for VehicleAudioPlugin {
    fn build(&self, app: &mut App) {
        app.add_audio_source::<CarSound>()
            .add_systems(NewSession, start)
            .init_resource::<Muted>()
            .add_systems(Update, mute.run_if(menu_closed))
            .add_systems(Update, listen.after(physics::gather_events));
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
    /// Whether the engine is a jet, and its thrust as a share of the greatest.
    jet: AtomicBool,
    thrust: Shared,
    /// Blades of a rotor that go by in a second, 0 without one, and its thrust as a share of the
    /// weight.
    beat: Shared,
    lift: Shared,
    /// Speed of the air past the aircraft, in m/s.
    airspeed: Shared,
    /// 1 while the stall warning sounds.
    warning: Shared,
    /// Speed of the water past the hull, in m/s; 0 out of the water.
    water: Shared,
    /// How hard the water, or something of wood or rubber, has just hit the hull, from 0 to 1.
    slam: Shared,
    /// How hard the hull has just hit something solid, and how much it scrapes on something hard,
    /// from 0 to 1.
    crunch: Shared,
    scrape: Shared,
    muted: AtomicBool,
}

#[derive(Asset, TypePath)]
pub struct CarSound {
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

/// White noise from -1 to 1 (xorshift).
fn white(state: &mut u32) -> f32 {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    *state as f32 / (u32::MAX as f32 / 2.0) - 1.0
}

pub struct Synth {
    dials: Arc<Dials>,
    /// Engine cycle in firings, from 0 to 4: once through every cylinder.
    engine: f32,
    /// The bang of the last firing, dying away, and the exhaust it sets ringing.
    bang: f32,
    exhaust: [Resonator; 3],
    noise: u32,
    /// The whistles of a jet, as shares of a turn, and its roar through two filters.
    whine: [f32; 2],
    roar: [f32; 2],
    /// The blades of a rotor: the share of the way to the next one, its thud and slap, and the air it
    /// moves.
    blade: f32,
    slap: [Resonator; 2],
    swish: Resonator,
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
    /// The water along the hull, its gurgling, and the thump of a blow: the level it was set off
    /// with, dying away, the same with a softened attack, and the two tones it rings.
    stream: Resonator,
    bubbles: Resonator,
    gurgle: f32,
    blow: f32,
    thud: f32,
    boom: [Resonator; 2],
    /// Crushed metal: the level a blow set it off with, dying away, the same with a softened
    /// attack, its crackling, and what the sheet rings at. Scraped metal rings on its own.
    /// It has a noise of its own.
    clatter: u32,
    crash: f32,
    crumple: f32,
    crackle: f32,
    sheet: [Resonator; 4],
    grind: [Resonator; 2],
    judder: f32,
    /// Smoothed rpm, throttle, squeal, gravel, volume, airspeed, warning, water, scrape, thrust,
    /// beat and lift.
    now: [f32; 12],
}

impl Synth {
    fn new(dials: Arc<Dials>) -> Self {
        Self {
            dials,
            engine: 0.0,
            bang: 0.0,
            exhaust: [Resonator::default(); 3],
            noise: 0x1234_5678,
            whine: [0.0; 2],
            roar: [0.0; 2],
            blade: 0.0,
            slap: [Resonator::default(); 2],
            swish: Resonator::default(),
            rumble: 0.0,
            gear: 1.0,
            shift: 0.0,
            screech: [Resonator::default(); 3],
            wander: [0.0; 3],
            scrub: Resonator::default(),
            chatter: 0.0,
            rush: 0.0,
            beep: 0.0,
            stream: Resonator::default(),
            bubbles: Resonator::default(),
            gurgle: 0.0,
            blow: 0.0,
            thud: 0.0,
            boom: [Resonator::default(); 2],
            clatter: 0x9E37_79B9,
            crash: 0.0,
            crumple: 0.0,
            crackle: 0.0,
            sheet: [Resonator::default(); 4],
            grind: [Resonator::default(); 2],
            judder: 0.0,
            now: [900.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        }
    }

    /// White noise from -1 to 1.
    fn hiss(&mut self) -> f32 {
        white(&mut self.noise)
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

    /// A jet engine: the whistle of the compressor, whose pitch follows the revs, and the roar of the
    /// air it throws out, which grows and brightens with the thrust.
    fn jet(&mut self, rpm: f32, thrust: f32, hiss: f32) -> f32 {
        let mut whine = 0.0;
        for (phase, blades) in self.whine.iter_mut().zip(BLADES) {
            *phase = (*phase + rpm / 60.0 * blades / RATE as f32) % 1.0;
            whine += (std::f32::consts::TAU * *phase).sin();
        }
        let turn = std::f32::consts::TAU / RATE as f32;
        let share = 1.0 - (-turn * (ROAR[0] + (ROAR[1] - ROAR[0]) * thrust)).exp();
        let mut roar = hiss;
        for stage in &mut self.roar {
            *stage += (roar - *stage) * share;
            roar = *stage;
        }
        whine * (0.012 + 0.012 * thrust) + (roar * (0.7 + 3.3 * thrust)).tanh() * 0.5
    }

    /// The rotor of a helicopter: each blade that goes by beats the air, harder the more it lifts,
    /// and there is a rush of air between one and the next.
    fn rotor(&mut self, beat: f32, lift: f32, hiss: f32) -> f32 {
        self.blade = (self.blade + beat / RATE as f32) % 1.0;
        // Close to 1 only as a blade goes by.
        let near = (0.5 + 0.5 * (std::f32::consts::TAU * self.blade).cos()).powi(6);
        let push = 0.35 + 0.65 * lift;
        let mut beat = 0.0;
        for (resonator, (pitch, q)) in self.slap.iter_mut().zip(BEAT) {
            beat += resonator.run(near * (0.6 + 0.8 * hiss), pitch, q);
        }
        let swish = self.swish.run(hiss, 900.0, 0.6) * (0.25 + 0.75 * near);
        (push * (5.0 * beat + 0.35 * swish)).tanh() * 0.4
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
    fn wind(&mut self, airspeed: f32, [gale, loudness]: [f32; 2], hiss: f32) -> f32 {
        self.rush += (hiss - self.rush) * 0.12;
        let speed = (airspeed / gale).min(1.0);
        self.rush * speed * speed * loudness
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

impl Synth {
    /// Water running along the hull: a hiss and an unsteady gurgle, louder the faster it goes.
    fn water(&mut self, speed: f32) -> f32 {
        let loudness = (speed / TORRENT).min(1.0).powf(1.5);
        let grain = self.hiss();
        let stream = self.stream.run(grain, 1300.0, 0.6);
        let shake = self.hiss();
        self.gurgle += (shake - self.gurgle) * 0.002;
        let pitch = 420.0 * (1.0 + 8.0 * self.gurgle).clamp(0.6, 1.8);
        let bubble = self.hiss();
        let bubbles = self.bubbles.run(bubble, pitch, 5.0);
        loudness * (0.22 * stream + 0.2 * bubbles)
    }

    /// The water, or something soft, hitting the hull: a short low thump.
    fn thump(&mut self, amount: f32) -> f32 {
        // The dial holds a blow for a frame; it rings on after that.
        self.blow = (self.blow * THUMP_DECAY).max(amount);
        // A couple of milliseconds to rise, so that it does not click.
        self.thud += (self.blow - self.thud) * 0.01;
        let grain = self.hiss();
        let low = self.boom[0].run(grain, 190.0, 2.5);
        let high = self.boom[1].run(grain, 520.0, 1.2);
        (self.thud * (4.0 * low + 1.6 * high)).tanh() * 0.5
    }
}

impl Synth {
    /// Sheet metal giving way: a dull knock and a burst of crackles that ring in it.
    fn crunch(&mut self, amount: f32) -> f32 {
        // The dial holds a blow for a frame; it rings on after that.
        self.crash = (self.crash * CRUNCH_DECAY).max(amount);
        self.crumple += (self.crash - self.crumple) * 0.02;
        // Folds snap one after the other, at random: each is a click that dies in milliseconds.
        let chance = white(&mut self.clatter);
        if chance > 0.994 {
            self.crackle = 1.0;
        }
        self.crackle *= 0.995;
        let grain = white(&mut self.clatter) * (0.25 + self.crackle);
        let mut ring = 0.0;
        for (i, (resonator, pitch)) in self.sheet.iter_mut().zip(SHEET).enumerate() {
            ring += [2.4, 1.6, 1.2, 0.8][i] * resonator.run(grain, pitch, 5.0);
        }
        (self.crumple * 5.0 * ring).tanh() * 0.5
    }

    /// Metal dragged over something hard: a harsh, juddering grind.
    fn scrape(&mut self, amount: f32) -> f32 {
        let shake = white(&mut self.clatter);
        self.judder += (shake - self.judder) * 0.01;
        let grain = white(&mut self.clatter) * (1.0 + 7.0 * self.judder).max(0.1);
        let low = self.grind[0].run(grain, 850.0, 1.5);
        let high = self.grind[1].run(grain, 2300.0, 4.0);
        amount * (0.45 * low + 0.7 * high)
    }
}

/// Leaves quiet samples as they are and bends loud ones so that they stay below 1.
fn soften(sample: f32) -> f32 {
    let over = sample.abs() - KNEE;
    if over <= 0.0 {
        return sample;
    }
    let room = 1.0 - KNEE;
    (KNEE + room * (over / room).tanh()).copysign(sample)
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
            d.water.get(),
            d.scrape.get(),
            d.thrust.get(),
            d.beat.get(),
            d.lift.get(),
        ];
        let is_jet = d.jet.load(Ordering::Relaxed);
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
        let [
            rpm,
            throttle,
            squeal,
            gravel,
            volume,
            airspeed,
            warning,
            water,
            scrape,
            thrust,
            beat,
            lift,
        ] = self.now;
        let hiss = self.hiss();
        // The drive is cut for a moment during a change of gear.
        let engine = if is_jet {
            self.jet(rpm, thrust, hiss)
        } else if beat > 0.01 {
            ROTOR_ENGINE * self.engine(rpm, throttle, hiss) + self.rotor(beat, lift, hiss)
        } else {
            self.engine(rpm, throttle, hiss) * (1.0 - 0.6 * (2.0 * self.shift).min(1.0))
        };
        let squeal = self.squeal(squeal);

        // Low noise for stones under the tyres.
        self.rumble += (hiss - self.rumble) * 0.04;
        let gravel = gravel * self.rumble * 1.2;

        let wind = self.wind(airspeed, if is_jet { JET_GALE } else { GALE }, hiss);
        let warning = self.warning(warning);
        let water = self.water(water);
        // Not smoothed as the others: a blow is sudden.
        let thump = self.thump(self.dials.slam.get());
        let crunch = self.crunch(self.dials.crunch.get());
        let scrape = self.scrape(scrape);

        let all = engine + squeal + gravel + wind + warning + water + thump + crunch + scrape;
        Some(soften(all * volume))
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

/// Whether the user wants silence.
#[derive(Resource, Default)]
struct Muted(bool);

fn mute(keys: Res<ButtonInput<KeyCode>>, mut muted: ResMut<Muted>) {
    if keys.just_pressed(KeyCode::KeyM) {
        muted.0 = !muted.0;
    }
}

fn listen(
    physics: Res<Physics>,
    look: Res<VehicleLook>,
    time: Res<Time<Virtual>>,
    sound: Res<Sound>,
    muted: Res<Muted>,
) {
    let dials = &sound.0;
    dials
        .muted
        .store(muted.0 || time.is_paused(), Ordering::Relaxed);

    let telemetry = physics.telemetry();
    let pitch = look.sound.pitch;
    if physics.is_plane() {
        let flight = physics.flight();
        dials.airspeed.set(flight.airspeed as f32);
        dials.warning.set(f32::from(u8::from(flight.warning)));
    }
    let rotor = physics.helicopter().zip(telemetry.rotor);
    if let (Some((config, rotor)), Some(own)) = (rotor, &look.helicopter) {
        let turns = rotor.speed * config.rotor.rpm / 60.0;
        dials.beat.set(turns as f32 * own.blades as f32);
        let weight = physics.config.mass() * GRAVITY;
        dials
            .lift
            .set((rotor.thrust / weight).clamp(0.0, 1.5) as f32);
        dials.airspeed.set(physics.flight().airspeed as f32);
    }
    if let Some(engine) = physics.engine() {
        // That of a helicopter is geared to its rotor.
        let rpm = telemetry
            .rotor
            .map_or(engine.speed * 60.0 / std::f64::consts::TAU, |rotor| {
                rotor.speed * ROTOR_ENGINE_RPM
            });
        dials.rpm.set(pitch * rpm as f32);
        dials.throttle.set(engine.throttle as f32);
        dials.gear.set(f32::from(engine.gear));
        dials.jet.store(physics.jet().is_some(), Ordering::Relaxed);
        let most = physics.jet().map_or(1.0, |jet| jet.static_thrust);
        dials
            .thrust
            .set((engine.thrust / most).clamp(0.0, 1.0) as f32);
    }
    let velocity = physics.state().velocity;
    let wet = !telemetry.water.is_empty();
    dials.water.set(if wet {
        velocity.with_y(0.0).length() as f32
    } else {
        0.0
    });
    let hardest = physics.splashes.iter().map(|s| s.peak).fold(0.0, f64::max);
    let weight = physics.config.mass() * GRAVITY;
    let clash = clash(&physics.impacts, weight, physics.gathered_for);
    dials.slam.set(slam(hardest / weight).max(clash.knock));
    let speed = velocity.length() as f32;
    let (mut squeal, mut gravel) = (0.0_f32, 0.0_f32);
    for wheel in &telemetry.wheels {
        // Under water a wheel makes none of these noises.
        let Some(contact) = wheel
            .contact
            .filter(|contact| !physics.under_water(contact.point))
        else {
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
    let bending = bending(physics.bending / weight, physics.gathered_for);
    dials.crunch.set(clash.crunch.max(bending));
    dials.scrape.set(clash.scrape);
    // On loose ground a hull stirs stones, as a wheel does.
    dials.gravel.set(gravel.max(clash.stones));
}

/// How loud the hull is against solid things, each from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Clash {
    crunch: f32,
    /// Of wood or rubber.
    knock: f32,
    /// Scraping on something hard, and on loose ground.
    scrape: f32,
    stones: f32,
}

/// What is heard of the impacts of a frame that lasted `dt`, on a vehicle of `weight` newtons.
fn clash(impacts: &[Impact], weight: f64, dt: f64) -> Clash {
    let mut clash = Clash::default();
    if dt <= 0.0 {
        return clash;
    }
    for impact in impacts {
        let blow = impact.peak / weight;
        let loud = |from: f64, full: f64| ((blow - from) / (full - from)).clamp(0.0, 1.0) as f32;
        clash.crunch = clash.crunch.max(loud(CRUNCH_FROM, CRUNCH_FULL));
        // They do not grind on the hull.
        if matches!(impact.surface.kind, SurfaceKind::Wood | SurfaceKind::Rubber) {
            clash.knock = clash.knock.max(loud(KNOCK_FROM, KNOCK_FULL));
            continue;
        }
        let load = (impact.impulse / (weight * dt)).min(1.0);
        let speed = (impact.slip.length() - SCRAPE_FROM) / (SCRAPE_FULL - SCRAPE_FROM);
        let grind = (load.sqrt() * speed.clamp(0.0, 1.0)) as f32;
        if is_loose(impact.surface.kind) {
            clash.stones = clash.stones.max(grind);
        } else {
            clash.scrape = clash.scrape.max(grind);
        }
    }
    clash
}

/// How loud the parts are that bent in a frame that lasted `dt`, from the work done on them for each
/// newton of weight of the vehicle. They bend fast at first and then ever more slowly, so that one blow
/// is one crunch, and a part that is dragged along when it is bent already adds nothing.
fn bending(work: f64, dt: f64) -> f32 {
    if dt <= 0.0 {
        return 0.0;
    }
    ((work / dt - BENDING_FROM) / (BENDING_FULL - BENDING_FROM)).clamp(0.0, 1.0) as f32
}

/// How loud a blow of the water is, from the push on the hardest hit part of the hull as a share
/// of the weight of the vehicle.
fn slam(load: f64) -> f32 {
    ((load - THUMP_FROM) / (THUMP_FULL - THUMP_FROM)).clamp(0.0, 1.0) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;
    use triphibian_sim::{
        CarConfig, DQuat, DVec3, Obstacle, PlaneWorld, STEP, Simulation, Solid, Surface,
        SurfaceKind, VehicleConfig, VehicleSpec,
    };

    /// The pitch in the look of the motorboat.
    const BOAT_PITCH: f32 = 1.2;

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

    /// The loudness of a second of sound, and its loudest sample.
    fn loudness(synth: &mut Synth) -> (f32, f32) {
        let samples: Vec<f32> = synth.take(RATE as usize).collect();
        let power = samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32;
        let peak = samples.iter().fold(0.0_f32, |p, s| p.max(s.abs()));
        (power.sqrt(), peak)
    }

    /// Water alone: an engine that does not turn makes no sound.
    fn water_alone(speed: f32) -> (f32, f32) {
        let dials = Arc::new(Dials::default());
        dials.water.set(speed);
        let mut synth = Synth::new(dials);
        synth.now[0] = 0.0;
        synth.by_ref().take(RATE as usize / 2).for_each(drop);
        loudness(&mut synth)
    }

    #[test]
    fn the_water_is_silent_at_rest_grows_with_the_speed_and_stays_under_the_engine() {
        let (still, slow, fast) = (water_alone(0.0).0, water_alone(5.0).0, water_alone(17.0).0);
        let engine = small_speaker(6500.0, 1.0);
        println!("water: {still:.4} {slow:.4} {fast:.4}, engine flat out {engine:.4}");
        assert!(still < 1e-4, "{still}");
        assert!(slow > 0.005 && fast > 2.0 * slow, "{slow} {fast}");
        assert!(fast < engine, "{fast} {engine}");
    }

    #[test]
    fn a_blow_of_the_water_thumps_and_dies_and_nothing_clips() {
        assert_eq!(slam(0.0), 0.0);
        // A planing boat, then one that lands on a wave, then a car entering the water.
        assert_eq!(slam(0.07), 0.0);
        assert!(slam(0.4) > 0.3 && slam(0.4) < 0.6);
        assert_eq!(slam(1.0), 1.0);

        // Everything a boat can sound like at once.
        let dials = Arc::new(Dials::default());
        dials.rpm.set(BOAT_PITCH * 5500.0);
        dials.throttle.set(1.0);
        dials.water.set(17.0);
        let mut synth = Synth::new(dials.clone());
        synth.by_ref().take(RATE as usize).for_each(drop);
        let (under_way, _) = loudness(&mut synth);
        dials.slam.set(1.0);
        synth.by_ref().take(RATE as usize / 60).for_each(drop);
        dials.slam.set(0.0);
        let tenth = RATE as usize / 10;
        let chunk: Vec<f32> = synth.by_ref().take(tenth).collect();
        let hit = (chunk.iter().map(|s| s * s).sum::<f32>() / tenth as f32).sqrt();
        assert!(chunk.iter().all(|s| s.abs() < 0.99), "it clips");
        synth.by_ref().take(RATE as usize).for_each(drop);
        let (after, peak) = loudness(&mut synth);
        println!("under way {under_way:.4}, hit {hit:.4}, after {after:.4}");
        assert!(hit > 1.15 * under_way, "{hit} {under_way}");
        assert!((after - under_way).abs() < 0.05 * under_way, "{after}");
        assert!(peak < 0.99);
    }

    /// Writes what a boat sounds like, to be listened to: idle, faster and faster, three blows.
    #[test]
    #[ignore = "writes a file"]
    fn sample_of_a_boat() {
        let dials = Arc::new(Dials::default());
        let mut synth = Synth::new(dials.clone());
        let mut samples = Vec::new();
        let step = RATE as usize / 20;
        for k in 0..200 {
            let gas = (k as f32 / 100.0 - 0.2).clamp(0.0, 1.0);
            dials.rpm.set(BOAT_PITCH * (900.0 + 4600.0 * gas));
            dials.throttle.set(gas);
            dials.water.set(17.0 * gas);
            let blow = match k {
                130 => 0.35,
                150 => 0.6,
                170 => 1.0,
                _ => 0.0,
            };
            dials.slam.set(blow);
            samples.extend(synth.by_ref().take(step));
        }
        write_wav(&samples);
    }

    /// Writes a sound to the file that `SAMPLE` names.
    fn write_wav(samples: &[f32]) {
        let path = std::env::var("SAMPLE").expect("SAMPLE names the file to write");
        let mut wav = Vec::new();
        let data = samples.len() as u32 * 2;
        wav.extend(b"RIFF");
        wav.extend((36 + data).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend([1u16, 1].into_iter().flat_map(u16::to_le_bytes));
        wav.extend([RATE, 2 * RATE].into_iter().flat_map(u32::to_le_bytes));
        wav.extend([2u16, 16].into_iter().flat_map(u16::to_le_bytes));
        wav.extend(b"data");
        wav.extend(data.to_le_bytes());
        wav.extend(
            samples
                .iter()
                .flat_map(|s| ((s * f32::from(i16::MAX)) as i16).to_le_bytes()),
        );
        std::fs::write(path, wav).expect("the sample is written");
    }

    /// The car, with its shell, as it runs into a wall of steel at `speed`, or slides on its roof:
    /// what each frame of the game would hear.
    fn accident(speed: f64, on_its_roof: bool, seconds: f64) -> Vec<Clash> {
        let ground = Surface {
            friction: 0.9,
            kind: SurfaceKind::Asphalt,
        };
        let steel = Surface {
            friction: 0.6,
            kind: SurfaceKind::Metal,
        };
        let config = VehicleConfig::Car(CarConfig::standard());
        let mut sim = Simulation::new(PlaneWorld::flat(ground));
        let (height, turn) = if on_its_roof { (1.3, PI) } else { (0.0, 0.0) };
        if !on_its_roof {
            sim.add_obstacle(Obstacle {
                shape: Solid::Box(DVec3::new(6.0, 5.0, 1.0)),
                position: DVec3::NEG_Z * 6.0,
                rotation: DQuat::IDENTITY,
                surface: steel,
            });
        }
        let id = sim.spawn(VehicleSpec {
            shell: config.shell(),
            velocity: DVec3::NEG_Z * speed,
            ..config.vehicle(DVec3::Y * height, DQuat::from_rotation_z(turn))
        });
        let steps = (1.0 / 60.0 / STEP).round() as usize;
        (0..(seconds * 60.0) as usize)
            .map(|_| {
                (0..steps).for_each(|_| sim.step());
                let impacts = sim.take_impacts(id);
                clash(&impacts, config.mass() * GRAVITY, 1.0 / 60.0)
            })
            .collect()
    }

    #[test]
    fn a_harder_crash_is_louder_and_a_slide_scrapes_until_it_stops() {
        let loudest = |clashes: &[Clash]| clashes.iter().map(|c| c.crunch).fold(0.0, f32::max);
        let [bump, crash, wreck] =
            [3.0, 8.0, 20.0].map(|speed| loudest(&accident(speed, false, 3.0)));
        println!("crunch at 3, 8 and 20 m/s: {bump:.2} {crash:.2} {wreck:.2}");
        assert!(bump > 0.05 && bump < 0.4, "{bump}");
        assert!(crash > bump + 0.1 && wreck > crash && wreck > 0.8);

        let slide = accident(20.0, true, 12.0);
        let mean = |part: &[Clash]| part.iter().map(|c| c.scrape).sum::<f32>() / part.len() as f32;
        let (sliding, after) = (mean(&slide[60..120]), mean(&slide[660..]));
        println!("scrape: sliding {sliding:.2}, at rest {after:.2}");
        assert!(sliding > 0.4 && after < 0.01, "{sliding} {after}");
        assert_eq!(loudest(&slide[660..]), 0.0, "a car at rest makes no noise");
    }

    #[test]
    fn wood_and_rubber_knock_and_do_not_grind() {
        let against = |kind, blow: f64| {
            let weight = 10_000.0;
            let impact = Impact {
                point: DVec3::ZERO,
                normal: DVec3::Z,
                slip: DVec3::X * 10.0,
                impulse: weight / 60.0,
                peak: blow * weight,
                surface: Surface {
                    friction: 0.6,
                    kind,
                },
            };
            clash(&[impact], weight, 1.0 / 60.0)
        };
        // A cone at 15 m/s, a crate that is pushed along.
        let (cone, pushed) = (
            against(SurfaceKind::Rubber, 6.0),
            against(SurfaceKind::Wood, 0.3),
        );
        assert!(cone.knock > 0.5 && cone.crunch < 0.1 && cone.scrape == 0.0);
        assert_eq!(pushed, Clash::default());
        let barrel = against(SurfaceKind::Metal, 6.0);
        assert!(barrel.knock == 0.0 && barrel.scrape > 0.5);
    }

    #[test]
    fn a_part_that_bends_is_heard_as_loud_at_any_frame_rate() {
        let frame = 1.0 / 60.0;
        // The work of a pole on the wing of a plane, in a frame: at 5, 15 and 30 m/s.
        let [touch, hit, wreck] = [7.0, 30.0, 70.0].map(|power| bending(power * frame, frame));
        assert!(touch > 0.03 && hit > touch + 0.2 && wreck == 1.0);
        assert_eq!(bending(30.0 * 2.0 * frame, 2.0 * frame), hit);
        // Straight, bent already, or in a frame without a step.
        assert_eq!(bending(0.0, frame), 0.0);
        assert_eq!(bending(0.0, 0.0), 0.0);
    }

    #[test]
    fn a_crunch_is_heard_over_the_engine_and_dies_and_nothing_clips() {
        // Everything a car can sound like at once.
        let dials = Arc::new(Dials::default());
        dials.rpm.set(6500.0);
        dials.throttle.set(1.0);
        let mut synth = Synth::new(dials.clone());
        synth.by_ref().take(RATE as usize).for_each(drop);
        let (before, _) = loudness(&mut synth);
        dials.scrape.set(1.0);
        synth.by_ref().take(RATE as usize / 4).for_each(drop);
        let (scraping, peak) = loudness(&mut synth);
        assert!(scraping > 1.1 * before, "{scraping} {before}");
        assert!(peak < 0.99, "it clips");
        dials.crunch.set(1.0);
        synth.by_ref().take(RATE as usize / 60).for_each(drop);
        dials.crunch.set(0.0);
        let tenth = RATE as usize / 10;
        let chunk: Vec<f32> = synth.by_ref().take(tenth).collect();
        let hit = (chunk.iter().map(|s| s * s).sum::<f32>() / tenth as f32).sqrt();
        let highest = chunk.iter().fold(0.0_f32, |p, s| p.max(s.abs()));
        dials.scrape.set(0.0);
        synth.by_ref().take(2 * RATE as usize).for_each(drop);
        let (after, _) = loudness(&mut synth);
        println!("engine {before:.3}, scraping {scraping:.3}, hit {hit:.3} ({highest:.2})");
        assert!(hit > 1.5 * before, "{hit} {before}");
        assert!(highest < 0.99, "it clips: {highest}");
        assert!((after - before).abs() < 0.05 * before, "{after} {before}");
    }

    /// Writes what accidents sound like, to be listened to: a wall at 3, 10 and 20 m/s, a slide.
    #[test]
    #[ignore = "writes a file"]
    fn sample_of_accidents() {
        let dials = Arc::new(Dials::default());
        dials.rpm.set(900.0);
        let mut synth = Synth::new(dials.clone());
        let mut samples = Vec::new();
        for (speed, on_its_roof, seconds) in [
            (3.0, false, 3.0),
            (10.0, false, 2.0),
            (20.0, false, 2.0),
            (20.0, true, 7.0),
        ] {
            for clash in accident(speed, on_its_roof, seconds) {
                dials.crunch.set(clash.crunch);
                dials.scrape.set(clash.scrape);
                samples.extend(synth.by_ref().take(RATE as usize / 60));
            }
        }
        write_wav(&samples);
    }

    /// A jet alone, turning at `rpm`, after half a second to settle.
    fn jet_alone(rpm: f32, thrust: f32) -> Synth {
        let dials = Arc::new(Dials::default());
        dials.jet.store(true, Ordering::Relaxed);
        dials.rpm.set(rpm);
        dials.thrust.set(thrust);
        let mut synth = Synth::new(dials);
        synth.by_ref().take(RATE as usize / 2).for_each(drop);
        synth
    }

    #[test]
    fn a_jet_whistles_with_the_revs_and_roars_with_the_thrust() {
        for rpm in [9000.0, 17_000.0] {
            let samples: Vec<f32> = jet_alone(rpm, 0.0).take(RATE as usize).collect();
            for blades in BLADES {
                let pitch = rpm / 60.0 * blades;
                let (note, beside) = (power(&samples, pitch), power(&samples, 1.07 * pitch));
                assert!(note > 100.0 * beside, "no whistle at {pitch} Hz");
            }
        }
        let of = |rpm, thrust| loudness(&mut jet_alone(rpm, thrust)).0;
        let (idle, half, full) = (of(9000.0, 0.03), of(14_700.0, 0.5), of(17_000.0, 1.0));
        let piston = small_speaker(6500.0, 1.0);
        println!("jet: {idle:.3} idle, {half:.3} half, {full:.3} full; a car flat out {piston:.3}");
        assert!(idle > 0.01 && half > 2.0 * idle && full > 1.3 * half);
        assert!(full < 2.0 * piston, "{full} {piston}");
    }

    #[test]
    fn a_jet_at_full_speed_with_the_warning_on_does_not_clip() {
        let mut synth = jet_alone(17_000.0, 1.0);
        synth.dials.airspeed.set(210.0);
        synth.dials.warning.set(1.0);
        synth.by_ref().take(RATE as usize / 2).for_each(drop);
        let (_, peak) = loudness(&mut synth);
        println!("loudest sample {peak:.2}");
        assert!(peak < 0.99, "it clips: {peak}");
    }

    /// Writes what a jet sounds like, to be listened to: idle, take-off, climb, throttle closed.
    #[test]
    #[ignore = "writes a file"]
    fn sample_of_a_jet() {
        let file = include_str!("../../../assets/vehicles/jet.toml");
        let plane = triphibian_sim::PlaneConfig::from_toml(file).expect("a sound file");
        let most = plane.jet.expect("a jet").static_thrust;
        let asphalt = Surface {
            friction: 1.0,
            kind: SurfaceKind::Asphalt,
        };
        let mut sim = Simulation::new(PlaneWorld::flat(asphalt));
        let id = sim.spawn(plane.vehicle(DVec3::ZERO, DQuat::IDENTITY));
        let dials = Arc::new(Dials::default());
        dials.jet.store(true, Ordering::Relaxed);
        dials.rpm.set(9000.0);
        let mut synth = Synth::new(dials.clone());
        synth.by_ref().take(RATE as usize).for_each(drop);
        let mut samples = Vec::new();
        for frame in 0..32 * 60 {
            let state = sim.state(id);
            let nose = (state.rotation * DVec3::NEG_Z).y;
            sim.set_controls(
                id,
                triphibian_sim::Controls {
                    throttle: if (3 * 60..25 * 60).contains(&frame) {
                        1.0
                    } else {
                        0.0
                    },
                    pitch: if state.velocity.length() > 50.0 && nose < 0.2 {
                        0.5
                    } else {
                        0.0
                    },
                    ..Default::default()
                },
            );
            for _ in 0..4 {
                sim.step();
            }
            let engine = sim.telemetry(id).engines[0];
            dials.rpm.set((engine.speed * 30.0 / PI) as f32);
            dials.thrust.set((engine.thrust / most) as f32);
            dials.airspeed.set(state.velocity.length() as f32);
            samples.extend(synth.by_ref().take(RATE as usize / 60));
        }
        write_wav(&samples);
    }

    /// A rotor and its engine, after half a second to settle.
    fn rotor_alone(beat: f32, lift: f32, throttle: f32) -> Synth {
        let dials = Arc::new(Dials::default());
        dials.rpm.set(ROTOR_ENGINE_RPM as f32);
        dials.throttle.set(throttle);
        dials.beat.set(beat);
        dials.lift.set(lift);
        let mut synth = Synth::new(dials);
        synth.by_ref().take(RATE as usize / 2).for_each(drop);
        synth
    }

    #[test]
    fn the_blades_of_a_rotor_beat_as_they_go_by_and_harder_the_more_they_lift() {
        // Two blades at 400 turns a minute.
        let beat = 40.0 / 3.0;
        let samples: Vec<f32> = rotor_alone(beat, 1.0, 0.6)
            .take(3 * RATE as usize)
            .collect();
        // How loud it is in each hundredth of a second, and how much of that comes and goes with the
        // blades.
        let loud: Vec<f32> = samples
            .chunks(RATE as usize / 100)
            .map(|c| (c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32).sqrt())
            .collect();
        let mean = loud.iter().sum::<f32>() / loud.len() as f32;
        let swing = |rate: f32| {
            let (mut c, mut s) = (0.0, 0.0);
            for (i, l) in loud.iter().enumerate() {
                let angle = std::f32::consts::TAU * rate * i as f32 / 100.0;
                c += (l - mean) * angle.cos();
                s += (l - mean) * angle.sin();
            }
            2.0 * c.hypot(s) / loud.len() as f32 / mean
        };
        let of = |lift| loudness(&mut rotor_alone(beat, lift, 0.6));
        let (idle, hover) = (of(0.0).0, of(1.0).0);
        println!(
            "beat {:.2} of the loudness, beside it {:.2}; {idle:.3} standing, {hover:.3} hovering",
            swing(beat),
            swing(1.37 * beat)
        );
        assert!(swing(beat) > 0.4 && swing(1.37 * beat) < 0.15);
        assert!(hover > 1.3 * idle && idle > 0.02);
        // Next to a car flat out it is neither lost nor deafening.
        let car = small_speaker(6500.0, 1.0);
        assert!(hover > 0.5 * car && hover < 2.0 * car, "{hover} {car}");
        let mut most = rotor_alone(beat, 1.5, 1.0);
        most.dials.airspeed.set(62.0);
        let (_, peak) = loudness(&mut most);
        assert!(peak < 0.99, "it clips: {peak}");
    }

    /// Writes what a helicopter sounds like, to be listened to: standing, up, forwards, let go, down.
    #[test]
    #[ignore = "writes a file"]
    fn sample_of_a_helicopter() {
        let config = triphibian_sim::HelicopterConfig::standard();
        let asphalt = Surface {
            friction: 1.0,
            kind: SurfaceKind::Asphalt,
        };
        let mut sim = Simulation::new(PlaneWorld::flat(asphalt));
        let id = sim.spawn(config.vehicle(DVec3::ZERO, DQuat::IDENTITY));
        let dials = Arc::new(Dials::default());
        let mut synth = Synth::new(dials.clone());
        let mut samples = Vec::new();
        for frame in 0..32 * 60 {
            let time = f64::from(frame) / 60.0;
            let (throttle, pitch) = match time {
                t if t < 4.0 => (0.5, 0.0),
                t if t < 9.0 => (1.0, 0.0),
                t if t < 18.0 => (0.5, -1.0),
                t if t < 23.0 => (0.5, 0.0),
                _ => (0.0, 0.0),
            };
            sim.set_controls(
                id,
                triphibian_sim::Controls {
                    throttle,
                    pitch,
                    ..Default::default()
                },
            );
            for _ in 0..4 {
                sim.step();
            }
            let telemetry = sim.telemetry(id);
            let rotor = telemetry.rotor.expect("a rotor");
            dials.rpm.set((rotor.speed * ROTOR_ENGINE_RPM) as f32);
            dials.throttle.set(telemetry.engines[0].throttle as f32);
            dials
                .beat
                .set((rotor.speed * config.rotor.rpm / 30.0) as f32);
            dials
                .lift
                .set((rotor.thrust / (config.body.mass * GRAVITY)) as f32);
            dials.airspeed.set(sim.state(id).velocity.length() as f32);
            samples.extend(synth.by_ref().take(RATE as usize / 60));
        }
        write_wav(&samples);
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
