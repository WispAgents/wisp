//! Both ways at once, for a call (ADR-0242): the microphone and the speaker, with what the speaker says taken out of what
//! the microphone hears. macOS and the phones have that in the system, a browser in its microphone; Windows and Linux get
//! WebRTC's own canceller.

use std::any::Any;
use std::sync::mpsc::Sender;

use crate::speaker::Speaker;

#[cfg(any(target_os = "macos", target_os = "windows"))]
const NONE: &str = "The microphone or the speaker couldn't be used. Check that both are plugged in and allowed.";

#[cfg(any(target_os = "macos", target_os = "windows"))]
const MUTE: &str = "The speaker couldn't be used. Check that one is plugged in.";

/// Hears and speaks until what it gives back is dropped. In words: why it can't.
pub fn open(to: Sender<Vec<i16>>, from: Speaker) -> Result<Box<dyn Any>, String> {
    // a recording in place of the microphone, for a test of the whole way: nothing is heard then
    if std::env::var_os("WISP_NATIVE_MIC").is_some() {
        let on = std::sync::Arc::new(());
        silent(from, std::sync::Arc::downgrade(&on));
        // dropped, both stop, as a device does
        let (one, hears) = std::sync::mpsc::channel();
        let left = std::sync::Arc::downgrade(&on);
        std::thread::spawn(move || {
            while let Ok(x) = hears.recv()
                && left.strong_count() > 0
                && to.send(x).is_ok()
            {}
        });
        return Ok(Box::new((crate::mic::open(one)?, on)));
    }
    device(to, from)
}

/// Plays into nothing, as fast as it would be heard.
fn silent(from: Speaker, on: std::sync::Weak<()>) {
    std::thread::spawn(move || {
        let (mut b, mut at) = ([0.0; 480], std::time::Instant::now());
        // the call's end leaves this the only one that holds the speaker
        while from.shared() && on.strong_count() > 0 {
            from.fill(48_000.0, &mut b);
            at += std::time::Duration::from_millis(10);
            std::thread::sleep(at.saturating_duration_since(std::time::Instant::now()));
        }
    });
}

/// Plays until what it gives back is dropped, with no microphone: a voice heard before it's picked.
pub fn play(from: Speaker) -> Result<Box<dyn Any>, String> {
    if std::env::var_os("WISP_NATIVE_MIC").is_some() {
        let on = std::sync::Arc::new(());
        silent(from, std::sync::Arc::downgrade(&on));
        return Ok(Box::new(on));
    }
    only(from)
}

#[cfg(target_os = "macos")]
fn only(from: Speaker) -> Result<Box<dyn Any>, String> {
    use coreaudio::audio_unit::audio_format::LinearPcmFlags;
    use coreaudio::audio_unit::render_callback::{Args, data};
    use coreaudio::audio_unit::{AudioUnit, Element, IOType, SampleFormat, Scope, StreamFormat};

    const RATE: u32 = 48_000;
    let made = || -> Result<AudioUnit, coreaudio::Error> {
        let mut unit = AudioUnit::new_uninitialized(IOType::DefaultOutput)?;
        let format = StreamFormat {
            sample_rate: f64::from(RATE),
            sample_format: SampleFormat::F32,
            flags: LinearPcmFlags::IS_FLOAT | LinearPcmFlags::IS_PACKED | LinearPcmFlags::IS_NON_INTERLEAVED,
            channels: 1,
        };
        unit.set_stream_format(format, Scope::Input, Element::Output)?;
        unit.set_render_callback(move |mut a: Args<data::NonInterleaved<f32>>| {
            if let Some(x) = a.data.channels_mut().next() {
                #[allow(clippy::cast_precision_loss)]
                from.fill(RATE as f32, x);
            }
            Ok(())
        })?;
        unit.initialize()?;
        unit.start()?;
        Ok(unit)
    };
    made().map(|u| Box::new(u) as Box<dyn Any>).map_err(|_| MUTE.to_owned())
}

