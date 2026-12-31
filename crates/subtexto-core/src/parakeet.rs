//! Parakeet TDT v3 on `sherpa-onnx-offline`, an external process without network.
//!
//! The engine has no option to choose the language, writes its result only at the end
//! and needs more memory the longer the audio is. With long audio it can also skip whole
//! sentences. So it receives short windows, a few in each process. See `docs/MODELS.md`.
use crate::{
    captions::{normalize_captions, Bytes, Caption, Word},
    media::{Control, Runtime},
    models::{self, Lease},
};
use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;
use std::{
    ffi::OsStr,
    io::SeekFrom,
    ops::Range,
    path::{Component, Path, PathBuf},
};
use tokio::{
    fs,
    io::{AsyncReadExt, AsyncSeekExt},
};

/// Of the audio that `Runtime` prepares: mono, 16 bits.
const RATE: u64 = 16_000;
/// A window ends at the quietest moment between these two lengths.
const SHORTEST: u64 = 12 * RATE;
const LONGEST: u64 = 18 * RATE;
/// Also heard on each side, so that no word is cut in the middle.
const CONTEXT: u64 = RATE;
/// Windows of a process: loading the model takes as long as recognizing two of them.
const BATCH: usize = 3;

/// As in the captions of Whisper (`-ml 43`).
const CAPTION_LETTERS: usize = 43;
/// Silence between two words that also separates their captions, in seconds.
const CAPTION_PAUSE: f64 = 0.8;
/// The engine measures in steps of 80 ms and can give a word no duration.
const SHORTEST_WORD: f64 = 0.04;

pub const LANGUAGE: &str =
    "Parakeet detecta el idioma automáticamente y no permite elegirlo. Usa la detección automática o un modelo Whisper.";
const INVALID: &str =
    "Parakeet devolvió una transcripción no válida. Vuelve a intentarlo o usa Whisper Base.";

impl Runtime {
    /// `audio` belongs to a job, in the same data folder as the model.
    pub(crate) async fn parakeet(
        &self,
        lease: &Lease,
        audio: &Path,
        duration: f64,
        directory: &Path,
        control: &Control,
    ) -> Result<Vec<Caption>> {
        let program = lease.path(models::PARAKEET_ENGINE);
        // The engine cannot open paths with accents, but it can from their folder.
        let model = lease.path("");
        let files: Vec<_> = (0..BATCH)
            .map(|index| directory.join(format!("window-{index}.wav")))
            .collect();
        let mut speech = Speech::open(audio, duration).await?;
        let mut words = Vec::new();
        let mut from = 0;
        while from < speech.samples {
            let mut arguments = arguments();
            let mut windows = Vec::new();
            for file in &files {
                if from == speech.samples {
                    break;
                }
                let to = speech.next_cut(from).await?;
                let heard = from.saturating_sub(CONTEXT)..(to + CONTEXT).min(speech.samples);
                speech.write(heard.clone(), file).await?;
                arguments.push(relative(&model, file));
                windows.push((from, heard));
                from = to;
            }
            let output = self
                .execute(
                    &program,
                    "Parakeet",
                    &arguments,
                    Some(&model),
                    Some(control),
                )
                .await;
            if control.cancel.is_cancelled() {
                bail!("El proceso se canceló.")
            }
            let output = output.map_err(|error| failure(&error))?;
            // One line for each file, in the same order.
            let lines: Vec<_> = output
                .split(|byte| *byte == b'\n')
                .filter(|line| line.starts_with(b"{"))
                .collect();
            ensure!(lines.len() == windows.len(), INVALID);
            for (line, (cut, heard)) in lines.into_iter().zip(windows) {
                join(&mut words, read(line, heard)?, seconds(cut));
            }
            if from < speech.samples {
                control.view.write().await.progress =
                    Some((from as f64 * 100. / speech.samples as f64).clamp(2., 99.));
            }
        }
        captions(words, duration)
    }
}

fn arguments() -> Vec<String> {
    // More threads than these take more processor for the same time.
    let threads =
        std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(1).clamp(1, 4));
    vec![
        format!("--encoder={}", models::PARAKEET_ENCODER),
        format!("--decoder={}", models::PARAKEET_DECODER),
        format!("--joiner={}", models::PARAKEET_JOINER),
        format!("--tokens={}", models::PARAKEET_TOKENS),
        "--model-type=nemo_transducer".into(),
        format!("--num-threads={threads}"),
        "--print-args=false".into(),
    ]
}

