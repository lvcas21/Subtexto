//! Stands in for FFmpeg, FFprobe and Whisper in the tests of `server.rs`, which copy it with
//! their names. It is never part of the application.
//!
//! `<name>.do`, next to the program, can order it to `wait` or to `fail`. The
//! arguments it received are left in `<name>.args`.
use std::{env, fs, process, thread, time::Duration};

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
            eprintln!("sin memoria");
            process::exit(1);
        }
        _ => {}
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
        None => fs::write(arguments.last().unwrap(), "audio").unwrap(),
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
