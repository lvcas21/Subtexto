use anyhow::{bail, Context, Result};
use serde::{de::Visitor, Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::fmt;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Word {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Caption {
    pub start: f64,
    pub end: f64,
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<Word>,
    /// Lines of the preview. Only exports send them; projects never store them.
    #[serde(skip)]
    pub lines: Option<Vec<LineStart>>,
}

/// First character of one preview line and how far from the center the browser
/// draws it, in hundredths of the font size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineStart {
    pub at: usize,
    pub shift: i32,
}

#[derive(Clone, Debug)]
pub struct Style {
    pub preset: &'static str,
    pub size: f64,
    pub x: f64,
    pub y: f64,
    pub font: &'static str,
    pub mode: &'static str,
    pub highlight: String,
}

fn bounded(value: &Value, default: f64, min: f64, max: f64) -> f64 {
    value
        .as_f64()
        .filter(|v| v.is_finite())
        .unwrap_or(default)
        .clamp(min, max)
}

pub fn normalize_style(value: &Value) -> Style {
    Style {
        preset: if value["preset"] == "box" {
            "box"
        } else {
            "classic"
        },
        size: bounded(&value["size"], 5.5, 3., 9.),
        x: bounded(&value["x"], 50., 0., 100.),
        y: bounded(
            &value["y"],
            match value["position"].as_str() {
                Some("top") => 12.,
                Some("middle") => 50.,
                _ => 88.,
            },
            0.,
            100.,
        ),
        font: crate::fonts::family(value["font"].as_str().unwrap_or("arial")),
        mode: match value["mode"].as_str() {
            Some("word") => "word",
            Some("karaoke") => "karaoke",
            _ => "phrase",
        },
        highlight: value["highlight"]
            .as_str()
            .filter(|v| {
                v.len() == 7 && v.starts_with('#') && v[1..].bytes().all(|b| b.is_ascii_hexdigit())
            })
            .unwrap_or("#ffd54f")
            .to_ascii_lowercase(),
    }
}

fn valid_words(words: &[Word], text: &str) -> bool {
    let tokens: Vec<_> = text.split_whitespace().collect();
    if words.is_empty() || words.len() != tokens.len() {
        return false;
    }
    // The visible caption window can be trimmed and later extended again.
    // Keep the original voice timing independently of that window.
    let mut previous_end = f64::NEG_INFINITY;
    for (word, token) in words.iter().zip(tokens) {
        if word.text != token
            || !word.start.is_finite()
            || !word.end.is_finite()
            || word.start < previous_end - 1e-6
            || word.end <= word.start
        {
            return false;
        }
        previous_end = word.end;
    }
    true
}

/// Reads `characters[:shift]` for each preview line. Anything that does not fit
/// the text is ignored, so libass wraps that caption as if it had no lines.
fn preview_lines(value: &Value, text: &str) -> Option<Vec<LineStart>> {
    let mut lines = Vec::new();
    let mut at = 0_usize;
    for part in value.as_str()?.split(' ') {
        let (length, shift) = part.split_once(':').unwrap_or((part, "0"));
        let length: usize = length.parse().ok().filter(|length| *length > 0)?;
        let shift: i32 = shift.parse().ok().filter(|v: &i32| v.abs() <= 100)?;
        lines.push(LineStart { at, shift });
        at = at.checked_add(length)?;
    }
    let mut starts = lines.iter().peekable();
    let (mut total, mut newline) = (0, false);
    for letter in text.chars() {
        let starting = starts.next_if(|line| line.at == total).is_some();
        if starting && collapsible(letter) {
            return None;
        }
        // A manual line break always starts a line.
        newline = !starting && (newline || letter == '\n');
        if newline && !letter.is_whitespace() {
            return None;
        }
        total += 1;
    }
    (total == at).then_some(lines)
}
/// Spaces that the browser joins into one and drops at the edges of a line.
fn collapsible(letter: char) -> bool {
    matches!(letter, ' ' | '\t' | '\n' | '\r')
}

pub fn normalize_captions(value: &Value, duration: f64) -> Result<Vec<Caption>> {
    let Some(entries) = value.as_array() else {
        bail!("La lista de subtítulos no es válida.")
    };
    if entries.len() > 12_000 {
        bail!("La lista de subtítulos supera el límite del proyecto.")
    }
    let mut captions = Vec::new();
    for entry in entries {
        let (Some(start), Some(end), Some(text)) = (
            entry["start"].as_f64(),
            entry["end"].as_f64(),
            entry["text"].as_str(),
        ) else {
            continue;
        };
        if !start.is_finite() || !end.is_finite() {
            continue;
        }
        let start = start.clamp(0., duration);
        let end = end.clamp(start, duration);
        let lines = preview_lines(&entry["lines"], text.trim());
        let text: String = text.trim().chars().take(500).collect();
        if text.is_empty() || end - start < 0.01 {
            continue;
        }
        let mut words: Vec<Word> =
            serde_json::from_value(entry["words"].clone()).unwrap_or_default();
        if !valid_words(&words, &text) {
            words.clear();
        }
        captions.push(Caption {
            start,
            end,
            text,
            words,
            lines,
        });
    }
    captions.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.end.total_cmp(&b.end)));
    Ok(captions)
}

/// Text of an engine as it was written: a token can hold only some of the bytes of a
/// letter, so by itself it is not always valid UTF-8.
pub(crate) struct Bytes(pub Vec<u8>);

impl<'de> Deserialize<'de> for Bytes {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Reader;
        impl Visitor<'_> for Reader {
            type Value = Bytes;
            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("un texto")
            }
            fn visit_bytes<E>(self, bytes: &[u8]) -> Result<Bytes, E> {
                Ok(Bytes(bytes.into()))
            }
        }
        deserializer.deserialize_bytes(Reader)
    }
}

#[derive(Deserialize)]
struct Transcript {
    transcription: Option<Vec<Segment>>,
}
#[derive(Deserialize)]
struct Segment {
    text: Option<Bytes>,
    offsets: Option<Offsets>,
    tokens: Option<Vec<Token>>,
}
#[derive(Deserialize)]
struct Token {
    id: Option<i64>,
    text: Option<Bytes>,
    offsets: Option<Offsets>,
}
#[derive(Deserialize)]
struct Offsets {
    from: Option<f64>,
    to: Option<f64>,
}
impl Offsets {
    fn read(offsets: &Option<Self>) -> Option<(f64, f64)> {
        let offsets = offsets.as_ref()?;
        Some((offsets.from?, offsets.to?))
    }
}

