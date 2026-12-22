//! The microphone, as 16 kHz mono in whole samples: what the voice on a wisp hears (ADR-0220).

use std::sync::mpsc::Sender;

/// Samples a second.
pub const RATE: u32 = 16_000;

/// Takes a device's own rate and channels to one channel at [`RATE`]: each sample out is the mean of those it covers.
pub struct Down {
    channels: usize,
    /// samples in for one out
    step: f64,
    /// how far into the next one out
    at: f64,
    sum: f32,
    n: f32,
    last: f32,
}

impl Down {
    #[must_use]
    pub fn new(rate: u32, channels: u16) -> Self {
        Self {
            channels: usize::from(channels.max(1)),
            step: f64::from(rate.max(1)) / f64::from(RATE),
            at: 0.0,
            sum: 0.0,
            n: 0.0,
            last: 0.0,
        }
    }

    pub fn push(&mut self, from: impl IntoIterator<Item = f32>, out: &mut Vec<i16>) {
        let mut frame = (0_usize, 0.0_f32);
        #[allow(clippy::cast_precision_loss)]
        let share = 1.0 / self.channels as f32;
        for x in from {
            frame = (frame.0 + 1, frame.1 + x);
            if frame.0 < self.channels {
                continue;
            }
            let x = frame.1 * share;
            frame = (0, 0.0);
            self.sum += x;
            self.n += 1.0;
            self.at += 1.0;
            // a device slower than ours gives the same one more than once
            while self.at >= self.step {
                self.at -= self.step;
                if self.n > 0.0 {
                    self.last = self.sum / self.n;
                }
                (self.sum, self.n) = (0.0, 0.0);
                #[allow(clippy::cast_possible_truncation)]
                out.push((self.last.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16);
            }
        }
    }
}

/// How loud it is, 0 to 1, as an ear would have it.
#[must_use]
pub fn loud(samples: &[i16]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    #[allow(clippy::cast_precision_loss)]
    let mean = samples.iter().map(|s| (f32::from(*s) / 32_768.0).powi(2)).sum::<f32>() / samples.len() as f32;
    (mean.sqrt() * 7.0).sqrt().min(1.0)
}

/// Listens until what it gives back is dropped. In words: why it can't.
pub fn open(to: Sender<Vec<i16>>) -> Result<Box<dyn std::any::Any>, String> {
    // a recording in place of the microphone, for a test of the whole way
    if let Some(p) = std::env::var_os("WISP_NATIVE_MIC") {
        return recording(&p, to);
    }
    device(to)
}

fn recording(p: &std::ffi::OsStr, to: Sender<Vec<i16>>) -> Result<Box<dyn std::any::Any>, String> {
    let b = std::fs::read(p).map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let all: Vec<i16> = b.as_chunks::<2>().0.iter().map(|x| i16::from_le_bytes(*x)).collect();
        for part in all.chunks(800).map(<[i16]>::to_vec).chain(std::iter::repeat_with(|| vec![0; 800])) {
            if to.send(part).is_err() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    });
    Ok(Box::new(()))
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn device(to: Sender<Vec<i16>>) -> Result<Box<dyn std::any::Any>, String> {
    use cpal::SampleFormat;
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    const NONE: &str = "No microphone could be used. Check that one is plugged in and allowed.";
    let dev = cpal::default_host().default_input_device().ok_or(NONE)?;
    let conf = dev.default_input_config().map_err(|_| NONE)?;
    let mut down = Down::new(conf.sample_rate(), conf.channels());
    let format = conf.sample_format();
    // a device that goes ends its stream: the words so far stay
    let lost = |_| {};
    let made = if format == SampleFormat::I16 {
        let hear = move |d: &[i16], _: &cpal::InputCallbackInfo| {
            let mut out = Vec::new();
            down.push(d.iter().map(|x| f32::from(*x) / 32_768.0), &mut out);
            let _ = to.send(out);
        };
        dev.build_input_stream(conf.into(), hear, lost, None)
    } else {
        let hear = move |d: &[f32], _: &cpal::InputCallbackInfo| {
            let mut out = Vec::new();
            down.push(d.iter().copied(), &mut out);
            let _ = to.send(out);
        };
        dev.build_input_stream(conf.into(), hear, lost, None)
    };
    let stream = made.map_err(|_| NONE)?;
    stream.play().map_err(|_| NONE)?;
    Ok(Box::new(stream))
}

/// On Linux a program records: `PipeWire`'s own, `PulseAudio`'s, then ALSA's.
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn device(to: Sender<Vec<i16>>) -> Result<Box<dyn std::any::Any>, String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    struct Gone(std::process::Child);
    impl Drop for Gone {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let ways: [(&str, &[&str]); 3] = [
        ("pw-record", &["--rate", "16000", "--channels", "1", "--format", "s16", "-"]),
        ("parec", &["--rate=16000", "--channels=1", "--format=s16le", "--latency-msec=50"]),
        ("arecord", &["-q", "-t", "raw", "-r", "16000", "-c", "1", "-f", "S16_LE"]),
    ];
    for (program, args) in ways {
        let Ok(mut c) = Command::new(program).args(args).stdin(Stdio::null()).stderr(Stdio::null()).stdout(Stdio::piped()).spawn() else {
            continue;
        };
        let Some(mut from) = c.stdout.take() else { continue };
        std::thread::spawn(move || {
            let mut b = [0_u8; 1_600];
            while from.read_exact(&mut b).is_ok() {
                if to.send(b.as_chunks::<2>().0.iter().map(|x| i16::from_le_bytes(*x)).collect()).is_err() {
                    return;
                }
            }
        });
        return Ok(Box::new(Gone(c)));
    }
    Err("Dictating needs pw-record, parec or arecord on this computer.".to_owned())
}

#[cfg(test)]
mod tests {
    use super::{Down, loud};

    #[test]
    fn any_device_comes_down_to_one_channel_at_our_rate() {
        for (rate, channels) in [(48_000, 2), (44_100, 1), (16_000, 1), (8_000, 1), (96_000, 4)] {
            let mut d = Down::new(rate, channels);
            let mut out = Vec::new();
            // a tenth of a second at a time, for a second
            for _ in 0..10 {
                d.push((0..rate / 10 * u32::from(channels)).map(|_| 0.5), &mut out);
            }
            assert!((15_990..=16_010).contains(&out.len()), "{rate}: {}", out.len());
            assert!(out.iter().all(|x| (16_300..=16_400).contains(x)), "{rate}");
        }
    }

    #[test]
    fn a_quiet_room_is_low_and_a_voice_is_not() {
        assert!(loud(&[0; 800]) < 0.01 && loud(&[]) < 0.01);
        assert!(loud(&[6_000; 800]) > 0.9);
    }
}
