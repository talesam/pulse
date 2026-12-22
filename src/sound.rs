//! Notes of the game. The audio device stays open only while a run needs it.

use std::num::NonZero;
use std::sync::mpsc::{self, Receiver, Sender};

use rodio::{
    DeviceSinkBuilder, DeviceSinkError, MixerDeviceSink, Source, buffer::SamplesBuffer, cpal,
};

static HIT: &[u8] = include_bytes!("../data/audio/hit.wav");
static MISS: &[u8] = include_bytes!("../data/audio/miss.wav");

const SAMPLE_RATE: NonZero<u32> = NonZero::new(44_100).expect("not zero");
/// About 12 ms, for the note to come with the tap.
const BUFFER_FRAMES: u32 = 512;

enum Command {
    Open,
    Close,
    Play(SamplesBuffer, f32),
}

/// Opening a device takes long enough to drop frames, so a thread does it.
pub struct Sound {
    commands: Sender<Command>,
    hit: SamplesBuffer,
    miss: SamplesBuffer,
}

impl Sound {
    pub fn new() -> Self {
        let (commands, received) = mpsc::channel();
        std::thread::spawn(move || serve(&received));
        let buffer = |wav| SamplesBuffer::new(NonZero::<u16>::MIN, SAMPLE_RATE, samples(wav));
        Self {
            commands,
            hit: buffer(HIT),
            miss: buffer(MISS),
        }
    }

    pub fn open(&self) {
        self.send(Command::Open);
    }

    pub fn close(&self) {
        self.send(Command::Close);
    }

    pub fn play_hit(&self, semitones: i32) {
        let speed = 2.0_f32.powf(semitones as f32 / 12.0);
        self.send(Command::Play(self.hit.clone(), speed));
    }

    pub fn play_first_of_two(&self) {
        self.send(Command::Play(self.hit.clone(), 1.5));
    }

    pub fn play_miss(&self) {
        self.send(Command::Play(self.miss.clone(), 1.0));
    }

    fn send(&self, command: Command) {
        if self.commands.send(command).is_err() {
            eprintln!("sound: its thread ended");
        }
    }
}

fn serve(commands: &Receiver<Command>) {
    let mut sink = None;
    for command in commands {
        match command {
            Command::Open if sink.is_none() => match open_device() {
                Ok(opened) => sink = Some(opened),
                Err(error) => eprintln!("sound: {error}"),
            },
            Command::Open => {}
            Command::Close => sink = None,
            Command::Play(samples, speed) => {
                if let Some(sink) = &sink {
                    sink.mixer().add(samples.speed(speed));
                }
            }
        }
    }
}

fn open_device() -> Result<MixerDeviceSink, DeviceSinkError> {
    let mut sink = DeviceSinkBuilder::from_default_device()?
        .with_buffer_size(cpal::BufferSize::Fixed(BUFFER_FRAMES))
        .with_error_callback(|error| eprintln!("sound: {error}"))
        .open_sink_or_fallback()?;
    sink.log_on_drop(false);
    Ok(sink)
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
