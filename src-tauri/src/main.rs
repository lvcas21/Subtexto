#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{error::Error, sync::Mutex};
use subtexto_core::server::{self, Config};
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
mod updates;

fn main() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![updates::update_status, updates::check_updates, updates::download_update, updates::cancel_update, updates::install_update])
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .setup(|app| -> Result<(), Box<dyn Error>> {
            app.manage(updates::Updates::new(app.package_info().version.to_string()));
            // El editor guarda los cambios por origen en localStorage.
            // Un puerto estable conserva esos datos entre aperturas.
            let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 41631))
                .map_err(|error| std::io::Error::new(error.kind(), format!("No se pudo abrir el puerto 41631. Cierra otra versión de Subtexto e inténtalo nuevamente: {error}")))?;
            listener.set_nonblocking(true)?;
            let address = listener.local_addr()?;
            let mut config = Config::development();
            if !cfg!(debug_assertions) || std::env::var_os("SUBTEXTO_DATA").is_none() {
                config.storage = app.path().app_data_dir()?.join("studio");
            }
            if !cfg!(debug_assertions) {
                config.runtime = app.path().resource_dir()?.join("runtime");
            }
            let test_profile = if cfg!(debug_assertions) && std::env::var_os("SUBTEXTO_TEST_HEADLESS").is_some() {
                Some(config.storage.join("webview-profile"))
            } else { None };
            // Inicializa el servidor antes de cargar la ventana.
            let listener = tauri::async_runtime::block_on(async {
                tokio::net::TcpListener::from_std(listener)
            })?;
            let studio =
                tauri::async_runtime::block_on(server::Studio::new(config, address.to_string()))?;
            let router = studio.router();
            if test_profile.is_some() { eprintln!("Subtexto desktop test: backend ready"); }
            let shutdown = studio.shutdown.clone();
            let signal = shutdown.clone();
            let task = tauri::async_runtime::spawn(async move {
                if let Err(error) = axum_serve(listener, router, signal).await {
                    eprintln!("Servidor Subtexto: {error}");
                }
            });
            app.manage(ServerState {
                studio,
                shutdown,
                task: Mutex::new(Some(task)),
            });
            let origin = format!("http://{address}");
            let allowed = origin.clone();
            let mut window = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(origin.parse()?))
                .initialization_script("Object.defineProperty(window, '__SUBTEXTO_UPDATER__', {value:Object.freeze({status:()=>window.__TAURI_INTERNALS__.invoke('update_status'),check:()=>window.__TAURI_INTERNALS__.invoke('check_updates'),download:()=>window.__TAURI_INTERNALS__.invoke('download_update'),cancel:()=>window.__TAURI_INTERNALS__.invoke('cancel_update'),install:()=>window.__TAURI_INTERNALS__.invoke('install_update')})});")
                .title("Subtexto")
                .visible(!cfg!(debug_assertions) || std::env::var_os("SUBTEXTO_TEST_HEADLESS").is_none())
                .inner_size(1440., 940.)
                .min_inner_size(760., 600.)
                .on_navigation(move |url| url.origin().ascii_serialization() == allowed);
            if let Some(profile) = test_profile { window = window.data_directory(profile); }
            window.build()?;
            if cfg!(debug_assertions) && std::env::var_os("SUBTEXTO_TEST_HEADLESS").is_some() { eprintln!("Subtexto desktop test: window ready"); }
            Ok(())
        });
    let application = builder
        .build(tauri::generate_context!())
        .expect("No se pudo iniciar Subtexto");
    application.run(|handle, event| {
        if let tauri::RunEvent::Exit = event {
            let state = handle.state::<ServerState>();
            state.shutdown.cancel();
            let task = state.task.lock().unwrap().take();
            if let Some(task) = task {
                task.abort();
            }
        }
    });
}

struct ServerState {
    studio: std::sync::Arc<server::Studio>,
    shutdown: subtexto_core::server::ShutdownToken,
    task: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
}

async fn axum_serve(
    listener: tokio::net::TcpListener,
    router: subtexto_core::server::StudioRouter,
    signal: subtexto_core::server::ShutdownToken,
) -> Result<(), std::io::Error> {
    subtexto_core::server::serve_router(listener, router, signal).await
}
