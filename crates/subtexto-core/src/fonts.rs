//! One catalog and the same fonts for browser preview and libass. The copy used by
//! one export only changes its line metrics, so the MP4 matches the preview.
use anyhow::{Context, Result};
use include_dir::{include_dir, Dir};
use serde::Deserialize;
use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};

static ASSETS: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../../ui/assets/fonts");
#[derive(Deserialize)]
pub struct Font {
    pub id: String,
    pub family: String,
    pub weight: u16,
    pub file: String,
}

/// Line height and background padding of `.caption-overlay`, in ems.
const LINE_HEIGHT: f64 = 1.1;
const BOX_PADDING: f64 = 0.27;
const BOX_SIDE: f64 = 0.34;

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
    let windows = table(b"OS/2")? + 74;
    let (above, below) = (word(windows)? as f64, word(windows + 2)? as f64);
    // On Windows the browser takes these metrics unless the font asks for the
    // typographic ones (bit 7 of fsSelection). Elsewhere it reads `hhea`.
    let (ascent, descent) = if cfg!(windows) && word(windows - 12)? & 0x80 == 0 {
        (above, below)
    } else {
        let line = if cfg!(windows) {
            windows - 6
        } else {
            table(b"hhea")? + 4
        };
        let signed = |at| Some(word(at)? as i16 as f64);
        (signed(line)?, -signed(line + 2)?)
    };
    Some(Vertical {
        em,
        ascent: ascent / em,
        descent: descent / em,
        windows,
    })
}
/// libass derives size, line spacing and vertical centering from the Windows
/// metrics. The copy used by one export gets those of the preview; glyphs and
/// every other byte stay the same. Also returns the height of the background.
fn preview_lines(bytes: &[u8]) -> Option<(Vec<u8>, f64)> {
    let font = vertical(bytes)?;
    let ascent = (LINE_HEIGHT + font.ascent - font.descent) / 2.;
    let mut copy = bytes.to_vec();
    for (index, value) in [ascent, LINE_HEIGHT - ascent].into_iter().enumerate() {
        let units = (value * font.em).round().max(0.) as u16;
        let at = font.windows + index * 2;
        copy[at..at + 2].copy_from_slice(&units.to_be_bytes());
    }
    Some((copy, font.ascent + font.descent + BOX_PADDING))
}
/// Font that one export hands to libass.
pub struct ExportFont {
    pub family: &'static str,
    /// Height of the preview text background, in ems. `None` when no file could
    /// be read: libass then chooses the font and its own metrics.
    background: Option<f64>,
}
impl ExportFont {
    /// Font size and horizontal and vertical background borders for the ASS style.
    pub fn measures(&self, size: f64) -> (f64, f64, f64) {
        match self.background {
            Some(height) => (
                size * LINE_HEIGHT,
                size * BOX_SIDE,
                size * ((height - LINE_HEIGHT) / 2.).max(0.),
            ),
            None => (size, size * BOX_SIDE, 6.),
        }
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
/// Files of the Windows fonts, with the weight used by the preview.
fn system_file(family: &str) -> Option<&'static str> {
    Some(match family {
        "Arial" => "arialbd.ttf",
        "Verdana" => "verdanab.ttf",
        "Georgia" => "georgiab.ttf",
        "Trebuchet MS" => "trebucbd.ttf",
        "Courier New" => "courbd.ttf",
        "Impact" => "impact.ttf",
        _ => return None,
    })
}
/// Folders with the fonts installed for every user and for the current one.
fn system_folders() -> Vec<PathBuf> {
    if !cfg!(windows) {
        return Vec::new();
    }
    [
        ("WINDIR", "Fonts"),
        ("LOCALAPPDATA", "Microsoft/Windows/Fonts"),
    ]
    .into_iter()
    .filter_map(|(root, folder)| Some(PathBuf::from(std::env::var_os(root)?).join(folder)))
    .collect()
}
/// Writes the font for one export. System fonts are read from this computer. A
/// missing one becomes Arial, which the preview also shows as its `sans-serif`.
pub async fn prepare(family: &'static str, directory: &Path) -> Result<ExportFont> {
    prepare_from(family, directory, &system_folders()).await
}
async fn prepare_from(
    family: &'static str,
    directory: &Path,
    folders: &[PathBuf],
) -> Result<ExportFont> {
    let target = directory.join("fonts");
    tokio::fs::create_dir_all(&target).await?;
    let mut found = None;
    if let Some(font) = catalog().iter().find(|font| font.family == family) {
        let file = ASSETS
            .get_file(&font.file)
            .context("Falta la fuente incluida.")?;
        let copy = preview_lines(file.contents()).context("Fuente incluida no válida.")?;
        found = Some((family, font.file.as_str(), copy));
    } else {
        let substitute = if weight(family) >= 600 {
            "arialbd.ttf"
        } else {
            "arial.ttf"
        };
        'search: for (family, file) in system_file(family)
            .map(|file| (family, file))
            .into_iter()
            .chain([("Arial", substitute)])
        {
            for folder in folders {
                let Ok(bytes) = tokio::fs::read(folder.join(file)).await else {
                    continue;
                };
                if let Some(copy) = preview_lines(&bytes) {
                    found = Some((family, file, copy));
                    break 'search;
                }
            }
        }
    }
    let Some((family, file, (copy, background))) = found else {
        return Ok(ExportFont {
            family,
            background: None,
        });
    };
    tokio::fs::write(target.join(file), copy).await?;
    Ok(ExportFont {
        family,
        background: Some(background),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_copies_only_change_the_line_metrics_read_by_libass() {
        for font in catalog() {
            let original = ASSETS.get_file(&font.file).unwrap().contents();
            let (copy, _) = preview_lines(original).unwrap();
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

    #[tokio::test]
    async fn system_fonts_use_the_installed_file_and_arial_when_it_is_missing() {
        let folder = tempfile::tempdir().unwrap();
        let job = tempfile::tempdir().unwrap();
        let folders = [folder.path().join("missing"), folder.path().to_path_buf()];
        // Bundled files stand in for the Windows ones, which cannot be distributed.
        let install = |name: &str, bundled: &str| {
            let bytes = ASSETS.get_file(bundled).unwrap().contents();
            std::fs::write(folder.path().join(name), bytes).unwrap();
            preview_lines(bytes).unwrap()
        };
        let read = |name: &str| std::fs::read(job.path().join("fonts").join(name)).unwrap();

        let font = prepare_from("Georgia", job.path(), &folders).await.unwrap();
        assert_eq!((font.family, font.background), ("Georgia", None));

        let (bold, _) = install("arialbd.ttf", "Poppins-Bold.ttf");
        let (regular, _) = install("arial.ttf", "Anton-Regular.ttf");
        std::fs::write(folder.path().join("georgiab.ttf"), b"damaged").unwrap();
        for (family, file, expected) in [
            ("Georgia", "arialbd.ttf", bold),
            ("Impact", "arial.ttf", regular),
        ] {
            let font = prepare_from(family, job.path(), &folders).await.unwrap();
            assert_eq!(font.family, "Arial");
            assert_eq!(read(file), expected);
        }

        let (georgia, background) = install("georgiab.ttf", "PatuaOne-Regular.ttf");
        let font = prepare_from("Georgia", job.path(), &folders).await.unwrap();
        assert_eq!(font.family, "Georgia");
        assert_eq!(font.background, Some(background));
        assert_eq!(read("georgiab.ttf"), georgia);
    }
}