/// Path of `file` seen from `folder`, without the part that both share.
fn relative(folder: &Path, file: &Path) -> String {
    let (folder, file): (Vec<_>, Vec<_>) =
        (folder.components().collect(), file.components().collect());
    let shared = folder.iter().zip(&file).take_while(|(a, b)| a == b).count();
    if shared == 0 {
        return file.iter().collect::<PathBuf>().to_string_lossy().into();
    }
    let up = folder[shared..]
        .iter()
        .map(|_| Component::ParentDir.as_os_str());
    let down = file[shared..].iter().map(|part| part.as_os_str());
    let parts: Vec<_> = up.chain(down).map(OsStr::to_string_lossy).collect();
    parts.join("/")
}

/// The engine also writes its whole configuration before the reason.
fn failure(error: &anyhow::Error) -> anyhow::Error {
    let text = error.to_string();
    let reason = text
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty() && !line.contains("Config("))
        .unwrap_or_default();
    let reason: String = reason.chars().take(200).collect();
    anyhow::anyhow!(
        "Parakeet no pudo reconocer la voz. Vuelve a intentarlo o usa Whisper Base. ({reason})"
    )
}

fn seconds(samples: u64) -> f64 {
    samples as f64 / RATE as f64
}

/// The samples of a WAV file, read in parts because a video can last hours.
struct Speech {
    file: fs::File,
    data: u64,
    samples: u64,
}

impl Speech {
    /// The audio of a video can outlast it. That part has no place in the captions.
    async fn open(path: &Path, duration: f64) -> Result<Self> {
        let mut file = fs::File::open(path).await?;
        let size = file.metadata().await?.len();
        let mut at = 12;
        loop {
            let mut header = [0; 8];
            file.seek(SeekFrom::Start(at)).await?;
            file.read_exact(&mut header)
                .await
                .context("No se pudo leer el audio preparado.")?;
            let length = u64::from(u32::from_le_bytes(header[4..].try_into().unwrap()));
            at += 8;
            if &header[..4] == b"data" {
                let samples = length.min(size - at) / 2;
                return Ok(Self {
                    file,
                    data: at,
                    samples: samples.min((duration * RATE as f64).ceil() as u64),
                });
            }
            at += length + length % 2;
        }
    }

    async fn bytes(&mut self, samples: Range<u64>) -> Result<Vec<u8>> {
        let mut bytes = vec![0; ((samples.end - samples.start) * 2) as usize];
        let start = self.data + samples.start * 2;
        self.file.seek(SeekFrom::Start(start)).await?;
        self.file.read_exact(&mut bytes).await?;
        Ok(bytes)
    }

    async fn next_cut(&mut self, from: u64) -> Result<u64> {
        if self.samples - from <= LONGEST {
            return Ok(self.samples);
        }
        let range = from + SHORTEST..from + LONGEST;
        let bytes = self.bytes(range.clone()).await?;
        let samples: Vec<_> = bytes
            .chunks_exact(2)
            .map(|sample| i16::from_le_bytes([sample[0], sample[1]]))
            .collect();
        Ok(range.start + quietest(&samples) as u64)
    }

    async fn write(&mut self, samples: Range<u64>, path: &Path) -> Result<()> {
        let bytes = self.bytes(samples).await?;
        let size = bytes.len() as u32;
        let rate = RATE as u32;
        let mut wav = Vec::with_capacity(44 + bytes.len());
        wav.extend(b"RIFF");
        wav.extend((36 + size).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16_u32.to_le_bytes());
        wav.extend([1, 0, 1, 0]); // PCM, one channel.
        wav.extend(rate.to_le_bytes());
        wav.extend((rate * 2).to_le_bytes());
        wav.extend([2, 0, 16, 0]); // Bytes and bits of a sample.
        wav.extend(b"data");
        wav.extend(size.to_le_bytes());
        wav.extend(bytes);
        fs::write(path, wav).await?;
        Ok(())
    }
}

/// Middle of the 0.4 seconds with the least energy.
fn quietest(samples: &[i16]) -> usize {
    const STEP: usize = 320;
    const STEPS: usize = 20;
    let energy: Vec<u64> = samples
        .chunks_exact(STEP)
        .map(|step| step.iter().map(|s| i64::from(*s).pow(2) as u64).sum())
        .collect();
    let first = energy
        .windows(STEPS)
        .enumerate()
        .rev()
        .min_by_key(|(_, steps)| steps.iter().sum::<u64>())
        .map_or(0, |(first, _)| first);
    (first + STEPS / 2) * STEP
}

