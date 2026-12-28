//! The microphone, as 16 kHz mono in whole samples: what the voice on a wisp hears (ADR-0220).

#[cfg(not(target_arch = "wasm32"))]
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

/// What a page's microphone is held by.
#[cfg(target_arch = "wasm32")]
pub use page::{Open, Plays, open, play, talk};

#[cfg(target_arch = "wasm32")]
mod page {
    use std::sync::mpsc::Sender;

    use wasm_bindgen::prelude::*;
    use wasm_bindgen_futures::{JsFuture, spawn_local};
    use web_sys::{AudioContext, AudioProcessingEvent, MediaStream, MediaStreamConstraints, MediaStreamTrack};

    /// Listens until it's dropped.
    pub struct Open {
        sound: AudioContext,
        from: MediaStream,
        _hears: Closure<dyn FnMut(AudioProcessingEvent)>,
    }

    impl Drop for Open {
        fn drop(&mut self) {
            for t in self.from.get_tracks() {
                t.unchecked_into::<MediaStreamTrack>().stop();
            }
            let _ = self.sound.close();
        }
    }

    pub fn open(to: Sender<Vec<i16>>, then: impl FnOnce(Result<Open, String>) + 'static) {
        spawn_local(async move { then(ask(to, None).await) });
    }

    /// The same, and plays what `from` says: a browser takes what its page plays out of what the microphone hears.
    pub fn talk(to: Sender<Vec<i16>>, from: crate::speaker::Speaker, then: impl FnOnce(Result<Open, String>) + 'static) {
        spawn_local(async move { then(ask(to, Some(from)).await) });
    }

    /// The speaker alone, until it's dropped.
    pub struct Plays {
        sound: AudioContext,
        _says: Closure<dyn FnMut(AudioProcessingEvent)>,
    }

    impl Drop for Plays {
        fn drop(&mut self) {
            let _ = self.sound.close();
        }
    }

    /// Plays what `from` says, with no microphone. Asked for in a press: a browser gives sound to nothing else.
    pub fn play(from: crate::speaker::Speaker) -> Result<Plays, String> {
        let make = || -> Result<Plays, JsValue> {
            let sound = AudioContext::new()?;
            let says = Closure::new(move |e: AudioProcessingEvent| {
                if let Ok(b) = e.output_buffer() {
                    let mut out = vec![0.0; b.length() as usize];
                    from.fill(b.sample_rate(), &mut out);
                    let _ = b.copy_to_channel(&out, 0);
                }
            });
            let node =
                sound.create_script_processor_with_buffer_size_and_number_of_input_channels_and_number_of_output_channels(2048, 1, 1)?;
            node.set_onaudioprocess(Some(says.as_ref().unchecked_ref()));
            node.connect_with_audio_node(&sound.destination())?;
            let _ = sound.resume()?;
            Ok(Plays { sound, _says: says })
        };
        make().map_err(|_| "This browser gave the page no sound.".to_owned())
    }

    async fn ask(to: Sender<Vec<i16>>, says: Option<crate::speaker::Speaker>) -> Result<Open, String> {
        const NONE: &str = "No microphone could be used. Check that one is plugged in and allowed.";
        let nav = web_sys::window().ok_or(NONE)?.navigator();
        // there's no such thing on a page that isn't secure
        let devices = js_sys::Reflect::get(&nav, &"mediaDevices".into()).ok().filter(JsValue::is_object);
        let devices: web_sys::MediaDevices = devices.ok_or("A browser gives the microphone only to a page on https.")?.unchecked_into();
        let what = MediaStreamConstraints::new();
        what.set_audio(&JsValue::TRUE);
        let asked = devices.get_user_media_with_constraints(&what).map_err(|_| NONE)?;
        let from: MediaStream = match JsFuture::from(asked).await {
            Ok(s) => s.unchecked_into(),
            Err(e) => {
                let name = js_sys::Reflect::get(&e, &"name".into()).ok().and_then(|n| n.as_string()).unwrap_or_default();
                return Err(if name == "NotAllowedError" { "Allow the microphone for this page in the browser" } else { NONE }.to_owned());
            }
        };
        let make = || -> Result<Open, JsValue> {
            let sound = AudioContext::new()?;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let mut down = super::Down::new(sound.sample_rate() as u32, 1);
            let hears = Closure::new(move |e: AudioProcessingEvent| {
                if let Ok(part) = e.input_buffer().and_then(|b| b.get_channel_data(0)) {
                    let mut out = Vec::new();
                    down.push(part, &mut out);
                    let _ = to.send(out);
                }
                if let (Some(s), Ok(b)) = (&says, e.output_buffer()) {
                    let mut out = vec![0.0; b.length() as usize];
                    s.fill(b.sample_rate(), &mut out);
                    let _ = b.copy_to_channel(&out, 0);
                }
            });
            let node =
                sound.create_script_processor_with_buffer_size_and_number_of_input_channels_and_number_of_output_channels(2048, 1, 1)?;
            node.set_onaudioprocess(Some(hears.as_ref().unchecked_ref()));
            sound.create_media_stream_source(&from)?.connect_with_audio_node(&node)?;
            node.connect_with_audio_node(&sound.destination())?;
            Ok(Open { sound, from: from.clone(), _hears: hears })
        };
        make().map_err(|_| NONE.to_owned())
    }
}