const DAMAGED: &str = "Whisper devolvió una transcripción dañada. Vuelve a generar los subtítulos.";

/// Reads texts in order, completing each letter in the one that has its last byte.
#[derive(Default)]
pub(crate) struct Letters {
    /// First bytes of a letter that continues in the next text.
    pub pending: Vec<u8>,
    /// Bytes read that were not valid UTF-8 where they were written.
    pub loose: usize,
}
impl Letters {
    pub fn read(&mut self, Bytes(bytes): &Bytes) -> Result<String> {
        self.loose += loose_bytes(bytes);
        self.pending.extend(bytes);
        let whole = match std::str::from_utf8(&self.pending) {
            Ok(text) => text.len(),
            Err(error) if error.error_len().is_none() => error.valid_up_to(),
            Err(_) => bail!(DAMAGED),
        };
        let rest = self.pending.split_off(whole);
        let text = std::mem::replace(&mut self.pending, rest);
        Ok(String::from_utf8(text)?)
    }
}

pub(crate) fn loose_bytes(bytes: &[u8]) -> usize {
    let chunks = bytes.utf8_chunks();
    chunks.map(|chunk| chunk.invalid().len()).sum()
}

/// A token whose letters are complete.
struct Spoken {
    text: String,
    /// In milliseconds, like Whisper.
    offsets: Option<(f64, f64)>,
    /// When its first letter started, in an earlier token.
    since: Option<f64>,
}

struct Phrase {
    text: String,
    offsets: Option<(f64, f64)>,
    tokens: Vec<Spoken>,
}

/// Every phrase and token of the file with its letters complete.
fn read_phrases(json: &[u8]) -> Result<Vec<Phrase>> {
    // `Bytes` accepts more than JSON does, so everything else is checked without them.
    let valid: String = json.utf8_chunks().map(|chunk| chunk.valid()).collect();
    serde_json::from_str::<Value>(&valid).context(DAMAGED)?;
    let transcript: Transcript = serde_json::from_slice(json).context(DAMAGED)?;
    let Some(segments) = transcript.transcription else {
        bail!("Whisper devolvió una transcripción no válida.")
    };
    // A phrase ends where the model places a mark, which can also be inside a letter.
    // Joined before anything is trimmed or discarded, no part of it can be lost.
    let (mut texts, mut tokens) = (Letters::default(), Letters::default());
    let mut since = None;
    let mut phrases: Vec<Phrase> = Vec::new();
    for segment in segments {
        let Some(text) = &segment.text else {
            continue;
        };
        // The previous phrase ended inside a letter: both are the same one.
        let continues = !texts.pending.is_empty() || !tokens.pending.is_empty();
        let text = texts.read(text)?;
        let mut spoken = Vec::new();
        for token in segment.tokens.iter().flatten() {
            if token.id.is_some_and(|id| id >= 50257) {
                continue;
            }
            let Some(bytes) = &token.text else {
                continue;
            };
            if bytes.0.starts_with(b"[_") && bytes.0.ends_with(b"_]") {
                continue;
            }
            let offsets = Offsets::read(&token.offsets);
            let text = tokens.read(bytes)?;
            spoken.push(Spoken {
                offsets,
                since: if text.is_empty() { None } else { since.take() },
                text,
            });
            if tokens.pending.is_empty() {
                since = None;
            } else if since.is_none() {
                since = offsets.map(|(from, _)| from);
            }
        }
        let offsets = Offsets::read(&segment.offsets);
        match phrases.last_mut().filter(|_| continues) {
            Some(phrase) => {
                phrase.text.push_str(&text);
                phrase.tokens.extend(spoken);
                phrase.offsets = match (phrase.offsets, offsets) {
                    (Some((from, _)), Some((_, to))) => Some((from, to)),
                    (before, after) => before.or(after),
                };
            }
            None => phrases.push(Phrase {
                text,
                offsets,
                tokens: spoken,
            }),
        }
    }
    if !texts.pending.is_empty()
        || !tokens.pending.is_empty()
        || texts.loose + tokens.loose != loose_bytes(json)
    {
        bail!(DAMAGED)
    }
    Ok(phrases)
}

/// Whitespace starts a word. BPE continuations and punctuation extend it.
fn whisper_words(tokens: &[Spoken], start: f64, end: f64) -> Vec<Word> {
    let mut words: Vec<Word> = Vec::new();
    let mut spaced = false;
    for token in tokens {
        let Some((from, to)) = token.offsets else {
            return Vec::new();
        };
        if from < 0. || to < from {
            return Vec::new();
        }
        let from = (from / 1000.).clamp(start, end);
        let to = (to / 1000.).clamp(from, end);
        let since = token
            .since
            .map_or(from, |at| (at / 1000.).clamp(start, end));
        let mut first = !token.text.starts_with(char::is_whitespace);
        for part in token.text.split_whitespace() {
            if first && !spaced && !words.is_empty() {
                let previous = words.last_mut().unwrap();
                previous.text.push_str(part);
                previous.end = previous.end.max(to);
            } else {
                words.push(Word {
                    start: if first { since } else { from },
                    end: to,
                    text: part.into(),
                });
            }
            first = false;
        }
        if !token.text.is_empty() {
            spaced = token.text.ends_with(char::is_whitespace);
        }
    }
    // Whisper can emit equal offsets for a short word. Give it one centisecond
    // only if the neighboring words leave room. Otherwise keep the existing
    // fallback for invalid timing instead of shifting a reliable boundary.
    const MIN_WORD_INTERVAL: f64 = 0.01;
    for index in 0..words.len() {
        let anchor = words[index].start;
        if words[index].end != anchor {
            continue;
        }
        let next_start = words.get(index + 1).map_or(end, |word| word.start);
        let previous_end = if index == 0 {
            start
        } else {
            words[index - 1].end
        };
        if previous_end <= anchor && anchor + MIN_WORD_INTERVAL <= next_start + 1e-9 {
            words[index].end = (anchor + MIN_WORD_INTERVAL).min(next_start);
        } else if anchor <= next_start && anchor - MIN_WORD_INTERVAL >= previous_end - 1e-9 {
            words[index].start = (anchor - MIN_WORD_INTERVAL).max(previous_end);
        }
    }
    words
}

