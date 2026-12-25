//! Whether the user is done speaking or only pausing to think, judged from how they sound (ADR-0242): Smart Turn v3.2
//! (BSD-2, 8.7 MB, int8) over the last 8 s of their voice. It reads Whisper's log-mel picture of the sound, made here.

use ort::session::Session;
use ort::value::TensorRef;
use rustfft::{Fft, FftPlanner, num_complex::Complex};
use std::path::Path;
use std::sync::Arc;

const SECS: usize = 8;
pub const SAMPLES: usize = SECS * 16_000;
const FFT: usize = 400;
const HOP: usize = 160;
const FRAMES: usize = SAMPLES / HOP;
const MELS: usize = 80;
const BINS: usize = FFT / 2 + 1;

unsafe extern "C" {
    /// ONNX Runtime's own entry point, linked in with sherpa-onnx: one runtime for both.
    fn OrtGetApiBase() -> *const ort::sys::OrtApiBase;
}

pub struct Judge {
    session: Session,
    mel: Mel,
}

impl Judge {
    pub fn new(model: &Path) -> Result<Self, String> {
        // SAFETY: sherpa-onnx links the runtime statically, so its base and the api it returns live as long as the program;
        // the version asked for is the one `ort` was built for, and a runtime too old for it answers null
        let api = unsafe {
            let p = ((*OrtGetApiBase()).GetApi)(ort::sys::ORT_API_VERSION);
            if p.is_null() {
                return Err("the runtime is too old for the turn model".to_owned());
            }
            std::ptr::read(p)
        };
        ort::set_api(api);
        let e = |e: &dyn std::fmt::Display| format!("the turn model didn't load: {e}");
        let env = ort::init().with_name("wisp-voice").build().map_err(|x| e(&x))?;
        let session = Session::builder(&env)
            .map_err(|x| e(&x))?
            .with_intra_threads(2)
            .map_err(|x| e(&x))?
            .commit_from_file(model)
            .map_err(|x| e(&x))?;
        Ok(Self { session, mel: Mel::new() })
    }

    /// How sure it is, 0 to 1, that who said this is done.
    pub fn done(&mut self, voice: &[f32]) -> Result<f32, String> {
        let x = self.mel.picture(voice);
        let t = TensorRef::from_array_view(([1_usize, MELS, FRAMES], x.as_slice())).map_err(|e| e.to_string())?;
        let out = self.session.run(ort::inputs!["input_features" => t]).map_err(|e| e.to_string())?;
        let (_, p) = out[0].try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
        p.first().copied().ok_or_else(|| "the turn model said nothing".to_owned())
    }
}

/// Whisper's features: 25 ms windows every 10 ms, 80 mel bands (Slaney's), log, 8 decades at most.
struct Mel {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    /// for each band, its first bin and its weights
    bands: Vec<(usize, Vec<f32>)>,
}

impl Mel {
    fn new() -> Self {
        let window = (0..FFT).map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / FFT as f32).cos()).collect();
        // Slaney's scale: even to 1 kHz, then even in the logarithm
        let step = 6.4_f64.ln() / 27.0;
        let hz = |m: f64| if m < 15.0 { m * 200.0 / 3.0 } else { 1000.0 * ((m - 15.0) * step).exp() };
        let top = 15.0 + (8000.0_f64 / 1000.0).ln() / step;
        let at: Vec<f64> = (0..MELS + 2).map(|i| hz(top * i as f64 / (MELS + 1) as f64)).collect();
        let bands = at
            .windows(3)
            .map(|w| {
                let each: Vec<f32> = (0..BINS)
                    .map(|b| {
                        let f = b as f64 * 16_000.0 / FFT as f64;
                        let rise = ((f - w[0]) / (w[1] - w[0])).min((w[2] - f) / (w[2] - w[1])).max(0.0);
                        (rise * 2.0 / (w[2] - w[0])) as f32
                    })
                    .collect();
                let from = each.iter().position(|x| *x > 0.0).unwrap_or(0);
                let to = each.iter().rposition(|x| *x > 0.0).map_or(from, |x| x + 1);
                (from, each[from..to].to_vec())
            })
            .collect();
        Self { fft: FftPlanner::new().plan_fft_forward(FFT), window, bands }
    }

    fn picture(&self, voice: &[f32]) -> Vec<f32> {
        let voice = &voice[voice.len().saturating_sub(SAMPLES)..];
        // the end of what was said is at the end; quiet goes before a short one
        let mut x = vec![0.0_f32; SAMPLES - voice.len()];
        x.extend_from_slice(voice);
        let mean = x.iter().sum::<f32>() / SAMPLES as f32;
        let var = x.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / SAMPLES as f32;
        let k = 1.0 / (var + 1e-7).sqrt();
        x.iter_mut().for_each(|v| *v = (*v - mean) * k);
        // each window is centred on its frame, the sound mirrored past its ends
        let half = FFT / 2;
        let sample = |i: usize| {
            let i = if i < half { half - i } else { i - half };
            x[if i < SAMPLES { i } else { 2 * (SAMPLES - 1) - i }]
        };
        let mut out = vec![0.0_f32; MELS * FRAMES];
        let mut buf = vec![Complex::new(0.0_f32, 0.0); FFT];
        let mut scratch = vec![Complex::new(0.0_f32, 0.0); self.fft.get_inplace_scratch_len()];
        for f in 0..FRAMES {
            for (i, b) in buf.iter_mut().enumerate() {
                *b = Complex::new(sample(f * HOP + i) * self.window[i], 0.0);
            }
            self.fft.process_with_scratch(&mut buf, &mut scratch);
            for (m, (from, w)) in self.bands.iter().enumerate() {
                let e: f32 = w.iter().zip(&buf[*from..]).map(|(w, c)| w * c.norm_sqr()).sum();
                out[m * FRAMES + f] = e.max(1e-10).log10();
            }
        }
        let floor = out.iter().copied().fold(f32::MIN, f32::max) - 8.0;
        out.iter_mut().for_each(|v| *v = (v.max(floor) + 4.0) / 4.0);
        out
    }
}
