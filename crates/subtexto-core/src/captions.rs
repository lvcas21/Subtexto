use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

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
        });
    }
    captions.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.end.total_cmp(&b.end)));
    Ok(captions)
}

/// Whitespace starts a word. BPE continuations and punctuation extend it.
fn whisper_words(segment: &Value, start: f64, end: f64) -> Vec<Word> {
    let Some(tokens) = segment["tokens"].as_array() else {
        return Vec::new();
    };
    let mut words: Vec<Word> = Vec::new();
    for token in tokens {
        if token["id"].as_i64().is_some_and(|id| id >= 50257) {
            continue;
        }
        let Some(text) = token["text"].as_str() else {
            continue;
        };
        if text.starts_with("[_") && text.ends_with("_]") {
            continue;
        }
        let (Some(from), Some(to)) = (
            token["offsets"]["from"].as_f64(),
            token["offsets"]["to"].as_f64(),
        ) else {
            return Vec::new();
        };
        if from < 0. || to < from {
            return Vec::new();
        }
        let from = (from / 1000.).clamp(start, end);
        let to = (to / 1000.).clamp(from, end);
        let mut first = true;
        for part in text.split_whitespace() {
            if first && !text.starts_with(char::is_whitespace) && !words.is_empty() {
                let previous = words.last_mut().unwrap();
                previous.text.push_str(part);
                previous.end = previous.end.max(to);
            } else {
                words.push(Word {
                    start: from,
                    end: to,
                    text: part.into(),
                });
            }
            first = false;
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

pub fn read_whisper(value: &Value, duration: f64) -> Result<Vec<Caption>> {
    let Some(segments) = value["transcription"].as_array() else {
        bail!("Whisper devolvió una transcripción no válida.")
    };
    let mut entries = Vec::new();
    for segment in segments {
        let Some(text) = segment["text"].as_str().map(str::trim) else {
            continue;
        };
        if text.is_empty()
            || ((text.starts_with('[') || text.starts_with('('))
                && (text.ends_with(']') || text.ends_with(')')))
        {
            continue;
        }
        let (Some(from), Some(to)) = (
            segment["offsets"]["from"].as_f64(),
            segment["offsets"]["to"].as_f64(),
        ) else {
            continue;
        };
        let start = (from / 1000.).clamp(0., duration);
        let end = (to / 1000.).clamp(start, duration);
        entries.push(serde_json::json!({ "start": start, "end": end, "text": text, "words": whisper_words(segment, start, end) }));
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

fn karaoke_text(caption: &Caption, color: &str) -> String {
    let words = caption_words(caption);
    let mut index = 0;
    let mut text = String::new();
    // Reset inherited animations for each word. Instant color transitions keep
    // previous and upcoming words white and preserve actual gaps in the voice.
    let normalized = caption.text.replace("\r\n", "\n").replace('\r', "\n");
    for part in normalized.split_inclusive(char::is_whitespace) {
        let token = part.trim_end_matches(char::is_whitespace);
        if !token.is_empty() {
            let word = &words[index];
            let from = ((word.start - caption.start) * 1000.).round() as u64;
            let to = ((word.end - caption.start) * 1000.).round() as u64;
            text.push_str(&format!("{{\\rCaption\\1c&HFFFFFF&\\t({from},{from},\\1c&H{color}&)\\t({to},{to},\\1c&HFFFFFF&)}}{}", ass_text(token)));
            index += 1;
        }
        text.push_str(&ass_text(&part[token.len()..]));
    }
    text
}

pub fn to_ass(captions: &[Caption], style: &Style, width: f64, height: f64) -> String {
    let width = (width / height * 720.).round() as u32;
    let (size, padding) = crate::fonts::export_size(style.font, 720. * style.size / 100.);
    let (outline, border) = match (style.preset == "box", padding) {
        (true, Some(padding)) => (format!("{padding:.2}"), 3),
        (true, None) => ("6".into(), 3),
        _ => ("2.25".to_string(), 1),
    };
    let margin = (width as f64 * 0.055).round() as u32;
    let bold = if crate::fonts::weight(style.font) >= 600 {
        -1
    } else {
        0
    };
    let mut result = format!("[Script Info]\nScriptType: v4.00+\nWrapStyle: 0\nScaledBorderAndShadow: yes\nPlayResX: {width}\nPlayResY: 720\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Caption,{},{:.2},&H00FFFFFF,&H00FFFFFF,&H20141017,&H30141017,{bold},0,0,0,100,100,0,0,{border},{outline},0,5,{margin},{margin},0,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n", style.font, size);
    let position = format!(
        "{{\\an5\\pos({:.2},{:.2})}}",
        style.x * width as f64 / 100.,
        style.y * 7.2
    );
    for (layer, caption) in captions.iter().enumerate() {
        let events = if style.mode == "word" {
            caption_words(caption)
                .into_iter()
                .map(|word| {
                    (
                        word.start.max(caption.start),
                        word.end.min(caption.end),
                        ass_text(&word.text),
                    )
                })
                .filter(|(start, end, _)| end > start)
                .collect::<Vec<_>>()
        } else {
            let text = if style.mode == "karaoke" {
                karaoke_text(caption, &ass_color(&style.highlight))
            } else {
                ass_text(&caption.text)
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
                "Dialogue: {layer},{start},{end},Caption,,0,0,0,,{position}{text}\n"
            ));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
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
        }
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
        let captions = read_whisper(&data, 3.).unwrap();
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
        let captions = read_whisper(&data, 2.).unwrap();
        let words = &captions[0].words;
        assert_eq!(words.len(), 6);
        assert_eq!((words[1].start, words[1].end), (0.08, 0.69));
        assert_eq!((words[2].start, words[2].end), (0.86, 0.87));
        assert_eq!((words[3].start, words[3].end), (0.91, 1.02));
        assert_eq!((words[5].start, words[5].end), (1.49, 1.5));

        data["transcription"][0]["tokens"][4]["offsets"]["to"] = json!(1500);
        assert!(read_whisper(&data, 2.).unwrap()[0].words.is_empty());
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
    fn export_size_matches_the_preview_only_where_the_catalog_asks_for_it() {
        let ass = |font: &str, preset: &str| {
            let style = normalize_style(&json!({"font":font,"preset":preset,"size":5}));
            to_ass(&[caption()], &style, 1280., 720.)
        };
        assert!(ass("bangers", "classic").contains("Style: Caption,Bangers,39.60,"));
        assert!(ass("bangers", "classic").contains(",1,2.25,0,5,"));
        assert!(ass("bangers", "box").contains(",3,4.21,0,5,"));
        // Earlier fonts keep the output of already exported projects.
        for (id, family) in [("poppins", "Poppins"), ("arial", "Arial")] {
            assert!(ass(id, "classic").contains(&format!("Style: Caption,{family},36.00,")));
            assert!(ass(id, "box").contains(",3,6,0,5,"));
        }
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
