//! The voice engine bench: each clip is fed in 100 ms chunks, as a live mic would send them, to one engine:
//! - `offline:*` (Moonshine v2, Parakeet): the growing utterance is decoded again every `--every` ms (the words
//!   the user sees while speaking), and once more when the audio ends (the final words);
//! - `online:*` (Nemotron, Zipformer): a true streaming recognizer, decoded as each chunk lands.
//!
//! Prints, per clip: the model's load time, the time to the first words (audio time, then wall time), the worst and
//! mean cost of one partial update, the end-of-speech → final text latency, and the word error rate.
//! Usage: voice-bench <engine> <models dir> <clips dir> [threads] [every_ms]

use sherpa_onnx::{
    OfflineModelConfig, OfflineMoonshineModelConfig, OfflineRecognizer, OfflineRecognizerConfig, OfflineTransducerModelConfig,
    OnlineModelConfig, OnlineRecognizer, OnlineRecognizerConfig, OnlineTransducerModelConfig, Wave,
};
use std::time::{Duration, Instant};

const RATE: i32 = 16_000;
const CHUNK: usize = 1_600; // 100 ms

fn p(dir: &str, f: &str) -> Option<String> {
    Some(format!("{dir}/{f}"))
}

enum Engine {
    Offline(OfflineRecognizer),
    Online(OnlineRecognizer),
}

fn load(engine: &str, models: &str, threads: i32) -> Engine {
    match engine {
        "moonshine-tiny" | "moonshine-base" => {
            let size = engine.trim_start_matches("moonshine-");
            let d = format!("{models}/sherpa-onnx-moonshine-{size}-en-quantized-2026-02-27");
            let c = OfflineRecognizerConfig {
                model_config: OfflineModelConfig {
                    moonshine: OfflineMoonshineModelConfig {
                        encoder: p(&d, "encoder_model.ort"),
                        merged_decoder: p(&d, "decoder_model_merged.ort"),
                        ..Default::default()
                    },
                    tokens: p(&d, "tokens.txt"),
                    num_threads: threads,
                    ..Default::default()
                },
                ..Default::default()
            };
            Engine::Offline(OfflineRecognizer::create(&c).expect("moonshine"))
        }
        "parakeet-v3" => {
            let d = format!("{models}/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8");
            let c = OfflineRecognizerConfig {
                model_config: OfflineModelConfig {
                    transducer: OfflineTransducerModelConfig {
                        encoder: p(&d, "encoder.int8.onnx"),
                        decoder: p(&d, "decoder.int8.onnx"),
                        joiner: p(&d, "joiner.int8.onnx"),
                    },
                    tokens: p(&d, "tokens.txt"),
                    model_type: Some("nemo_transducer".into()),
                    num_threads: threads,
                    ..Default::default()
                },
                ..Default::default()
            };
            Engine::Offline(OfflineRecognizer::create(&c).expect("parakeet"))
        }
        "nemotron" | "kroko" => {
            let (d, int8) = if engine == "nemotron" {
                (format!("{models}/sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-160ms-int8-2026-06-11"), true)
            } else {
                (format!("{models}/sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06"), false)
            };
            let f = |n: &str| p(&d, &if int8 { format!("{n}.int8.onnx") } else { format!("{n}.onnx") });
            let c = OnlineRecognizerConfig {
                model_config: OnlineModelConfig {
                    transducer: OnlineTransducerModelConfig { encoder: f("encoder"), decoder: f("decoder"), joiner: f("joiner") },
                    tokens: p(&d, "tokens.txt"),
                    num_threads: threads,
                    ..Default::default()
                },
                decoding_method: Some("greedy_search".into()),
                ..Default::default()
            };
            Engine::Online(OnlineRecognizer::create(&c).expect("online"))
        }
        _ => panic!("unknown engine {engine}"),
    }
}

fn words(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).map(str::to_owned).collect()
}

