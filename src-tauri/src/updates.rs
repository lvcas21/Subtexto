use serde::Serialize;
use std::{sync::Mutex, time::Duration};
use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_updater::{Update, UpdaterExt};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    phase: String,
    current_version: String,
    version: Option<String>,
    notes: Option<String>,
    downloaded: u64,
    total: Option<u64>,
    error: Option<String>,
}
struct Pending {
    view: View,
    update: Option<Update>,
    bytes: Option<Vec<u8>>,
    cancel: Option<tokio::sync::watch::Sender<bool>>,
}
pub struct Updates {
    operation: tokio::sync::Mutex<()>,
    pending: Mutex<Pending>,
}
impl Updates {
    pub fn new(current_version: String) -> Self {
        Self {
            operation: tokio::sync::Mutex::new(()),
            pending: Mutex::new(Pending {
                view: View {
                    phase: "idle".into(),
                    current_version,
                    version: None,
                    notes: None,
                    downloaded: 0,
                    total: None,
                    error: None,
                },
                update: None,
                bytes: None,
                cancel: None,
            }),
        }
    }
}
fn authorize(window: &WebviewWindow) -> Result<(), String> {
    let url = window.url().map_err(|e| e.to_string())?;
    if window.label() != "main"
        || url.scheme() != "http"
        || url.host_str() != Some("127.0.0.1")
        || url.port() != Some(41631)
    {
        return Err("Esta ventana no puede usar el actualizador.".into());
    }
    if !cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        return Err("Las actualizaciones están disponibles para Windows x64.".into());
    }
    Ok(())
}
fn stable_upgrade(current: &semver::Version, candidate: &semver::Version) -> bool {
    candidate.pre.is_empty() && candidate.cmp_precedence(current).is_gt()
}
fn release_asset(url: &tauri::Url, version: &str) -> bool {
    let prefix = format!("/lvcas21/Subtexto/releases/download/v{version}/");
    url.scheme() == "https"
        && url.host_str() == Some("github.com")
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && url.path().starts_with(&prefix)
        && url.path().ends_with("_x64-setup.exe")
}
fn permitted_asset(url: &tauri::Url, version: &str) -> bool {
    if release_asset(url, version) {
        return true;
    }
    // The installer QA seed can use only its isolated loopback server. This branch
    // is absent from release binaries; signature and signed-version checks remain on.
    #[cfg(debug_assertions)]
    if std::env::var("GITHUB_ACTIONS").as_deref() == Ok("true") {
        if let Ok(origin) = std::env::var("SUBTEXTO_UPDATE_TEST_ORIGIN") {
            if let Ok(origin) = tauri::Url::parse(&origin) {
                return origin.scheme() == "http"
                    && origin.host_str() == Some("127.0.0.1")
                    && origin.port().is_some()
                    && url.origin() == origin.origin()
                    && url.path() == format!("/Subtexto_{version}_x64-setup.exe")
                    && url.query().is_none()
                    && url.fragment().is_none();
            }
        }
    }
    false
}
#[tauri::command]
pub fn update_status(window: WebviewWindow, state: State<'_, Updates>) -> Result<View, String> {
    authorize(&window)?;
    Ok(state.pending.lock().unwrap().view.clone())
}
#[tauri::command]
pub async fn check_updates(
    window: WebviewWindow,
    app: AppHandle,
    state: State<'_, Updates>,
) -> Result<View, String> {
    authorize(&window)?;
    let _guard = state
        .operation
        .try_lock()
        .map_err(|_| "Hay otra operación de actualización en curso.")?;
    {
        let mut pending = state.pending.lock().unwrap();
        pending.view.phase = "checking".into();
        pending.view.error = None;
    }
    let result = async {
        let updater = app
            .updater_builder()
            .timeout(Duration::from_secs(30))
            .version_comparator(|current, release| stable_upgrade(&current, &release.version))
            .build()
            .map_err(|e| e.to_string())?;
        let update = updater
            .check()
            .await
            .map_err(|e| format!("No se pudo revisar GitHub Releases: {e}"))?;
        if let Some(update) = &update {
            if !permitted_asset(&update.download_url, &update.version) {
                return Err(
                    "El release no contiene un instalador Windows x64 del canal autorizado.".into(),
                );
            }
        }
        Ok::<_, String>(update)
    }
    .await;
    let mut pending = state.pending.lock().unwrap();
    match result {
        Ok(update) => {
            pending.view.version = update.as_ref().map(|u| u.version.clone());
            pending.view.notes = update.as_ref().and_then(|u| u.body.clone());
            pending.view.phase = if update.is_some() {
                "available"
            } else {
                "current"
            }
            .into();
            pending.view.downloaded = 0;
            pending.view.total = None;
            pending.update = update;
            pending.bytes = None;
        }
        Err(error) => {
            pending.view.phase = if pending.bytes.is_some() {
                "ready"
            } else if pending.update.is_some() {
                "available"
            } else {
                "error"
            }
            .into();
            pending.view.error = Some(error.clone());
            return Err(error);
        }
    }
    Ok(pending.view.clone())
}
#[tauri::command]
pub async fn download_update(
    window: WebviewWindow,
    state: State<'_, Updates>,
) -> Result<View, String> {
    authorize(&window)?;
    let _guard = state
        .operation
        .try_lock()
        .map_err(|_| "Hay otra operación de actualización en curso.")?;
    let (update, mut cancel) = {
        let mut pending = state.pending.lock().unwrap();
        let update = pending
            .update
            .clone()
            .ok_or("Revisa si hay una actualización antes de descargar.")?;
        let (sender, receiver) = tokio::sync::watch::channel(false);
        pending.cancel = Some(sender);
        pending.view.phase = "downloading".into();
        pending.view.downloaded = 0;
        pending.view.total = None;
        pending.view.error = None;
        pending.bytes = None;
        (update, receiver)
    };
    let download = update.download(
        |length, total| {
            let mut pending = state.pending.lock().unwrap();
            pending.view.downloaded = pending.view.downloaded.saturating_add(length as u64);
            pending.view.total = total;
        },
        || {},
    );
    let result = tokio::select! {
        result=download=>result.map_err(|e|format!("La descarga no se pudo verificar: {e}")),
        _=cancel.changed()=>Err("Descarga cancelada. Puedes intentarlo de nuevo.".into()),
    };
    let mut pending = state.pending.lock().unwrap();
    pending.cancel = None;
    match result {
        Ok(bytes) => {
            pending.bytes = Some(bytes);
            pending.view.phase = "ready".into();
        }
        Err(error) => {
            pending.view.phase = "available".into();
            pending.view.error = Some(error.clone());
            return Err(error);
        }
    }
    Ok(pending.view.clone())
}
#[tauri::command]
pub fn cancel_update(window: WebviewWindow, state: State<'_, Updates>) -> Result<(), String> {
    authorize(&window)?;
    if let Some(cancel) = &state.pending.lock().unwrap().cancel {
        let _ = cancel.send(true);
    }
    Ok(())
}
#[tauri::command]
pub async fn install_update(
    window: WebviewWindow,
    app: AppHandle,
    state: State<'_, Updates>,
) -> Result<(), String> {
    authorize(&window)?;
    let _operation = state
        .operation
        .try_lock()
        .map_err(|_| "Hay otra operación de actualización en curso.")?;
    let server = app.state::<crate::ServerState>();
    let _studio = server
        .studio
        .lock_for_update()
        .await
        .map_err(|e| e.to_string())?;
    let (update, bytes) = {
        let mut pending = state.pending.lock().unwrap();
        let update = pending
            .update
            .clone()
            .ok_or("No hay una actualización disponible.")?;
        let bytes = pending
            .bytes
            .take()
            .ok_or("Descarga y verifica la actualización antes de instalar.")?;
        pending.view.phase = "installing".into();
        pending.view.error = None;
        (update, bytes)
    };
    // The official plugin verifies the signature and signed version again before installation.
    if let Err(error) = update.install(&bytes) {
        let mut pending = state.pending.lock().unwrap();
        pending.bytes = Some(bytes);
        pending.view.phase = "ready".into();
        pending.view.error = Some(error.to_string());
        return Err(error.to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    async fn official_update(
        version: &str,
        truncate: bool,
    ) -> (tauri_plugin_updater::Update, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let package = include_bytes!("../tests/fixtures/update-package.txt");
        let signature = include_str!("../tests/fixtures/update-package.txt.sig").trim();
        let manifest=serde_json::json!({"version":version,"platforms":{"windows-x86_64":{"signature":signature,"url":format!("{origin}/installer")}}}).to_string();
        let server = tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut request = [0; 2048];
                let read = stream.read(&mut request).await.unwrap_or(0);
                let installer =
                    String::from_utf8_lossy(&request[..read]).starts_with("GET /installer ");
                let body = if installer {
                    package.as_slice()
                } else {
                    manifest.as_bytes()
                };
                let _=stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len()).as_bytes()).await;
                let actual = if installer && truncate {
                    &body[..4]
                } else {
                    body
                };
                let _ = stream.write_all(actual).await;
            }
        });
        let mut context = tauri::test::mock_context(tauri::test::noop_assets());
        context.package_info_mut().version = "1.4.0".parse().unwrap();
        context.config_mut().identifier = "cl.subtexto.updater-tests".into();
        // Plain HTTP is permitted only inside this isolated test context.
        context.config_mut().plugins.0.insert("updater".into(),serde_json::json!({"pubkey":include_str!("../updater.pub").trim(),"requireSignedVersion":true,"dangerousInsecureTransportProtocol":true}));
        let app = tauri::test::mock_builder()
            .plugin(tauri_plugin_updater::Builder::new().build())
            .build(context)
            .unwrap();
        let update = app
            .updater_builder()
            .endpoints(vec![format!("{origin}/manifest").parse().unwrap()])
            .unwrap()
            .timeout(Duration::from_secs(3))
            .build()
            .unwrap()
            .check()
            .await
            .unwrap()
            .unwrap();
        (update, server)
    }

    #[tokio::test]
    async fn official_plugin_verifies_shipped_signature_version_and_interrupted_downloads() {
        let bytes = include_bytes!("../tests/fixtures/update-package.txt");
        let (update, server) = official_update("1.5.0", false).await;
        update.verify(bytes).unwrap();
        let mut altered = bytes.to_vec();
        altered[0] ^= 1;
        assert!(update.verify(&altered).is_err());
        assert_eq!(update.download(|_, _| {}, || {}).await.unwrap(), bytes);
        server.abort();
        let (wrong_version, server) = official_update("1.6.0", false).await;
        assert!(wrong_version.verify(bytes).is_err());
        server.abort();
        let (interrupted, server) = official_update("1.5.0", true).await;
        assert!(interrupted.download(|_, _| {}, || {}).await.is_err());
        server.abort();
    }
    #[test]
    fn only_newer_stable_versions_and_own_windows_assets_are_accepted() {
        let current = semver::Version::parse("1.4.0").unwrap();
        for version in ["1.3.9", "1.4.0", "1.4.0+new", "1.5.0-rc.1"] {
            assert!(!stable_upgrade(
                &current,
                &semver::Version::parse(version).unwrap()
            ));
        }
        assert!(stable_upgrade(
            &current,
            &semver::Version::parse("1.5.0").unwrap()
        ));
        let valid="https://github.com/lvcas21/Subtexto/releases/download/v1.5.0/Subtexto_1.5.0_x64-setup.exe";
        assert!(release_asset(&valid.parse().unwrap(), "1.5.0"));
        for url in [
            valid.replace("https:", "http:"),
            valid.replace("github.com/", "github.com.attacker.example/"),
            valid.replace("lvcas21", "other"),
            valid.replace("x64", "arm64"),
            valid.replace("v1.5.0/", "v1.4.0/"),
        ] {
            assert!(!release_asset(&url.parse().unwrap(), "1.5.0"));
        }
    }
}
