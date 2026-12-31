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

fn word(bytes: &[u8], at: usize) -> Option<u16> {
    let pair = bytes.get(at..at + 2)?;
    Some(u16::from_be_bytes([pair[0], pair[1]]))
}
fn long(bytes: &[u8], at: usize) -> Option<u32> {
    Some(((word(bytes, at)? as u32) << 16) | word(bytes, at + 2)? as u32)
}
/// Position of a table in the TrueType directory.
fn entry(bytes: &[u8], tag: &[u8]) -> Option<usize> {
    (0..word(bytes, 4)? as usize)
        .map(|index| 12 + index * 16)
        .find(|entry| bytes.get(*entry..entry + 4) == Some(tag))
}
fn table(bytes: &[u8], tag: &[u8]) -> Option<usize> {
    Some(long(bytes, entry(bytes, tag)? + 8)? as usize)
}
fn checksum(bytes: &[u8]) -> u32 {
    bytes.chunks(4).fold(0, |sum: u32, part| {
        let mut value = [0; 4];
        value[..part.len()].copy_from_slice(part);
        sum.wrapping_add(u32::from_be_bytes(value))
    })
}
/// Updates the checksums of the changed table and of the whole file.
fn seal(bytes: &mut [u8]) -> Option<()> {
    let os2 = entry(bytes, b"OS/2")?;
    let (from, length) = (table(bytes, b"OS/2")?, long(bytes, os2 + 12)? as usize);
    let sum = checksum(bytes.get(from..from.checked_add(length)?)?);
    bytes[os2 + 4..os2 + 8].copy_from_slice(&sum.to_be_bytes());
    let total = table(bytes, b"head")? + 8;
    bytes.get_mut(total..total + 4)?.fill(0);
    let sum = 0xB1B0_AFBA_u32.wrapping_sub(checksum(bytes));
    bytes[total..total + 4].copy_from_slice(&sum.to_be_bytes());
    Some(())
}

/// Vertical metrics the browser uses, in ems, and where libass reads its own.
struct Vertical {
    em: f64,
    ascent: f64,
    descent: f64,
    windows: usize,
}
fn vertical(bytes: &[u8]) -> Option<Vertical> {
    let word = |at| word(bytes, at);
    let table = |tag| table(bytes, tag);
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
/// metrics. The copy used by one export gets those of the preview; besides them
/// only its checksums change. Also returns the height of the background.
fn preview_lines(bytes: &[u8]) -> Option<(Vec<u8>, f64)> {
    let font = vertical(bytes)?;
    let ascent = (LINE_HEIGHT + font.ascent - font.descent) / 2.;
    let mut copy = bytes.to_vec();
    for (index, value) in [ascent, LINE_HEIGHT - ascent].into_iter().enumerate() {
        let units = (value * font.em).round().max(0.) as u16;
        let at = font.windows + index * 2;
        copy[at..at + 2].copy_from_slice(&units.to_be_bytes());
    }
    seal(&mut copy)?;
    Some((copy, font.ascent + font.descent + BOX_PADDING))
}
/// Font that one export hands to libass.
pub struct ExportFont {
    pub family: &'static str,
    /// Copy of a font of this computer, which must not outlive the export.
    borrowed: Option<PathBuf>,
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
    pub async fn remove_system_copy(&self) {
        if let Some(path) = &self.borrowed {
            let _ = tokio::fs::remove_file(path).await;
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
            borrowed: None,
            background: None,
        });
    };
    let target = target.join(file);
    tokio::fs::write(&target, copy).await?;
    let bundled = catalog().iter().any(|font| font.family == family);
    Ok(ExportFont {
        family,
        borrowed: (!bundled).then_some(target),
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
            let sums = [
                entry(original, b"OS/2").unwrap() + 4,
                table(original, b"head").unwrap() + 8,
            ];
            for (index, (before, after)) in original.iter().zip(&copy).enumerate() {
                let expected = [at, sums[0], sums[1]]
                    .iter()
                    .any(|from| (*from..from + 4).contains(&index));
                assert!(before == after || expected, "{} {index}", font.family);
            }
            // Constant that every valid TrueType file adds up to.
            assert_eq!(checksum(&copy), 0xB1B0_AFBA, "{}", font.family);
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
        // Nothing of the installed font stays in the job; bundled ones may.
        font.remove_system_copy().await;
        assert!(!job.path().join("fonts/georgiab.ttf").exists());
        let font = prepare_from("Poppins", job.path(), &folders).await.unwrap();
        font.remove_system_copy().await;
        assert!(job.path().join("fonts/Poppins-Bold.ttf").exists());
    }
}
