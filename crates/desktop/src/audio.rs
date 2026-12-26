//! A little mixer: plays the game's sounds over each other.

use std::sync::{Arc, Mutex, PoisonError};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, FromSample, SampleFormat, SizedSample, StreamConfig};
use tylerdoom::{load_sounds, Sound, SAMPLE_RATE};

const MAX_VOICES: usize = 16;
const FADE_SECS: f32 = 0.08;

struct Voice {
    id: u32,
    samples: Arc<[i16]>,
    pos: f64,
    gain: f32,
    fading: bool,
}

pub struct Audio {
    sounds: Vec<Arc<[i16]>>,
    voices: Arc<Mutex<Vec<Voice>>>,
    _stream: cpal::Stream,
}

impl Audio {
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let device = cpal::default_host().default_output_device().ok_or("no sound output")?;
        let supported = device.default_output_config()?;
        let format = supported.sample_format();
        let mut config: StreamConfig = supported.into();
        config.buffer_size = BufferSize::Fixed(config.sample_rate / 100); // aim for quick response
        let voices = Arc::new(Mutex::new(Vec::new()));
        let open = |config| match format {
            SampleFormat::I16 => stream::<i16>(&device, config, voices.clone()),
            SampleFormat::I32 => stream::<i32>(&device, config, voices.clone()),
            SampleFormat::U8 => stream::<u8>(&device, config, voices.clone()),
            _ => stream::<f32>(&device, config, voices.clone()),
        };
        let stream = open(config).or_else(|_| open(StreamConfig { buffer_size: BufferSize::Default, ..config }))?;
        stream.play()?;
        Ok(Audio { sounds: load_sounds().into_iter().map(Arc::from).collect(), voices, _stream: stream })
    }

    pub fn play(&self, sound: Sound, id: u32) {
        let mut voices = self.voices.lock().unwrap_or_else(PoisonError::into_inner);
        if voices.len() < MAX_VOICES {
            let samples = self.sounds[sound as usize].clone();
            voices.push(Voice { id, samples, pos: 0.0, gain: 1.0, fading: false });
        }
    }

    pub fn fade_out(&self, id: u32) {
        let mut voices = self.voices.lock().unwrap_or_else(PoisonError::into_inner);
        voices.iter_mut().filter(|v| v.id == id).for_each(|v| v.fading = true);
    }
}

fn stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: StreamConfig,
    voices: Arc<Mutex<Vec<Voice>>>,
) -> Result<cpal::Stream, cpal::Error> {
    let (rate, channels) = (config.sample_rate, config.channels as usize);
    let fill = move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
        let mut voices = voices.lock().unwrap_or_else(PoisonError::into_inner);
        for frame in out.chunks_mut(channels) {
            frame.fill(T::from_sample(mix(&mut voices, rate)));
        }
    };
    device.build_output_stream(config, fill, |e| eprintln!("sound: {e}"), None)
}

/// The next output sample at `rate` Hz, dropping voices that have finished.
fn mix(voices: &mut Vec<Voice>, rate: u32) -> f32 {
    let mut sum = 0.0;
    voices.retain_mut(|v| {
        let i = v.pos as usize;
        let Some(&a) = v.samples.get(i) else { return false };
        let b = v.samples.get(i + 1).copied().unwrap_or(0);
        sum += (a as f32 + (b as f32 - a as f32) * v.pos.fract() as f32) / 32768.0 * v.gain;
        v.pos += SAMPLE_RATE as f64 / rate as f64;
        if v.fading {
            v.gain -= 1.0 / (FADE_SECS * rate as f32);
        }
        v.gain > 0.0
    });
    sum.clamp(-1.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(samples: &[i16], fading: bool) -> Voice {
        Voice { id: 0, samples: samples.into(), pos: 0.0, gain: 1.0, fading }
    }

    #[test]
    fn mixes_resamples_and_finishes() {
        let mut voices = vec![voice(&[8192, 16384], false), voice(&[8192], false)];
        let out: Vec<f32> = (0..5).map(|_| mix(&mut voices, SAMPLE_RATE * 2)).collect();
        assert_eq!(out, [0.5, 0.5, 0.5, 0.25, 0.0]);
        assert!(voices.is_empty());
    }

    #[test]
    fn fades_out_in_80_ms() {
        let mut voices = vec![voice(&[i16::MAX; 22050], true)];
        let n = (0..SAMPLE_RATE).take_while(|_| mix(&mut voices, SAMPLE_RATE) > 0.0).count();
        assert!((1750..1780).contains(&n), "{n}");
    }
}
