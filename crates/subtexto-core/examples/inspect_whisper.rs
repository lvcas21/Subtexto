use anyhow::{ensure, Context, Result};
use std::{env, fs, io};
use subtexto_core::captions::{parse_whisper, read_whisper};

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    ensure!(
        args.len() == 2,
        "Uso: inspect_whisper transcript.json duración"
    );
    let duration: f64 = args[1]
        .to_string_lossy()
        .parse()
        .context("Duración inválida")?;
    ensure!(duration.is_finite() && duration > 0., "Duración inválida");
    let transcript = parse_whisper(&fs::read(&args[0])?)?;
    let captions = read_whisper(&transcript, duration)?;
    serde_json::to_writer_pretty(io::stdout().lock(), &captions)?;
    Ok(())
}
