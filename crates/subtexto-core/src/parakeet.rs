//! Parakeet TDT v3 on `sherpa-onnx-offline`, an external process without network.
//!
//! The engine has no option to choose the language, writes its result only at the end
//! and needs more memory the longer the audio is. With long audio it can also skip whole
//! sentences. So it receives short windows, a few in each process. See `docs/MODELS.md`.
use crate::{
    captions::{loose_bytes, normalize_captions, Bytes, Caption, Letters, Word},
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
/// Shortest part of a window that is recognized again.
const HALF: u64 = 4 * RATE;
/// Two windows can place the same word this far apart, in seconds. The engine brings
/// forward the last words of a window: up to 0.54 seconds, as measured.
const DRIFT: f64 = 0.6;
/// Part of a word that can remain at the beginning of a window.
const PIECE: f64 = 0.3;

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
        let mut speech = Speech::open(audio, duration).await?;
        let mut words = Vec::new();
        let mut from = 0;
        while from < speech.samples {
            let (mut cuts, mut windows) = (Vec::new(), Vec::new());
            while windows.len() < BATCH && from < speech.samples {
                let to = speech.next_cut(from).await?;
                cuts.push(from);
                windows.push(from.saturating_sub(CONTEXT)..(to + CONTEXT).min(speech.samples));
                from = to;
            }
            let whole: Vec<_> = windows.iter().map(|w| (w.clone(), 0)).collect();
            let mut found = self
                .recognize(lease, &mut speech, &whole, directory, control)
                .await?;
            // The engine can skip most of a window. It usually recognizes its two halves,
            // or a very short voice if there is some silence around it.
            let (mut again, mut missing) = (Vec::new(), Vec::new());
            for (index, window) in windows.iter().enumerate() {
                let samples = speech.samples_of(window.clone()).await?;
                let gaps = skipped(&samples, seconds(window.start), &found[index]);
                if gaps.is_empty() {
                    continue;
                }
                let middle = window.start + samples.len() as u64 / 2;
                if (samples.len() as u64) < 2 * HALF {
                    missing.push((index, gaps, None));
                    again.push((window.clone(), RATE));
                } else {
                    let near = (middle - HALF / 2 - window.start) as usize;
                    let cut = quietest(&samples[near..near + HALF as usize]);
                    let cut = middle - HALF / 2 + cut as u64;
                    missing.push((index, gaps, Some(cut)));
                    again.push((window.start..cut + CONTEXT, 0));
                    again.push((cut - CONTEXT..window.end, 0));
                }
            }
            if !again.is_empty() {
                let mut second = self
                    .recognize(lease, &mut speech, &again, directory, control)
                    .await?
                    .into_iter();
                for (index, gaps, cut) in missing {
                    let mut all = second.next().unwrap_or_default();
                    if let Some(cut) = cut {
                        join(&mut all, second.next().unwrap_or_default(), seconds(cut));
                    }
                    fill(&mut found[index], &all, &gaps);
                }
            }
            for (cut, next) in cuts.into_iter().zip(found) {
                join(&mut words, next, seconds(cut));
            }
            if from < speech.samples {
                control.view.write().await.progress =
                    Some((from as f64 * 100. / speech.samples as f64).clamp(2., 99.));
            }
        }
        captions(words, duration)
    }

    /// The words of each window, in one process. Each one has its samples of silence
    /// around it.
    async fn recognize(
        &self,
        lease: &Lease,
        speech: &mut Speech,
        windows: &[(Range<u64>, u64)],
        directory: &Path,
        control: &Control,
    ) -> Result<Vec<Vec<Word>>> {
        // The engine cannot open paths with accents, but it can from their folder.
        let model = lease.path("");
        let mut arguments = arguments();
        for (index, (window, silence)) in windows.iter().enumerate() {
            let file = directory.join(format!("window-{index}.wav"));
            speech.write(window.clone(), *silence, &file).await?;
            arguments.push(relative(&model, &file));
        }
        let program = lease.path(models::PARAKEET_ENGINE);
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
        lines
            .into_iter()
            .zip(windows)
            .map(|(line, (window, silence))| read(line, window.clone(), *silence))
            .collect()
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
        let samples = self.samples_of(range.clone()).await?;
        Ok(range.start + quietest(&samples) as u64)
    }

    async fn samples_of(&mut self, samples: Range<u64>) -> Result<Vec<i16>> {
        let bytes = self.bytes(samples).await?;
        let pairs = bytes.chunks_exact(2);
        Ok(pairs.map(|s| i16::from_le_bytes([s[0], s[1]])).collect())
    }

    async fn write(&mut self, samples: Range<u64>, silence: u64, path: &Path) -> Result<()> {
        let silence = vec![0; silence as usize * 2];
        let bytes = [&silence, &self.bytes(samples).await?[..], &silence].concat();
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

/// Part of a window without words: its times and the position of the next word.
type Gap = (f64, f64, usize);

/// The parts of the window without words that sound almost as loud as the rest: of at
/// least 3 seconds, or of any length if there are no words. `start` is in seconds.
fn skipped(samples: &[i16], start: f64, words: &[Word]) -> Vec<Gap> {
    const STEP: usize = 320;
    let peaks: Vec<u16> = samples
        .chunks(STEP)
        .map(|step| step.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0))
        .collect();
    // A voice has pauses. In a steady noise the engine would invent words. A very short
    // voice can have no pauses, and there it did not.
    let mut sorted = peaks.clone();
    sorted.sort_unstable();
    let (quiet, top) = match sorted.last() {
        Some(top) => (sorted[sorted.len() / 10], *top),
        None => return Vec::new(),
    };
    if samples.len() as u64 >= 2 * HALF && quiet > top / 5 {
        return Vec::new();
    }
    // Below 32 there is only the rounding of a digital silence.
    let loud = (top / 10).max(32);
    let step = |time: f64| (((time - start) * 50.) as usize).min(peaks.len());
    let end = start + seconds(samples.len() as u64);
    let starts = words.iter().map(|word| word.start).chain([end]);
    let ends = [start].into_iter().chain(words.iter().map(|word| word.end));
    ends.zip(starts)
        .enumerate()
        .map(|(next, (from, to))| (from, to, next))
        .filter(|&(from, to, _)| {
            let (from, to) = (step(from), step(to));
            if to <= from || !words.is_empty() && to - from < 3 * 50 {
                return false;
            }
            let count = peaks[from..to].iter().filter(|peak| **peak > loud).count();
            count * 4 >= to - from
        })
        .collect()
}

