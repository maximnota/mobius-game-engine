//! What can be done to a sound on its way to the speakers: tone, echo, reverb, pitch... All of
//! them can be changed while the sound plays.

/// Levels and gains are in decibels, times in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SoundEffect {
    Equalizer { low: f32, mid: f32, high: f32 },
    Reverb { decay: f32, dry: f32, wet: f32 },
    Echo { delay: f32, feedback: f32, dry: f32, wet: f32 },
    /// How many times higher (2: an octave up), at the same speed.
    Pitch(f32),
    Compressor { threshold: f32, ratio: f32, attack: f32, release: f32, makeup: f32 },
    /// From 0 to 1.
    Distortion(f32),
    /// Louder and quieter, `rate` times a second.
    Tremolo { rate: f32, depth: f32 },
    /// A wavering copy of the sound mixed in: slow and deep for a chorus, quick and short for a
    /// flange (`longest`: how far behind it gets).
    Waver { rate: f32, depth: f32, mix: f32, longest: f32 },
    /// Only what's below (or, with `high`, above) this many hertz.
    Filter { cutoff: f32, high: bool },
}

impl SoundEffect {
    /// Whether one can turn into the other without starting the sound again.
    pub fn like(&self, other: &SoundEffect) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }
}

type Sample = [f32; 2];

fn amplitude(decibels: f32) -> f32 {
    if decibels <= -79.0 { 0.0 } else { 10f32.powf(decibels / 20.0) }
}

/// The last few seconds of a sound.
struct Tape {
    kept: Vec<Sample>,
    at: usize,
}

impl Tape {
    fn new(samples: usize) -> Self {
        Self { kept: vec![[0.0; 2]; samples.max(2)], at: 0 }
    }

    fn push(&mut self, s: Sample) {
        self.at = (self.at + 1) % self.kept.len();
        self.kept[self.at] = s;
    }

    /// What was pushed this many samples ago (0: the last), between two if it isn't whole.
    fn ago(&self, samples: f32) -> Sample {
        let samples = samples.clamp(0.0, (self.kept.len() - 2) as f32);
        let (whole, part) = (samples as usize, samples.fract());
        let at = |i: usize| self.kept[(self.at + self.kept.len() - i) % self.kept.len()];
        let (a, b) = (at(whole), at(whole + 1));
        [0, 1].map(|c| a[c] + (b[c] - a[c]) * part)
    }
}

/// An effect at work on one sound.
pub(super) struct Working {
    pub(super) now: SoundEffect,
    rate: f32,
    tape: Tape,
    /// The reverb's echoes off the walls, each a different way away, and how bright each still is.
    walls: Vec<(Tape, Sample)>,
    low: [Sample; 2],
    loud: f32,
    turn: f32,
}

impl Working {
    pub(super) fn new(now: SoundEffect, rate: f32) -> Self {
        let seconds = match now {
            SoundEffect::Echo { .. } => 5.0,
            SoundEffect::Pitch(_) => 0.2,
            SoundEffect::Waver { .. } => 0.1,
            _ => 0.0,
        };
        let walls = if matches!(now, SoundEffect::Reverb { .. }) { &[0.0297, 0.0371, 0.0411, 0.0437, 0.0533, 0.0617][..] } else { &[] };
        let walls = walls.iter().map(|s| (Tape::new((s * rate) as usize), [0.0; 2])).collect();
        Self { now, rate, tape: Tape::new((seconds * rate) as usize), walls, low: [[0.0; 2]; 2], loud: 0.0, turn: 0.0 }
    }

    /// What's below a frequency: a simple filter, whose state is `low[i]`.
    fn below(&mut self, i: usize, s: Sample, cutoff: f32) -> Sample {
        let k = 1.0 - (-std::f32::consts::TAU * cutoff.clamp(10.0, self.rate * 0.45) / self.rate).exp();
        for c in 0..2 {
            self.low[i][c] += (s[c] - self.low[i][c]) * k;
        }
        self.low[i]
    }

    /// A slow wave from 0 to 1.
    fn wave(&mut self, per_second: f32) -> f32 {
        self.turn = (self.turn + per_second / self.rate).fract();
        0.5 + 0.5 * (self.turn * std::f32::consts::TAU).sin()
    }