#[cfg(phone)]
fn only(from: Speaker) -> Result<Box<dyn Any>, String> {
    crate::native::play(from)
}

#[cfg(target_os = "windows")]
fn only(from: Speaker) -> Result<Box<dyn Any>, String> {
    speaks(from, |_, _| Ok(((), |_: &[f32]| ()))).map(|(s, ())| Box::new(s) as Box<dyn Any>).map_err(|_: String| MUTE.to_owned())
}

#[cfg(not(any(target_os = "macos", target_os = "windows", phone)))]
fn only(from: Speaker) -> Result<Box<dyn Any>, String> {
    let (mut into, on) = program()?;
    let goes = on.0.clone();
    std::thread::spawn(move || paced(&from, &goes, &mut into, |_| ()));
    Ok(Box::new(on))
}

/// The system's own voice unit: one device for both ways, and it knows what it plays.
#[cfg(target_os = "macos")]
fn device(to: Sender<Vec<i16>>, from: Speaker) -> Result<Box<dyn Any>, String> {
    use coreaudio::audio_unit::audio_format::LinearPcmFlags;
    use coreaudio::audio_unit::render_callback::{Args, data};
    use coreaudio::audio_unit::{AudioUnit, Element, IOType, SampleFormat, Scope, StreamFormat};

    /// `kAUVoiceIOProperty_OtherAudioDuckingConfiguration` and its value (`AudioUnitProperties.h`)
    const DUCKING: u32 = 2108;
    #[repr(C)]
    struct Ducking {
        advanced: u8,
        level: u32,
    }
    const LEAST: u32 = 10;
    const RATE: u32 = 48_000;

    let made = || -> Result<AudioUnit, coreaudio::Error> {
        let mut unit = AudioUnit::new_uninitialized(IOType::VoiceProcessingIO)?;
        let format = StreamFormat {
            sample_rate: f64::from(RATE),
            sample_format: SampleFormat::F32,
            flags: LinearPcmFlags::IS_FLOAT | LinearPcmFlags::IS_PACKED | LinearPcmFlags::IS_NON_INTERLEAVED,
            channels: 1,
        };
        unit.set_stream_format(format, Scope::Output, Element::Input)?;
        unit.set_stream_format(format, Scope::Input, Element::Output)?;
        // what else plays is turned down as little as can be: a call isn't the only sound here (macOS 14 on)
        let _ = unit.set_property(DUCKING, Scope::Global, Element::Output, Some(&Ducking { advanced: 0, level: LEAST }));
        let mut down = crate::mic::Down::new(RATE, 1);
        unit.set_input_callback(move |a: Args<data::NonInterleaved<f32>>| {
            if let Some(x) = a.data.channels().next() {
                let mut out = Vec::new();
                down.push(x.iter().copied(), &mut out);
                let _ = to.send(out);
            }
            Ok(())
        })?;
        unit.set_render_callback(move |mut a: Args<data::NonInterleaved<f32>>| {
            if let Some(x) = a.data.channels_mut().next() {
                #[allow(clippy::cast_precision_loss)]
                from.fill(RATE as f32, x);
            }
            Ok(())
        })?;
        unit.initialize()?;
        unit.start()?;
        Ok(unit)
    };
    made().map(|u| Box::new(u) as Box<dyn Any>).map_err(|_| NONE.to_owned())
}

/// A phone's own side does both, and says whether it may.
#[cfg(phone)]
fn device(to: Sender<Vec<i16>>, from: Speaker) -> Result<Box<dyn Any>, String> {
    crate::native::talk(to, from)
}

#[cfg(target_os = "windows")]
fn device(to: Sender<Vec<i16>>, from: Speaker) -> Result<Box<dyn Any>, String> {
    let (plays, clean) = speaks(from, |rate, _| {
        let (echo, clean) = echo::between(to, rate);
        Ok((clean, move |x: &[f32]| echo.spoke(x)))
    })?;
    let hears = crate::mic::open(clean)?;
    Ok(Box::new((hears, plays)))
}

