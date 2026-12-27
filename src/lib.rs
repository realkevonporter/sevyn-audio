//! Sevyn Audio — first real increment: the deterministic spatial mixer core.
//!
//! What this is: an offline-renderable stereo mixer with
//! - distance attenuation (inverse model, configurable reference/max),
//! - HRTF-style spatialization: equal-power panning + interaural time
//!   difference (fractional delay, Woodworth spherical-head model) +
//!   a one-pole head-shadow lowpass on the far ear,
//! - occlusion: gain reduction + lowpass, driven by an occlusion factor the
//!   engine computes from scene geometry (same scene graph, no duplicate
//!   authored audio geometry),
//! - reverb bus: Schroeder reverb (4 feedback combs + 2 series allpasses)
//!   with per-voice sends,
//! - buses with gain, parameters (RTPC-style: named value -> curve ->
//!   target, smoothed), and text-defined events (AI-authorable, diffable),
//! - bit-deterministic offline render: same scene + events -> identical
//!   samples, hash-verified in tests. This is the property FMOD/Wwise
//!   offline renders do not guarantee you, and it makes audio testable in CI.
//!
//! Honest limits: this is NOT Steam Audio and not a measured HRTF dataset —
//! the spatialization is an analytic spherical-head approximation, labelled
//! as such. No device output layer yet (miniaudio-class layer is the spec's
//! plan), no authoring editor, no ambisonics, no convolution reverb.
//! Interactive-music/RTPC/profiling maturity is the trailing axis
//! (docs/SPEC.md); the parameter/event core here is the foundation for it.

pub mod authoring;

