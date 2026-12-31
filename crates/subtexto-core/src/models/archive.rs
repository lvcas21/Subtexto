//! Extracts a fixed list of regular files from an already verified `.tar.bz2`.
use super::{Cancelled, Member};
use anyhow::{bail, Context, Result};
use std::{
    collections::HashSet,
    fs,
    io::{self, Read, Write},
    path::Path,
};
use tokio_util::sync::CancellationToken;

/// Stops on cancellation and when the archive expands beyond its known size.
struct Guarded<'a, R> {
    inner: R,
    left: u64,
    cancel: &'a CancellationToken,
}

impl<R: Read> Read for Guarded<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.cancel.is_cancelled() {
            return Err(io::Error::other(Cancelled));
        }
        let count = self.inner.read(buffer)?;
        self.left = self
            .left
            .checked_sub(count as u64)
            .ok_or_else(|| io::Error::other("El paquete ocupa más de lo previsto."))?;
        Ok(count)
    }
}

/// `target` must be a new folder owned by the caller, which discards it on error.
pub(super) fn extract(
    archive: &Path,
    target: &Path,
    members: &[Member],
    unpacked_limit: u64,
    cancel: &CancellationToken,
    mut progress: impl FnMut(u64),
) -> Result<()> {
    let file = io::BufReader::with_capacity(1 << 20, fs::File::open(archive)?);
    let mut archive = tar::Archive::new(Guarded {
        inner: bzip2::read::BzDecoder::new(file),
        left: unpacked_limit,
        cancel,
    });
    let mut seen = HashSet::new();
    let mut extracted = 0;
    let mut buffer = vec![0; 1 << 18];
    for entry in archive.entries()? {
        let mut entry = entry?;
        let kind = entry.header().entry_type();
        let raw = entry.path_bytes().into_owned();
        let name = std::str::from_utf8(&raw).context("El paquete contiene un nombre no válido.")?;
        let name = match kind {
            tar::EntryType::Directory => name.strip_suffix('/').unwrap_or(name),
            tar::EntryType::Regular => name,
            _ => bail!("El paquete contiene un enlace o un archivo especial."),
        };
        if !safe_name(name) {
            bail!("El paquete contiene una ruta no permitida.")
        }
        if kind == tar::EntryType::Directory {
            continue;
        }
        if !seen.insert(name.to_lowercase()) {
            bail!("El paquete contiene archivos duplicados.")
        }
        let Some(member) = members.iter().find(|member| member.source == name) else {
            continue;
        };
        if entry.size() != member.size {
            bail!("Un archivo del paquete no tiene el tamaño esperado.")
        }
        let path = target.join(member.target);
        fs::create_dir_all(path.parent().context("Ruta de paquete no válida.")?)?;
        let mut output = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        let mut left = member.size;
        while left > 0 {
            let count = entry.read(&mut buffer)?;
            if count == 0 {
                bail!("El paquete está incompleto.")
            }
            output.write_all(&buffer[..count])?;
            left -= count as u64;
            progress(count as u64);
        }
        output.sync_all()?;
        extracted += 1;
    }
    if extracted != members.len() {
        bail!("Al paquete le faltan archivos.")
    }
    Ok(())
}

/// Accepts only relative names that mean the same file on every platform.
fn safe_name(name: &str) -> bool {
    !name.is_empty() && name.split('/').all(safe_component)
}

fn safe_component(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or("").trim_end();
    let device = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"]
        .iter()
        .any(|reserved| stem.eq_ignore_ascii_case(reserved));
    let mut characters = stem.chars();
    let prefix: String = characters.by_ref().take(3).collect();
    let numbered = (prefix.eq_ignore_ascii_case("COM") || prefix.eq_ignore_ascii_case("LPT"))
        && matches!(
            (characters.next(), characters.next()),
            (Some('0'..='9' | '¹' | '²' | '³'), None)
        );
    !part.is_empty()
        && !part.ends_with(['.', ' '])
        && !part.contains(['\\', ':', '<', '>', '"', '|', '?', '*'])
        && !part.contains(char::is_control)
        && !device
        && !numbered
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_relative_and_portable() {
        for name in ["a/b.txt", "bin/onnxruntime.dll", "console.txt", "com10.bin"] {
            assert!(safe_name(name), "{name}");
        }
        for name in [
            "",
            "/a",
            "a//b",
            "../a",
            "a/../b",
            "./a",
            "a/",
            "C:/a",
            "C:a",
            "a\\b",
            "a:stream",
            "a.",
            "a ",
            "nul",
            "NUL.txt",
            "dir/Aux.tar.gz",
            "com1",
            "LPT9.log",
            "com¹",
            "conin$",
            "a\0b",
        ] {
            assert!(!safe_name(name), "{name:?}");
        }
    }
}