/// The system's speaker, playing. `with` is told its rate and channels, and gives what hears each piece as it's played.
#[cfg(target_os = "windows")]
fn speaks<T, F: FnMut(&[f32]) + Send + 'static>(
    from: Speaker,
    with: impl FnOnce(u32, usize) -> Result<(T, F), String>,
) -> Result<(cpal::Stream, T), String> {
    use cpal::SampleFormat;
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

    let dev = cpal::default_host().default_output_device().ok_or(NONE)?;
    let conf = dev.default_output_config().map_err(|_| NONE)?;
    let (rate, channels, format) = (conf.sample_rate(), usize::from(conf.channels().max(1)), conf.sample_format());
    let (kept, mut spoke) = with(rate, channels)?;
    let mut one = Vec::new();
    let mut play = move |frames: usize| -> Vec<f32> {
        one.resize(frames, 0.0);
        #[allow(clippy::cast_precision_loss)]
        from.fill(rate as f32, &mut one);
        spoke(&one);
        one.clone()
    };
    let lost = |_| {};
    let made = if format == SampleFormat::I16 {
        let put = move |out: &mut [i16], _: &cpal::OutputCallbackInfo| {
            let frames = out.len() / channels;
            for (f, x) in out.chunks_mut(channels).zip(play(frames)) {
                #[allow(clippy::cast_possible_truncation)]
                f.fill((x.clamp(-1.0, 1.0) * 32_767.0) as i16);
            }
        };
        dev.build_output_stream(conf.into(), put, lost, None)
    } else {
        let put = move |out: &mut [f32], _: &cpal::OutputCallbackInfo| {
            let x = play(out.len() / channels);
            for (f, x) in out.chunks_mut(channels).zip(x) {
                f.fill(x);
            }
        };
        dev.build_output_stream(conf.into(), put, lost, None)
    };
    let stream = made.map_err(|_| NONE)?;
    stream.play().map_err(|_| NONE)?;
    Ok((stream, kept))
}

/// Dropped, the voice stops: opened again (headphones pulled out), two would play the same line, half each.
#[cfg(not(any(target_os = "macos", target_os = "windows", phone)))]
struct Stop(std::sync::Arc<std::sync::atomic::AtomicBool>, std::process::Child);

#[cfg(not(any(target_os = "macos", target_os = "windows", phone)))]
impl Drop for Stop {
    fn drop(&mut self) {
        self.0.store(false, std::sync::atomic::Ordering::Relaxed);
        // ended from here: a program that no longer reads would keep the thread at its write for good
        let _ = self.1.kill();
        let _ = self.1.wait();
    }
}

/// On Linux a program plays too, as one records: `PipeWire`'s own, `PulseAudio`'s, then ALSA's.
#[cfg(not(any(target_os = "macos", target_os = "windows", phone)))]
fn program() -> Result<(std::process::ChildStdin, Stop), String> {
    use std::process::{Command, Stdio};

    let ways: [(&str, &[&str]); 3] = [
        ("pw-play", &["--rate", "48000", "--channels", "1", "--format", "s16", "--latency", "40ms", "-"]),
        ("paplay", &["--raw", "--rate=48000", "--channels=1", "--format=s16le", "--latency-msec=40"]),
        ("aplay", &["-q", "-t", "raw", "-r", "48000", "-c", "1", "-f", "S16_LE", "-B", "60000"]),
    ];
    for (program, args) in ways {
        let mut run = Command::new(program);
        run.args(crate::mic::raw(program)).args(args);
        let Ok(mut c) = run.stdin(Stdio::piped()).stderr(Stdio::null()).stdout(Stdio::null()).spawn() else {
            continue;
        };
        let Some(into) = c.stdin.take() else { continue };
        // one that is there and can't play (no sound server of its kind) ends at once: the next may
        std::thread::sleep(std::time::Duration::from_millis(60));
        if c.try_wait().is_ok_and(|x| x.is_some()) {
            continue;
        }
        return Ok((into, Stop(std::sync::Arc::new(true.into()), c)));
    }
    Err("Hearing an agent needs pw-play, paplay or aplay on this computer.".to_owned())
}