#[derive(Deserialize)]
struct Recognition {
    tokens: Vec<Bytes>,
    timestamps: Vec<f64>,
    durations: Vec<f64>,
}

/// Words that the engine recognized in the window `heard`, in seconds of the video.
fn read(line: &[u8], heard: Range<u64>) -> Result<Vec<Word>> {
    let result: Recognition = serde_json::from_slice(line).context(INVALID)?;
    let count = result.tokens.len();
    ensure!(
        result.timestamps.len() == count && result.durations.len() == count,
        INVALID
    );
    let (start, end) = (seconds(heard.start), seconds(heard.end));
    let times = result.timestamps.iter().zip(&result.durations);
    let mut words: Vec<Spoken> = Vec::new();
    let mut spaced = true;
    for (Bytes(token), (from, length)) in result.tokens.iter().zip(times) {
        // Marks of the model, as `<|es|>` or `<unk>`. A lone byte is `<0xC3>`.
        let byte = lone_byte(token);
        if byte.is_none() && token.len() > 2 && token.starts_with(b"<") && token.ends_with(b">") {
            continue;
        }
        let text = byte.as_ref().map_or(token.as_slice(), std::slice::from_ref);
        let trimmed = text.trim_ascii_start();
        spaced |= trimmed.len() < text.len();
        if trimmed.is_empty() {
            continue;
        }
        if spaced {
            words.push(Spoken::default());
            spaced = false;
        }
        let from = (start + from).clamp(start, end);
        let to = (from + length.max(0.)).min(end);
        words.last_mut().unwrap().add(trimmed, from, to);
    }
    Ok(words.into_iter().map(Spoken::word).collect())
}

fn lone_byte(token: &[u8]) -> Option<u8> {
    let digits = token.strip_prefix(b"<0x")?.strip_suffix(b">")?;
    u8::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()
}

/// A word while its tokens are being joined. Its letters can be split between them.
#[derive(Default)]
struct Spoken {
    text: Vec<u8>,
    /// Of the letters. Punctuation has times too, but nobody pronounces it.
    voice: Option<(f64, f64)>,
    any: Option<(f64, f64)>,
}

impl Spoken {
    fn add(&mut self, token: &[u8], from: f64, to: f64) {
        self.text.extend_from_slice(token);
        let extend = |times: &mut Option<(f64, f64)>| {
            let (start, end) = times.unwrap_or((from, to));
            *times = Some((start.min(from), end.max(to)));
        };
        extend(&mut self.any);
        if String::from_utf8_lossy(token)
            .chars()
            .any(|c| c.is_alphanumeric() || c == char::REPLACEMENT_CHARACTER)
        {
            extend(&mut self.voice);
        }
    }

    fn word(self) -> Word {
        let (start, end) = self.voice.or(self.any).unwrap_or_default();
        Word {
            start,
            end,
            text: String::from_utf8_lossy(&self.text).into(),
        }
    }
}

/// Adds the words of the next window, which begins at `cut`. Both windows heard the
/// words around it, so each one is taken from the window that has its middle.
fn join(words: &mut Vec<Word>, next: Vec<Word>, cut: f64) {
    let middle = |word: &Word| (word.start + word.end) / 2.;
    let split = words.partition_point(|word| middle(word) < cut);
    let mut after = words.split_off(split);
    let first = next.partition_point(|word| middle(word) < cut);
    // Each window can place a word that crosses the cut on the side of the other.
    if let (Some(left), Some(right)) = (after.first(), first.checked_sub(1).map(|i| &next[i])) {
        if same_moment(left, right) && !words.last().is_some_and(|last| same_moment(last, right)) {
            words.push(left.clone());
            after.remove(0);
        }
    }
    // Unless the previous window also heard both.
    let other = after.first().map(|word| plain(&word.text));
    let repeated = |word: &Word| {
        words.last().is_some_and(|last| same_moment(last, word))
            && other.as_ref() != Some(&plain(&word.text))
    };
    let skipped = next[first..].iter().take_while(|w| repeated(w)).count();
    words.extend(next.into_iter().skip(first + skipped));
}

/// Whether two windows heard the same word. They can write it differently, and their
/// times differ by up to 0.25 seconds.
fn same_moment(a: &Word, b: &Word) -> bool {
    let shared = a.end.min(b.end) - a.start.max(b.start);
    let shortest = (a.end - a.start).min(b.end - b.start);
    shared > 0. && shared >= shortest / 2.
        || (a.start - b.start).abs() < 0.3 && plain(&a.text) == plain(&b.text)
}

