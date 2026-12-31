use crate::captions::{Caption, Word};
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Span {
    pub start: f64,
    pub end: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub threshold_db: f64,
    pub minimum_silence: f64,
    pub padding: f64,
}

impl Settings {
    pub fn parse(value: &Value) -> Result<Self> {
        if !value.is_null() && !value.is_object() {
            bail!("Los ajustes de silencio no son válidos.")
        }
        fn field(value: &Value, key: &str, default: f64, min: f64, max: f64) -> Result<f64> {
            if value[key].is_null() {
                return Ok(default);
            }
            let Some(number) = value[key]
                .as_f64()
                .filter(|n| n.is_finite() && *n >= min && *n <= max)
            else {
                bail!("El ajuste {key} está fuera del rango admitido.")
            };
            Ok(number)
        }
        Ok(Self {
            threshold_db: field(value, "thresholdDb", -35., -60., -15.)?,
            minimum_silence: field(value, "minimumSilence", 0.5, 0.15, 5.)?,
            padding: field(value, "padding", 0.12, 0., 0.5)?,
        })
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub settings: Settings,
    pub original_duration: f64,
    pub duration: f64,
    pub removed_duration: f64,
    pub frame_rate: f64,
    pub removed: Vec<Span>,
    pub kept: Vec<Span>,
}

/// Read the complete metadata file, including a silence that reaches EOF.
pub fn parse_metadata(text: &str, duration: f64) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut pending = None;
    for line in text.lines() {
        let Some((key, raw)) = line.split_once('=') else {
            continue;
        };
        let Some(value) = raw.trim().parse::<f64>().ok().filter(|v| v.is_finite()) else {
            continue;
        };
        match key.trim() {
            "lavfi.silence_start" => {
                pending = Some(value.clamp(0., duration));
            }
            "lavfi.silence_end" => {
                if let Some(start) = pending.take() {
                    let end = value.clamp(start, duration);
                    if end > start {
                        spans.push(Span { start, end });
                    }
                }
            }
            _ => {}
        }
    }
    if let Some(start) = pending {
        if duration > start {
            spans.push(Span {
                start,
                end: duration,
            });
        }
    }
    spans
}

pub fn plan(spans: &[Span], duration: f64, frame_rate: f64, settings: Settings) -> Result<Plan> {
    let frame_rate = if frame_rate.is_finite() && frame_rate > 0. {
        frame_rate.clamp(1., 120.)
    } else {
        30.
    };
    let mut candidates = Vec::new();
    for span in spans {
        if !span.start.is_finite() || !span.end.is_finite() {
            continue;
        }
        let start = span.start.clamp(0., duration);
        let end = span.end.clamp(start, duration);
        if end - start + 1e-6 < settings.minimum_silence {
            continue;
        }
        // Keep at least the requested voice margin. Cuts use a common frame grid
        // so concatenated audio/video and caption clocks do not drift per cut.
        let start = if start <= 1e-6 {
            0.
        } else {
            ((start + settings.padding) * frame_rate - 1e-6).ceil() / frame_rate
        };
        let end = if end >= duration - 1e-6 {
            duration
        } else {
            ((end - settings.padding) * frame_rate + 1e-6).floor() / frame_rate
        };
        if end - start >= 1. / frame_rate - 1e-6 {
            candidates.push(Span { start, end });
        }
    }
    candidates.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut removed: Vec<Span> = Vec::new();
    for span in candidates {
        if let Some(last) = removed.last_mut() {
            if span.start <= last.end + 1e-6 {
                last.end = last.end.max(span.end);
                continue;
            }
        }
        removed.push(span);
    }
    let mut kept = Vec::new();
    let mut cursor = 0.;
    for span in &removed {
        if span.start - cursor > 1e-6 {
            kept.push(Span {
                start: cursor,
                end: span.start,
            });
        }
        cursor = span.end;
    }
    if duration - cursor > 1e-6 {
        kept.push(Span {
            start: cursor,
            end: duration,
        });
    }
    if kept.len() > 1000 {
        bail!("Se detectaron demasiados cortes. Aumenta la duración mínima del silencio.")
    }
    let result_duration: f64 = kept.iter().map(|s| s.end - s.start).sum();
    Ok(Plan {
        settings,
        original_duration: duration,
        duration: result_duration,
        removed_duration: (duration - result_duration).max(0.),
        frame_rate,
        removed,
        kept,
    })
}