/// Listens until what it gives back is dropped. In words: why it can't.
#[cfg(not(target_arch = "wasm32"))]
pub fn open(to: Sender<Vec<i16>>) -> Result<Box<dyn std::any::Any>, String> {
    // a recording in place of the microphone, for a test of the whole way
    if let Some(p) = std::env::var_os("WISP_NATIVE_MIC") {
        return recording(&p, to);
    }
    device(false, to)
}

/// The same for what this computer plays: the others on a call, whatever app it's in (ADR-0299).
#[cfg(not(any(phone, target_arch = "wasm32")))]
pub fn open_call(to: Sender<Vec<i16>>) -> Result<Box<dyn std::any::Any>, String> {
    if let Some(p) = std::env::var_os("WISP_NATIVE_CALL") {
        return recording(&p, to);
    }
    device(true, to)
}

/// The device either of them would open now: a headset put in is another one.
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub fn which(call: bool) -> Option<String> {
    use cpal::traits::DeviceTrait;
    usual(call)?.id().ok().map(|id| id.to_string())
}

/// Its sound server moves a program that records to the new one by itself.
#[cfg(not(any(target_os = "macos", target_os = "windows", target_arch = "wasm32")))]
pub fn which(_: bool) -> Option<String> {
    None
}

#[cfg(not(target_arch = "wasm32"))]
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
fn usual(call: bool) -> Option<cpal::Device> {
    use cpal::traits::HostTrait;
    let host = cpal::default_host();
    if call { host.default_output_device() } else { host.default_input_device() }
}

/// `call`: what the computer plays, which both systems give for a speaker that is listened to.
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn device(call: bool, to: Sender<Vec<i16>>) -> Result<Box<dyn std::any::Any>, String> {
    use cpal::SampleFormat;
    use cpal::traits::{DeviceTrait, StreamTrait};
    let none = match () {
        () if !call => "No microphone could be used. Check that one is plugged in and allowed.",
        () if cfg!(target_os = "macos") => {
            "The call's sound can't be heard. It needs macOS 14.6, and wisp allowed in System Settings, Privacy & Security, Screen & System Audio Recording."
        }
        () => "The call's sound can't be heard on this computer.",
    };
    let dev = usual(call).ok_or(none)?;
    let conf = if call { dev.default_output_config() } else { dev.default_input_config() }.map_err(|_| none)?;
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
    let stream = made.map_err(|_| none)?;
    stream.play().map_err(|_| none)?;
    Ok(Box::new(stream))
}

/// A phone's own side hears, and says whether it may.
#[cfg(phone)]
fn device(_: bool, to: Sender<Vec<i16>>) -> Result<Box<dyn std::any::Any>, String> {
    crate::native::hear(to)
}

/// `PipeWire`'s programs take `-` for a sound file unless told it's raw, from 1.4 on; the ones before don't know the word.
#[cfg(not(any(target_os = "macos", target_os = "windows", phone, target_arch = "wasm32")))]
pub(crate) fn raw(program: &str) -> &'static [&'static str] {
    use std::process::Command;
    if !program.starts_with("pw-") {
        return &[];
    }
    let help = Command::new(program).arg("--help").output();
    let knows = help.is_ok_and(|o| [o.stdout, o.stderr].iter().any(|b| String::from_utf8_lossy(b).contains("--raw")));
    if knows { &["--raw"] } else { &[] }
}

/// On Linux a program records: `PipeWire`'s own, `PulseAudio`'s, then ALSA's.
#[cfg(not(any(target_os = "macos", target_os = "windows", phone, target_arch = "wasm32")))]
fn device(call: bool, to: Sender<Vec<i16>>) -> Result<Box<dyn std::any::Any>, String> {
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
    // what's played is recorded from where it goes out; ALSA alone has no such place
    let out: [(&str, &[&str]); 2] = [
        ("pw-record", &["-P", "{ stream.capture.sink=true }", "--rate", "16000", "--channels", "1", "--format", "s16", "-"]),
        ("parec", &["-d", "@DEFAULT_MONITOR@", "--rate=16000", "--channels=1", "--format=s16le", "--latency-msec=50"]),
    ];
    for (program, args) in if call { &out[..] } else { &ways[..] } {
        let Ok(mut c) =
            Command::new(program).args(raw(program)).args(*args).stdin(Stdio::null()).stderr(Stdio::null()).stdout(Stdio::piped()).spawn()
        else {
            continue;
        };
        let Some(mut from) = c.stdout.take() else { continue };
        // one that is there and can't record (no sound server of its kind) ends at once: the next may
        std::thread::sleep(std::time::Duration::from_millis(60));
        if c.try_wait().is_ok_and(|x| x.is_some()) {
            continue;
        }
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
    let why = if call { "The call's sound needs pw-record or parec" } else { "The microphone needs pw-record, parec or arecord" };
    Err(format!("{why} on this computer."))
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
