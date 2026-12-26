//! Sound effects as 22050 Hz mono samples: noise bursts generated here, and recordings.

use crate::rng::Rng;

pub const SAMPLE_RATE: u32 = 22050;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sound {
    Pistol,
    Shotgun,
    Hurt,
    Beam,
    Explosion,
    Powerup,
    Chomp,
    Rifle,
    Swing,
    Slide,
    Punch1,
    Punch2,
    Punch3,
    Punch4,
    Punch5,
    Punch6,
    Reload,
}

pub const PUNCHES: [Sound; 6] =
    [Sound::Punch1, Sound::Punch2, Sound::Punch3, Sound::Punch4, Sound::Punch5, Sound::Punch6];

/// Decaying white noise.
fn noise(dur: f64, vol: f64, decay: f64, seed: u32) -> Vec<i16> {
    let mut rng = Rng::new(seed);
    let n = (SAMPLE_RATE as f64 * dur) as usize;
    (0..n)
        .map(|i| (rng.uniform(-1.0, 1.0) * vol * 32767.0 * (1.0 - i as f64 / n as f64).powf(decay)) as i16)
        .collect()
}

/// Samples of an embedded 16-bit mono .wav, minus `skip` seconds of lead-in.
fn wav(data: &[u8], skip: f64) -> Vec<i16> {
    let start = data.windows(4).position(|w| w == b"data").expect("embedded wav") + 8;
    data[start..].chunks_exact(2).skip((skip * SAMPLE_RATE as f64) as usize).map(|b| i16::from_le_bytes([b[0], b[1]])).collect()
}

/// Every sound's samples, in `Sound` order.
pub fn load_all() -> Vec<Vec<i16>> {
    vec![
        noise(0.15, 0.5, 3.0, 1),
        noise(0.35, 0.8, 2.0, 2),
        noise(0.1, 0.3, 1.0, 3),
        noise(0.09, 0.15, 0.5, 4),
        noise(0.7, 1.0, 1.5, 5),
        noise(0.25, 0.25, 0.3, 6),
        noise(0.12, 0.6, 4.0, 7),
        noise(0.1, 0.4, 3.0, 8),
        noise(0.18, 0.12, 0.6, 9), // whoosh
        noise(0.5, 0.12, 1.2, 11),
        wav(include_bytes!("../assets/punch1.wav"), 0.0),
        wav(include_bytes!("../assets/punch2.wav"), 0.0),
        wav(include_bytes!("../assets/punch3.wav"), 0.0),
        wav(include_bytes!("../assets/punch4.wav"), 0.0),
        wav(include_bytes!("../assets/punch5.wav"), 0.0),
        wav(include_bytes!("../assets/punch6.wav"), 0.0),
        wav(include_bytes!("../assets/reload.wav"), 0.33), // starts after 0.37s of silence
    ]
}