/// Whether any letter or number is outside brackets like those of «[Música]». One that
/// is never closed does not hide what follows.
fn speaks(text: &str) -> bool {
    // The mark that closes each open bracket and whether it holds letters.
    let mut open: Vec<(char, bool)> = Vec::new();
    for letter in text.chars() {
        match letter {
            '[' => open.push((']', false)),
            '(' => open.push((')', false)),
            ']' | ')' => {
                if let Some(at) = open.iter().rposition(|(close, _)| *close == letter) {
                    open.truncate(at);
                }
            }
            _ if letter.is_alphanumeric() => match open.last_mut() {
                Some((_, letters)) => *letters = true,
                None => return true,
            },
            _ => {}
        }
    }
    open.iter().any(|(_, letters)| *letters)
}

/// Reads the JSON file of Whisper.
pub fn read_whisper(json: &[u8], duration: f64) -> Result<Vec<Caption>> {
    let mut entries = Vec::new();
    for phrase in read_phrases(json)? {
        let text = phrase.text.trim();
        if text.is_empty()
            || ((text.starts_with('[') || text.starts_with('('))
                && (text.ends_with(']') || text.ends_with(')'))
                && !speaks(text))
        {
            continue;
        }
        let Some((from, to)) = phrase.offsets else {
            continue;
        };
        let start = (from / 1000.).clamp(0., duration);
        let end = (to / 1000.).clamp(start, duration);
        entries.push(serde_json::json!({ "start": start, "end": end, "text": text, "words": whisper_words(&phrase.tokens, start, end) }));
    }
    normalize_captions(&Value::Array(entries), duration)
}

pub fn caption_words(caption: &Caption) -> Vec<Word> {
    if valid_words(&caption.words, &caption.text) {
        return caption.words.clone();
    }
    let tokens: Vec<_> = caption.text.split_whitespace().collect();
    let total: usize = tokens.iter().map(|text| text.chars().count()).sum();
    let mut used = 0;
    tokens
        .into_iter()
        .map(|text| {
            let start = caption.start + (caption.end - caption.start) * used as f64 / total as f64;
            used += text.chars().count();
            Word {
                text: text.into(),
                start,
                end: caption.start + (caption.end - caption.start) * used as f64 / total as f64,
            }
        })
        .collect()
}

fn ass_clock(time: f64) -> String {
    let value = (time.max(0.) * 100.).round() as u64;
    let seconds = value / 100;
    format!(
        "{}:{:02}:{:02}.{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60,
        value % 100
    )
}

fn ass_text(text: &str) -> String {
    text.replace('\\', "＼")
        .replace('{', "｛")
        .replace('}', "｝")
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', "\\N")
}
fn ass_color(color: &str) -> String {
    format!("{}{}{}", &color[5..7], &color[3..5], &color[1..3]).to_ascii_uppercase()
}

#[derive(Clone, Default)]
struct Line {
    /// Hundredths of the font size, as in `LineStart`.
    shift: i32,
    /// Text with the index of its word, or `None` for the spaces between words.
    pieces: Vec<(Option<usize>, String)>,
}
/// Visible lines. A long word can continue on the next one.
fn caption_lines(caption: &Caption) -> Vec<Line> {
    let mut starts = caption.lines.iter().flatten().peekable();
    let mut lines = vec![Line::default()];
    let (mut words, mut inside, mut space) = (0, false, false);
    let mut chars = caption.text.chars().enumerate().peekable();
    while let Some((at, letter)) = chars.next() {
        let start = starts.next_if(|line| line.at == at);
        if collapsible(letter) {
            (inside, space) = (false, true);
            let next = chars.peek().map(|(_, next)| *next);
            if letter == '\n' || (letter == '\r' && next != Some('\n')) {
                lines.push(Line::default());
            }
            continue;
        }
        if start.is_some() && !lines[lines.len() - 1].pieces.is_empty() {
            lines.push(Line::default());
        }
        let line = lines.last_mut().unwrap();
        if let Some(start) = start {
            line.shift = start.shift;
        }
        if space && !line.pieces.is_empty() {
            line.pieces.push((None, " ".into()));
        }
        space = false;
        let word = if letter.is_whitespace() {
            inside = false;
            None
        } else {
            words += usize::from(!inside);
            inside = true;
            Some(words - 1)
        };
        match line.pieces.last_mut() {
            Some((last, text)) if *last == word => text.push(letter),
            _ => line.pieces.push((word, letter.into())),
        }
    }
    lines
}
/// `size` is the font size of the preview in the units of the ASS script.
fn join_lines(
    lines: &[Line],
    borders: &str,
    size: f64,
    piece: impl Fn(&(Option<usize>, String)) -> String,
) -> String {
    let reset = format!("{{\\rCaption{borders}}}");
    lines
        .iter()
        .map(|line| {
            if line.pieces.is_empty() {
                // libass halves empty lines and gives them no background. A drawing
                // without width has the full height and the sides of the preview.
                let (hidden, height) = (if borders.is_empty() { "alpha" } else { "1a" }, size * 1.1);
                return format!(
                    "{{\\{hidden}&HFF&\\p1}}m 0 0 l 0.1 0 0.1 {height:.2} 0 {height:.2}{{\\p0}}{reset}"
                );
            }
            let text: String = line.pieces.iter().map(&piece).collect();
            // libass centers every line. An invisible drawing on one side moves
            // the text by half its width.
            let width = f64::from(line.shift.abs()) * size / 50.;
            let spacer =
                format!("{{\\alpha&HFF&\\p1}}m 0 0 l {width:.2} 0 {width:.2} 1 0 1{{\\p0}}{reset}");
            match line.shift {
                0 => text,
                1.. => spacer + &text,
                _ => text + &spacer,
            }
        })
        .collect::<Vec<_>>()
        .join("\\N")
}