/// Adds what a second attempt recognized in the parts without words. Everything that the
/// first one recognized stays, and is not repeated at the edges of those parts.
fn fill(words: &mut Vec<Word>, again: &[Word], gaps: &[Gap]) {
    let pairs = align(words, again);
    let known: Vec<_> = again
        .iter()
        .enumerate()
        .map(|(index, word)| {
            pairs.iter().any(|pair| pair.1 == index)
                || words.iter().any(|w| same_moment(times(w), times(word)))
        })
        .collect();
    // From the last one, so that the positions of the others are still valid.
    for &(from, to, next) in gaps.iter().rev() {
        let new = again.iter().zip(&known).filter(|(word, known)| {
            let middle = (word.start + word.end) / 2.;
            !**known && (from..=to).contains(&middle)
        });
        words.splice(next..next, new.map(|(word, _)| word.clone()));
    }
}

#[derive(Deserialize)]
struct Recognition {
    tokens: Vec<Bytes>,
    timestamps: Vec<f64>,
    durations: Vec<f64>,
}

/// Words that the engine recognized in the window `heard`, in seconds of the video. The
/// engine received it after `silence` samples.
fn read(line: &[u8], heard: Range<u64>, silence: u64) -> Result<Vec<Word>> {
    // `Bytes` accepts more than JSON does, so everything else is checked without them.
    let valid: String = line.utf8_chunks().map(|chunk| chunk.valid()).collect();
    serde_json::from_str::<serde_json::Value>(&valid).context(INVALID)?;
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
    let mut letters = Letters::default();
    let mut loose = loose_bytes(line);
    // When the letter that is not complete yet started.
    let mut since = None;
    for (token, (from, length)) in result.tokens.into_iter().zip(times) {
        // A lone byte is written `<0xC3>`. Other marks, as `<|es|>` or `<unk>`, are
        // not text.
        let token = match lone_byte(&token.0) {
            Some(byte) => {
                loose += loose_bytes(&[byte]);
                Bytes(vec![byte])
            }
            None if token.0.starts_with(b"<0x") => bail!(INVALID),
            None if token.0.len() > 2 && token.0.starts_with(b"<") && token.0.ends_with(b">") => {
                continue
            }
            None => token,
        };
        let from = start + from - seconds(silence);
        let to = (from + length.max(0.)).clamp(start, end);
        let from = from.clamp(start, end);
        let text = letters.read(&token).context(INVALID)?;
        let began = if text.is_empty() { None } else { since.take() };
        if !letters.pending.is_empty() {
            since.get_or_insert(from);
        }
        let trimmed = text.trim_start();
        spaced |= trimmed.len() < text.len();
        if trimmed.is_empty() {
            continue;
        }
        if spaced {
            words.push(Spoken::default());
            spaced = false;
        }
        let word = words.last_mut().unwrap();
        word.add(trimmed, began.unwrap_or(from), to);
    }
    // Only the bytes of a letter split between tokens can be apart.
    ensure!(
        letters.pending.is_empty() && letters.loose == loose,
        INVALID
    );
    Ok(words.into_iter().map(Spoken::word).collect())
}

