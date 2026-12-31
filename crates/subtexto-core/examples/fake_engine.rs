//! Stands in for FFmpeg, FFprobe, Whisper and Parakeet in the tests of `server.rs`, which
//! copy it with their names. It is never part of the application.
//!
//! `<name>.do`, next to the program, can order it to `wait` or to `fail`. The
//! arguments it received are left in `<name>.args`.
//!
//! FFmpeg writes as many seconds of audio as `ffmpeg.do` says. All the samples of a
//! second are 100 times its number plus one, and Parakeet recognizes a word in each second.
use std::{env, fs, process, thread, time::Duration};

const RATE: usize = 16_000;

fn audio(order: &str) -> Vec<u8> {
    let silence = order == "silence";
    let seconds = order.parse().unwrap_or(2);
    let mut wav = b"RIFF\0\0\0\0WAVE".to_vec();
    // Real files have other parts before the samples.
    wav.extend(b"LIST\x03\0\0\0abc\0");
    wav.extend(b"data");
    wav.extend((seconds as u32 * RATE as u32 * 2).to_le_bytes());
    for second in 0..seconds {
        let sample = if silence {
            0
        } else {
            (second as i16 + 1) * 100
        };
        wav.extend(sample.to_le_bytes().repeat(RATE));
    }
    wav
}

/// It can skip the audio that does not begin with silence, or that lasts too long. With
/// `partial`, long audio only gives its first 3 seconds and a part of it, all the others.
fn recognize(file: &str, order: &str) -> String {
    let wav = fs::read(file).unwrap();
    assert!(wav.starts_with(b"RIFF") && &wav[36..40] == b"data");
    let samples: Vec<_> = wav[44..]
        .chunks_exact(2)
        .map(|sample| i16::from_le_bytes([sample[0], sample[1]]))
        .collect();
    let long = samples.len() > 12 * RATE;
    let skip = order == "shy" && samples[0] != 0 || order == "long" && long;
    let (mut tokens, mut times, mut lengths) = (Vec::new(), Vec::new(), Vec::new());
    let mut at = 0;
    for run in samples.chunk_by(|a, b| a == b) {
        let partial = order == "partial" && long != (run[0] <= 300);
        if run[0] > 0 && !skip && !partial {
            tokens.push(r#"" ñ""#.to_owned());
            tokens.push(format!(r#""{}""#, run[0] / 100 - 1));
            let start = at as f64 / RATE as f64;
            let half = run.len() as f64 / RATE as f64 / 2.;
            times.extend([start, start + half].map(|time| format!("{time:.2}")));
            lengths.extend([half, half].map(|time| format!("{time:.2}")));
        }
        at += run.len();
    }
    format!(
        r#"{{"lang": "", "text": "", "timestamps": [{}], "durations": [{}], "tokens":[{}]}}"#,
        times.join(", "),
        lengths.join(", "),
        tokens.join(", ")
    )
}

fn main() {
    let program = env::current_exe().unwrap();
    let arguments: Vec<_> = env::args().skip(1).collect();
    let order = fs::read_to_string(program.with_extension("do")).unwrap_or_default();
    fs::write(program.with_extension("args"), arguments.join("\n")).unwrap();
    if program.file_stem().unwrap() == "whisper-cli" {
        eprintln!("whisper_print_progress_callback: progress =  40%");
    }
    if program.file_stem().unwrap() == "ffprobe" {
        // A video that needs a converted preview.
        println!(
            r#"{{"streams":[{{"codec_type":"video","codec_name":"vp9","width":640,"height":360,"index":0}}],"format":{{"duration":"2"}}}}"#
        );
        return;
    }
    match order.as_str() {
        // Bounded, so that a failed test leaves no process behind.
        "wait" => thread::sleep(Duration::from_secs(60)),
        "fail" => {
            eprintln!("OfflineRecognizerConfig(feat_config=FeatureExtractorConfig(dim=80))");
            eprintln!("sin memoria");
            process::exit(1);
        }
        _ => {}
    }
    if program.file_stem().unwrap() == "sherpa-onnx-offline" {
        match order.as_str() {
            "corrupt" => println!(r#"{{"text": "Hola", "tokens":["#),
            "uneven" => println!(r#"{{"timestamps":[],"durations":[],"tokens":["a"]}}"#),
            "mute" => {}
            _ => {
                for file in arguments.iter().filter(|value| !value.starts_with("--")) {
                    println!("{}", recognize(file, &order));
                }
            }
        }
        return;
    }
    match arguments.iter().position(|value| value == "-of") {
        Some(at) => fs::write(
            format!("{}.json", arguments[at + 1]),
            // Turbo can split the bytes of a letter between two tokens, as here.
            [
                header(&arguments).as_slice(),
                r#""transcription":[{"offsets":{"from":0,"to":1200},"text":" Hola avión","tokens":[
                {"text":"[_BEG_]","offsets":{"from":0,"to":0}},
                {"text":" Hola","offsets":{"from":0,"to":500}},
                {"text":" avi"#
                    .as_bytes(),
                b"\xc3",
                br#"","offsets":{"from":500,"to":900}},{"text":""#,
                b"\xb3n",
                br#"","offsets":{"from":900,"to":1200}}]}]}"#,
            ]
            .concat(),
        )
        .unwrap(),
        None => fs::write(arguments.last().unwrap(), audio(&order)).unwrap(),
    }
}

/// Whisper copies the path of the model with the encoding of Windows, not in UTF-8.
fn header(arguments: &[String]) -> Vec<u8> {
    let at = arguments.iter().position(|value| value == "-m").unwrap();
    let model = &arguments[at + 1];
    assert!(fs::metadata(model).unwrap().is_file());
    let mut header = br#"{"params":{"model":""#.to_vec();
    header.extend(model.replace('\\', "/").chars().map(|letter| letter as u8));
    header.extend(br#""},"#);
    header
}