fn plain(text: &str) -> String {
    let letters = text.chars().filter(|c| c.is_alphanumeric());
    letters.flat_map(char::to_lowercase).collect()
}

/// Gives every word its own time, in order and inside the video. Only the words
/// without room move, by the least that makes it.
fn arrange(words: &mut [Word], duration: f64) {
    let shortest = SHORTEST_WORD.min(duration / words.len().max(1) as f64);
    let mut earliest = 0.;
    for word in words.iter_mut() {
        word.start = word.start.max(earliest);
        earliest = word.start + shortest;
    }
    let mut latest = duration;
    for word in words.iter_mut().rev() {
        word.start = word.start.min(latest - shortest).max(0.);
        word.end = word.end.max(word.start + shortest).min(latest);
        latest = word.start;
    }
}

fn captions(mut words: Vec<Word>, duration: f64) -> Result<Vec<Caption>> {
    arrange(&mut words, duration);
    let mut captions: Vec<Caption> = Vec::new();
    for word in words {
        match captions.last_mut() {
            Some(caption)
                if !caption.text.ends_with(['.', '?', '!', '…'])
                    && word.start - caption.end < CAPTION_PAUSE
                    && caption.text.chars().count() + 1 + word.text.chars().count()
                        <= CAPTION_LETTERS =>
            {
                caption.end = word.end;
                caption.text.push(' ');
                caption.text.push_str(&word.text);
                caption.words.push(word);
            }
            _ => captions.push(Caption {
                start: word.start,
                end: word.end,
                text: word.text.clone(),
                words: vec![word],
                lines: None,
            }),
        }
    }
    normalize_captions(&serde_json::to_value(captions)?, duration)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(start: f64, end: f64, text: &str) -> Word {
        Word {
            start,
            end,
            text: text.into(),
        }
    }

    fn texts(words: &[Word]) -> Vec<&str> {
        words.iter().map(|word| word.text.as_str()).collect()
    }

    fn output(tokens: &[(&str, f64, f64)]) -> Vec<u8> {
        serde_json::json!({
            "tokens": tokens.iter().map(|t| t.0).collect::<Vec<_>>(),
            "timestamps": tokens.iter().map(|t| t.1).collect::<Vec<_>>(),
            "durations": tokens.iter().map(|t| t.2).collect::<Vec<_>>(),
        })
        .to_string()
        .into_bytes()
    }

    #[test]
    fn tokens_become_words_timed_by_their_letters() {
        let json = output(&[
            ("<|es|>", 0., 0.),
            (" ¿", 0.08, 0.16),
            ("Qu", 0.4, 0.08),
            ("é", 0.48, 0.16),
            ("?", 0.64, 0.32),
            // A lone space starts a word: these are "19" and "%".
            (" ", 1.2, 0.08),
            ("1", 1.28, 0.08),
            ("9", 1.36, 0.08),
            ("%", 1.44, 0.24),
            (" -", 2., 0.08),
            ("<unk>", 2.08, 0.08),
        ]);
        let words = read(&json, 10 * RATE..20 * RATE).unwrap();
        assert_eq!(texts(&words), ["¿Qué?", "19%", "-"]);
        let close = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a} {b}");
        close(words[0].start, 10.4);
        close(words[0].end, 10.64);
        close(words[1].start, 11.28);
        close(words[1].end, 11.44);
        close(words[2].start, 12.);
    }

    #[test]
    fn letters_split_between_tokens_are_joined() {
        let named = output(&[(" avi", 0., 0.1), ("<0xC3>", 0.1, 0.), ("<0xB3>", 0.1, 0.1)]);
        assert_eq!(texts(&read(&named, 0..RATE).unwrap()), ["avió"]);
        let raw = [
            br#"{"timestamps":[0,0.2],"durations":[0.2,0.2],"tokens":[" avi"#.as_slice(),
            b"\xc3",
            br#"",""#,
            b"\xb3n",
            br#""]}"#,
        ]
        .concat();
        let words = read(&raw, 0..RATE).unwrap();
        assert_eq!(texts(&words), ["avión"]);
        assert_eq!((words[0].start, words[0].end), (0., 0.4));
    }

    #[test]
    fn marks_out_of_range_or_without_duration_keep_every_word_in_order() {
        let json = output(&[
            (" uno", -3., 0.1),
            (" dos", 1., 0.),
            (" tres", 1., 0.),
            (" cuatro", 0.9, 0.5),
            (" cinco", 1.96, 9.),
            (" seis", 70., -1.),
            (" siete", 70., 0.),
        ]);
        let result = captions(read(&json, 0..2 * RATE).unwrap(), 2.).unwrap();
        let words: Vec<_> = result.iter().flat_map(|c| c.words.clone()).collect();
        assert_eq!(
            texts(&words),
            ["uno", "dos", "tres", "cuatro", "cinco", "seis", "siete"]
        );
        let mut previous = 0.;
        for word in &words {
            assert!(
                word.start >= previous && word.end >= word.start + 0.039,
                "{words:?}"
            );
            previous = word.end;
        }
        assert!(previous <= 2.);
        // Those with a place of their own do not move.
        assert_eq!((words[1].start, words[1].end), (1., 1.04));
        // More words than fit with the shortest duration.
        let many: Vec<_> = (0..50).map(|_| word(0.1, 0.1, "a")).collect();
        let result = captions(many, 0.1).unwrap();
        assert_eq!(result.iter().flat_map(|c| &c.words).count(), 50);
    }

    #[test]
    fn captions_end_with_the_sentence_a_pause_or_their_length() {
        let mut words = vec![word(0., 0.3, "Hola."), word(0.3, 0.6, "Sigue")];
        words.push(word(1.5, 1.8, "luego"));
        words.extend((0..12).map(|i| word(2. + i as f64 / 4., 2.2 + i as f64 / 4., "palabra")));
        let result = captions(words, 10.).unwrap();
        let texts: Vec<_> = result.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(texts[..2], ["Hola.", "Sigue"]);
        assert_eq!(texts[2], "luego palabra palabra palabra palabra");
        assert!(texts
            .iter()
            .all(|text| text.chars().count() <= CAPTION_LETTERS));
        assert!(captions(Vec::new(), 10.).unwrap().is_empty());
    }

    #[test]
    fn a_word_on_the_cut_is_kept_once() {
        let join_at = |cut, mut words: Vec<Word>, next| {
            join(&mut words, next, cut);
            words
        };
        let (a, b, c) = (
            word(8., 8.4, "uno"),
            word(9.8, 10.2, "dos"),
            word(11., 11.4, "tres"),
        );
        let shifted = |by: f64| word(9.8 + by, 10.2 + by, "Dos,");
        // Each window puts it before the cut, after it, on its side or on the other.
        for (left, right) in [(-0.1, -0.1), (0.1, 0.1), (-0.1, 0.1), (0.1, -0.1)] {
            let words = join_at(
                10.,
                vec![a.clone(), shifted(left), c.clone()],
                vec![a.clone(), shifted(right), c.clone()],
            );
            assert_eq!(texts(&words), ["uno", "Dos,", "tres"], "{left} {right}");
        }
        // Written as two words by the other window.
        let words = join_at(
            10.,
            vec![word(9.6, 10.2, "haber")],
            vec![word(9.6, 9.8, "a"), word(9.85, 10.2, "ver"), c.clone()],
        );
        assert_eq!(texts(&words), ["haber", "tres"]);
        // Short neighbours that both windows heard are different words.
        let words = join_at(
            10.,
            vec![word(9.92, 10., "de"), word(10., 10.16, "la")],
            vec![word(9.88, 9.96, "de"), word(9.94, 10.1, "la"), c],
        );
        assert_eq!(texts(&words), ["de", "la", "tres"]);
        // A window that only one of them understood.
        assert_eq!(texts(&join_at(10., Vec::new(), vec![b.clone()])), ["dos"]);
        assert_eq!(texts(&join_at(10.1, vec![b], Vec::new())), ["dos"]);
    }

    #[test]
    fn windows_end_in_the_quietest_moment() {
        let mut samples = vec![500_i16; 10 * RATE as usize];
        samples[6 * RATE as usize..7 * RATE as usize].fill(3);
        let cut = quietest(&samples) as f64 / RATE as f64;
        assert!((6.2..=6.8).contains(&cut), "{cut}");
        assert!(quietest(&vec![i16::MIN; 16 * RATE as usize]) <= 16 * RATE as usize);
    }

    #[test]
    fn the_audio_is_named_from_the_folder_of_the_model() {
        let data = Path::new("C:/Datos de Íñigo");
        let window = data.join("jobs/1/window.wav");
        assert_eq!(
            relative(&data.join("models/parakeet-1"), &window),
            "../../jobs/1/window.wav"
        );
        // As `Lease::path("")`, which ends in a separator.
        assert_eq!(
            relative(&data.join("models/a").join(""), &window),
            "../../jobs/1/window.wav"
        );
    }
}
