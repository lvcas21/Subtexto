//! Downloads one catalogue file, checking its size and SHA-256 as it is written.
use super::{Cancelled, Download, Origin};
use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use tokio_util::sync::CancellationToken;

const REDIRECTS: usize = 5;
const BLOCK: usize = 1 << 20;

/// Entries that start with a dot also accept any subdomain.
fn allowed(url: &reqwest::Url, hosts: &[&str], https_only: bool) -> bool {
    (url.scheme() == "https" || !https_only)
        && url.host_str().is_some_and(|host| {
            hosts.iter().any(|allowed| {
                host == *allowed || (allowed.starts_with('.') && host.ends_with(allowed))
            })
        })
}

fn client(hosts: &'static [&'static str], origin: &Origin) -> Result<reqwest::Client> {
    // Fails when the updater already installed the same provider. The deprecation
    // only announces that ring will not gain post-quantum key exchanges.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let https_only = origin.https_only;
    let redirects = reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() > REDIRECTS || !allowed(attempt.url(), hosts, https_only) {
            attempt.error("host not allowed")
        } else {
            attempt.follow()
        }
    });
    Ok(reqwest::Client::builder()
        .user_agent("model-downloader")
        .referer(false)
        .https_only(https_only)
        .redirect(redirects)
        .connect_timeout(origin.idle)
        .read_timeout(origin.idle)
        .build()?)
}

fn explain(error: reqwest::Error) -> anyhow::Error {
    let message = if error.is_redirect() {
        "La descarga intentó salir de los sitios autorizados."
    } else if error.is_timeout() {
        "La descarga dejó de recibir datos. Comprueba la conexión y vuelve a intentarlo."
    } else if error.is_connect() {
        "No se pudo conectar con el sitio de descarga. Comprueba la conexión a internet."
    } else {
        "La descarga se interrumpió. Comprueba la conexión y vuelve a intentarlo."
    };
    anyhow::Error::from(error).context(message)
}

struct Writer {
    file: fs::File,
    digest: Sha256,
    #[cfg(test)]
    room: u64,
}

impl Writer {
    fn write(&mut self, block: &[u8]) -> std::io::Result<()> {
        #[cfg(test)]
        {
            self.room = self
                .room
                .checked_sub(block.len() as u64)
                .ok_or(std::io::ErrorKind::StorageFull)?;
        }
        self.digest.update(block);
        self.file.write_all(block)
    }
}

pub(super) async fn fetch(
    download: &Download,
    path: PathBuf,
    origin: &Origin,
    cancel: &CancellationToken,
    progress: impl FnMut(u64),
) -> Result<()> {
    tokio::select! {
        biased;
        _ = cancel.cancelled() => Err(Cancelled.into()),
        result = transfer(download, &path, origin, progress) => result,
    }
}

async fn transfer(
    download: &Download,
    path: &Path,
    origin: &Origin,
    mut progress: impl FnMut(u64),
) -> Result<()> {
    let url = reqwest::Url::parse(download.url)?;
    if !allowed(&url, download.hosts, origin.https_only) {
        bail!("El origen de la descarga no está autorizado.")
    }
    let mut response = client(download.hosts, origin)?
        .get(url)
        .send()
        .await
        .map_err(explain)?;
    if response.status() != reqwest::StatusCode::OK {
        bail!(
            "El sitio de descarga respondió con un error ({}). Inténtalo más tarde.",
            response.status().as_u16()
        )
    }
    let unexpected = "El archivo descargado no tiene el tamaño esperado.";
    if response
        .content_length()
        .is_some_and(|length| length != download.size)
    {
        bail!(unexpected)
    }
    let mut writer = Writer {
        file: fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?,
        digest: Sha256::new(),
        #[cfg(test)]
        room: origin.room,
    };
    let mut received = 0;
    let mut block = Vec::with_capacity(BLOCK);
    loop {
        let chunk = response.chunk().await.map_err(explain)?;
        let last = chunk.is_none();
        if let Some(chunk) = chunk {
            received += chunk.len() as u64;
            if received > download.size {
                bail!(unexpected)
            }
            block.extend_from_slice(&chunk);
            progress(chunk.len() as u64);
        }
        if last || block.len() >= BLOCK {
            (writer, block) = tokio::task::spawn_blocking(move || {
                writer.write(&block)?;
                block.clear();
                if last {
                    writer.file.sync_all()?;
                }
                Ok::<_, std::io::Error>((writer, block))
            })
            .await
            .context("No se pudo guardar la descarga.")??;
        }
        if last {
            break;
        }
    }
    if received != download.size {
        bail!("La descarga quedó incompleta. Vuelve a intentarlo.")
    }
    if format!("{:x}", writer.digest.finalize()) != download.sha256 {
        bail!("El archivo descargado no coincide con el original. Se descartó por seguridad.")
    }
    Ok(())
}

/// SHA-256 of a file that is already on disk.
pub(super) fn digest(path: &Path, cancel: &CancellationToken) -> Result<String> {
    let mut file = fs::File::open(path)?;
    let mut digest = Sha256::new();
    let mut block = vec![0; BLOCK];
    loop {
        if cancel.is_cancelled() {
            return Err(Cancelled.into());
        }
        let count = file.read(&mut block)?;
        if count == 0 {
            return Ok(format!("{:x}", digest.finalize()));
        }
        digest.update(&block[..count]);
    }
}

pub(super) const IDLE: Duration = Duration::from_secs(30);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_secure_addresses_of_the_listed_sites_are_allowed() {
        let hosts = &["huggingface.co", ".hf.co"];
        let check = |url: &str| allowed(&url.parse().unwrap(), hosts, true);
        assert!(check("https://huggingface.co/a"));
        assert!(check("https://us.aws.cdn.hf.co/a"));
        for url in [
            "http://huggingface.co/a",
            "https://huggingface.co.example.com/a",
            "https://evilhf.co/a",
            "https://example.com/huggingface.co",
            "https://huggingface.co@example.com/a",
            "https://127.0.0.1/a",
        ] {
            assert!(!check(url), "{url}");
        }
    }
}