fn karaoke_text(
    caption: &Caption,
    lines: &[Line],
    color: &str,
    borders: &str,
    size: f64,
) -> String {
    let words = caption_words(caption);
    // Reset inherited animations for each word. Instant color transitions keep
    // previous and upcoming words white and preserve actual gaps in the voice.
    join_lines(lines, borders, size, |(index, text)| {
        let Some(word) = index.map(|index| &words[index]) else {
            return ass_text(text);
        };
        let from = ((word.start - caption.start) * 1000.).round() as u64;
        let to = ((word.end - caption.start) * 1000.).round() as u64;
        format!("{{\\rCaption{borders}\\1c&HFFFFFF&\\t({from},{from},\\1c&H{color}&)\\t({to},{to},\\1c&HFFFFFF&)}}{}", ass_text(text))
    })
}

pub fn to_ass(
    captions: &[Caption],
    style: &Style,
    font: &crate::fonts::ExportFont,
    width: f64,
    height: f64,
) -> String {
    let width = (width / height * 720.).round() as u32;
    let em = 720. * style.size / 100.;
    let (size, side, padding) = font.measures(em);
    let (outline, border, borders) = if style.preset == "box" {
        let borders = format!("\\xbord{side:.2}\\ybord{padding:.2}");
        (format!("{side:.2}"), 3, borders)
    } else {
        ("2.25".into(), 1, String::new())
    };
    let margin = (width as f64 * 0.055).round() as u32;
    let bold = if crate::fonts::weight(style.font) >= 600 {
        -1
    } else {
        0
    };
    let mut result = format!("[Script Info]\nScriptType: v4.00+\nWrapStyle: 0\nScaledBorderAndShadow: yes\nKerning: yes\nPlayResX: {width}\nPlayResY: 720\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Caption,{},{:.2},&H00FFFFFF,&H00FFFFFF,&H20141017,&H30141017,{bold},0,0,0,100,100,0,0,{border},{outline},0,5,{margin},{margin},0,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n", font.family, size);
    let position = format!(
        "\\an5\\pos({:.2},{:.2}){borders}",
        style.x * width as f64 / 100.,
        style.y * 7.2
    );
    for (layer, caption) in captions.iter().enumerate() {
        let lines = caption_lines(caption);
        // The preview already decided the lines: libass must not wrap them again.
        let wrap = if caption.lines.is_some() { "\\q2" } else { "" };
        let events = if style.mode == "word" {
            caption_words(caption)
                .into_iter()
                .enumerate()
                .map(|(index, word)| {
                    let shown: Vec<_> = lines
                        .iter()
                        .map(|line| Line {
                            shift: line.shift,
                            pieces: line
                                .pieces
                                .iter()
                                .filter(|(word, _)| *word == Some(index))
                                .cloned()
                                .collect(),
                        })
                        .filter(|line| !line.pieces.is_empty())
                        .collect();
                    (
                        word.start.max(caption.start),
                        word.end.min(caption.end),
                        join_lines(&shown, &borders, em, |(_, text)| ass_text(text)),
                    )
                })
                .filter(|(start, end, _)| end > start)
                .collect::<Vec<_>>()
        } else {
            let text = if style.mode == "karaoke" {
                karaoke_text(caption, &lines, &ass_color(&style.highlight), &borders, em)
            } else {
                join_lines(&lines, &borders, em, |(_, text)| ass_text(text))
            };
            vec![(caption.start, caption.end, text)]
        };
        for (start, end, text) in events {
            let start = ass_clock(start);
            let end = ass_clock(end);
            if start == end {
                continue;
            }
            result.push_str(&format!(
                "Dialogue: {layer},{start},{end},Caption,,0,0,0,,{{{wrap}{position}}}{text}\n"
            ));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_split_between_tokens_keep_their_words_and_times() {
        let json = [
            br#"{"transcription":[{"offsets":{"from":0,"to":1000},"text":" "#.as_slice(),
            "Avión à 😀".as_bytes(),
            br#"","tokens":[{"text":" Avi"#,
            b"\xc3",
            br#"","offsets":{"from":0,"to":300}},{"text":""#,
            b"\xb3n",
            br#"","offsets":{"from":300,"to":500}},{"text":" "#,
            b"\xc3",
            br#"","offsets":{"from":500,"to":600}},{"text":""#,
            b"\xa0",
            br#"","offsets":{"from":600,"to":700}},{"text":" "#,
            b"\xf0\x9f",
            br#"","offsets":{"from":700,"to":800}},{"text":""#,
            b"\x98\x80",
            br#"","offsets":{"from":800,"to":1000}}]}]}"#,
        ]
        .concat();
        assert!(serde_json::from_slice::<Value>(&json).is_err());
        let captions = read_whisper(&json, 1.).unwrap();
        assert_eq!(captions[0].text, "Avión à 😀");
        let words: Vec<_> = captions[0]
            .words
            .iter()
            .map(|word| (word.text.as_str(), word.start, word.end))
            .collect();
        assert_eq!(
            words,
            [("Avión", 0., 0.5), ("à", 0.5, 0.7), ("😀", 0.7, 1.)]
        );
        assert!(read_whisper(b"{}", 1.).is_err());
    }

    /// A phrase with the times of its tokens, in milliseconds.
    fn timed(from: usize, to: usize, text: &[u8], tokens: &[(&[u8], usize, usize)]) -> Vec<u8> {
        let offsets = |from, to| format!(r#""offsets":{{"from":{from},"to":{to}}},"text":""#);
        let tokens: Vec<_> = tokens
            .iter()
            .map(|(text, from, to)| [b"{", offsets(from, to).as_bytes(), text, b"\"}"].concat())
            .collect();
        [
            b"{",
            offsets(&from, &to).as_bytes(),
            text,
            b"\",\"tokens\":[",
            &tokens.join(&b","[..]),
            b"]}",
        ]
        .concat()
    }

    /// A phrase of one second whose tokens last 100 ms each.
    fn phrase(start: usize, text: &[u8], tokens: &[&[u8]]) -> Vec<u8> {
        let times = |index| start + index * 100;
        let tokens = tokens.iter().enumerate();
        let tokens: Vec<_> = tokens
            .map(|(index, text)| (*text, times(index), times(index + 1)))
            .collect();
        timed(start, start + 1000, text, &tokens)
    }

    fn transcript(phrases: &[Vec<u8>]) -> Vec<u8> {
        [b"{\"transcription\":[", &phrases.join(&b","[..])[..], b"]}"].concat()
    }

    fn read_tokens(text: &str, tokens: &[&[u8]]) -> Caption {
        let json = transcript(&[phrase(0, text.as_bytes(), tokens)]);
        read_whisper(&json, 1.).unwrap().remove(0)
    }

    fn read_words(caption: &Caption) -> Vec<(&str, f64, f64)> {
        let words = caption.words.iter();
        words.map(|w| (w.text.as_str(), w.start, w.end)).collect()
    }

    #[test]
    fn phrases_that_share_a_letter_are_one() {
        // Four phrases for one letter, and the next one apart.
        let json = transcript(&[
            phrase(0, b" un avi\xc3", &[b" un", b" avi", b"\xc3"]),
            phrase(1000, b"\xb3n \xf0", &[b"\xb3", b"n", b" \xf0"]),
            phrase(2000, b"\x9f", &[b"\x9f"]),
            phrase(3000, b"\x98\x80 va", &[b"\x98", b"\x80", b" va"]),
            phrase(4000, b" fin", &[b" fin"]),
        ]);
        let captions = read_whisper(&json, 5.).unwrap();
        assert_eq!(captions.len(), 2);
        assert_eq!((captions[0].start, captions[0].end), (0., 4.));
        assert_eq!(captions[0].text, "un avión 😀 va");
        assert_eq!(
            read_words(&captions[0]),
            [
                ("un", 0., 0.1),
                ("avión", 0.1, 1.2),
                ("😀", 1.2, 3.2),
                ("va", 3.2, 3.3)
            ]
        );
        assert_eq!(captions[1].text, "fin");

        // Phrases that would be discarded or trimmed on their own.
        let json = transcript(&[
            timed(
                0,
                3000,
                b"lo envi\xc3",
                &[
                    (b" lo", 0, 600),
                    (b" envi", 600, 2960),
                    (b"\xc3", 2960, 3000),
                ],
            ),
            timed(3000, 3020, b"\xb3", &[(b"\xb3", 3000, 3020)]),
        ]);
        let captions = read_whisper(&json, 3.005).unwrap();
        assert_eq!(captions[0].text, "lo envió");
        assert_eq!(
            read_words(&captions[0]),
            [("lo", 0., 0.6), ("envió", 0.6, 3.005)]
        );
        let json = transcript(&[
            timed(1000, 1000, b" \xc3", &[(b" \xc3", 1000, 1000)]),
            timed(1000, 2000, b"\xb3pera", &[(b"\xb3pera", 1000, 2000)]),
        ]);
        let captions = read_whisper(&json, 3.).unwrap();
        assert_eq!(read_words(&captions[0]), [("ópera", 1., 2.)]);
        let json = transcript(&[
            timed(
                0,
                1000,
                b" a \xf0",
                &[(b" a", 0, 1000), (b" \xf0", 1000, 1000)],
            ),
            timed(
                1000,
                2000,
                b"\x9f\x98\x80",
                &[(b"\x9f\x98\x80", 1000, 2000)],
            ),
        ]);
        let captions = read_whisper(&json, 3.).unwrap();
        assert_eq!(read_words(&captions[0]), [("a", 0., 1.), ("😀", 1., 2.)]);
    }

    #[test]
    fn only_phrases_without_speech_outside_brackets_are_discarded() {
        let read = |text: &str| {
            let json = transcript(&[phrase(0, text.as_bytes(), &[])]);
            let captions = read_whisper(&json, 1.).unwrap();
            captions.into_iter().next().map(|caption| caption.text)
        };
        for text in [
            "[Música]",
            "(risas)",
            "[Música] [Aplausos]",
            "[Música] (risas)",
            "[Música (suave)]",
            "[Música] ♪ ... [Aplausos]",
            "[]",
        ] {
            assert_eq!(read(text), None, "{text}");
        }
        for text in [
            "[Música] cantó [Aplausos]",
            "(ayer) vino (hoy)",
            "[Música] 3 (risas)",
            "[Música cantó (risas)",
            "[Música] (cantó [Aplausos]",
            "(uno [dos) tres]",
            "[Música] cantó",
        ] {
            assert_eq!(read(text).as_deref(), Some(text));
        }
        let json = transcript(&[
            phrase(
                0,
                b"[M\xc3\xbasica] cant\xc3",
                &[b"[M\xc3\xbasica]", b" cant\xc3"],
            ),
            phrase(1000, b"\xb3 [Aplausos]", &[b"\xb3", b" [Aplausos]"]),
        ]);
        let captions = read_whisper(&json, 2.).unwrap();
        assert_eq!(captions[0].text, "[Música] cantó [Aplausos]");
        assert_eq!(captions[0].words[1].text, "cantó");
    }

    #[test]
    fn a_text_divided_at_any_byte_is_read_whole() {
        let text = " ñu 漢字 ópera 😀 fin";
        let bytes = text.as_bytes();
        for at in 1..bytes.len() {
            for (first, second) in [
                (1000, 1000),
                (0, 1000),
                (5, 1000),
                (1000, 0),
                (1000, 5),
                (5, 0),
                (5, 5),
                (0, 5),
                (0, 0),
            ] {
                // The tokens are whole phrases, words or single bytes.
                for size in [bytes.len(), 0, 1] {
                    let half = |from: usize, to: usize, start: usize, length: usize| {
                        let mut parts = Vec::new();
                        let mut begin = from;
                        for end in from + 1..=to {
                            let word = size == 0 && bytes.get(end) == Some(&b' ');
                            if end == to || word || end - begin == size {
                                parts.push(&bytes[begin..end]);
                                begin = end;
                            }
                        }
                        let count = parts.len();
                        let time = |index| start + length * index / count;
                        let parts = parts.into_iter().enumerate();
                        parts
                            .map(|(i, part)| (part, time(i), time(i + 1)))
                            .collect::<Vec<_>>()
                    };
                    let (before, after) =
                        (half(0, at, 0, first), half(at, bytes.len(), first, second));
                    let total = first + second;
                    let divided = transcript(&[
                        timed(0, first, &bytes[..at], &before),
                        timed(first, total, &bytes[at..], &after),
                    ]);
                    let captions = read_whisper(&divided, 3.).unwrap();
                    let case = format!("{at} {first} {second} {size}");
                    for caption in &captions {
                        let mut last = caption.start;
                        for word in &caption.words {
                            assert!(last <= word.start && word.start < word.end, "{case}");
                            last = word.end;
                        }
                        assert!(last <= caption.end, "{case}");
                    }
                    if text.is_char_boundary(at) {
                        // As always: two phrases, and those under 10 ms are discarded.
                        let kept = [(first, &text[..at]), (second, &text[at..])];
                        let kept = kept
                            .iter()
                            .filter(|(time, part)| *time >= 10 && !part.trim().is_empty());
                        let kept: Vec<_> = kept.map(|(_, part)| part.trim()).collect();
                        let read: Vec<_> = captions.iter().map(|c| c.text.as_str()).collect();
                        assert_eq!(read, kept, "{case}");
                        continue;
                    }
                    let whole = [before, after].concat();
                    let whole = transcript(&[timed(0, total, bytes, &whole)]);
                    assert_eq!(captions, read_whisper(&whole, 3.).unwrap(), "{case}");
                    if total < 10 {
                        assert!(captions.is_empty(), "{case}");
                        continue;
                    }
                    assert_eq!(captions.len(), 1, "{case}");
                    assert_eq!(captions[0].text, text.trim(), "{case}");
                    assert_eq!(captions[0].end, total as f64 / 1000., "{case}");
                    if (first, second) == (1000, 1000) && size != bytes.len() {
                        assert_eq!(captions[0].words.len(), 5, "{case}");
                    }
                }
            }
        }
    }

    #[test]
    fn damaged_files_are_refused() {
        let good = |text: &[u8], token: &[u8]| transcript(&[phrase(0, text, &[token])]);
        assert!(read_whisper(&good(b" hola", b" hola"), 1.).is_ok());
        let mut cases = vec![b"{".to_vec()];
        for bad in [
            &b" ho\xffla"[..],
            b" ho\nla",
            b" hola\\uD800",
            b" hola\xe2\x82",
            b" ho\xe2\x82la",
            b"\xb3 hola",
        ] {
            cases.push(good(bad, b" hola"));
            cases.push(good(b" hola", bad));
        }
        // The end of a letter only counts right after its beginning.
        cases.push(good(b" hola\xc3", b" hola\xb3"));
        cases.push(transcript(&[phrase(
            0,
            b" hola",
            &[b" hola\xc3", b" ", b"\xb3"],
        )]));
        // Outside the texts nothing is tolerated either.
        for extra in [&b"\"model\":\"\xc3\","[..], b"\xff", b"\"a\":\"\n\","] {
            cases.push([b"{", extra, &good(b" hola", b" hola")[1..]].concat());
        }
        for json in cases {
            let error = read_whisper(&json, 1.).unwrap_err();
            let shown = String::from_utf8_lossy(&json);
            assert!(error.to_string().contains("dañada"), "{shown}: {error}");
        }
    }

    #[test]
    fn a_token_with_only_a_space_separates_words() {
        for tokens in [
            &[b" un".as_slice(), b" ", b"avi", b"on"][..],
            &[b" un ", b"avion"],
            &[b" un", b"\xc2", b"\xa0", b" ", b"avion"],
        ] {
            let text = String::from_utf8(tokens.concat()).unwrap();
            let caption = read_tokens(text.trim(), tokens);
            let words: Vec<_> = caption.words.iter().map(|w| w.text.as_str()).collect();
            assert_eq!(words, ["un", "avion"], "{tokens:?}");
        }
    }

    #[test]
    fn spaces_split_between_tokens_also_separate_words() {
        for tokens in [
            &[b" un".as_slice(), b"\xc2", b"\xa0avion"][..],
            &[b" un\xc2", b"\xa0", b"avion"],
            &[b" un", b"\xc2", b"\xa0", b"avi", b"on"],
            // The space \u{2003} takes three bytes.
            &[b" un\xe2", b"\x80", b"\x83avion"],
        ] {
            let space = if tokens[0].ends_with(b"\xe2") {
                '\u{2003}'
            } else {
                '\u{a0}'
            };
            let caption = read_tokens(&format!("un{space}avion"), tokens);
            let words: Vec<_> = caption.words.iter().map(|w| w.text.as_str()).collect();
            assert_eq!(words, ["un", "avion"], "{tokens:?}");
            assert_eq!((caption.words[0].start, caption.words[0].end), (0., 0.1));
            assert!(caption.words[1].start >= 0.1);
            assert_eq!(caption.words[1].end, tokens.len() as f64 / 10.);
        }
        let split = read_tokens("un\u{a0}avion", &[b" un", b"\xc2", b"\xa0avion"]);
        assert_eq!(split.words[1].start, 0.2);
    }

    #[test]
    fn valid_text_is_never_taken_for_loose_bytes() {
        for text in ["a\u{10fe41}b", "a\u{e041}b", "a\u{fffd}b", "a\u{10ffff}b"] {
            let caption = read_tokens(text, &[text.as_bytes()]);
            assert_eq!(caption.text, text);
            assert_eq!(caption.words[0].text, text);
        }
    }
    use serde_json::json;
    fn caption() -> Caption {
        Caption {
            start: 1.,
            end: 3.,
            text: "Hola mundo".into(),
            words: vec![
                Word {
                    start: 1.1,
                    end: 1.7,
                    text: "Hola".into(),
                },
                Word {
                    start: 2.,
                    end: 2.8,
                    text: "mundo".into(),
                },
            ],
            lines: None,
        }
    }
    fn to_ass(captions: &[Caption], style: &Style, width: f64, height: f64) -> String {
        let directory = tempfile::tempdir().unwrap();
        let font = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(crate::fonts::prepare(style.font, directory.path()))
            .unwrap();
        super::to_ass(captions, style, &font, width, height)
    }
    #[test]
    fn trimmed_words_survive_storage_and_export_only_inside_the_window() {
        let mut cue = caption();
        cue.start = 1.4;
        cue.end = 2.5;
        let saved = normalize_captions(&json!([cue.clone()]), 4.).unwrap();
        assert_eq!(saved[0].words, cue.words);
        let ass = to_ass(
            &saved,
            &normalize_style(&json!({"mode":"word"})),
            1280.,
            720.,
        );
        assert!(ass.contains("0:00:01.40,0:00:01.70"));
        assert!(ass.contains("0:00:02.00,0:00:02.50"));
        cue.start = 1.8;
        let ass = to_ass(
            &[cue],
            &normalize_style(&json!({"mode":"word"})),
            1280.,
            720.,
        );
        assert!(!ass.contains("Hola\n"));
        assert!(ass.contains("mundo\n"));
    }

    #[test]
    fn normalizes_untrusted_captions_and_word_timings() {
        let values = json!([{"start":8,"end":30,"text":" último "},{"start":-4,"end":2,"text":" primero "},{"start":4,"end":3,"text":"descartar"},{"start":"0","end":2,"text":"descartar"}]);
        let captions = normalize_captions(&values, 10.).unwrap();
        assert_eq!(captions.len(), 2);
        assert_eq!(captions[0].start, 0.);
        assert_eq!(captions[1].end, 10.);
        assert!(normalize_captions(&json!(null), 10.).is_err());
        assert!(normalize_captions(&json!(vec![json!({}); 12001]), 10.).is_err());
        assert_eq!(
            normalize_captions(&json!([caption()]), 4.).unwrap()[0],
            caption()
        );
        let mut stale = caption();
        stale.text = "Texto editado".into();
        assert!(normalize_captions(&json!([stale]), 4.).unwrap()[0]
            .words
            .is_empty());
        let mut overlap = caption();
        overlap.words[1].start = 1.5;
        assert!(normalize_captions(&json!([overlap]), 4.).unwrap()[0]
            .words
            .is_empty());
    }
    #[test]
    fn normalizes_style_and_legacy_positions() {
        assert_eq!(normalize_style(&json!({"position":"top"})).y, 12.);
        let style = normalize_style(
            &json!({"x":-4,"y":500,"font":"evil","highlight":"bad","mode":"unknown"}),
        );
        assert_eq!((style.x, style.y), (0., 100.));
        assert_eq!(style.font, "Arial");
        assert_eq!(style.highlight, "#ffd54f");
        assert_eq!(style.mode, "phrase");
    }
    #[test]
    fn whisper_merges_subwords_and_punctuation() {
        let data = json!({"transcription":[{"offsets":{"from":0,"to":2200},"text":" grabación, hola","tokens":[
            {"id":50364,"text":"[_BEG_]","offsets":{"from":0,"to":0}},
            {"text":" grab","offsets":{"from":100,"to":600}}, {"text":"ación","offsets":{"from":600,"to":1000}},
            {"text":",","offsets":{"from":1000,"to":1100}}, {"text":" hola","offsets":{"from":1500,"to":2000}}
        ]},{"offsets":{"from":2200,"to":2500},"text":"[Música]"}]});
        let captions = read_whisper(&serde_json::to_vec(&data).unwrap(), 3.).unwrap();
        assert_eq!(captions.len(), 1);
        assert_eq!(captions[0].words.len(), 2);
        assert_eq!(
            captions[0].words[0],
            Word {
                start: 0.1,
                end: 1.1,
                text: "grabación,".into()
            }
        );
        assert_eq!(captions[0].words[1].start, 1.5);
    }
    #[test]
    fn whisper_keeps_neighboring_timings_when_short_words_have_equal_offsets() {
        let mut data = json!({"transcription":[{"offsets":{"from":0,"to":1500},"text":"a través de la voz se","tokens":[
            {"text":" a","offsets":{"from":0,"to":80}},
            {"text":" través","offsets":{"from":80,"to":690}},
            {"text":" de","offsets":{"from":860,"to":860}},
            {"text":" la","offsets":{"from":910,"to":1020}},
            {"text":" voz","offsets":{"from":1040,"to":1360}},
            {"text":" se","offsets":{"from":1500,"to":1500}}
        ]}]});
        let captions = read_whisper(&serde_json::to_vec(&data).unwrap(), 2.).unwrap();
        let words = &captions[0].words;
        assert_eq!(words.len(), 6);
        assert_eq!((words[1].start, words[1].end), (0.08, 0.69));
        assert_eq!((words[2].start, words[2].end), (0.86, 0.87));
        assert_eq!((words[3].start, words[3].end), (0.91, 1.02));
        assert_eq!((words[5].start, words[5].end), (1.49, 1.5));

        data["transcription"][0]["tokens"][4]["offsets"]["to"] = json!(1500);
        assert!(
            read_whisper(&serde_json::to_vec(&data).unwrap(), 2.).unwrap()[0]
                .words
                .is_empty()
        );
    }
    #[test]
    fn manual_words_have_bounded_deterministic_timings() {
        let mut caption = caption();
        caption.words.clear();
        let words = caption_words(&caption);
        assert_eq!(words[0].start, 1.);
        assert_eq!(words[1].end, 3.);
        assert!((words[0].end - (1. + 8. / 9.)).abs() < 1e-9);
    }
    #[test]
    fn export_size_and_background_match_the_preview() {
        let ass = |font: &str, preset: &str| {
            let style = normalize_style(&json!({"font":font,"preset":preset,"size":5}));
            to_ass(&[caption()], &style, 1280., 720.)
        };
        for (id, family, vertical) in [
            ("bangers", "Bangers", "4.21"),
            ("poppins", "Poppins", "10.26"),
        ] {
            assert!(ass(id, "classic").contains(&format!("Style: Caption,{family},39.60,")));
            assert!(ass(id, "classic").contains(",1,2.25,0,5,"));
            let boxed = ass(id, "box");
            assert!(boxed.contains(",3,12.24,0,5,"));
            assert!(
                boxed.contains(&format!("\\xbord12.24\\ybord{vertical}}}")),
                "{boxed}"
            );
        }
    }
    #[test]
    fn export_keeps_the_automatic_lines_of_the_preview_in_every_mode() {
        let entry = json!({"start":0,"end":4,"text":"Uno  dos\ntres electro","lines":"5 4 7 5"});
        let ass = |mode: &str, entry: &Value| {
            let captions = normalize_captions(&json!([entry]), 4.).unwrap();
            // Projects never store the lines of one export.
            assert!(!serde_json::to_string(&captions).unwrap().contains("lines"));
            let style = normalize_style(&json!({"mode":mode,"preset":"box"}));
            to_ass(&captions, &style, 1280., 720.)
        };
        let visible = |ass: String| -> Vec<String> {
            ass.lines()
                .filter(|line| line.starts_with("Dialogue:"))
                .map(|line| {
                    assert!(line.contains("{\\q2\\an5"));
                    let text = line.splitn(10, ',').nth(9).unwrap();
                    text.split('{')
                        .map(|part| part.rsplit('}').next().unwrap())
                        .collect()
                })
                .collect()
        };
        let lines = r"Uno\Ndos\Ntres el\Nectro";
        assert_eq!(visible(ass("phrase", &entry)), [lines]);
        assert_eq!(visible(ass("karaoke", &entry)), [lines]);
        assert_eq!(
            visible(ass("word", &entry)),
            ["Uno", "dos", "tres", r"el\Nectro"]
        );
        // The background survives the style reset of every highlighted piece.
        let karaoke = ass("karaoke", &entry);
        assert_eq!(karaoke.matches("\\rCaption\\xbord").count(), 5);
        let blank = ass("phrase", &json!({"start":0,"end":4,"text":"Uno\n\ndos"}));
        assert!(blank
            .contains(r"Uno\N{\1a&HFF&\p1}m 0 0 l 0.1 0 0.1 43.56 0 43.56{\p0}{\rCaption\xbord"));
    }
    #[test]
    fn invalid_preview_lines_leave_the_wrapping_to_libass() {
        let read = |lines: Value, text: &str| {
            let entry = json!([{"start":0,"end":4,"text":text,"lines":lines}]);
            normalize_captions(&entry, 4.).unwrap()[0].lines.clone()
        };
        let line = |at, shift| LineStart { at, shift };
        assert_eq!(
            read(json!("4:-17 3"), "Uno dos"),
            Some(vec![line(0, -17), line(4, 0)])
        );
        assert_eq!(read(json!("5 3"), "Uno\n\ndos").unwrap().len(), 2);
        for lines in [
            json!(null),
            json!([4, 3]),
            json!(""),
            json!("x"),
            json!("4 0 3"),
            json!("4 4"),
            json!("4 2"),
            json!("3 4"),
            json!("4:900 3"),
            json!("4 18446744073709551615"),
        ] {
            assert_eq!(read(lines.clone(), "Uno dos"), None, "{lines}");
        }
        assert_eq!(read(json!("7"), "Uno\ndos"), None);
        let captions = normalize_captions(
            &json!([{"start":0,"end":4,"text":"Uno dos","lines":"4 2"}]),
            4.,
        )
        .unwrap();
        let ass = to_ass(&captions, &normalize_style(&json!({})), 1280., 720.);
        assert!(!ass.contains("\\q2"));
        // Long texts are shortened for the export; their lines still fit.
        let long = "a ".repeat(400) + "a";
        assert!(read(json!("801"), &long).is_some());
    }
    #[test]
    fn export_keeps_visible_spaces_and_moves_the_lines_the_browser_moves() {
        let entry = json!({"start":0,"end":3,"text":"Uno\u{a0}\u{a0} dos \u{2003}tres","lines":"6:-10 9:10",
            "words":[{"start":0,"end":1,"text":"Uno"},{"start":1,"end":2,"text":"dos"},{"start":2,"end":3,"text":"tres"}]});
        let captions = normalize_captions(&json!([entry]), 3.).unwrap();
        assert_eq!(captions[0].words.len(), 3);
        let ass = |mode: &str| {
            let style = normalize_style(&json!({"mode":mode,"size":5}));
            to_ass(&captions, &style, 1280., 720.)
        };
        // Moving a line 0.1 em takes a drawing of 0.2 em on the other side.
        let spacer = r"{\alpha&HFF&\p1}m 0 0 l 7.20 0 7.20 1 0 1{\p0}{\rCaption}";
        let phrase = ass("phrase");
        assert!(
            phrase.contains(&format!(
                "Uno\u{a0}\u{a0}{spacer}\\N{spacer}dos \u{2003}tres"
            )),
            "{phrase}"
        );
        let karaoke = ass("karaoke");
        assert!(karaoke.contains("Uno\u{a0}\u{a0}"), "{karaoke}");
        assert!(karaoke.contains("\\t(2000,2000,\\1c&H4FD5FF&)\\t(3000,3000,\\1c&HFFFFFF&)}tres"));
        assert!(ass("word").contains(&format!(
            "0:00:01.00,0:00:02.00,Caption,,0,0,0,,{{\\q2\\an5\\pos(640.00,633.60)}}{spacer}dos\n"
        )));
    }
    #[test]
    fn ass_modes_preserve_position_font_and_active_word_timing() {
        let input = caption();
        let style = normalize_style(&json!({"mode":"word","font":"georgia","x":25,"y":35}));
        let ass = to_ass(std::slice::from_ref(&input), &style, 1280., 720.);
        assert!(ass.contains("Style: Caption,Georgia,"));
        assert!(ass.contains("\\pos(320.00,252.00)"));
        assert!(ass.contains("0:00:01.10,0:00:01.70"));
        assert_eq!(ass.matches("Dialogue:").count(), 2);
        let ass = to_ass(
            &[input],
            &normalize_style(&json!({"mode":"karaoke","highlight":"#12ab34"})),
            1280.,
            720.,
        );
        assert_eq!(ass.matches("Dialogue:").count(), 1);
        assert!(ass.contains("\\t(100,100,\\1c&H34AB12&)"));
        assert!(ass.contains("\\t(700,700,\\1c&HFFFFFF&)"));
        assert!(ass.len() < 2000);
    }
    #[test]
    fn ass_escapes_override_codes_and_carries_seconds() {
        let input = Caption {
            start: 59.999,
            end: 62.,
            text: "{\\pos(0,0)}\r\nhola".into(),
            words: vec![],
            lines: None,
        };
        for mode in ["phrase", "word", "karaoke"] {
            let ass = to_ass(
                std::slice::from_ref(&input),
                &normalize_style(&json!({"mode":mode})),
                1280.,
                720.,
            );
            assert!(!ass.contains("{\\pos(0,0)}"));
            assert!(ass.contains("｛＼pos(0,0)｝"));
            if mode == "phrase" {
                assert!(ass.contains("0:01:00.00,0:01:02.00"));
                assert!(ass.contains("\\Nhola"));
            }
        }
    }
}