/// Word error rate: edit distance over words / reference words.
fn wer(reference: &str, hyp: &str) -> f64 {
    let (r, h) = (words(reference), words(hyp));
    let mut prev: Vec<usize> = (0..=h.len()).collect();
    for (i, rw) in r.iter().enumerate() {
        let mut cur = vec![i + 1; h.len() + 1];
        for (j, hw) in h.iter().enumerate() {
            cur[j + 1] = (prev[j] + usize::from(rw != hw)).min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        prev = cur;
    }
    prev[h.len()] as f64 / r.len().max(1) as f64
}

struct Run {
    first_audio_ms: Option<u64>,
    partial_max: Duration,
    partial_sum: Duration,
    partials: u32,
    final_ms: Duration,
    text: String,
}

fn run_offline(r: &OfflineRecognizer, audio: &[f32], every_ms: usize) -> Run {
    let mut run = Run {
        first_audio_ms: None,
        partial_max: Duration::ZERO,
        partial_sum: Duration::ZERO,
        partials: 0,
        final_ms: Duration::ZERO,
        text: String::new(),
    };
    let every = every_ms * 16;
    let mut next = every;
    let mut fed = 0;
    while fed < audio.len() {
        fed = (fed + CHUNK).min(audio.len());
        if fed >= next && fed < audio.len() {
            next += every;
            let t = Instant::now();
            let s = r.create_stream();
            s.accept_waveform(RATE, &audio[..fed]);
            r.decode(&s);
            let text = s.get_result().map(|x| x.text).unwrap_or_default();
            let dt = t.elapsed();
            run.partial_max = run.partial_max.max(dt);
            run.partial_sum += dt;
            run.partials += 1;
            if run.first_audio_ms.is_none() && !text.trim().is_empty() {
                run.first_audio_ms = Some((fed / 16) as u64);
            }
        }
    }
    let t = Instant::now();
    let s = r.create_stream();
    s.accept_waveform(RATE, audio);
    r.decode(&s);
    run.text = s.get_result().map(|x| x.text).unwrap_or_default();
    run.final_ms = t.elapsed();
    run
}

fn run_online(r: &OnlineRecognizer, audio: &[f32]) -> Run {
    let mut run = Run {
        first_audio_ms: None,
        partial_max: Duration::ZERO,
        partial_sum: Duration::ZERO,
        partials: 0,
        final_ms: Duration::ZERO,
        text: String::new(),
    };
    let s = r.create_stream();
    let mut fed = 0;
    while fed < audio.len() {
        let end = (fed + CHUNK).min(audio.len());
        let t = Instant::now();
        s.accept_waveform(RATE, &audio[fed..end]);
        while r.is_ready(&s) {
            r.decode(&s);
        }
        let text = r.get_result(&s).map(|x| x.text).unwrap_or_default();
        let dt = t.elapsed();
        fed = end;
        run.partial_max = run.partial_max.max(dt);
        run.partial_sum += dt;
        run.partials += 1;
        if run.first_audio_ms.is_none() && !text.trim().is_empty() {
            run.first_audio_ms = Some((fed / 16) as u64);
        }
    }
    let t = Instant::now();
    // the tail: pad 0.5 s of silence so the last frames leave the model's lookahead, then flush
    s.accept_waveform(RATE, &vec![0.0; 8_000]);
    s.input_finished();
    while r.is_ready(&s) {
        r.decode(&s);
    }
    run.text = r.get_result(&s).map(|x| x.text).unwrap_or_default();
    run.final_ms = t.elapsed();
    run
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (engine, models, clips) = (&a[1], &a[2], &a[3]);
    let threads: i32 = a.get(4).and_then(|x| x.parse().ok()).unwrap_or(4);
    let every: usize = a.get(5).and_then(|x| x.parse().ok()).unwrap_or(200);
    let t = Instant::now();
    let e = load(engine, models, threads);
    let load_ms = t.elapsed().as_millis();
    let mut names: Vec<_> = std::fs::read_dir(clips)
        .unwrap()
        .filter_map(|e| {
            let n = e.ok()?.file_name().into_string().ok()?;
            n.ends_with(".wav").then_some(n)
        })
        .collect();
    names.sort();
    // warm the engine once (first inference allocates)
    if let Some(n) = names.first() {
        let w = Wave::read(&format!("{clips}/{n}")).unwrap();
        match &e {
            Engine::Offline(r) => drop(run_offline(r, w.samples(), 100_000)),
            Engine::Online(r) => drop(run_online(r, w.samples())),
        }
    }
    println!("engine={engine} threads={threads} every={every}ms load={load_ms}ms");
    let (mut fin, mut wsum, mut pmax, mut psum, mut pn) = (0u128, 0f64, Duration::ZERO, Duration::ZERO, 0u32);
    for n in &names {
        let w = Wave::read(&format!("{clips}/{n}")).unwrap();
        assert_eq!(w.sample_rate(), RATE);
        let reference = std::fs::read_to_string(format!("{clips}/{}", n.replace(".wav", ".txt"))).unwrap_or_default();
        let run = match &e {
            Engine::Offline(r) => run_offline(r, w.samples(), every),
            Engine::Online(r) => run_online(r, w.samples()),
        };
        let wr = wer(&reference, &run.text);
        println!(
            "  {n}: first_words@{:?}ms partial max {:?} mean {:?} | final {:?} | wer {:.1}% | {}",
            run.first_audio_ms,
            run.partial_max,
            run.partial_sum / run.partials.max(1),
            run.final_ms,
            wr * 100.0,
            run.text.trim()
        );
        fin += run.final_ms.as_millis();
        wsum += wr;
        pmax = pmax.max(run.partial_max);
        psum += run.partial_sum;
        pn += run.partials;
    }
    let k = names.len().max(1);
    println!(
        "SUMMARY engine={engine} threads={threads} load={load_ms}ms final_mean={}ms partial_max={:?} partial_mean={:?} wer_mean={:.1}%",
        fin / k as u128,
        pmax,
        psum / pn.max(1),
        wsum / k as f64 * 100.0
    );
}