pub fn retime_captions(captions: &[Caption], kept: &[Span]) -> Vec<Caption> {
    let mut offsets = Vec::with_capacity(kept.len());
    let mut total = 0.;
    for span in kept {
        offsets.push(total);
        total += span.end - span.start;
    }
    let mut result = Vec::new();
    for caption in captions {
        let first = kept.partition_point(|span| span.end <= caption.start);
        if caption.words.is_empty() {
            // Without reliable word timings preserve the complete edited text;
            // estimating which words were silent would discard user edits.
            let intersections: Vec<_> = kept
                .iter()
                .enumerate()
                .skip(first)
                .take_while(|(_, s)| s.start < caption.end)
                .filter_map(|(i, span)| {
                    let start = caption.start.max(span.start);
                    let end = caption.end.min(span.end);
                    (end > start).then_some((
                        offsets[i] + start - span.start,
                        offsets[i] + end - span.start,
                    ))
                })
                .collect();
            if let (Some(from), Some(to)) = (intersections.first(), intersections.last()) {
                if to.1 - from.0 >= 0.01 {
                    result.push(Caption {
                        start: from.0,
                        end: to.1,
                        text: caption.text.clone(),
                        words: vec![],
                        breaks: None,
                    });
                }
            }
            continue;
        }
        let mut groups: BTreeMap<usize, Vec<Word>> = BTreeMap::new();
        for word in &caption.words {
            let first = kept.partition_point(|span| span.end <= word.start);
            let best = kept
                .iter()
                .enumerate()
                .skip(first)
                .take_while(|(_, span)| span.start < word.end)
                .filter_map(|(i, span)| {
                    let overlap = word.end.min(span.end) - word.start.max(span.start);
                    (overlap > 1e-6).then_some((i, overlap))
                })
                .max_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((i, _)) = best {
                let span = &kept[i];
                groups.entry(i).or_default().push(Word {
                    start: offsets[i] + word.start.max(span.start) - span.start,
                    end: offsets[i] + word.end.min(span.end) - span.start,
                    text: word.text.clone(),
                });
            }
        }
        for (i, words) in groups {
            let span = &kept[i];
            let start = offsets[i] + caption.start.max(span.start) - span.start;
            let end = offsets[i] + caption.end.min(span.end) - span.start;
            if end - start < 0.01 {
                continue;
            }
            result.push(Caption {
                start,
                end,
                text: words
                    .iter()
                    .map(|w| w.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
                words,
                breaks: None,
            });
        }
    }
    result.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.end.total_cmp(&b.end)));
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn handles_leading_trailing_silences_and_safe_margins() {
        let metadata="frame:1\nlavfi.silence_start=0\nlavfi.silence_end=1\nlavfi.silence_start=2\nlavfi.silence_end=3.5\nlavfi.silence_start=4.5\n";
        let spans = parse_metadata(metadata, 5.5);
        let plan = plan(
            &spans,
            5.5,
            30.,
            Settings::parse(&json!({"padding":0.1})).unwrap(),
        )
        .unwrap();
        assert_eq!(
            plan.kept,
            vec![
                Span {
                    start: 0.9,
                    end: 2.1
                },
                Span {
                    start: 3.4,
                    end: 4.6
                }
            ]
        );
        assert!((plan.duration - 2.4).abs() < 1e-9);
        assert_eq!(plan.removed.len(), 3);
    }
    #[test]
    fn no_silence_and_all_silence_are_explicit() {
        let settings = Settings::parse(&json!({})).unwrap();
        assert_eq!(plan(&[], 5., 30., settings.clone()).unwrap().duration, 5.);
        assert!(plan(&[Span { start: 0., end: 5. }], 5., 30., settings)
            .unwrap()
            .kept
            .is_empty());
        assert!(Settings::parse(&json!({"thresholdDb":-500})).is_err());
        assert!(Settings::parse(&json!({"minimumSilence":"0.5"})).is_err());
    }
    #[test]
    fn retimes_words_and_preserves_manual_text_without_duplicates() {
        let kept = vec![Span { start: 1., end: 2. }, Span { start: 4., end: 5. }];
        let precise = Caption {
            start: 0.,
            end: 6.,
            text: "Hola mundo".into(),
            words: vec![
                Word {
                    start: 1.1,
                    end: 1.8,
                    text: "Hola".into(),
                },
                Word {
                    start: 4.2,
                    end: 4.8,
                    text: "mundo".into(),
                },
            ],
            breaks: None,
        };
        let result = retime_captions(std::slice::from_ref(&precise), &kept);
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].text, "Hola");
        assert_eq!(result[1].text, "mundo");
        assert!((result[1].words[0].start - 1.2).abs() < 1e-9);
        let mut manual = precise;
        manual.words.clear();
        let result = retime_captions(&[manual], &kept);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].text, "Hola mundo");
        assert_eq!(result[0].end, 2.);
        let removed = Caption {
            start: 2.5,
            end: 3.,
            text: "silencio".into(),
            words: vec![],
            breaks: None,
        };
        assert!(retime_captions(&[removed], &kept).is_empty());
    }
}