fn lone_byte(token: &[u8]) -> Option<u8> {
    let digits = token.strip_prefix(b"<0x")?.strip_suffix(b">")?;
    let digits: [u8; 2] = digits.try_into().ok()?;
    let digit = |digit: u8| char::from(digit).to_digit(16);
    Some((digit(digits[0])? * 16 + digit(digits[1])?) as u8)
}

/// A word while its tokens are being joined.
#[derive(Default)]
struct Spoken {
    text: String,
    /// Of the letters. Punctuation has times too, but nobody pronounces it.
    voice: Option<(f64, f64)>,
    any: Option<(f64, f64)>,
}

impl Spoken {
    fn add(&mut self, text: &str, from: f64, to: f64) {
        self.text.push_str(text);
        let extend = |times: &mut Option<(f64, f64)>| {
            let (start, end) = times.unwrap_or((from, to));
            *times = Some((start.min(from), end.max(to)));
        };
        extend(&mut self.any);
        if text.contains(char::is_alphanumeric) {
            extend(&mut self.voice);
        }
    }

    fn word(self) -> Word {
        let (start, end) = self.voice.or(self.any).unwrap_or_default();
        Word {
            start,
            end,
            text: self.text,
        }
    }
}

/// Adds the words of the next window, which begins at `cut`. Both windows heard the
/// zone around it. There, the words that both recognized are taken once and those of
/// only one are kept. The cut only decides when they wrote the same moment differently.
fn join(words: &mut Vec<Word>, mut next: Vec<Word>, cut: f64) {
    let zone = (cut - seconds(CONTEXT), cut + seconds(CONTEXT));
    let first = words
        .iter()
        .rposition(|word| word.end <= zone.0 - DRIFT)
        .map_or(0, |last| last + 1);
    let left = words.split_off(first);
    let last = next.partition_point(|word| word.start < zone.1 + DRIFT);
    let rest = next.split_off(last);
    let right = next;

    let pairs = align(&left, &right);
    let mut drifts: Vec<_> = pairs
        .iter()
        .map(|&(l, r)| right[r].start - left[l].start)
        .collect();
    drifts.sort_by(f64::total_cmp);
    let drift = drifts.get(drifts.len() / 2).copied().unwrap_or(0.);
    // To compare the times of the right window with those of the left one.
    let moved = |word: &Word| (word.start - drift, word.end - drift);
    let alone_left: Vec<_> = (0..left.len())
        .filter(|l| pairs.iter().all(|pair| pair.0 != *l))
        .collect();
    let alone_right: Vec<_> = (0..right.len())
        .filter(|r| pairs.iter().all(|pair| pair.1 != *r))
        .collect();
    // At its edges a window hears only a part of a word, and can write another there.
    // If the one that heard it whole wrote something else, that is the good one. This can also
    // remove a real word that the other one missed. Some invented ones do not overlap either
    // and end farther from the edge, so stricter rules added more errors than they avoided.
    let near = |a: (f64, f64), b: (f64, f64)| a.0 < b.1 + PIECE && b.0 < a.1 + PIECE;
    let damaged_left = |l: usize| {
        let time = (left[l].start, left[l].end);
        time.1 > (cut + zone.1) / 2. && alone_right.iter().any(|&r| near(time, moved(&right[r])))
    };
    let damaged_right = |r: usize| {
        right[r].start < zone.0 + PIECE
            && alone_left
                .iter()
                .any(|&l| near((left[l].start, left[l].end), (zone.0, right[r].end)))
    };

    let (mut l, mut r) = (0, 0);
    for pair in pairs.iter().map(Some).chain([None]) {
        let &(pair_l, pair_r) = pair.unwrap_or(&(left.len(), right.len()));
        // Between two common words: those of each window, in order.
        let mut others: Vec<_> = (l..pair_l)
            .filter(|&l| !damaged_left(l))
            .map(|l| (true, (left[l].start, left[l].end), &left[l]))
            .chain(
                (r..pair_r)
                    .filter(|&r| !damaged_right(r))
                    .map(|r| (false, moved(&right[r]), &right[r])),
            )
            .collect();
        others.sort_by(|a, b| a.1 .0.total_cmp(&b.1 .0));
        let mut from = 0;
        while from < others.len() {
            let mut to = from + 1;
            while to < others.len()
                && others[from..to]
                    .iter()
                    .any(|other| other.0 != others[to].0 && same_moment(other.1, others[to].1))
            {
                to += 1;
            }
            let group = &others[from..to];
            let end = group.iter().fold(0., |end: f64, other| end.max(other.1 .1));
            let side = (group[0].1 .0 + end) / 2. < cut;
            let one = group.iter().all(|other| other.0 == group[0].0);
            words.extend(
                group
                    .iter()
                    .filter(|other| one || other.0 == side)
                    .map(|other| other.2.clone()),
            );
            from = to;
        }
        if pair.is_some() {
            let word = &left[pair_l];
            let word = if (word.start + word.end) / 2. < cut {
                word
            } else {
                &right[pair_r]
            };
            words.push(word.clone());
        }
        (l, r) = (pair_l + 1, pair_r + 1);
    }
    words.extend(rest);
}

