use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Caption {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct Style {
    pub preset: &'static str,
    pub size: f64,
    pub position: &'static str,
}

pub fn normalize_style(value: &Value) -> Style {
    Style {
        preset: if value["preset"] == "box" {
            "box"
        } else {
            "classic"
        },
        size: value["size"]
            .as_f64()
            .filter(|v| v.is_finite())
            .unwrap_or(5.5)
            .clamp(3., 9.),
        position: match value["position"].as_str() {
            Some("top") => "top",
            Some("middle") => "middle",
            _ => "bottom",
        },
    }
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
        if !text.is_empty() && end - start >= 0.01 {
            captions.push(Caption { start, end, text });
        }
    }
    captions.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.end.total_cmp(&b.end)));
    Ok(captions)
}

pub fn read_whisper(value: &Value, duration: f64) -> Result<Vec<Caption>> {
    let Some(segments) = value["transcription"].as_array() else {
        bail!("Whisper devolvió una transcripción no válida.")
    };
    let entries: Vec<Value> = segments.iter().filter_map(|segment| {
        let text = segment["text"].as_str()?.trim();
        if text.is_empty() || ((text.starts_with('[') || text.starts_with('(')) && (text.ends_with(']') || text.ends_with(')'))) { return None }
        Some(serde_json::json!({ "start": segment["offsets"]["from"].as_f64()? / 1000., "end": segment["offsets"]["to"].as_f64()? / 1000., "text": text }))
    }).collect();
    normalize_captions(&Value::Array(entries), duration)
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

pub fn to_ass(captions: &[Caption], style: &Style, width: f64, height: f64) -> String {
    let width = (width / height * 720.).round() as u32;
    let alignment = match style.position {
        "top" => 8,
        "middle" => 5,
        _ => 2,
    };
    let (outline, border) = if style.preset == "box" {
        ("6", 3)
    } else {
        ("2.25", 1)
    };
    let margin = (width as f64 * 0.055).round() as u32;
    let mut result = format!("[Script Info]\nScriptType: v4.00+\nWrapStyle: 0\nScaledBorderAndShadow: yes\nPlayResX: {width}\nPlayResY: 720\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Caption,Arial,{:.2},&H00FFFFFF,&H00FFFFFF,&H20141017,&H30141017,-1,0,0,0,100,100,0,0,{border},{outline},0,{alignment},{margin},{margin},57,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n", 720. * style.size / 100.);
    for (layer, caption) in captions.iter().enumerate() {
        let start = ass_clock(caption.start);
        let end = ass_clock(caption.end);
        if start == end {
            continue;
        }
        let text = caption
            .text
            .replace('\\', "＼")
            .replace('{', "｛")
            .replace('}', "｝")
            .replace("\r\n", "\n")
            .replace('\n', "\\N");
        result.push_str(&format!(
            "Dialogue: {layer},{start},{end},Caption,,0,0,0,,{text}\n"
        ));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn normalizes_untrusted_captions() {
        let captions = normalize_captions(
            &json!([
                {"start":8,"end":30,"text":" último "},
                {"start":-4,"end":2,"text":" primero "},
                {"start":4,"end":3,"text":"descartar"},
                {"start":"0","end":2,"text":"descartar"},
                {"start":0,"end":1,"text":"   "}
            ]),
            10.,
        )
        .unwrap();
        assert_eq!(
            captions,
            vec![
                Caption {
                    start: 0.,
                    end: 2.,
                    text: "primero".into()
                },
                Caption {
                    start: 8.,
                    end: 10.,
                    text: "último".into()
                }
            ]
        );
        assert!(normalize_captions(&json!(null), 10.).is_err());
        assert!(normalize_captions(&json!(vec![json!({}); 12001]), 10.).is_err());
    }

    #[test]
    fn ass_escapes_override_codes_and_carries_seconds() {
        let captions = vec![Caption {
            start: 59.999,
            end: 62.,
            text: "{\\pos(0,0)}\r\nhola".into(),
        }];
        let ass = to_ass(&captions, &normalize_style(&json!({})), 1280., 720.);
        assert!(ass.contains("0:01:00.00,0:01:02.00"));
        assert!(ass.contains("｛＼pos(0,0)｝\\Nhola"));
        assert!(!ass.contains("{\\pos"));
    }

    #[test]
    fn whisper_filters_non_speech_and_converts_milliseconds() {
        let value = json!({"transcription":[{"offsets":{"from":500,"to":3000},"text":" Hola "},{"offsets":{"from":0,"to":200},"text":"[Música]"}]});
        assert_eq!(
            read_whisper(&value, 2.).unwrap(),
            vec![Caption {
                start: 0.5,
                end: 2.,
                text: "Hola".into()
            }]
        );
    }
}