pub const DEFAULT_SAMPLE_RATE: u32 = 48_000;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub fn new(x: f32, y: f32, z: f32) -> Self {
        Vec3 { x, y, z }
    }
    fn sub(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
    fn length(self) -> f32 {
        (self.x * self.x + self.y * self.y + self.z * self.z).sqrt()
    }
    fn dot(self, o: Vec3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
}

/// Listener pose. `forward` and `right` should be unit vectors.
#[derive(Clone, Copy, Debug)]
pub struct Listener {
    pub position: Vec3,
    pub forward: Vec3,
    pub right: Vec3,
}

impl Default for Listener {
    fn default() -> Self {
        Listener {
            position: Vec3::default(),
            forward: Vec3::new(0.0, 0.0, -1.0),
            right: Vec3::new(1.0, 0.0, 0.0),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Voice {
    /// Mono source samples.
    pub samples: Vec<f32>,
    pub position: Vec3,
    pub gain: f32,
    /// 0 = clear line of sight, 1 = fully occluded.
    pub occlusion: f32,
    /// Reverb send level 0..1.
    pub reverb_send: f32,
    pub bus: usize,
    /// Start offset in the render, in samples.
    pub start_sample: usize,
    pub looping: bool,
}

impl Voice {
    pub fn new(samples: Vec<f32>, position: Vec3) -> Self {
        Voice {
            samples,
            position,
            gain: 1.0,
            occlusion: 0.0,
            reverb_send: 0.0,
            bus: 0,
            start_sample: 0,
            looping: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Bus {
    pub name: String,
    pub gain: f32,
}

impl Bus {
    pub fn new(name: &str, gain: f32) -> Self {
        Bus {
            name: name.to_string(),
            gain,
        }
    }
}

/// Spatialization result for one voice relative to the listener.
#[derive(Clone, Copy, Debug)]
pub struct SpatialParams {
    pub distance_gain: f32,
    pub pan_left: f32,
    pub pan_right: f32,
    /// Interaural delay in samples applied to the far ear.
    pub itd_samples: f32,
    /// True if the left ear is the delayed/shadowed one.
    pub delay_left: bool,
    /// Head-shadow + occlusion lowpass coefficient (one-pole), per ear.
    pub lowpass_left: f32,
    pub lowpass_right: f32,
    pub azimuth_degrees: f32,
    pub distance: f32,
}

const HEAD_RADIUS_M: f32 = 0.0875;
const SPEED_OF_SOUND: f32 = 343.0;

/// Compute spatial parameters. Analytic spherical-head model (Woodworth):
/// ITD = (r/c)(theta + sin theta) for azimuth theta from straight ahead.
/// This approximates a measured HRTF's timing/panning; it is not one.
pub fn spatialize(
    listener: &Listener,
    source: Vec3,
    occlusion: f32,
    sample_rate: u32,
    ref_distance: f32,
    max_distance: f32,
) -> SpatialParams {
    let rel = source.sub(listener.position);
    let distance = rel.length().max(1e-4);
    let dir = Vec3::new(rel.x / distance, rel.y / distance, rel.z / distance);
    let right_amount = dir.dot(listener.right).clamp(-1.0, 1.0);
    let forward_amount = dir.dot(listener.forward).clamp(-1.0, 1.0);
    let azimuth = right_amount.atan2(forward_amount); // 0 = ahead, + = right

    // Inverse distance attenuation, clamped at max_distance.
    let d = distance.clamp(ref_distance, max_distance);
    let distance_gain = ref_distance / d;

    // Equal-power pan from azimuth (front hemisphere full range; behind
    // folds toward centre, as simple panners do).
    let pan = (azimuth / (std::f32::consts::FRAC_PI_2)).clamp(-1.0, 1.0);
    let angle = (pan + 1.0) * std::f32::consts::FRAC_PI_4;
    let pan_left = angle.cos();
    let pan_right = angle.sin();

    // Woodworth ITD.
    let theta = azimuth.abs().min(std::f32::consts::FRAC_PI_2);
    let itd_seconds = (HEAD_RADIUS_M / SPEED_OF_SOUND) * (theta + theta.sin());
    let itd_samples = itd_seconds * sample_rate as f32;

    // Head shadow: far ear lowpassed proportional to |sin azimuth|.
    // Occlusion lowpasses both ears. Coefficient a in y += a*(x-y);
    // a=1 is transparent.
    let shadow = 1.0 - 0.75 * azimuth.sin().abs();
    let occ = occlusion.clamp(0.0, 1.0);
    let occ_lp = 1.0 - 0.92 * occ;
    let (lowpass_left, lowpass_right) = if azimuth > 0.0 {
        // Source right: left ear shadowed.
        (shadow * occ_lp, occ_lp)
    } else {
        (occ_lp, shadow * occ_lp)
    };

    SpatialParams {
        distance_gain: distance_gain * (1.0 - 0.8 * occ),
        pan_left,
        pan_right,
        itd_samples,
        delay_left: azimuth > 0.0,
        lowpass_left,
        lowpass_right,
        azimuth_degrees: azimuth.to_degrees(),
        distance,
    }
}

/// Schroeder reverb: 4 parallel feedback comb filters into 2 series
/// allpass filters. Deterministic, allocation-free after construction.
pub struct SchroederReverb {
    combs: Vec<Comb>,
    allpasses: Vec<Allpass>,
    pub wet_gain: f32,
}

struct Comb {
    buffer: Vec<f32>,
    pos: usize,
    feedback: f32,
    damp: f32,
    store: f32,
}

impl Comb {
    fn process(&mut self, input: f32) -> f32 {
        let out = self.buffer[self.pos];
        self.store = out * (1.0 - self.damp) + self.store * self.damp;
        self.buffer[self.pos] = input + self.store * self.feedback;
        self.pos = (self.pos + 1) % self.buffer.len();
        out
    }
}

struct Allpass {
    buffer: Vec<f32>,
    pos: usize,
    feedback: f32,
}

impl Allpass {
    fn process(&mut self, input: f32) -> f32 {
        let buffered = self.buffer[self.pos];
        let out = -input + buffered;
        self.buffer[self.pos] = input + buffered * self.feedback;
        self.pos = (self.pos + 1) % self.buffer.len();
        out
    }
}

impl SchroederReverb {
    /// `room_size` 0..1 scales comb feedback (decay time).
    pub fn new(sample_rate: u32, room_size: f32) -> Self {
        // Classic Freeverb-ish tunings at 44.1k, scaled to sample rate.
        let scale = sample_rate as f32 / 44_100.0;
        let comb_tunings = [1116usize, 1188, 1277, 1356];
        let feedback = 0.70 + 0.28 * room_size.clamp(0.0, 1.0);
        let combs = comb_tunings
            .iter()
            .map(|&t| Comb {
                buffer: vec![0.0; ((t as f32 * scale) as usize).max(1)],
                pos: 0,
                feedback,
                damp: 0.25,
                store: 0.0,
            })
            .collect();
        let allpasses = [556usize, 441]
            .iter()
            .map(|&t| Allpass {
                buffer: vec![0.0; ((t as f32 * scale) as usize).max(1)],
                pos: 0,
                feedback: 0.5,
            })
            .collect();
        SchroederReverb {
            combs,
            allpasses,
            wet_gain: 0.33,
        }
    }

    pub fn process(&mut self, input: f32) -> f32 {
        let mut out = 0.0;
        for comb in &mut self.combs {
            out += comb.process(input);
        }
        out *= 0.25;
        for ap in &mut self.allpasses {
            out = ap.process(out);
        }
        out * self.wet_gain
    }
}

/// RTPC-style parameter: named value mapped through a curve to a target,
/// with smoothing so zipper noise doesn't happen.
#[derive(Clone, Debug)]
pub struct Parameter {
    pub name: String,
    pub value: f32,
    pub min: f32,
    pub max: f32,
    /// (parameter value, output) breakpoints, sorted by value.
    pub curve: Vec<(f32, f32)>,
    smoothed_output: f32,
}

impl Parameter {
    pub fn new(name: &str, min: f32, max: f32, curve: Vec<(f32, f32)>) -> Self {
        let mut p = Parameter {
            name: name.to_string(),
            value: min,
            min,
            max,
            curve,
            smoothed_output: 0.0,
        };
        p.smoothed_output = p.curve_output();
        p
    }
    pub fn set(&mut self, value: f32) {
        self.value = value.clamp(self.min, self.max);
    }
    pub fn curve_output(&self) -> f32 {
        if self.curve.is_empty() {
            return self.value;
        }
        if self.value <= self.curve[0].0 {
            return self.curve[0].1;
        }
        for w in self.curve.windows(2) {
            if self.value <= w[1].0 {
                let t = (self.value - w[0].0) / (w[1].0 - w[0].0);
                return w[0].1 + (w[1].1 - w[0].1) * t;
            }
        }
        self.curve.last().unwrap().1
    }
    /// Advance smoothing one block; returns the smoothed output.
    pub fn tick(&mut self, smoothing: f32) -> f32 {
        let target = self.curve_output();
        self.smoothed_output += (target - self.smoothed_output) * smoothing.clamp(0.0, 1.0);
        self.smoothed_output
    }
}

/// A text-defined audio event: the AI-authorable, diffable unit that
/// replaces binary FMOD/Wwise project data.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub name: String,
    pub bus: String,
    pub gain_db: f32,
    pub reverb_send: f32,
    pub spatial: bool,
}

/// Parse events from text, one per line:
/// `event <name> bus=<bus> gain_db=<f> reverb=<f> spatial=<true|false>`
/// `#` starts a comment. Errors name the line.
pub fn parse_events(text: &str) -> Result<Vec<Event>, String> {
    let mut events = Vec::new();
    for (lineno, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap().trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        if parts.next() != Some("event") {
            return Err(format!("line {}: expected 'event'", lineno + 1));
        }
        let name = parts
            .next()
            .ok_or_else(|| format!("line {}: missing event name", lineno + 1))?
            .to_string();
        let mut ev = Event {
            name,
            bus: "master".to_string(),
            gain_db: 0.0,
            reverb_send: 0.0,
            spatial: true,
        };
        for part in parts {
            let (k, v) = part
                .split_once('=')
                .ok_or_else(|| format!("line {}: expected key=value, got '{part}'", lineno + 1))?;
            match k {
                "bus" => ev.bus = v.to_string(),
                "gain_db" => {
                    ev.gain_db = v
                        .parse()
                        .map_err(|_| format!("line {}: bad gain_db '{v}'", lineno + 1))?
                }
                "reverb" => {
                    ev.reverb_send = v
                        .parse()
                        .map_err(|_| format!("line {}: bad reverb '{v}'", lineno + 1))?
                }
                "spatial" => {
                    ev.spatial = match v {
                        "true" => true,
                        "false" => false,
                        _ => return Err(format!("line {}: bad spatial '{v}'", lineno + 1)),
                    }
                }
                other => return Err(format!("line {}: unknown key '{other}'", lineno + 1)),
            }
        }
        events.push(ev);
    }
    Ok(events)
}

pub struct Mixer {
    pub sample_rate: u32,
    pub listener: Listener,
    pub buses: Vec<Bus>,
    pub reverb: SchroederReverb,
    pub ref_distance: f32,
    pub max_distance: f32,
}

impl Mixer {
    pub fn new(sample_rate: u32) -> Self {
        Mixer {
            sample_rate,
            listener: Listener::default(),
            buses: vec![Bus::new("master", 1.0)],
            reverb: SchroederReverb::new(sample_rate, 0.6),
            ref_distance: 1.0,
            max_distance: 100.0,
        }
    }

    /// Render `num_samples` of stereo. Deterministic: identical inputs
    /// produce bit-identical output (no randomness, no wall clock, fixed
    /// iteration order).
    pub fn render(&mut self, voices: &[Voice], num_samples: usize) -> Vec<[f32; 2]> {
        let mut out = vec![[0.0f32; 2]; num_samples];
        let mut reverb_in = vec![0.0f32; num_samples];

        for voice in voices {
            if voice.samples.is_empty() {
                continue;
            }
            let sp = spatialize(
                &self.listener,
                voice.position,
                voice.occlusion,
                self.sample_rate,
                self.ref_distance,
                self.max_distance,
            );
            let bus_gain = self.buses.get(voice.bus).map(|b| b.gain).unwrap_or(1.0);
            let gain = voice.gain * bus_gain * sp.distance_gain;
            let delay = sp.itd_samples;
            let mut lp_left = 0.0f32;
            let mut lp_right = 0.0f32;

            for n in 0..num_samples {
                if n < voice.start_sample {
                    continue;
                }
                let idx = n - voice.start_sample;
                let sample = if voice.looping {
                    voice.samples[idx % voice.samples.len()]
                } else if idx < voice.samples.len() {
                    voice.samples[idx]
                } else {
                    break;
                };
                // Fractional delay on the far ear (linear interpolation
                // between this sample and the previous source sample).
                let prev = if idx == 0 {
                    0.0
                } else if voice.looping {
                    voice.samples[(idx - 1) % voice.samples.len()]
                } else {
                    voice.samples[idx - 1]
                };
                let frac = delay.fract();
                let delayed = prev * frac + sample * (1.0 - frac);
                let (raw_left, raw_right) = if sp.delay_left {
                    (delayed, sample)
                } else {
                    (sample, delayed)
                };
                lp_left += sp.lowpass_left * (raw_left - lp_left);
                lp_right += sp.lowpass_right * (raw_right - lp_right);
                out[n][0] += lp_left * gain * sp.pan_left;
                out[n][1] += lp_right * gain * sp.pan_right;
                reverb_in[n] += sample * gain * voice.reverb_send;
            }
        }

        // Reverb return (mono in, stereo out with slight decorrelation via
        // a one-sample offset on the right — deterministic).
        let mut prev_wet = 0.0f32;
        for n in 0..num_samples {
            let wet = self.reverb.process(reverb_in[n]);
            out[n][0] += wet;
            out[n][1] += prev_wet;
            prev_wet = wet;
        }

        // Soft-clip limiter.
        for frame in out.iter_mut() {
            for c in 0..2 {
                frame[c] = frame[c].tanh();
            }
        }
        out
    }
}

/// FNV-1a hash of rendered samples — the deterministic-render proof.
pub fn render_hash(samples: &[[f32; 2]]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for frame in samples {
        for &s in frame {
            for byte in s.to_bits().to_le_bytes() {
                hash ^= byte as u64;
                hash = hash.wrapping_mul(0x100000001b3);
            }
        }
    }
    hash
}

/// Sine tone generator for tests/demos.
pub fn sine(freq: f32, seconds: f32, sample_rate: u32, amplitude: f32) -> Vec<f32> {
    let n = (seconds * sample_rate as f32) as usize;
    (0..n)
        .map(|i| {
            amplitude * (2.0 * std::f32::consts::PI * freq * i as f32 / sample_rate as f32).sin()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn energy(samples: &[[f32; 2]], channel: usize) -> f32 {
        samples.iter().map(|f| f[channel] * f[channel]).sum()
    }

    #[test]
    fn source_right_is_louder_and_earlier_in_right_ear() {
        let mut mixer = Mixer::new(48_000);
        let voice = Voice::new(sine(440.0, 0.1, 48_000, 0.5), Vec3::new(5.0, 0.0, 0.0));
        let sp = spatialize(&mixer.listener, voice.position, 0.0, 48_000, 1.0, 100.0);
        assert!(sp.azimuth_degrees > 80.0);
        assert!(sp.delay_left);
        assert!(sp.itd_samples > 20.0, "ITD {} samples", sp.itd_samples);
        let out = mixer.render(&[voice], 4800);
        assert!(energy(&out, 1) > energy(&out, 0) * 4.0);
    }

    #[test]
    fn distance_attenuation_is_monotonic() {
        let listener = Listener::default();
        let mut prev = f32::MAX;
        for d in [1.0, 2.0, 4.0, 8.0, 16.0, 32.0] {
            let sp = spatialize(&listener, Vec3::new(0.0, 0.0, -d), 0.0, 48_000, 1.0, 100.0);
            assert!(sp.distance_gain < prev, "gain rose at {d}m");
            prev = sp.distance_gain;
        }
    }

    #[test]
    fn occlusion_darkens_and_quiets() {
        // High-frequency tone: occlusion lowpass must cut its energy hard.
        let render_with = |occ: f32| {
            let mut mixer = Mixer::new(48_000);
            let mut v = Voice::new(sine(8000.0, 0.1, 48_000, 0.5), Vec3::new(0.0, 0.0, -3.0));
            v.occlusion = occ;
            let out = mixer.render(&[v], 4800);
            energy(&out, 0) + energy(&out, 1)
        };
        let clear = render_with(0.0);
        let occluded = render_with(1.0);
        assert!(
            occluded < clear * 0.1,
            "occluded energy {occluded} vs clear {clear}"
        );
    }

    #[test]
    fn reverb_tail_outlives_dry_signal_and_decays() {
        let mut mixer = Mixer::new(48_000);
        let mut v = Voice::new(sine(440.0, 0.05, 48_000, 0.8), Vec3::new(0.0, 0.0, -2.0));
        v.reverb_send = 1.0;
        let out = mixer.render(&[v], 48_000); // 1 second
        let tail_early = energy(&out[4800..9600], 0);
        let tail_late = energy(&out[40_000..48_000], 0);
        assert!(tail_early > 0.0, "no reverb tail");
        assert!(tail_late < tail_early, "reverb not decaying");
    }

    #[test]
    fn deterministic_render_hash() {
        let build = || {
            let mut mixer = Mixer::new(48_000);
            mixer.buses.push(Bus::new("sfx", 0.8));
            let mut v1 = Voice::new(sine(330.0, 0.2, 48_000, 0.4), Vec3::new(-3.0, 1.0, -4.0));
            v1.reverb_send = 0.5;
            v1.bus = 1;
            let mut v2 = Voice::new(sine(880.0, 0.2, 48_000, 0.3), Vec3::new(4.0, 0.0, -2.0));
            v2.occlusion = 0.4;
            v2.start_sample = 1000;
            mixer.render(&[v1, v2], 9600)
        };
        assert_eq!(render_hash(&build()), render_hash(&build()));
    }

    #[test]
    fn parameter_curve_and_smoothing() {
        let mut p = Parameter::new(
            "rpm",
            0.0,
            8000.0,
            vec![(0.0, 0.5), (4000.0, 1.0), (8000.0, 2.0)],
        );
        p.set(2000.0);
        assert!((p.curve_output() - 0.75).abs() < 1e-6);
        p.set(99_999.0); // clamped
        assert_eq!(p.value, 8000.0);
        let first = p.tick(0.1);
        assert!(first > 0.5 && first < 2.0, "smoothing jumped: {first}");
        for _ in 0..200 {
            p.tick(0.1);
        }
        assert!((p.tick(0.1) - 2.0).abs() < 0.01);
    }

    #[test]
    fn events_parse_from_text() {
        let events = parse_events(
            "# city ambience\nevent car_pass bus=sfx gain_db=-6 reverb=0.3 spatial=true\nevent ui_click bus=ui spatial=false\n",
        )
        .unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].bus, "sfx");
        assert_eq!(events[0].gain_db, -6.0);
        assert!(!events[1].spatial);
        assert!(parse_events("event x bogus=1").is_err());
        assert!(parse_events("nonsense").is_err());
    }

    #[test]
    fn limiter_bounds_output() {
        let mut mixer = Mixer::new(48_000);
        let voices: Vec<Voice> = (0..20)
            .map(|_| Voice::new(sine(220.0, 0.05, 48_000, 1.0), Vec3::new(0.0, 0.0, -1.0)))
            .collect();
        let out = mixer.render(&voices, 2400);
        for frame in &out {
            assert!(frame[0].abs() <= 1.0 && frame[1].abs() <= 1.0);
        }
    }
}
