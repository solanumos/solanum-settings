use std::f64::consts::TAU;

const RATE: u32 = 48_000;
const LENGTH: f64 = 2.2;
const SECOND: f64 = 1.2;
const NOTE: f64 = 0.9;
const PITCH: f64 = 523.25;
const LOUD: f64 = 0.6;
const RISE: f64 = 0.012;
const FALL: f64 = 3.2;
const FADE: f64 = 0.15;
const OVERTONES: [(f64, f64); 3] = [(1.0, 1.0), (2.0, 0.3), (3.0, 0.1)];

fn note(at: f64) -> f64 {
    if !(0.0..=NOTE).contains(&at) {
        return 0.0;
    }
    let weight: f64 = OVERTONES.iter().map(|(_, loud)| loud).sum();
    let wave = OVERTONES
        .iter()
        .map(|(times, loud)| loud * (TAU * PITCH * times * at).sin());
    let shape = (at / RISE).min(1.0) * (-FALL * at).exp() * ((NOTE - at) / FADE).min(1.0);
    LOUD * shape * wave.sum::<f64>() / weight
}

fn sample(at: f64) -> [u8; 2] {
    let level = note(at).clamp(-1.0, 1.0) * f64::from(i16::MAX);
    (level.round() as i16).to_le_bytes()
}

pub fn left_then_right() -> Vec<u8> {
    let count = (LENGTH * f64::from(RATE)) as u32;
    let size = count * 4;
    let mut out = Vec::with_capacity(44 + size as usize);
    out.extend(b"RIFF");
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend([1u16, 2].into_iter().flat_map(u16::to_le_bytes));
    out.extend([RATE, RATE * 4].into_iter().flat_map(u32::to_le_bytes));
    out.extend([4u16, 16].into_iter().flat_map(u16::to_le_bytes));
    out.extend(b"data");
    out.extend(size.to_le_bytes());
    for index in 0..count {
        let at = f64::from(index) / f64::from(RATE);
        out.extend(sample(at));
        out.extend(sample(at - SECOND));
    }
    out
}