/// Paced here, two pieces ahead: a pipe takes half a second of sound, and a voice that's told to stop would go on.
#[cfg(not(any(target_os = "macos", target_os = "windows", phone)))]
fn paced(from: &Speaker, goes: &std::sync::atomic::AtomicBool, into: &mut impl std::io::Write, spoke: impl Fn(&[f32])) {
    use std::time::{Duration, Instant};

    let mut at = Instant::now().checked_sub(Duration::from_millis(20)).unwrap_or_else(Instant::now);
    let mut b = [0.0; 480];
    while goes.load(std::sync::atomic::Ordering::Relaxed) && from.shared() {
        from.fill(48_000.0, &mut b);
        spoke(&b);
        #[allow(clippy::cast_possible_truncation)]
        let bytes: Vec<u8> = b.iter().flat_map(|x| ((x.clamp(-1.0, 1.0) * 32_767.0) as i16).to_le_bytes()).collect();
        if into.write_all(&bytes).and_then(|()| into.flush()).is_err() {
            break;
        }
        at += Duration::from_millis(10);
        std::thread::sleep(at.saturating_duration_since(Instant::now()));
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows", phone)))]
fn device(to: Sender<Vec<i16>>, from: Speaker) -> Result<Box<dyn Any>, String> {
    let (mut into, on) = program()?;
    let (echo, clean) = echo::between(to, 48_000);
    // one that fails takes the program with it
    let hears = crate::mic::open(clean)?;
    let goes = on.0.clone();
    std::thread::spawn(move || paced(&from, &goes, &mut into, |x| echo.spoke(x)));
    Ok(Box::new((hears, on)))
}

/// WebRTC's canceller, where the system has none of its own.
#[cfg(any(test, not(any(target_os = "macos", phone))))]
mod echo {
    use std::sync::mpsc::{Sender, channel};
    use std::sync::{Arc, Mutex, PoisonError};

    use sonora::config::{EchoCanceller, NoiseSuppression};
    use sonora::{AudioProcessing, Config, StreamConfig};

    use crate::mic::{Down, RATE};

    /// 10 ms, what it takes at a time.
    const FRAME: usize = RATE as usize / 100;

    struct Both {
        voice: AudioProcessing,
        down: Down,
        spoke: Vec<i16>,
        heard: Vec<i16>,
    }

    /// Told what the speaker says.
    pub struct Echo(Arc<Mutex<Both>>);

    /// What the microphone hears goes in the sender this gives, and comes out at `to` without what was spoken at `rate`.
    pub fn between(to: Sender<Vec<i16>>, rate: u32) -> (Echo, Sender<Vec<i16>>) {
        let config = Config {
            echo_canceller: Some(EchoCanceller::default()),
            noise_suppression: Some(NoiseSuppression::default()),
            ..Config::default()
        };
        let voice = AudioProcessing::builder()
            .config(config)
            .capture_config(StreamConfig::new(RATE, 1))
            .render_config(StreamConfig::new(RATE, 1))
            .build();
        let both = Arc::new(Mutex::new(Both { voice, down: Down::new(rate, 1), spoke: Vec::new(), heard: Vec::new() }));
        let (tx, rx) = channel::<Vec<i16>>();
        let b = both.clone();
        std::thread::spawn(move || {
            while let Ok(x) = rx.recv() {
                let clean = b.lock().unwrap_or_else(PoisonError::into_inner).hears(&x);
                if to.send(clean).is_err() {
                    return;
                }
            }
        });
        (Echo(both), tx)
    }

    impl Echo {
        pub fn spoke(&self, x: &[f32]) {
            let mut b = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            let b = &mut *b;
            b.down.push(x.iter().copied(), &mut b.spoke);
            let whole = b.spoke.len() / FRAME * FRAME;
            let mut out = [0; FRAME];
            for f in b.spoke[..whole].chunks(FRAME) {
                let _ = b.voice.process_render_i16(f, &mut out);
            }
            b.spoke.drain(..whole);
        }
    }

    impl Both {
        fn hears(&mut self, x: &[i16]) -> Vec<i16> {
            self.heard.extend_from_slice(x);
            let whole = self.heard.len() / FRAME * FRAME;
            let mut clean = Vec::with_capacity(whole);
            let mut out = [0; FRAME];
            for f in self.heard[..whole].chunks(FRAME) {
                // one it can't take goes as it is, rather than the words with it
                if self.voice.process_capture_i16(f, &mut out).is_err() {
                    out.copy_from_slice(f);
                }
                clean.extend_from_slice(&out);
            }
            self.heard.drain(..whole);
            clean
        }
    }

    #[cfg(test)]
    mod tests {
        use std::sync::mpsc::channel;

        /// A voice-like sound: a hum with breath in it, in syllables. A pure hum is what no canceller can learn a room by.
        fn voice(n: usize, seed: u32) -> Vec<f32> {
            let (mut phase, mut dice, mut soft) = (0.0_f32, seed.wrapping_mul(7_919) | 1, 0.0_f32);
            #[allow(clippy::cast_precision_loss)]
            (0..n)
                .map(|i| {
                    let t = i as f32 / 16_000.0 + seed as f32;
                    phase += (140.0 + 60.0 * (t * 3.1).sin()) / 16_000.0 * std::f32::consts::TAU;
                    dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    soft += ((dice >> 16) as f32 / 32_768.0 - 1.0 - soft) * 0.4;
                    let loud = (t * 9.0).sin().max(0.0);
                    (soft + 0.4 * phase.sin() + 0.2 * (phase * 3.0).sin()) * 0.3 * loud
                })
                .collect()
        }

        fn power(x: &[i16]) -> f64 {
            x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / f64::from(u32::try_from(x.len().max(1)).unwrap())
        }

        #[test]
        fn what_the_speaker_says_is_taken_out_and_what_you_say_stays() {
            let (tx, _rx) = channel();
            let (echo, _mic) = super::between(tx, 16_000);
            let (ours, theirs) = (voice(16_000 * 8, 1), voice(16_000 * 8, 2));
            // the room: 60 ms later, half as loud. You speak in the last two seconds
            let (mut raw, mut clean) = (Vec::new(), Vec::new());
            for i in 0..800 {
                let at = i * 160;
                echo.spoke(&ours[at..at + 160]);
                let you = if i >= 600 { 1.0 } else { 0.0 };
                #[allow(clippy::cast_possible_truncation)]
                let x: Vec<i16> = (at..at + 160)
                    .map(|j| ((j.checked_sub(960).map_or(0.0, |j| ours[j]) * 0.5 + theirs[j] * you) * 32_000.0) as i16)
                    .collect();
                raw.extend_from_slice(&x);
                // as the thread does, in step
                clean.extend(echo.0.lock().unwrap().hears(&x));
            }
            assert_eq!(clean.len(), raw.len());
            // once it knows the room
            let (s, e) = (16_000 * 3, 16_000 * 6);
            let left = 10.0 * (power(&raw[s..e]) / power(&clean[s..e]).max(1.0)).log10();
            assert!(left > 25.0, "our own voice is {left:.0} dB quieter");
            let kept = 10.0 * (power(&clean[e..]) / power(&raw[e..]).max(1.0)).log10();
            assert!(kept > -12.0, "yours is {kept:.0} dB");
        }
    }
}
