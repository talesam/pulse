//! Notes of the game. The audio device stays open only while a run needs it.

use std::cell::RefCell;
use std::num::NonZero;

use rodio::{DeviceSinkBuilder, MixerDeviceSink, Source, buffer::SamplesBuffer, cpal};

static HIT: &[u8] = include_bytes!("../data/audio/hit.wav");
static MISS: &[u8] = include_bytes!("../data/audio/miss.wav");

const SAMPLE_RATE: NonZero<u32> = NonZero::new(44_100).expect("not zero");
/// About 12 ms, for the note to come with the tap.
const BUFFER_FRAMES: u32 = 512;

pub struct Sound {
    sink: RefCell<Option<MixerDeviceSink>>,
    hit: Vec<f32>,
    miss: Vec<f32>,
}

impl Sound {
    pub fn new() -> Self {
        Self {
            sink: RefCell::default(),
            hit: samples(HIT),
            miss: samples(MISS),
        }
    }

    pub fn open(&self) {
        if self.sink.borrow().is_some() {
            return;
        }
        let sink = DeviceSinkBuilder::from_default_device().and_then(|builder| {
            builder
                .with_buffer_size(cpal::BufferSize::Fixed(BUFFER_FRAMES))
                .with_error_callback(|error| eprintln!("sound: {error}"))
                .open_sink_or_fallback()
        });
        match sink {
            Ok(mut sink) => {
                sink.log_on_drop(false);
                self.sink.replace(Some(sink));
            }
            Err(error) => eprintln!("sound: {error}"),
        }
    }

    pub fn close(&self) {
        self.sink.take();
    }

    pub fn play_hit(&self, semitones: i32) {
        self.play(&self.hit, 2.0_f32.powf(semitones as f32 / 12.0));
    }

    pub fn play_first_of_two(&self) {
        self.play(&self.hit, 1.5);
    }

    pub fn play_miss(&self) {
        self.play(&self.miss, 1.0);
    }

    fn play(&self, samples: &[f32], speed: f32) {
        if let Some(sink) = self.sink.borrow().as_ref() {
            let mono = NonZero::<u16>::MIN;
            sink.mixer()
                .add(SamplesBuffer::new(mono, SAMPLE_RATE, samples).speed(speed));
        }
    }
}

/// Samples of an embedded 16-bit mono WAV file.
fn samples(wav: &[u8]) -> Vec<f32> {
    let data = wav
        .windows(4)
        .position(|name| name == b"data")
        .expect("the embedded files have a data chunk")
        + 8;
    wav[data..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|bytes| f32::from(i16::from_le_bytes(*bytes)) / 32_768.0)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_sounds_are_audible_and_in_range() {
        for wav in [HIT, MISS] {
            let samples = samples(wav);
            let peak = samples.iter().fold(0.0_f32, |peak, s| peak.max(s.abs()));
            assert!(samples.len() > 10_000 && (0.1..=1.0).contains(&peak));
        }
    }
}