    pub(super) fn one(&mut self, s: Sample) -> Sample {
        match self.now {
            SoundEffect::Equalizer { low, mid, high } => {
                let (under, over) = (self.below(0, s, 400.0), self.below(1, s, 4000.0));
                let (low, mid, high) = (amplitude(low), amplitude(mid), amplitude(high));
                [0, 1].map(|c| under[c] * low + (over[c] - under[c]) * mid + (s[c] - over[c]) * high)
            }
            SoundEffect::Reverb { decay, dry, wet } => {
                let mut heard = [0.0; 2];
                let count = self.walls.len() as f32;
                for (tape, soft) in &mut self.walls {
                    let length = tape.kept.len() as f32;
                    let back = tape.ago(length - 2.0);
                    //(quieter by 60 dB after `decay` seconds)
                    let keep = 10f32.powf(-3.0 * length / self.rate / decay.max(0.1));
                    for c in 0..2 {
                        soft[c] += (back[c] - soft[c]) * 0.6;
                        heard[c] += back[c] / count * 1.5;
                    }
                    //(the sides swap at each wall, so it sounds wide)
                    tape.push([s[0] * 0.5 + soft[1] * keep, s[1] * 0.5 + soft[0] * keep]);
                }
                let (dry, wet) = (amplitude(dry), amplitude(wet));
                [0, 1].map(|c| s[c] * dry + heard[c] * wet)
            }
            SoundEffect::Echo { delay, feedback, dry, wet } => {
                let back = self.tape.ago(delay * self.rate);
                let feedback = feedback.clamp(0.0, 0.95);
                self.tape.push([0, 1].map(|c| s[c] + back[c] * feedback));
                let (dry, wet) = (amplitude(dry), amplitude(wet));
                [0, 1].map(|c| s[c] * dry + back[c] * wet)
            }
            SoundEffect::Pitch(times) => {
                //two readers going along the tape faster (or slower) than it's written, each faded
                //out as it's put back where it started
                self.tape.push(s);
                let window = 0.06 * self.rate;
                self.turn = (self.turn + (1.0 - times) / window).rem_euclid(1.0);
                let (a, b) = (self.turn, (self.turn + 0.5).fract());
                let (heard_a, heard_b) = (self.tape.ago(a * window + 1.0), self.tape.ago(b * window + 1.0));
                let weight = 1.0 - (2.0 * a - 1.0).abs();
                [0, 1].map(|c| heard_a[c] * weight + heard_b[c] * (1.0 - weight))
            }
            SoundEffect::Compressor { threshold, ratio, attack, release, makeup } => {
                let peak = s[0].abs().max(s[1].abs());
                let time = if peak > self.loud { attack } else { release };
                self.loud += (peak - self.loud) * (1.0 - (-1.0 / (time.max(0.0005) * self.rate)).exp());
                let over = (20.0 * self.loud.max(1e-5).log10() - threshold).max(0.0);
                let gain = amplitude(makeup - over * (1.0 - 1.0 / ratio.max(1.0)));
                s.map(|v| v * gain)
            }
            SoundEffect::Distortion(level) => {
                let drive = 1.0 + level.clamp(0.0, 1.0) * 20.0;
                s.map(|v| (v * drive).tanh() / drive.sqrt())
            }
            SoundEffect::Tremolo { rate, depth } => {
                let gain = 1.0 - depth.clamp(0.0, 1.0) * self.wave(rate);
                s.map(|v| v * gain)
            }
            SoundEffect::Waver { rate, depth, mix, longest } => {
                self.tape.push(s);
                let behind = (0.2 + 0.8 * depth.clamp(0.0, 1.0) * self.wave(rate)) * longest * self.rate;
                let copy = self.tape.ago(behind);
                let mix = mix.clamp(0.0, 1.0) * 0.5;
                [0, 1].map(|c| s[c] * (1.0 - mix) + copy[c] * mix)
            }
            SoundEffect::Filter { cutoff, high } => {
                let under = self.below(0, s, cutoff);
                let under = self.below(1, under, cutoff);
                if high { [0, 1].map(|c| s[c] - under[c]) } else { under }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48000.0;

    /// How loud a steady note is once it's gone through an effect, and how often it crosses zero.
    fn through(effect: SoundEffect, note: f32) -> (f32, f32) {
        let mut working = Working::new(effect, RATE);
        let (mut loud, mut crossings, mut last) = (0.0f32, 0, 0.0);
        for i in 0..RATE as usize {
            let v = (i as f32 / RATE * note * std::f32::consts::TAU).sin() * 0.5;
            let [out, _] = working.one([v, v]);
            assert!(out.is_finite() && out.abs() < 8.0, "{effect:?} gives {out}");
            if i > RATE as usize / 2 {
                loud = loud.max(out.abs());
                crossings += (out * last < 0.0) as u32;
            }
            last = out;
        }
        (loud, crossings as f32)
    }

    #[test]
    fn effects_do_what_they_say() {
        let quiet_lows = SoundEffect::Equalizer { low: -80.0, mid: 0.0, high: 0.0 };
        assert!(through(quiet_lows, 60.0).0 < 0.12);
        assert!(through(quiet_lows, 2000.0).0 > 0.4);
        assert!(through(SoundEffect::Filter { cutoff: 300.0, high: false }, 5000.0).0 < 0.02);
        assert!(through(SoundEffect::Filter { cutoff: 300.0, high: true }, 5000.0).0 > 0.4);
        let press = SoundEffect::Compressor { threshold: -20.0, ratio: 40.0, attack: 0.01, release: 0.1, makeup: 0.0 };
        assert!(through(press, 440.0).0 < 0.2);
        //an octave up crosses zero twice as often
        let (_, plain) = through(SoundEffect::Pitch(1.0), 440.0);
        let (_, up) = through(SoundEffect::Pitch(2.0), 440.0);
        assert!((up / plain - 2.0).abs() < 0.15, "{up} and {plain}");
        for effect in [SoundEffect::Tremolo { rate: 5.0, depth: 1.0 }, SoundEffect::Distortion(0.75), SoundEffect::Waver { rate: 5.0, depth: 0.45, mix: 0.85, longest: 0.01 }] {
            assert!(through(effect, 440.0).0 > 0.1);
        }
    }

    #[test]
    fn echoes_come_back_and_die_away() {
        for (effect, after) in [(SoundEffect::Echo { delay: 0.5, feedback: 0.5, dry: 0.0, wet: 0.0 }, 0.5), (SoundEffect::Reverb { decay: 1.5, dry: 0.0, wet: 0.0 }, 0.1)] {
            let mut working = Working::new(effect, RATE);
            let heard: Vec<f32> = (0..(RATE * 8.0) as usize).map(|i| working.one([(i < 200) as u8 as f32; 2])[0].abs()).collect();
            let loudest = |from: f32, to: f32| heard[(from * RATE) as usize..(to * RATE) as usize].iter().fold(0.0f32, |a, b| a.max(*b));
            assert!(loudest(after - 0.02, after + 0.1) > 0.05, "{effect:?}");
            assert!(loudest(7.0, 8.0) < 0.01, "{effect:?}");
        }
    }
}
