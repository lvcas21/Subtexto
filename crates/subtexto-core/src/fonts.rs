//! One catalog and the same bundled fonts for browser preview and libass. Fonts
//! marked `matchPreview` only change their line metrics in the exported copy.
use anyhow::{Context, Result};
use include_dir::{include_dir, Dir};
use serde::Deserialize;
use std::{path::Path, sync::OnceLock};

static ASSETS: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../../ui/assets/fonts");
#[derive(Deserialize)]
pub struct Font {
    pub id: String,
    pub family: String,
    pub weight: u16,
    pub file: String,
    #[serde(default, rename = "matchPreview")]
    pub match_preview: bool,
}

/// Line height and vertical background padding of `.caption-overlay`, in ems.
const LINE_HEIGHT: f64 = 1.1;
const BOX_PADDING: f64 = 0.27;

/// Vertical metrics the browser uses, in ems, and where libass reads its own.
struct Vertical {
    em: f64,
    ascent: f64,
    descent: f64,
    windows: usize,
}
fn vertical(bytes: &[u8]) -> Option<Vertical> {
    let word = |at: usize| {
        let pair = bytes.get(at..at + 2)?;
        Some(u16::from_be_bytes([pair[0], pair[1]]))
    };
    let table = |tag: &[u8]| {
        (0..word(4)? as usize).find_map(|index| {
            let entry = 12 + index * 16;
            (bytes.get(entry..entry + 4)? == tag)
                .then(|| Some(((word(entry + 8)? as usize) << 16) | word(entry + 10)? as usize))?
        })
    };
    let em = word(table(b"head")? + 18)? as f64;
    let hhea = table(b"hhea")?;
    let windows = table(b"OS/2")? + 74;
    word(windows + 2)?;
    Some(Vertical {
        em,
        ascent: word(hhea + 4)? as i16 as f64 / em,
        descent: -(word(hhea + 6)? as i16 as f64) / em,
        windows,
    })
}
/// libass derives size, line spacing and vertical centering from the Windows
/// metrics. The copy used by one export gets those of the preview; glyphs and
/// every other byte stay the same.
fn preview_lines(bytes: &[u8]) -> Option<Vec<u8>> {
    let font = vertical(bytes)?;
    let ascent = (LINE_HEIGHT + font.ascent - font.descent) / 2.;
    let mut copy = bytes.to_vec();
    for (index, value) in [ascent, LINE_HEIGHT - ascent].into_iter().enumerate() {
        let units = (value * font.em).round().max(0.) as u16;
        let at = font.windows + index * 2;
        copy[at..at + 2].copy_from_slice(&units.to_be_bytes());
    }
    Some(copy)
}
fn matching(family: &str) -> Option<&'static [u8]> {
    let font = catalog().iter().find(|font| font.family == family)?;
    font.match_preview
        .then(|| ASSETS.get_file(&font.file))?
        .map(|file| file.contents())
}
/// Size for the ASS style and, when it matches the preview, the box border.
pub fn export_size(family: &str, size: f64) -> (f64, Option<f64>) {
    match matching(family).and_then(vertical) {
        Some(font) => (
            size * LINE_HEIGHT,
            Some(size * (font.ascent + font.descent + BOX_PADDING - LINE_HEIGHT) / 2.),
        ),
        None => (size, None),
    }
}
pub fn catalog() -> &'static [Font] {
    static CATALOG: OnceLock<Vec<Font>> = OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str(include_str!("../../../ui/assets/fonts/catalog.json"))
            .expect("Bundled font catalog must be valid")
    })
}
pub fn family(id: &str) -> &'static str {
    match id {
        "verdana" => "Verdana",
        "georgia" => "Georgia",
        "trebuchet" => "Trebuchet MS",
        "courier" => "Courier New",
        "impact" => "Impact",
        _ => catalog()
            .iter()
            .find(|font| font.id == id)
            .map(|font| font.family.as_str())
            .unwrap_or("Arial"),
    }
}
pub fn id(family: &str) -> &'static str {
    match family {
        "Verdana" => "verdana",
        "Georgia" => "georgia",
        "Trebuchet MS" => "trebuchet",
        "Courier New" => "courier",
        "Impact" => "impact",
        _ => catalog()
            .iter()
            .find(|font| font.family == family)
            .map(|font| font.id.as_str())
            .unwrap_or("arial"),
    }
}
pub fn weight(family: &str) -> u16 {
    catalog()
        .iter()
        .find(|font| font.family == family)
        .map(|font| font.weight)
        .unwrap_or(if family == "Impact" { 400 } else { 700 })
}
pub async fn prepare(family: &str, directory: &Path) -> Result<()> {
    tokio::fs::create_dir_all(directory.join("fonts")).await?;
    if let Some(font) = catalog().iter().find(|font| font.family == family) {
        let file = ASSETS
            .get_file(&font.file)
            .context("Falta la fuente incluida.")?;
        let target = directory.join("fonts").join(&font.file);
        if font.match_preview {
            let copy = preview_lines(file.contents()).context("Fuente incluida no válida.")?;
            tokio::fs::write(target, copy).await?;
        } else {
            tokio::fs::write(target, file.contents()).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_copies_only_change_the_line_metrics_read_by_libass() {
        for font in catalog().iter().filter(|font| font.match_preview) {
            let original = ASSETS.get_file(&font.file).unwrap().contents();
            let copy = preview_lines(original).unwrap();
            let at = vertical(original).unwrap().windows;
            assert_eq!(original[..at], copy[..at], "{}", font.family);
            assert_eq!(original[at + 4..], copy[at + 4..], "{}", font.family);
            let units = |at: usize| u16::from_be_bytes([copy[at], copy[at + 1]]) as f64;
            let source = vertical(original).unwrap();
            let line = (units(at) + units(at + 2)) / source.em;
            assert!((line - LINE_HEIGHT).abs() < 0.002, "{}", font.family);
            let center = (units(at) - units(at + 2)) / source.em;
            assert!((center - source.ascent + source.descent).abs() < 0.002);
        }
    }
}