fn times(word: &Word) -> (f64, f64) {
    (word.start, word.end)
}

/// Whether two windows wrote the same sound, by the time that they share.
fn same_moment(a: (f64, f64), b: (f64, f64)) -> bool {
    let shared = a.1.min(b.1) - a.0.max(b.0);
    shared > 0. && shared >= (a.1 - a.0).min(b.1 - b.0) / 2.
}

/// Words that both windows recognized, by their text and order: as many as possible and,
/// among those, the closest ones.
fn align(left: &[Word], right: &[Word]) -> Vec<(usize, usize)> {
    let texts = |words: &[Word]| -> Vec<_> { words.iter().map(|w| plain(&w.text)).collect() };
    let (left_texts, right_texts) = (texts(left), texts(right));
    let delay = |l: usize, r: usize| right[r].start - left[l].start;
    let equal = |l: usize, r: usize| {
        l < left.len()
            && r < right.len()
            && left_texts[l] == right_texts[r]
            && delay(l, r).abs() <= DRIFT
    };
    // Equal words that do not even overlap can be a repetition. They can be the same one if
    // the word before or after them is common too, and the delay did not shrink between both:
    // it grows towards the end of the left window.
    let follows = |l: usize, r: usize| {
        equal(l, r) && equal(l + 1, r + 1) && delay(l + 1, r + 1) - delay(l, r) > -SHORTEST_WORD
    };
    // Whether a row of common words like that has one that overlaps.
    let mut firm = vec![vec![false; right.len() + 1]; left.len() + 1];
    for l in 0..left.len() {
        for r in 0..right.len() {
            firm[l][r] = equal(l, r)
                && (delay(l, r).abs() < SHORTEST_WORD
                    || left[l].end.min(right[r].end) > left[l].start.max(right[r].start)
                    || l > 0 && r > 0 && firm[l - 1][r - 1] && follows(l - 1, r - 1));
        }
    }
    // Best value of the words from each position to the end.
    let mut best = vec![vec![0_f64; right.len() + 1]; left.len() + 1];
    for l in (0..left.len()).rev() {
        for r in (0..right.len()).rev() {
            firm[l][r] |= firm[l + 1][r + 1] && follows(l, r);
            best[l][r] = best[l + 1][r].max(best[l][r + 1]);
            let worth = if firm[l][r] {
                1.
            } else if follows(l, r) || l > 0 && r > 0 && follows(l - 1, r - 1) {
                // Two of these are not worth one that is certain.
                0.4
            } else {
                continue;
            };
            // The delay only decides between alignments with the same words.
            let value = worth - delay(l, r).abs() / 100. + best[l + 1][r + 1];
            best[l][r] = best[l][r].max(value);
        }
    }
    let (mut l, mut r) = (0, 0);
    let mut pairs = Vec::new();
    while l < left.len() && r < right.len() {
        if best[l][r] == best[l + 1][r] {
            l += 1;
        } else if best[l][r] == best[l][r + 1] {
            r += 1;
        } else {
            pairs.push((l, r));
            (l, r) = (l + 1, r + 1);
        }
    }
    pairs
}

