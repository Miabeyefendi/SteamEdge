//! The notification sounds of src/main/js/sounds.js, worked out here instead of by Web Audio. No sound files.

use std::f32::consts::TAU;
use std::sync::Mutex;

use rand::Rng;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use windows::core::PCWSTR;

const RATE: f32 = 44_100.0;

enum Source {
    Sine,
    Triangle,
    /// White noise through a filter
    Low(f32),
    Band(f32),
}

struct Voice {
    source: Source,
    at: f32,
    length: f32,
    gain: f32,
    attack: f32,
    /// The frequency passes through these
    path: &'static [f32],
}

const fn voice(source: Source, at: f32, length: f32, gain: f32, attack: f32, path: &'static [f32]) -> Voice {
    Voice { source, at, length, gain, attack, path }
}

use Source::{Band, Low, Sine, Triangle};

fn voices(name: &str) -> &'static [Voice] {
    match name {
        "hit" => {
            &const {
                [
                    voice(Low(0.7), 0.0, 0.09, 0.34, 0.001, &[6000.0, 900.0]),
                    voice(Triangle, 0.0, 0.55, 0.30, 0.008, &[190.0, 55.0]),
                    voice(Band(6.0), 0.04, 1.2, 0.09, 0.01, &[2400.0, 1600.0]),
                ]
            }
        }
        "thud" => {
            &const { [voice(Sine, 0.0, 1.1, 0.38, 0.008, &[110.0, 38.0]), voice(Low(1.0), 0.0, 0.07, 0.14, 0.001, &[1400.0, 300.0])] }
        }
        "drip" => {
            &const {
                [
                    voice(Sine, 0.0, 0.14, 0.22, 0.008, &[420.0, 1500.0]),
                    voice(Sine, 0.55, 0.16, 0.18, 0.008, &[380.0, 1300.0]),
                    voice(Sine, 1.15, 0.9, 0.16, 0.008, &[440.0, 1600.0]),
                ]
            }
        }
        "whoosh" => &const { [voice(Band(1.6), 0.0, 1.5, 0.30, 0.25, &[240.0, 1200.0, 5200.0, 2400.0, 500.0])] },
        // "knock", also for a name this version does not know
        _ => {
            &const {
                [
                    voice(Triangle, 0.0, 0.26, 0.32, 0.008, &[210.0, 70.0]),
                    voice(Triangle, 0.21, 0.26, 0.32, 0.008, &[210.0, 70.0]),
                    voice(Triangle, 0.42, 0.26, 0.32, 0.008, &[210.0, 70.0]),
                    voice(Low(1.0), 0.0, 0.05, 0.18, 0.001, &[3000.0, 600.0]),
                    voice(Low(1.0), 0.21, 0.05, 0.18, 0.001, &[3000.0, 600.0]),
                    voice(Low(1.0), 0.42, 0.05, 0.18, 0.001, &[3000.0, 600.0]),
                    voice(Low(1.0), 0.42, 0.9, 0.06, 0.02, &[900.0, 200.0]),
                ]
            }
        }
    }
}

// exponential between the points, as exponentialRampToValueAtTime
fn frequency(path: &[f32], part: f32) -> f32 {
    let steps = path.len() - 1;
    if steps == 0 {
        return path[0];
    }
    let place = part.clamp(0.0, 1.0) * steps as f32;
    let n = (place as usize).min(steps - 1);
    path[n] * (path[n + 1] / path[n]).powf(place - n as f32)
}

fn render(voices: &[Voice]) -> Vec<f32> {
    let end = voices.iter().map(|v| v.at + v.length).fold(0.0, f32::max);
    let mut out = vec![0.0; (end * RATE) as usize + 1];
    let mut random = rand::rng();
    for v in voices {
        let first = (v.at * RATE) as usize;
        let count = (v.length * RATE) as usize;
        let attack = v.attack.min(v.length * 0.5);
        let (mut phase, mut x1, mut x2, mut y1, mut y2) = (0.0f32, 0.0, 0.0, 0.0, 0.0);
        for (i, slot) in out.iter_mut().skip(first).take(count).enumerate() {
            let t = i as f32 / RATE;
            let level = if t < attack {
                0.0001 * (v.gain / 0.0001f32).powf(t / attack)
            } else {
                v.gain * (0.0001 / v.gain).powf((t - attack) / (v.length - attack))
            };
            let f = frequency(v.path, t / v.length);
            let sample = match v.source {
                Sine | Triangle => {
                    phase = (phase + f / RATE).fract();
                    if matches!(v.source, Sine) { (phase * TAU).sin() } else { 1.0 - 4.0 * (phase - 0.5).abs() }
                }
                // the cookbook biquads Web Audio uses; its low pass takes Q in decibels
                Low(q) | Band(q) => {
                    let x = random.random_range(-1.0f32..1.0);
                    let w = TAU * f.min(RATE * 0.45) / RATE;
                    let low = matches!(v.source, Low(_));
                    let alpha = w.sin() / (2.0 * if low { 10f32.powf(q / 20.0) } else { q });
                    let (b0, b1, b2) = if low {
                        let b = (1.0 - w.cos()) / 2.0;
                        (b, 2.0 * b, b)
                    } else {
                        (alpha, 0.0, -alpha)
                    };
                    let y = (b0 * x + b1 * x1 + b2 * x2 + 2.0 * w.cos() * y1 - (1.0 - alpha) * y2) / (1.0 + alpha);
                    (x2, x1, y2, y1) = (x1, x, y1, y);
                    y
                }
            };
            *slot += sample * level;
        }
    }
    out
}

// 16 bit mono
fn wav(samples: &[f32]) -> Vec<u8> {
    let data = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    for part in [16u32, 0x0001_0001, RATE as u32, RATE as u32 * 2, 0x0010_0002] {
        out.extend_from_slice(&part.to_le_bytes());
    }
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    out
}

/// Plays the tone chosen in the settings; "none" is silence.
pub fn play(name: &str) {
    // Windows reads the buffer while it plays: it stays here until the next sound takes its place
    static PLAYING: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    if name == "none" {
        return;
    }
    let sound = wav(&render(voices(name)));
    let mut playing = PLAYING.lock().unwrap();
    // SAFETY: stops what still reads the old buffer before it is dropped.
    let _ = unsafe { PlaySoundW(PCWSTR::null(), None, SND_ASYNC) };
    *playing = sound;
    // SAFETY: with SND_MEMORY the pointer is the sound itself, kept in PLAYING.
    let _ = unsafe { PlaySoundW(PCWSTR(playing.as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_is_audible_and_does_not_clip_hard() {
        for name in ["hit", "knock", "thud", "drip", "whoosh"] {
            let loudest = render(voices(name)).iter().fold(0.0f32, |m, s| m.max(s.abs()));
            assert!(loudest > 0.05 && loudest < 1.5, "{name} {loudest}");
        }
        assert_eq!(&wav(&[0.0])[..4], b"RIFF");
    }
}
