//! One catalog and the same unmodified font files for browser preview and libass.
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
    #[serde(default)]
    pub export: Metrics,
}
/// libass scales a font by its Windows line height and centers that line, while
/// the browser uses the em square. In ems: the size factor and the offset that
/// make the export match the preview. Fonts without them keep the ASS default.
#[derive(Clone, Copy, Deserialize)]
pub struct Metrics {
    pub scale: f64,
    pub shift: f64,
}
impl Default for Metrics {
    fn default() -> Self {
        Self {
            scale: 1.,
            shift: 0.,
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
pub fn metrics(family: &str) -> Metrics {
    catalog()
        .iter()
        .find(|font| font.family == family)
        .map(|font| font.export)
        .unwrap_or_default()
}
pub async fn prepare(family: &str, directory: &Path) -> Result<()> {
    tokio::fs::create_dir_all(directory.join("fonts")).await?;
    if let Some(font) = catalog().iter().find(|font| font.family == family) {
        let file = ASSETS
            .get_file(&font.file)
            .context("Falta la fuente incluida.")?;
        tokio::fs::write(directory.join("fonts").join(&font.file), file.contents()).await?;
    }
    Ok(())
}