/// Without case or punctuation, unless there is nothing else.
fn plain(text: &str) -> String {
    let letters = text.chars().filter(|c| c.is_alphanumeric());
    let letters: String = letters.flat_map(char::to_lowercase).collect();
    if letters.is_empty() {
        text.into()
    } else {
        letters
    }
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
        let words = read(&json, 10 * RATE..20 * RATE, 0).unwrap();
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
        assert_eq!(texts(&read(&named, 0..RATE, 0).unwrap()), ["avió"]);
        let raw = [
            br#"{"timestamps":[0,0.2],"durations":[0.2,0.2],"tokens":[" avi"#.as_slice(),
            b"\xc3",
            br#"",""#,
            b"\xb3n",
            br#""]}"#,
        ]
        .concat();
        let words = read(&raw, 0..RATE, 0).unwrap();
        assert_eq!(texts(&words), ["avión"]);
        assert_eq!((words[0].start, words[0].end), (0., 0.4));
    }

    #[test]
    fn long_parts_with_voice_and_without_words_are_noticed() {
        let gap =
            |samples: &[i16], start, words: &[Word]| !skipped(samples, start, words).is_empty();
        let mut samples = vec![1000_i16; 10 * RATE as usize];
        // A steady noise.
        assert!(!gap(&samples, 5., &[]));
        for second in samples.chunks_mut(RATE as usize) {
            second[..RATE as usize / 5].fill(0);
        }
        let words = |list: &[(f64, f64)]| -> Vec<Word> {
            list.iter().map(|(a, b)| word(*a, *b, "a")).collect()
        };
        assert!(gap(&samples, 5., &[]));
        assert!(gap(&samples, 5., &words(&[(5., 7.), (11., 15.)])));
        assert!(gap(&samples, 5., &words(&[(14., 15.)])));
        assert!(!gap(&samples, 5., &words(&[(5., 7.), (9., 12.5)])));
        // The part without words is a pause.
        samples[2 * RATE as usize..6 * RATE as usize].fill(40);
        assert!(!gap(&samples, 5., &words(&[(5., 7.), (11., 15.)])));
        assert!(!gap(&vec![3; RATE as usize], 0., &[]));
        assert!(gap(&vec![300; RATE as usize / 3], 0., &[]));
        assert!(!gap(&[], 0., &[]));
    }

    #[test]
    fn a_second_attempt_only_adds_what_the_first_one_skipped() {
        let filled = |first: &[(f64, f64, &str)], again: &[(f64, f64, &str)], gaps: &[Gap]| {
            let words = |list: &[(f64, f64, &str)]| -> Vec<Word> {
                list.iter().map(|(a, b, text)| word(*a, *b, text)).collect()
            };
            let mut all = words(first);
            fill(&mut all, &words(again), gaps);
            texts(&all).join(" ")
        };
        let first = [
            (0.4, 0.6, "Tú"),
            (0.6, 0.8, "has"),
            (0.8, 1.2, "muerto"),
            (6., 6.3, "pero"),
            (6.4, 6.6, "él"),
        ];
        let gaps = [(1.2, 6., 3), (6.6, 10., 5)];
        // Without the beginning, with other times for a word at the edge, and with another
        // text outside the gaps.
        let again = [
            (0.4, 0.6, "Twas"),
            (1.1, 1.5, "muerto,"),
            (1.6, 1.7, "en"),
            (1.7, 2.4, "mansedumbre."),
            (5.8, 6.1, "Pero"),
            (6.2, 6.6, "el"),
            (7., 7.3, "vino"),
        ];
        let text = filled(&first, &again, &gaps);
        assert_eq!(text, "Tú has muerto en mansedumbre. pero él vino");
        // A repetition inside the gap is another word.
        let text = filled(&first, &[(1.6, 2., "muerto"), (6., 6.3, "pero")], &gaps);
        assert_eq!(text, "Tú has muerto muerto pero él");
        assert_eq!(filled(&first, &[], &gaps), "Tú has muerto pero él");
        assert_eq!(filled(&[], &[(0., 0.2, "sí")], &[(0., 0.9, 0)]), "sí");
    }

    #[test]
    fn the_silence_added_to_a_window_does_not_move_its_words() {
        let json = output(&[(" a", 0.4, 0.3), (" b", 1., 0.2), (" c", 11.9, 0.4)]);
        let words = read(&json, 20 * RATE..31 * RATE, RATE / 2).unwrap();
        let times: Vec<_> = words.iter().map(|w| (w.start, w.end)).collect();
        for (time, expected) in times.iter().zip([(20., 20.2), (20.5, 20.7), (31., 31.)]) {
            assert!((time.0 - expected.0).abs() < 1e-9 && (time.1 - expected.1).abs() < 1e-9);
        }
    }

    #[test]
    fn damaged_output_is_refused() {
        let line = |text: &[u8]| {
            let mut line = br#"{"timestamps":[0,0.2],"durations":[0.2,0.2],"tokens":["#.to_vec();
            line.extend(text);
            line.extend(b"]}");
            read(&line, 0..RATE, 0)
        };
        assert!(line(b"\" a\",\"b\"").is_ok());
        for damaged in [
            b"\" a\xff\",\"b\"".as_slice(), // Never valid.
            b"\" a\xc3\",\"b\"",            // Without its second byte.
            b"\" a\",\"b\xc3\"",
            b"\" a\",\"<0xC3>\"",
            b"\" a\n\",\"b\"",
            br#"" a\ud800","b""#,
            b"\xc3\" a\",\"b\"", // Outside a text.
            b"\" a\",\"<\xc3>\"",
            b"\" a\",\"<0xGG>\"",
            b"\" a\",\"<0x+F>\"",
            b"\" a\",\"<0x4>\"",
            b"\" a\",\"<0x\"",
        ] {
            let error = line(damaged).unwrap_err().to_string();
            assert_eq!(error, INVALID, "{}", String::from_utf8_lossy(damaged));
        }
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
        let result = captions(read(&json, 0..2 * RATE, 0).unwrap(), 2.).unwrap();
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
            word(9.2, 9.5, "uno"),
            word(9.8, 10.2, "dos"),
            word(10.6, 10.9, "tres"),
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

    /// Joins two windows and returns the text. A word is `(start, end, text)`.
    fn joined(cut: f64, left: &[(f64, f64, &str)], right: &[(f64, f64, &str)]) -> String {
        let words = |list: &[(f64, f64, &str)]| -> Vec<Word> {
            list.iter().map(|(a, b, text)| word(*a, *b, text)).collect()
        };
        let mut all = words(left);
        join(&mut all, words(right), cut);
        texts(&all).join(" ")
    }

    #[test]
    fn words_that_only_one_window_recognized_are_kept() {
        let (before, after) = ((30.2, 30.44, "vida."), (32., 32.24, "Tú"));
        // Both middles are on the side of the window that did not recognize them.
        let found = [(30.96, 31.2, "Pero"), (31.2, 31.44, "Él,"), after];
        assert_eq!(joined(31.46, &[before], &found), "vida. Pero Él, Tú");
        let found = [before, (31.5, 31.7, "pero"), (31.7, 31.9, "él")];
        assert_eq!(joined(31.46, &found, &[after]), "vida. pero él Tú");
    }

    #[test]
    fn real_repetitions_are_kept() {
        let (first, second) = ((15.84, 16., "no"), (16.08, 16.24, "no"));
        let end = (16.3, 16.6, "quiero");
        // Heard by both windows, by one each, or partly by one of them.
        for (left, right) in [
            (vec![first, second, end], vec![first, second, end]),
            (vec![first], vec![second, end]),
            (vec![first, second, end], vec![second, end]),
            (vec![first, end], vec![first, second, end]),
        ] {
            let text = joined(16., &left, &right);
            assert_eq!(text, "no no quiero", "{left:?} {right:?}");
        }
        // The times of the second window are later.
        let late = [
            (16.06, 16.22, "No,"),
            (16.3, 16.46, "no"),
            (16.52, 16.8, "quiero"),
        ];
        assert_eq!(joined(16., &[first, second, end], &late), "no no quiero");
    }

    #[test]
    fn equal_words_apart_are_two_if_their_neighbours_did_not_move() {
        // Each window heard one, and the next word has the same times in both.
        let quiero = (16.3, 16.6, "quiero");
        let left = [(15.84, 16., "no"), quiero];
        let right = [(16.08, 16.24, "no"), quiero];
        assert_eq!(joined(16., &left, &right), "no no quiero");
        assert_eq!(joined(16.3, &left, &right), "no no quiero");
    }

    /// With the same times in both windows, the seam cannot be noticed.
    #[test]
    fn windows_that_agree_give_the_original_words_for_any_cut() {
        let mut seed = 7_u64;
        let mut random = |below: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) % below
        };
        for round in 0..400 {
            // With few different words, many are repeated in a row.
            let different = 1 + round % 6;
            let mut at = 0;
            let words: Vec<_> = (0..40)
                .map(|_| {
                    // In the steps of the engine, often without a pause.
                    let start = at + random(3) * random(5);
                    at = start + 1 + random(9);
                    let text = ["no", "de", "la", "que", "sí", "y"][random(different) as usize];
                    word(start as f64 * 0.08, at as f64 * 0.08, text)
                })
                .collect();
            for cut in 0..at {
                let cut = cut as f64 * 0.08 + 0.03;
                let mut all: Vec<_> = words
                    .iter()
                    .filter(|w| w.end <= cut + 1.)
                    .cloned()
                    .collect();
                let right = words.iter().filter(|w| w.start >= cut - 1.).cloned();
                join(&mut all, right.collect(), cut);
                let times = |words: &[Word]| -> Vec<_> {
                    words
                        .iter()
                        .map(|w| (w.start, w.end, w.text.clone()))
                        .collect()
                };
                assert_eq!(times(&all), times(&words), "{cut}");
            }
        }
    }

    #[test]
    fn times_that_differ_between_windows_do_not_repeat_words() {
        // Measured with the engine: "el" and "tren" do not even overlap.
        let left = [
            (62.12, 62.76, "pilares."),
            (63., 63.32, "Cuando"),
            (63.32, 63.48, "el"),
            (63.48, 63.56, "tren"),
            (63.72, 63.96, "arriba"),
        ];
        let right = [
            (62.1, 62.66, "Pilares."),
            (63.14, 63.54, "Cuando"),
            (63.54, 63.7, "el"),
            (63.7, 63.86, "tren"),
            (64.02, 64.5, "arrancó"),
        ];
        assert_eq!(
            joined(63.1, &left, &right),
            "pilares. Cuando el tren arrancó"
        );
    }

    #[test]
    fn words_that_moved_together_are_the_same() {
        // Measured with the engine: none of these overlaps with itself.
        let left = [
            (484.84, 485.4, "sonda."),
            (486.12, 486.28, "Y"),
            (486.28, 486.52, "allí."),
        ];
        let right = [(486.32, 486.64, "Y"), (486.64, 487.2, "allí,")];
        assert_eq!(joined(485.8, &left, &right), "sonda. Y allí,");
        let left = [
            (163.58, 163.74, "Pero,"),
            (163.82, 164.06, "como"),
            (164.06, 164.14, "era"),
        ];
        let right = [
            (163.76, 163.92, "Pero,"),
            (164.08, 164.32, "como"),
            (164.32, 164.64, "eran"),
        ];
        assert_eq!(joined(163.48, &left, &right), "Pero, como eran");
    }

    #[test]
    fn invented_ends_of_a_window_are_not_added() {
        // Seams of a real reading, with the times that the engine gave to each window.
        let left = [
            (28.42, 29.22, "bogan,"),
            (29.54, 29.86, "donde"),
            (29.86, 30.02, "se"),
            (30.02, 30.18, "me"),
            (30.5, 30.5, "la"),
            (30.5, 30.5, "la."),
        ];
        let right = [
            (29.5, 29.98, "Donde"),
            (30.14, 30.3, "se"),
            (30.3, 30.86, "mecen"),
        ];
        assert_eq!(joined(29.54, &left, &right), "bogan, Donde se mecen");
        let left = [
            (385.1, 385.9, "mañana,"),
            (386.06, 386.3, "y"),
            (386.3, 386.46, "no"),
            (386.46, 386.62, "se"),
            (386.62, 386.78, "lo."),
        ];
        let right = [
            (385.22, 386.02, "Mañana,"),
            (386.26, 386.5, "y"),
            (386.5, 386.74, "no"),
            (386.74, 386.98, "ser"),
            (387.06, 387.38, "otro"),
        ];
        assert_eq!(joined(386.06, &left, &right), "mañana, y no ser otro");
        let left = [
            (111.58, 111.74, "el"),
            (111.74, 111.98, "alma"),
            (111.98, 112.06, "de"),
            (112.06, 112.14, "los"),
        ];
        let right = [
            (111.72, 111.96, "el"),
            (111.96, 112.36, "alma"),
            (112.36, 112.6, "de"),
            (112.6, 112.84, "los"),
            (112.84, 113.4, "campos,"),
        ];
        assert_eq!(joined(111.68, &left, &right), "el alma de los campos,");
        let left = [(60.94, 61.26, "Tal"), (61.26, 61.5, "vez.")];
        let right = [
            (60.86, 61.5, "Tal"),
            (61.5, 61.74, "vez"),
            (61.98, 62.3, "cuando"),
        ];
        assert_eq!(joined(60.9, &left, &right), "Tal vez cuando");
        let left = [
            (77.98, 78.22, "A"),
            (78.22, 78.46, "dar"),
            (78.46, 78.62, "voz."),
        ];
        let right = [
            (77.98, 78.14, "A"),
            (78.38, 78.7, "dar"),
            (78.7, 79.1, "voces"),
        ];
        assert_eq!(joined(77.94, &left, &right), "A dar voces");
    }

    #[test]
    fn words_damaged_at_the_edge_of_a_window_are_not_added() {
        let whole = [
            (8.6, 9.3, "mansedumbre,"),
            (9.5, 9.8, "tú"),
            (10.2, 10.5, "con"),
        ];
        let right = [
            (9.12, 9.36, "Hombre."),
            (9.5, 9.8, "Tú"),
            (10.2, 10.5, "con"),
        ];
        assert_eq!(joined(10., &whole, &right), "mansedumbre, tú con");
        let left = [(9.5, 9.8, "tú"), (10.2, 10.5, "con"), (10.84, 11., "dul.")];
        let right = [
            (9.5, 9.8, "Tú"),
            (10.2, 10.5, "con"),
            (10.8, 11.4, "dulzura"),
        ];
        assert_eq!(joined(10., &left, &right), "tú con dulzura");
    }

    #[test]
    fn a_common_zone_without_words_adds_nothing() {
        let (left, right) = ([(7., 7.4, "uno")], [(12., 12.4, "dos")]);
        assert_eq!(joined(10., &left, &right), "uno dos");
        assert_eq!(joined(10., &left, &[]), "uno");
        assert_eq!(joined(0., &[], &[(0., 0.2, "dos")]), "dos");
        assert_eq!(joined(10., &[], &[]), "");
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
