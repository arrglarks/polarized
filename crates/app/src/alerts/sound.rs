//! The sound of a kill warning. Polarized plays it itself, through the
//! default audio device: the webview may refuse or delay it while the
//! window is minimised.

use std::num::NonZero;
use std::time::Duration;

use rodio::Source;
use rodio::buffer::SamplesBuffer;

/// Made by `sounds/kill-warning.mjs`, well below full volume.
const WARNING: &[u8] = include_bytes!("../../sounds/kill-warning.wav");

/// What the script writes: 16-bit mono samples after a header of 44 bytes.
const HEADER: usize = 44;
const CHANNELS: NonZero<u16> = NonZero::new(1).unwrap();
const RATE: NonZero<u32> = NonZero::new(44_100).unwrap();

/// How long the device may take to play what it was given last.
const TAIL: Duration = Duration::from_millis(300);

fn warning() -> SamplesBuffer {
    let (samples, _) = WARNING[HEADER..].as_chunks();
    let samples: Vec<f32> = (samples.iter())
        .map(|s| f32::from(i16::from_le_bytes(*s)) / 32768.0)
        .collect();
    SamplesBuffer::new(CHANNELS, RATE, samples)
}

/// Plays the sound of a kill warning, and returns when it is over. The
/// device is opened each time, so it is the default one of the moment, and
/// left alone in between.
pub(super) fn play_warning() -> Result<(), String> {
    let mut device =
        rodio::DeviceSinkBuilder::open_default_sink().map_err(|e| format!("no audio: {e}"))?;
    device.log_on_drop(false);
    let sound = warning();
    let takes = sound.total_duration().unwrap_or_default();
    device.mixer().add(sound);
    // Not until the device says so: one that is unplugged never does.
    std::thread::sleep(takes + TAIL);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sound_is_short_and_well_below_full_volume() {
        let u16_at = |i: usize| u16::from_le_bytes(WARNING[i..i + 2].try_into().unwrap());
        let u32_at = |i: usize| u32::from_le_bytes(WARNING[i..i + 4].try_into().unwrap());
        // PCM, mono, 44.1 kHz, 16 bits, and samples to the end.
        assert_eq!(&WARNING[..4], b"RIFF");
        assert_eq!(
            (u16_at(20), u16_at(22), u32_at(24), u16_at(34)),
            (1, CHANNELS.get(), RATE.get(), 16)
        );
        assert_eq!(&WARNING[36..40], b"data");
        assert_eq!(u32_at(40) as usize, WARNING.len() - HEADER);

        let sound = warning();
        let takes = sound.total_duration().unwrap();
        assert!(takes < Duration::from_secs(1), "{takes:?}");
        let loudest = sound.fold(0.0, |loudest: f32, s| loudest.max(s.abs()));
        assert!((0.1..0.5).contains(&loudest), "{loudest}");
    }
}
