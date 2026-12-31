use crate::{
    captions::{normalize_captions, normalize_style},
    media::{Control, JobView, Media, Runtime},
    models::{ModelError, ModelId, Models, ModelsView, Refusal},
    silence::{self, Plan, Settings},
};
use anyhow::{Context, Result};
use axum::{
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, Path as RoutePath, Query, Request, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{delete, get, patch, post},
    Json, Router,
};
use futures_util::StreamExt;
use include_dir::{include_dir, Dir};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::{Component, Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime},
};
use tokio::{
    fs,
    io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt},
    net::TcpListener,
    sync::{Mutex, RwLock, Semaphore},
};
use tokio_util::{io::ReaderStream, sync::CancellationToken};
use uuid::Uuid;

/// Present in a project folder until its import has been saved.
const IMPORT_MARK: &str = "import.partial";
static PUBLIC: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../../ui");
/// Simultaneous imports.
const IMPORTS: u32 = 2;
const BYTE_LIMIT: u64 = 2_000_000_000;
const JSON_LIMIT: usize = 6_000_000;
// Exports add the lines of the preview, at most seven bytes for each character
// (" 1:-17"), to captions that fit in the usual limit.
const EXPORT_LIMIT: usize = 8 * JSON_LIMIT;
const CSP: &str = "default-src 'self'; connect-src 'self' ipc: http://ipc.localhost; img-src 'self' data:; style-src 'self' 'unsafe-inline'; media-src 'self' blob:; object-src 'none'; base-uri 'none'";
pub type ShutdownToken = CancellationToken;
pub type StudioRouter = Router;

pub async fn serve_router(
    listener: TcpListener,
    router: Router,
    signal: CancellationToken,
) -> std::io::Result<()> {
    axum::serve(listener, router)
        .with_graceful_shutdown(signal.cancelled_owned())
        .await
}

#[derive(Clone)]
pub struct Config {
    pub storage: PathBuf,
    pub runtime: PathBuf,
}

impl Config {
    pub fn development() -> Self {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let home = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .unwrap_or_else(|| root.clone());
        Self {
            storage: std::env::var_os("SUBTEXTO_DATA")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".subtexto")),
            runtime: std::env::var_os("SUBTEXTO_RUNTIME")
                .map(PathBuf::from)
                .unwrap_or_else(|| root.join("resources/runtime")),
        }
    }
}

struct Job {
    control: Control,
    directory: PathBuf,
    download_name: String,
    created: SystemTime,
    operation: Operation,
    project_id: String,
}

#[derive(Clone, Copy, PartialEq)]
enum Operation {
    Transcribe,
    Export,
    AnalyzeSilence,
    CutSilence,
}

pub struct Studio {
    documents: crate::projects::Store,
    mutations: Arc<Mutex<()>>,
    storage: PathBuf,
    runtime: Runtime,
    jobs: RwLock<HashMap<String, Arc<Job>>>,
    imports: Arc<Semaphore>,
    active_imports: RwLock<HashMap<String, Control>>,
    processing: Arc<Semaphore>,
    /// Large models need most of the processor and the memory: one at a time.
    heavy: Arc<Semaphore>,
    pub models: Arc<Models>,
    pub shutdown: CancellationToken,
    host: String,
}

/// Blocks changes to projects and models until dropped.
pub struct UpdateGuard {
    _mutations: tokio::sync::OwnedMutexGuard<()>,
    _models: crate::models::Pause,
}

#[derive(Debug)]
struct ApiError(StatusCode, String);
type ApiResult<T> = std::result::Result<T, ApiError>;

impl From<anyhow::Error> for ApiError {
    fn from(error: anyhow::Error) -> Self {
        Self(StatusCode::UNPROCESSABLE_ENTITY, error.to_string())
    }
}
impl From<std::io::Error> for ApiError {
    fn from(error: std::io::Error) -> Self {
        Self::from(anyhow::Error::from(error))
    }
}
impl From<ModelError> for ApiError {
    fn from(error: ModelError) -> Self {
        let status = match error.reason {
            Refusal::Busy => StatusCode::CONFLICT,
            Refusal::Missing => StatusCode::NOT_FOUND,
            Refusal::NoSpace => StatusCode::INSUFFICIENT_STORAGE,
            Refusal::Failed => StatusCode::UNPROCESSABLE_ENTITY,
        };
        Self(status, error.message)
    }
}
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"error":self.1}))).into_response()
    }
}
fn error(status: StatusCode, message: &str) -> ApiError {
    ApiError(status, message.into())
}
fn missing() -> ApiError {
    error(StatusCode::NOT_FOUND, "Archivo o proyecto no disponible.")
}

impl Studio {
    pub async fn new(config: Config, host: String) -> Result<Arc<Self>> {
        let shutdown = CancellationToken::new();
        let models = Models::open(
            absolute(&config.storage)?.join("models"),
            &absolute(&config.runtime)?,
            shutdown.clone(),
        )?;
        Self::with_models(config, host, models, shutdown).await
    }

    async fn with_models(
        config: Config,
        host: String,
        models: Arc<Models>,
        shutdown: CancellationToken,
    ) -> Result<Arc<Self>> {
        let storage = absolute(&config.storage)?;
        let runtime = Runtime {
            root: absolute(&config.runtime)?,
            shutdown: shutdown.clone(),
        };
        for folder in ["projects", "jobs", "demo"] {
            fs::create_dir_all(storage.join(folder)).await?;
        }
        for name in ["demo.mp4", "demo.json", "demo-sprite.jpg"] {
            let file = PUBLIC
                .get_file(format!("assets/{name}"))
                .context("Falta el ejemplo integrado.")?;
            fs::write(storage.join("demo").join(name), file.contents()).await?;
        }
        let studio = Arc::new(Self {
            documents: crate::projects::Store::new(storage.clone()),
            mutations: Arc::new(Mutex::new(())),
            storage,
            runtime,
            jobs: RwLock::new(HashMap::new()),
            imports: Arc::new(Semaphore::new(IMPORTS as usize)),
            active_imports: RwLock::new(HashMap::new()),
            processing: Arc::new(Semaphore::new(2)),
            heavy: Arc::new(Semaphore::new(1)),
            models,
            shutdown,
            host,
        });
        studio.discard_interrupted_imports().await;
        studio.sweep().await;
        let weak = Arc::downgrade(&studio);
        let shutdown = studio.shutdown.clone();
        tokio::spawn(async move {
            loop {
                tokio::select! { _ = shutdown.cancelled() => break, _ = tokio::time::sleep(Duration::from_secs(3600)) => {} }
                let Some(studio) = weak.upgrade() else { break };
                studio.sweep().await;
            }
        });
        Ok(studio)
    }

    pub fn router(self: &Arc<Self>) -> Router {
        Router::new()
            .route(
                "/api/status",
                get(|| async { Json(json!({"ready":true,"local":true,"windowsDownload":false})) }),
            )
            .route("/api/projects", get(project_list).post(import_project))
            .route(
                "/api/imports/{id}",
                get(import_status).delete(cancel_import),
            )
            .route("/api/library", get(library).post(create_project))
            .route("/api/library/{id}", patch(manage_project))
            .route("/api/library/{id}/duplicate", post(duplicate_project))
            .route("/api/session", get(get_session).post(set_session))
            .route(
                "/api/projects/{id}/editor",
                get(editor_document).put(save_document),
            )
            .route("/api/projects/{id}", get(project))
            .route("/api/projects/{id}/video", get(video))
            .route("/api/projects/{id}/sprite", get(sprite))
            .route("/api/projects/{id}/transcribe", post(transcribe))
            .route("/api/projects/{id}/export", post(export))
            .route("/api/projects/{id}/silences/analyze", post(analyze_silence))
            .route("/api/projects/{id}/silences/cut", post(cut_silence))
            .route("/api/jobs/{id}", get(job).merge(delete(cancel_job)))
            .route("/api/jobs/{id}/download", get(download))
            .route("/api/models", get(model_list))
            .route("/api/models/{id}", delete(remove_model))
            .route(
                "/api/models/{id}/download",
                post(download_model).delete(cancel_model),
            )
            .fallback(static_file)
            .layer(DefaultBodyLimit::disable())
            .layer(middleware::from_fn_with_state(self.clone(), protect))
            .with_state(self.clone())
    }

    /// Hold across native installation so no import, save, job or model change can begin.
    pub async fn lock_for_update(&self) -> Result<UpdateGuard> {
        let mutations = self.mutations.clone().lock_owned().await;
        for job in self.jobs.read().await.values() {
            if job.control.view.read().await.state == "running" {
                anyhow::bail!("Hay procesos en curso. Espera a que terminen antes de instalar.");
            }
        }
        Ok(UpdateGuard {
            _models: self.models.pause().await?,
            _mutations: mutations,
        })
    }

    /// Cancels everything and waits for jobs and imports to end their processes, which
    /// could otherwise keep working for a long time after the application closes.
    pub async fn stop(&self) {
        self.shutdown.cancel();
        let ended = async {
            for job in self.jobs.read().await.values() {
                while job.control.view.read().await.state == "running" {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            }
            // Every import holds one until it has cleaned up.
            let _ = self.imports.acquire_many(IMPORTS).await;
        };
        let _ = tokio::time::timeout(Duration::from_secs(5), ended).await;
    }

    async fn get_project(&self, id: &str) -> ApiResult<(Value, PathBuf)> {
        if id != "demo" && Uuid::parse_str(id).is_err() {
            return Err(missing());
        }
        let directory = if id == "demo" {
            self.storage.join("demo")
        } else {
            self.storage.join("projects").join(id)
        };
        let manifest = directory.join(if id == "demo" {
            "demo.json"
        } else {
            "project.json"
        });
        let bytes = fs::read(manifest).await.map_err(|_| missing())?;
        let value = serde_json::from_slice(&bytes).map_err(|_| missing())?;
        Ok((value, directory))
    }

    async fn get_job(&self, id: &str) -> ApiResult<Arc<Job>> {
        self.jobs.read().await.get(id).cloned().ok_or_else(missing)
    }

    /// Closing the application can end the process before an import cleans up.
    /// Runs only at startup, when no import is active.
    async fn discard_interrupted_imports(&self) {
        let Ok(mut entries) = fs::read_dir(self.storage.join("projects")).await else {
            return;
        };
        while let Ok(Some(entry)) = entries.next_entry().await {
            let directory = entry.path();
            let mark = directory.join(IMPORT_MARK);
            if Uuid::parse_str(&entry.file_name().to_string_lossy()).is_err()
                || !fs::try_exists(&mark).await.unwrap_or(false)
            {
                continue;
            }
            match fs::try_exists(directory.join("project.json")).await {
                Ok(true) => drop(fs::remove_file(mark).await),
                Ok(false) => drop(discard_import(&directory).await),
                Err(_) => {}
            }
        }
    }

    async fn sweep(&self) {
        let now = SystemTime::now();
        let mut jobs = self.jobs.write().await;
        let mut active = Vec::new();
        let mut expired = Vec::new();
        for (id, job) in jobs.iter() {
            if job.control.view.read().await.state == "running" {
                active.push(job.directory.clone());
            } else if now.duration_since(job.created).unwrap_or_default()
                > Duration::from_secs(86400)
            {
                expired.push(id.clone());
            }
        }
        for id in expired {
            jobs.remove(&id);
        }
        drop(jobs);
        if let Ok(mut entries) = fs::read_dir(self.storage.join("jobs")).await {
            while let Ok(Some(entry)) = entries.next_entry().await {
                if active.contains(&entry.path())
                    || Uuid::parse_str(&entry.file_name().to_string_lossy()).is_err()
                {
                    continue;
                }
                if let Ok(meta) = entry.metadata().await {
                    if meta.is_dir()
                        && meta
                            .modified()
                            .ok()
                            .and_then(|t| now.duration_since(t).ok())
                            .is_some_and(|age| age > Duration::from_secs(86400))
                    {
                        let _ = fs::remove_dir_all(entry.path()).await;
                    }
                }
            }
        }
    }
}

pub async fn serve(
    listener: TcpListener,
    config: Config,
    shutdown: CancellationToken,
) -> Result<()> {
    let studio = Studio::new(config, listener.local_addr()?.to_string()).await?;
    let tasks = studio.clone();
    let signal = shutdown.clone();
    tokio::spawn(async move {
        signal.cancelled().await;
        tasks.shutdown.cancel();
        for job in tasks.jobs.read().await.values() {
            job.control.cancel.cancel();
        }
    });
    axum::serve(listener, studio.router())
        .with_graceful_shutdown(shutdown.cancelled_owned())
        .await?;
    Ok(())
}

async fn protect(State(studio): State<Arc<Studio>>, request: Request, next: Next) -> Response {
    let host = request
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok());
    if host != Some(studio.host.as_str()) {
        return error(
            StatusCode::FORBIDDEN,
            "El editor solo acepta conexiones locales.",
        )
        .into_response();
    }
    if request.method() != "GET" && request.method() != "HEAD" {
        let cross_site = request
            .headers()
            .get("sec-fetch-site")
            .is_some_and(|v| v == "cross-site");
        let invalid_origin = request
            .headers()
            .get(header::ORIGIN)
            .is_some_and(|v| v.to_str().ok() != Some(format!("http://{}", studio.host).as_str()));
        if cross_site || invalid_origin {
            return error(
                StatusCode::FORBIDDEN,
                "El editor no acepta esta solicitud externa.",
            )
            .into_response();
        }
    }
    let mut response = next.run(request).await;
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response.headers_mut().insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CSP),
    );
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
}

fn document_error(error: anyhow::Error) -> ApiError {
    if error.is::<crate::projects::Conflict>() {
        return ApiError(StatusCode::CONFLICT, error.to_string());
    }
    ApiError::from(error)
}

async fn project_list(State(studio): State<Arc<Studio>>) -> ApiResult<Json<Value>> {
    Ok(Json(studio.documents.list().await.map_err(document_error)?))
}

async fn library(State(studio): State<Arc<Studio>>) -> ApiResult<Json<Value>> {
    let documents = studio.documents.list().await.map_err(document_error)?;
    let mut rows = Vec::new();
    for document in documents.as_array().unwrap() {
        let id = document["mediaId"].as_str().unwrap();
        let (meta, directory) = studio.get_project(id).await?;
        let available = match meta["source"].as_str() {
            Some(name) => fs::try_exists(safe_child(&directory, &json!(name))?).await?,
            None => false,
        };
        let mut row = document.clone();
        row.as_object_mut().unwrap().remove("captions");
        row["duration"] = meta["duration"].clone();
        row["empty"] = json!(meta["empty"] == true);
        row["available"] = json!(available);
        row["hasSprite"] = meta["hasSprite"].clone();
        let mut tasks = Vec::new();
        for (job_id, job) in studio.jobs.read().await.iter() {
            if document["mediaRevisions"]
                .as_array()
                .unwrap()
                .contains(&json!(job.project_id))
            {
                let view = job.control.view.read().await;
                if view.state == "running" {
                    tasks.push(json!({"id":job_id,"projectId":job.project_id,"label":view.label,"progress":view.progress}));
                }
            }
        }
        row["tasks"] = json!(tasks);
        rows.push(row);
    }
    Ok(Json(json!(rows)))
}

async fn create_project(
    State(studio): State<Arc<Studio>>,
    request: Request,
) -> ApiResult<Json<Value>> {
    let body = document_body(request).await?;
    let _guard = studio.mutations.lock().await;
    Ok(Json(
        studio
            .documents
            .create_empty(
                body["name"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("Nuevo proyecto"),
            )
            .await
            .map_err(document_error)?,
    ))
}

async fn ensure_idle(studio: &Studio, id: &str) -> ApiResult<()> {
    let document = studio.documents.load(id).await.map_err(document_error)?;
    for job in studio.jobs.read().await.values() {
        if document["mediaRevisions"]
            .as_array()
            .unwrap()
            .contains(&json!(job.project_id))
            && job.control.view.read().await.state == "running"
        {
            return Err(error(
                StatusCode::CONFLICT,
                "Este proyecto tiene un proceso en curso. Espera a que termine.",
            ));
        }
    }
    Ok(())
}

async fn manage_project(
    State(studio): State<Arc<Studio>>,
    RoutePath(id): RoutePath<String>,
    request: Request,
) -> ApiResult<Json<Value>> {
    let body = document_body(request).await?;
    let _guard = studio.mutations.lock().await;
    ensure_idle(&studio, &id).await?;
    Ok(Json(
        studio
            .documents
            .manage(&id, &body)
            .await
            .map_err(document_error)?,
    ))
}

async fn duplicate_project(
    State(studio): State<Arc<Studio>>,
    RoutePath(id): RoutePath<String>,
) -> ApiResult<Json<Value>> {
    let _guard = studio.mutations.lock().await;
    ensure_idle(&studio, &id).await?;
    Ok(Json(
        studio
            .documents
            .duplicate(&id)
            .await
            .map_err(document_error)?,
    ))
}

async fn get_session(State(studio): State<Arc<Studio>>) -> ApiResult<Json<Value>> {
    Ok(Json(
        studio
            .documents
            .session(None)
            .await
            .map_err(document_error)?,
    ))
}

async fn document_body(request: Request) -> ApiResult<Value> {
    let bytes = axum::body::to_bytes(request.into_body(), JSON_LIMIT)
        .await
        .map_err(|_| {
            error(
                StatusCode::PAYLOAD_TOO_LARGE,
                "El proyecto supera el tamaño admitido.",
            )
        })?;
    serde_json::from_slice(&bytes)
        .map_err(|_| error(StatusCode::BAD_REQUEST, "Documento no válido."))
}

async fn set_session(
    State(studio): State<Arc<Studio>>,
    request: Request,
) -> ApiResult<Json<Value>> {
    let body = document_body(request).await?;
    let id = body["id"].as_str().ok_or_else(missing)?;
    studio.get_project(id).await?;
    Ok(Json(
        studio
            .documents
            .session(Some(id))
            .await
            .map_err(document_error)?,
    ))
}

async fn editor_document(
    State(studio): State<Arc<Studio>>,
    RoutePath(id): RoutePath<String>,
) -> ApiResult<Json<Value>> {
    studio.get_project(&id).await?;
    Ok(Json(
        studio.documents.load(&id).await.map_err(document_error)?,
    ))
}

async fn save_document(
    State(studio): State<Arc<Studio>>,
    RoutePath(id): RoutePath<String>,
    request: Request,
) -> ApiResult<Json<Value>> {
    let _guard = studio.mutations.lock().await;
    studio.get_project(&id).await?;
    let body = document_body(request).await?;
    Ok(Json(
        studio
            .documents
            .save(&id, &body)
            .await
            .map_err(document_error)?,
    ))
}

fn public_project(mut value: Value) -> Value {
    if let Some(object) = value.as_object_mut() {
        for key in ["directory", "source", "preview"] {
            object.remove(key);
        }
    }
    value
}
async fn project(
    State(studio): State<Arc<Studio>>,
    RoutePath(id): RoutePath<String>,
) -> ApiResult<Json<Value>> {
    Ok(Json(public_project(studio.get_project(&id).await?.0)))
}

async fn import_project(
    State(studio): State<Arc<Studio>>,
    Query(query): Query<HashMap<String, String>>,
    request: Request,
) -> ApiResult<Response> {
    let control = Control {
        cancel: studio.shutdown.child_token(),
        view: Arc::new(RwLock::new(JobView {
            project_id: query.get("projectId").cloned().unwrap_or_default(),
            state: "running".into(),
            label: "Copiando el video…".into(),
            progress: None,
            result: Value::Null,
            error: None,
            download: false,
            model: None,
        })),
        duration: 1.,
    };
    let import_id = query.get("importId").cloned();
    if let Some(id) = &import_id {
        let mut active = studio.active_imports.write().await;
        if Uuid::parse_str(id).is_err() || active.contains_key(id) {
            return Err(error(
                StatusCode::CONFLICT,
                "Esta importación ya está en curso.",
            ));
        }
        active.insert(id.clone(), control.clone());
    }
    // Closing or reloading the window drops this handler. The import runs apart
    // so that it always removes its partial files after being cancelled.
    let _abandoned = control.cancel.clone().drop_guard();
    tokio::spawn(async move {
        let result = run_import(&studio, &query, request, &control).await;
        if let Some(id) = &import_id {
            studio.active_imports.write().await.remove(id);
        }
        if result.is_err() && control.cancel.is_cancelled() {
            return Err(import_cancelled());
        }
        result
    })
    .await
    .map_err(anyhow::Error::from)?
}

/// Removes the mark last: a converter that outlived the application may still
/// hold a file, and the next startup has to be able to try again.
async fn discard_import(directory: &Path) -> std::io::Result<()> {
    let mut entries = fs::read_dir(directory).await?;
    while let Some(entry) = entries.next_entry().await? {
        if entry.file_name() == IMPORT_MARK {
            continue;
        }
        if entry.file_type().await?.is_dir() {
            fs::remove_dir_all(entry.path()).await?;
        } else {
            fs::remove_file(entry.path()).await?;
        }
    }
    fs::remove_dir_all(directory).await
}

fn import_cancelled() -> ApiError {
    error(StatusCode::CONFLICT, "La importación se canceló.")
}

async fn import_status(
    State(studio): State<Arc<Studio>>,
    RoutePath(id): RoutePath<String>,
) -> ApiResult<Json<JobView>> {
    let active = studio.active_imports.read().await;
    let view = active.get(&id).ok_or_else(missing)?.view.read().await;
    Ok(Json(view.clone()))
}

/// Answers whether the import was stopped. Once it is being saved it finishes.
async fn cancel_import(
    State(studio): State<Arc<Studio>>,
    RoutePath(id): RoutePath<String>,
) -> ApiResult<Json<Value>> {
    let active = studio.active_imports.read().await;
    let control = active.get(&id).ok_or_else(missing)?;
    let view = control.view.write().await;
    let cancelled = view.state == "running";
    if cancelled {
        control.cancel.cancel();
    }
    Ok(Json(json!({"cancelled":cancelled})))
}

async fn run_import(
    studio: &Arc<Studio>,
    query: &HashMap<String, String>,
    request: Request,
    control: &Control,
) -> ApiResult<Response> {
    let _guard = tokio::select! {
        guard = studio.mutations.lock() => guard,
        _ = control.cancel.cancelled() => return Err(import_cancelled()),
    };
    if request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        != Some("application/octet-stream")
    {
        return Err(error(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "Selecciona un archivo de video.",
        ));
    }
    if request
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .is_some_and(|v| v > BYTE_LIMIT)
    {
        return Err(error(
            StatusCode::PAYLOAD_TOO_LARGE,
            "El tamaño máximo por video es de 2 GB.",
        ));
    }
    let _permit = studio.imports.clone().try_acquire_owned().map_err(|_| {
        error(
            StatusCode::TOO_MANY_REQUESTS,
            "Hay videos en proceso. Inténtalo de nuevo en un momento.",
        )
    })?;
    let target = if let Some(id) = query.get("projectId") {
        ensure_idle(studio, id).await?;
        let document = studio.documents.load(id).await.map_err(document_error)?;
        if document["archived"] == true || document["deleted"] == true {
            return Err(error(
                StatusCode::CONFLICT,
                "Restaura el proyecto antes de importar.",
            ));
        }
        if query.get("revision").and_then(|s| s.parse::<u64>().ok())
            != document["revision"].as_u64()
        {
            return Err(error(
                StatusCode::CONFLICT,
                "El proyecto cambió. Vuelve a abrirlo.",
            ));
        }
        Some(document)
    } else {
        None
    };
    let id = Uuid::new_v4().to_string();
    let directory = studio.storage.join("projects").join(&id);
    fs::create_dir(&directory).await?;
    let runtime = Runtime {
        root: studio.runtime.root.clone(),
        shutdown: control.cancel.clone(),
    };
    let operation = async {
        fs::write(directory.join(IMPORT_MARK), b"").await?;
        let source = directory.join("source.media");
        let mut file = fs::File::create(&source).await?;
        let mut uploaded = 0_u64;
        let mut stream = request.into_body().into_data_stream();
        loop {
            let chunk = tokio::select! {
                chunk = stream.next() => chunk,
                _ = control.cancel.cancelled() => return Err(import_cancelled()),
            };
            let Some(chunk) = chunk else { break };
            let chunk = chunk.map_err(|_| error(StatusCode::BAD_REQUEST, "La transferencia del video se interrumpió."))?;
            uploaded += chunk.len() as u64;
            if uploaded > BYTE_LIMIT { return Err(error(StatusCode::PAYLOAD_TOO_LARGE, "El tamaño máximo por video es de 2 GB.")) }
            file.write_all(&chunk).await?;
        }
        file.flush().await?;
        drop(file);
        control.stage("Analizando el video…").await;
        let media = runtime.probe(&source).await.map_err(|cause| {
            // The diagnostic of ffprobe only names the internal copy of the file.
            if cause.to_string().starts_with("ffprobe: ") {
                error(StatusCode::UNPROCESSABLE_ENTITY, "No se pudo leer el video. Comprueba que el archivo no esté dañado y que sea un video.")
            } else {
                ApiError::from(cause)
            }
        })?;
        let preview = if media.browser_ready { "source.media" } else { "preview.mp4" };
        if !media.browser_ready {
            control.stage("Convirtiendo el video para la vista previa…").await;
            runtime.proxy(&media, &source, &directory.join(preview), control).await?;
        }
        control.stage("Creando las miniaturas y la forma de onda…").await;
        let visuals = runtime.visuals(&media, &source, &directory).await?;
        let mut value = serde_json::to_value(&media).map_err(anyhow::Error::from)?;
        let object = value.as_object_mut().unwrap();
        object.extend(visuals.as_object().unwrap().clone());
        object.extend(json!({"id":id,"name":clean_name(query.get("name").map(String::as_str).unwrap_or("Video")),"source":"source.media","preview":preview}).as_object().unwrap().clone());
        if let Some(document) = &target {
            let previous_id = document["mediaId"].as_str().unwrap();
            let (previous, previous_dir) = studio.get_project(previous_id).await?;
            let relink = query.get("mode").is_some_and(|s| s == "relink");
            if relink && (previous["empty"] == true || fs::try_exists(safe_child(&previous_dir, &previous["source"])?).await?
                || (previous["duration"].as_f64().unwrap_or(0.0) - media.duration).abs() > 0.1) {
                return Err(error(StatusCode::CONFLICT, "Para revincular, el video debe faltar y conservar la duración original."));
            }
            value["original"] = json!({"id":previous_id,"name":previous["name"],"captions":document["captions"],"empty":previous["empty"] == true});
        }
        {
            // Shares the lock with cancel_import: from here on it always finishes.
            let mut view = control.view.write().await;
            if control.cancel.is_cancelled() { return Err(import_cancelled()) }
            view.state = "saving".into();
            view.label = "Guardando el proyecto…".into();
            view.progress = None;
        }
        fs::write(directory.join("project.json"), serde_json::to_vec(&value).map_err(anyhow::Error::from)?).await?;
        if let Some(mut document) = target.clone() {
            document["mediaId"] = json!(id);
            if !query.get("mode").is_some_and(|s| s == "relink") {
                document["captions"] = json!([]);
                document["selected"] = Value::Null;
                document["current"] = json!(0);
            }
            studio.documents.save(document["projectId"].as_str().unwrap(), &document).await.map_err(document_error)?;
        }
        let _ = fs::remove_file(directory.join(IMPORT_MARK)).await;
        Ok::<_, ApiError>((StatusCode::CREATED, Json(public_project(value))).into_response())
    }.await;
    if operation.is_err() {
        let _ = fs::remove_dir_all(directory).await;
    }
    operation
}

async fn video(
    State(studio): State<Arc<Studio>>,
    RoutePath(id): RoutePath<String>,
    request: Request,
) -> ApiResult<Response> {
    let (project, directory) = studio.get_project(&id).await?;
    send_file(
        request,
        safe_child(&directory, &project["preview"])?,
        "video/mp4",
        None,
    )
    .await
}
async fn sprite(
    State(studio): State<Arc<Studio>>,
    RoutePath(id): RoutePath<String>,
    request: Request,
) -> ApiResult<Response> {
    let (_, directory) = studio.get_project(&id).await?;
    send_file(
        request,
        directory.join(if id == "demo" {
            "demo-sprite.jpg"
        } else {
            "sprite.jpg"
        }),
        "image/jpeg",
        None,
    )
    .await
}

async fn transcribe(
    State(studio): State<Arc<Studio>>,
    RoutePath(id): RoutePath<String>,
    request: Request,
) -> ApiResult<Response> {
    queue_job(studio, id, request, Operation::Transcribe).await
}
async fn export(
    State(studio): State<Arc<Studio>>,
    RoutePath(id): RoutePath<String>,
    request: Request,
) -> ApiResult<Response> {
    queue_job(studio, id, request, Operation::Export).await
}

async fn analyze_silence(
    State(studio): State<Arc<Studio>>,
    RoutePath(id): RoutePath<String>,
    request: Request,
) -> ApiResult<Response> {
    queue_job(studio, id, request, Operation::AnalyzeSilence).await
}
async fn cut_silence(
    State(studio): State<Arc<Studio>>,
    RoutePath(id): RoutePath<String>,
    request: Request,
) -> ApiResult<Response> {
    queue_job(studio, id, request, Operation::CutSilence).await
}

async fn queue_job(
    studio: Arc<Studio>,
    id: String,
    request: Request,
    operation: Operation,
) -> ApiResult<Response> {
    let limit = if operation == Operation::Export {
        EXPORT_LIMIT
    } else {
        JSON_LIMIT
    };
    let bytes = axum::body::to_bytes(request.into_body(), limit)
        .await
        .map_err(|_| {
            error(
                StatusCode::PAYLOAD_TOO_LARGE,
                "La solicitud supera el tamaño admitido.",
            )
        })?;
    let body: Value = serde_json::from_slice(&bytes)
        .map_err(|_| error(StatusCode::BAD_REQUEST, "La solicitud no es válida."))?;
    if !body.is_object() {
        return Err(error(StatusCode::BAD_REQUEST, "La solicitud no es válida."));
    }
    let guard = studio.mutations.lock().await;
    ensure_idle(&studio, &id).await?;
    let document = studio.documents.load(&id).await.map_err(document_error)?;
    if document["archived"] == true || document["deleted"] == true {
        return Err(error(
            StatusCode::CONFLICT,
            "Restaura el proyecto antes de procesarlo.",
        ));
    }
    let (project, project_dir) = studio.get_project(&id).await?;
    let media: Media = serde_json::from_value(project.clone()).map_err(anyhow::Error::from)?;
    if operation != Operation::Export && !media.has_audio {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "Este video no tiene una pista de audio.",
        ));
    }
    let source = safe_child(&project_dir, &project["source"])?;
    let captions = if matches!(operation, Operation::Export | Operation::CutSilence) {
        normalize_captions(&body["captions"], media.duration)?
    } else {
        Vec::new()
    };
    if operation == Operation::Export && captions.is_empty() {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "Agrega al menos un subtítulo antes de exportar.",
        ));
    }
    let settings = if operation == Operation::AnalyzeSilence {
        Some(Settings::parse(&body["settings"])?)
    } else {
        None
    };
    let plan = if operation == Operation::CutSilence {
        let analysis = studio
            .get_job(body["analysisId"].as_str().unwrap_or(""))
            .await?;
        let view = analysis.control.view.read().await;
        if analysis.operation != Operation::AnalyzeSilence
            || analysis.project_id != id
            || view.state != "done"
        {
            return Err(error(
                StatusCode::CONFLICT,
                "Analiza los silencios de este video antes de aplicar el corte.",
            ));
        }
        let plan: Plan =
            serde_json::from_value(view.result.clone()).map_err(anyhow::Error::from)?;
        if plan.removed.is_empty() {
            return Err(error(
                StatusCode::BAD_REQUEST,
                "No hay silencios para eliminar con estos ajustes.",
            ));
        }
        if plan.kept.is_empty() || plan.duration < 0.1 {
            return Err(error(
                StatusCode::BAD_REQUEST,
                "El audio completo se considera silencio. Reduce el umbral y vuelve a analizar.",
            ));
        }
        Some(plan)
    } else {
        None
    };
    let model = if operation == Operation::Transcribe {
        let model = requested_model(&body["model"])?;
        // Accepting a language would promise something that its engine cannot do.
        let language = &body["language"];
        if model == ModelId::Parakeet && !(language.is_null() || language == "auto") {
            return Err(error(
                StatusCode::UNPROCESSABLE_ENTITY,
                crate::parakeet::LANGUAGE,
            ));
        }
        studio.models.usable(model).await?;
        Some(model)
    } else {
        None
    };
    // Refused instead of queued: waiting would also hold one of the slots below.
    let heavy = if model.is_some_and(|model| model != ModelId::Base) {
        Some(studio.heavy.clone().try_acquire_owned().map_err(|_| {
            error(
                StatusCode::TOO_MANY_REQUESTS,
                "Ya hay una transcripción con un modelo grande en curso. Espera a que termine o usa Whisper Base.",
            )
        })?)
    } else {
        None
    };
    let permit = studio.processing.clone().try_acquire_owned().map_err(|_| {
        error(
            StatusCode::TOO_MANY_REQUESTS,
            "El editor está procesando otros archivos. Inténtalo en un momento.",
        )
    })?;
    let id = Uuid::new_v4().to_string();
    let directory = studio.storage.join("jobs").join(&id);
    fs::create_dir(&directory).await?;
    let control = Control {
        cancel: studio.shutdown.child_token(),
        view: Arc::new(RwLock::new(JobView {
            project_id: project["id"].as_str().unwrap_or("").into(),
            state: "running".into(),
            label: "Preparando…".into(),
            progress: None,
            result: Value::Null,
            error: None,
            download: false,
            model,
        })),
        duration: media.duration,
    };
    let name = clean_name(body["name"].as_str().unwrap_or("Video"));
    let name = Path::new(&name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Video");
    let job = Arc::new(Job {
        control,
        directory,
        download_name: format!("{name} - subtitulado.mp4"),
        created: SystemTime::now(),
        operation,
        project_id: project["id"].as_str().unwrap_or("").into(),
    });
    studio.jobs.write().await.insert(id.clone(), job.clone());
    drop(guard);
    tokio::spawn(async move {
        let result = async {
            if let Some(model) = model {
                let language = body["language"]
                    .as_str()
                    .filter(|s| ["auto", "es", "en", "pt", "fr", "it", "de"].contains(s))
                    .unwrap_or("auto");
                job.control.label("Comprobando el modelo…").await;
                let lease = studio.models.acquire(model, &job.control.cancel).await?;
                Ok(serde_json::to_value(
                    studio
                        .runtime
                        .transcribe(
                            &media,
                            &source,
                            &job.directory,
                            language,
                            &lease,
                            &job.control,
                        )
                        .await?,
                )?)
            } else if operation == Operation::Export {
                studio
                    .runtime
                    .export(
                        &media,
                        &source,
                        &job.directory,
                        &captions,
                        &normalize_style(&body["style"]),
                        &job.control,
                    )
                    .await?;
                Ok::<_, anyhow::Error>(Value::Null)
            } else if operation == Operation::AnalyzeSilence {
                Ok(serde_json::to_value(
                    studio
                        .runtime
                        .analyze_silence(
                            &media,
                            &source,
                            &job.directory,
                            settings.unwrap(),
                            &job.control,
                        )
                        .await?,
                )?)
            } else {
                create_cut_project(
                    &studio,
                    &project,
                    &media,
                    &source,
                    &captions,
                    &body,
                    plan.as_ref().unwrap(),
                    &job,
                )
                .await
            }
        }
        .await;
        // Before announcing the end, so that trying again at once finds them free.
        drop((heavy, permit));
        let mut view = job.control.view.write().await;
        let mut orphan = None;
        if job.control.cancel.is_cancelled() {
            view.state = "cancelled".into();
            view.error = Some("El proceso se canceló.".into());
            if operation == Operation::CutSilence {
                orphan = result
                    .as_ref()
                    .ok()
                    .and_then(|r| r["id"].as_str())
                    .map(str::to_owned);
            }
        } else {
            match result {
                Ok(result) => {
                    view.state = "done".into();
                    view.result = result;
                    view.progress = Some(100.);
                    view.download = operation == Operation::Export;
                }
                Err(error) => {
                    view.state = "failed".into();
                    view.error = Some(error.to_string());
                }
            }
        }
        let clean = operation != Operation::Export || view.state != "done";
        drop(view);
        if let Some(id) = orphan {
            if Uuid::parse_str(&id).is_ok() {
                let _ = fs::remove_dir_all(studio.storage.join("projects").join(id)).await;
            }
        }
        if clean {
            let _ = fs::remove_dir_all(&job.directory).await;
        }
    });
    Ok((StatusCode::ACCEPTED, Json(json!({"id":id}))).into_response())
}

/// Requests that name no model, like those of earlier versions, use Base.
fn requested_model(value: &Value) -> ApiResult<ModelId> {
    if value.is_null() {
        return Ok(ModelId::Base);
    }
    match value.as_str().and_then(ModelId::parse) {
        Some(model) => Ok(model),
        None => Err(error(
            StatusCode::BAD_REQUEST,
            "El modelo de transcripción no es válido.",
        )),
    }
}

#[allow(clippy::too_many_arguments)]
async fn create_cut_project(
    studio: &Arc<Studio>,
    project: &Value,
    media: &Media,
    source: &Path,
    captions: &[crate::captions::Caption],
    body: &Value,
    plan: &Plan,
    job: &Job,
) -> Result<Value> {
    let id = Uuid::new_v4().to_string();
    let directory = studio.storage.join("projects").join(&id);
    fs::create_dir(&directory).await?;
    let runtime = Runtime {
        root: studio.runtime.root.clone(),
        shutdown: job.control.cancel.clone(),
    };
    let result=async {
        let output=directory.join("source.mp4");
        runtime.cut_silence(media,source,&output,&job.directory,plan,&job.control).await?;
        job.control.label("Actualizando el video y los subtítulos…").await;
        let updated=runtime.probe(&output).await?;
        if (updated.duration-plan.duration).abs()>(2./plan.frame_rate).max(0.08) { anyhow::bail!("No se pudo conservar la sincronización al unir los fragmentos. Prueba con una duración mínima de silencio mayor.") }
        let retimed=silence::retime_captions(captions,&plan.kept);
        let retimed=normalize_captions(&serde_json::to_value(retimed)?,updated.duration)?;
        let visuals=runtime.visuals(&updated,&output,&directory).await?;
        let mut value=serde_json::to_value(&updated)?;
        let object=value.as_object_mut().unwrap();
        object.extend(visuals.as_object().unwrap().clone());
        let name=clean_name(body["name"].as_str().unwrap_or("Video"));
        object.extend(json!({"id":id,"name":format!("{name} - sin silencios.mp4"),"source":"source.mp4","preview":"source.mp4","captions":retimed,
            "original":{"id":project["id"],"name":name,"captions":captions},
            "silenceCut":{"removedDuration":plan.removed_duration,"cuts":plan.removed.len(),"originalDuration":plan.original_duration}
        }).as_object().unwrap().clone());
        if job.control.cancel.is_cancelled() { anyhow::bail!("El proceso se canceló.") }
        fs::write(directory.join("project.json"),serde_json::to_vec(&value)?).await?;
        Ok::<_,anyhow::Error>(public_project(value))
    }.await;
    if result.is_err() || job.control.cancel.is_cancelled() {
        let _ = fs::remove_dir_all(&directory).await;
    }
    result
}

async fn job(
    State(studio): State<Arc<Studio>>,
    RoutePath(id): RoutePath<String>,
) -> ApiResult<Json<JobView>> {
    Ok(Json(
        studio.get_job(&id).await?.control.view.read().await.clone(),
    ))
}
async fn cancel_job(
    State(studio): State<Arc<Studio>>,
    RoutePath(id): RoutePath<String>,
) -> ApiResult<Json<Value>> {
    let job = studio.get_job(&id).await?;
    let view = job.control.view.read().await;
    if view.state == "running" {
        job.control.cancel.cancel();
    }
    Ok(Json(json!({"state":view.state})))
}
async fn download(
    State(studio): State<Arc<Studio>>,
    RoutePath(id): RoutePath<String>,
    request: Request,
) -> ApiResult<Response> {
    let job = studio.get_job(&id).await?;
    if !job.control.view.read().await.download {
        return Err(missing());
    }
    send_file(
        request,
        job.directory.join("export.mp4"),
        "video/mp4",
        Some(&job.download_name),
    )
    .await
}

fn model_id(id: &str) -> ApiResult<ModelId> {
    ModelId::parse(id).ok_or_else(|| error(StatusCode::NOT_FOUND, "Modelo no disponible."))
}
async fn model_list(State(studio): State<Arc<Studio>>) -> ApiResult<Json<ModelsView>> {
    Ok(Json(studio.models.view().await?))
}
async fn download_model(
    State(studio): State<Arc<Studio>>,
    RoutePath(id): RoutePath<String>,
) -> ApiResult<Response> {
    studio.models.start(model_id(&id)?).await?;
    Ok((StatusCode::ACCEPTED, Json(json!({"id":id}))).into_response())
}
async fn cancel_model(
    State(studio): State<Arc<Studio>>,
    RoutePath(id): RoutePath<String>,
) -> ApiResult<Json<Value>> {
    let cancelled = studio.models.cancel(model_id(&id)?);
    Ok(Json(json!({"cancelled":cancelled})))
}
async fn remove_model(
    State(studio): State<Arc<Studio>>,
    RoutePath(id): RoutePath<String>,
) -> ApiResult<Json<Value>> {
    studio.models.remove(model_id(&id)?).await?;
    Ok(Json(json!({"removed":true})))
}

async fn static_file(request: Request) -> ApiResult<Response> {
    if request.method() != "GET" && request.method() != "HEAD" {
        return Err(missing());
    }
    let name = match request.uri().path() {
        "/" => "index.html",
        other => other.trim_start_matches('/'),
    };
    if name.split('/').any(|s| s == ".." || s.starts_with('.')) || name.contains('\\') {
        return Err(missing());
    }
    let file = PUBLIC.get_file(name).ok_or_else(missing)?;
    let data = file.contents();
    let extension = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    let mime = match extension {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "png" => "image/png",
        "jpg" => "image/jpeg",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "mp4" => "video/mp4",
        _ => "text/plain; charset=utf-8",
    };
    bytes_response(&request, data, mime)
}

fn byte_range(headers: &HeaderMap, length: u64) -> ApiResult<Option<(u64, u64)>> {
    let Some(value) = headers.get(header::RANGE) else {
        return Ok(None);
    };
    let invalid = || error(StatusCode::RANGE_NOT_SATISFIABLE, "Rango no válido.");
    let value = value
        .to_str()
        .map_err(|_| invalid())?
        .strip_prefix("bytes=")
        .ok_or_else(invalid)?;
    let (from, to) = value.split_once('-').ok_or_else(invalid)?;
    if length == 0 {
        return Err(invalid());
    }
    let (start, end) = if from.is_empty() {
        let suffix: u64 = to.parse().map_err(|_| invalid())?;
        if suffix == 0 {
            return Err(invalid());
        }
        (length.saturating_sub(suffix), length - 1)
    } else {
        let start: u64 = from.parse().map_err(|_| invalid())?;
        let end = if to.is_empty() {
            length - 1
        } else {
            to.parse::<u64>().map_err(|_| invalid())?.min(length - 1)
        };
        (start, end)
    };
    if start > end || start >= length {
        return Err(invalid());
    }
    Ok(Some((start, end)))
}

fn range_error(length: u64) -> Response {
    (
        StatusCode::RANGE_NOT_SATISFIABLE,
        [(header::CONTENT_RANGE, format!("bytes */{length}"))],
    )
        .into_response()
}
fn bytes_response(request: &Request, data: &'static [u8], mime: &str) -> ApiResult<Response> {
    let length = data.len() as u64;
    let range = match byte_range(request.headers(), length) {
        Ok(value) => value,
        Err(_) => return Ok(range_error(length)),
    };
    let (start, end) = range.unwrap_or((0, length.saturating_sub(1)));
    let count = if length == 0 { 0 } else { end - start + 1 };
    let body = if request.method() == "HEAD" || count == 0 {
        Body::empty()
    } else {
        Body::from(Bytes::from_static(&data[start as usize..=end as usize]))
    };
    file_response(body, range, length, count, mime, None)
}
async fn send_file(
    request: Request,
    path: PathBuf,
    mime: &str,
    download: Option<&str>,
) -> ApiResult<Response> {
    let mut file = fs::File::open(path).await.map_err(|_| missing())?;
    let meta = file.metadata().await?;
    if !meta.is_file() {
        return Err(missing());
    }
    let length = meta.len();
    let range = match byte_range(request.headers(), length) {
        Ok(value) => value,
        Err(_) => return Ok(range_error(length)),
    };
    let (start, end) = range.unwrap_or((0, length.saturating_sub(1)));
    let count = if length == 0 { 0 } else { end - start + 1 };
    file.seek(std::io::SeekFrom::Start(start)).await?;
    let body = if request.method() == "HEAD" || count == 0 {
        Body::empty()
    } else {
        Body::from_stream(ReaderStream::new(file.take(count)))
    };
    file_response(body, range, length, count, mime, download)
}
fn file_response(
    body: Body,
    range: Option<(u64, u64)>,
    length: u64,
    count: u64,
    mime: &str,
    download: Option<&str>,
) -> ApiResult<Response> {
    let mut response = Response::builder()
        .status(if range.is_some() {
            StatusCode::PARTIAL_CONTENT
        } else {
            StatusCode::OK
        })
        .header(header::CONTENT_TYPE, mime)
        .header(header::CONTENT_LENGTH, count)
        .header(header::ACCEPT_RANGES, "bytes");
    if let Some((start, end)) = range {
        response = response.header(
            header::CONTENT_RANGE,
            format!("bytes {start}-{end}/{length}"),
        );
    }
    if let Some(name) = download {
        let ascii: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_graphic() && c != '"' && c != '\\' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let unicode: String = name
            .as_bytes()
            .iter()
            .map(|b| {
                if b.is_ascii_alphanumeric() || b"-._~".contains(b) {
                    (*b as char).to_string()
                } else {
                    format!("%{b:02X}")
                }
            })
            .collect();
        response = response.header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{ascii}\"; filename*=UTF-8''{unicode}"),
        );
    }
    response
        .body(body)
        .map_err(|e| ApiError::from(anyhow::Error::from(e)))
}

fn clean_name(value: &str) -> String {
    let name: String = value
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let name: String = name.trim().chars().take(110).collect();
    if name.is_empty() {
        "Video".into()
    } else {
        name
    }
}
fn absolute(path: &Path) -> Result<PathBuf> {
    Ok(if path.is_absolute() {
        path.to_owned()
    } else {
        std::env::current_dir()?.join(path)
    })
}
fn safe_child(directory: &Path, name: &Value) -> ApiResult<PathBuf> {
    let name = name.as_str().ok_or_else(missing)?;
    let path = Path::new(name);
    if name.is_empty()
        || path.components().count() != 1
        || !matches!(path.components().next(), Some(Component::Normal(_)))
        || name.contains(['/', '\\', ':'])
    {
        return Err(missing());
    }
    Ok(directory.join(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models;
    use tower::ServiceExt;

    #[test]
    fn ranges_support_seek_suffix_and_reject_invalid_values() {
        for (value, expected) in [
            ("bytes=2-5", Some((2, 5))),
            ("bytes=8-", Some((8, 9))),
            ("bytes=-3", Some((7, 9))),
            ("bytes=0-999", Some((0, 9))),
        ] {
            let mut headers = HeaderMap::new();
            headers.insert(header::RANGE, value.parse().unwrap());
            assert_eq!(byte_range(&headers, 10).unwrap(), expected);
        }
        for value in [
            "bytes=10-",
            "bytes=5-2",
            "bytes=-0",
            "bytes=0-1,4-5",
            "bytes=-",
        ] {
            let mut headers = HeaderMap::new();
            headers.insert(header::RANGE, value.parse().unwrap());
            assert!(byte_range(&headers, 10).is_err());
        }
        assert!(safe_child(Path::new("."), &json!("../private")).is_err());
    }

    #[tokio::test]
    async fn update_installation_lock_waits_for_saves_and_blocks_new_project_mutations() {
        let temp = tempfile::tempdir().unwrap();
        let studio = Studio::new(
            Config {
                storage: temp.path().into(),
                runtime: temp.path().into(),
            },
            "127.0.0.1:3000".into(),
        )
        .await
        .unwrap();
        let guard = studio.lock_for_update().await.unwrap();
        let response = studio.router().oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/library")
                .header("host", "127.0.0.1:3000")
                .body(Body::from(r#"{"name":"During installation"}"#))
                .unwrap(),
        );
        tokio::pin!(response);
        assert!(
            tokio::time::timeout(Duration::from_millis(20), &mut response)
                .await
                .is_err()
        );
        drop(guard);
        assert_eq!(response.await.unwrap().status(), StatusCode::OK);
        studio.shutdown.cancel();
    }

    #[tokio::test]
    async fn model_api_answers_known_models_and_waits_for_updates() {
        let temp = tempfile::tempdir().unwrap();
        let studio = test_studio(&temp).await;
        let app = studio.router();
        let send = |method: &str, path: &str| {
            let request = local_request(method, format!("/api/models{path}"), Body::empty());
            let app = app.clone();
            async move {
                let response = app.oneshot(request).await.unwrap();
                let status = response.status();
                let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
                    .await
                    .unwrap();
                (status, serde_json::from_slice::<Value>(&bytes).unwrap())
            }
        };
        let (status, list) = send("GET", "").await;
        assert_eq!(status, StatusCode::OK);
        let states: Vec<_> = list["models"]
            .as_array()
            .unwrap()
            .iter()
            .map(|model| {
                (
                    model["id"].as_str().unwrap(),
                    model["state"].as_str().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            states,
            [
                ("base", "installed"),
                ("turbo", "available"),
                ("parakeet", "available")
            ]
        );
        assert_eq!(list["models"][1]["downloadBytes"], 574_041_195);
        assert_eq!(list["models"][2]["downloadBytes"], 520_568_106);

        for (method, path, expected) in [
            ("POST", "/otro/download", StatusCode::NOT_FOUND),
            ("POST", "/base/download", StatusCode::CONFLICT),
            ("DELETE", "/base", StatusCode::CONFLICT),
            ("DELETE", "/turbo", StatusCode::NOT_FOUND),
        ] {
            let (status, body) = send(method, path).await;
            assert_eq!(status, expected, "{method} {path}");
            assert!(body["error"].is_string());
        }
        let (status, body) = send("DELETE", "/turbo/download").await;
        assert_eq!((status, body), (StatusCode::OK, json!({"cancelled":false})));

        let guard = studio.lock_for_update().await.unwrap();
        let (status, body) = send("POST", "/turbo/download").await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert!(body["error"].as_str().unwrap().contains("actualización"));
        drop(guard);
        assert!(studio.lock_for_update().await.is_ok());

        let mut external =
            local_request("POST", "/api/models/turbo/download".into(), Body::empty());
        external
            .headers_mut()
            .insert(header::ORIGIN, "https://other.invalid".parse().unwrap());
        let response = app.clone().oneshot(external).await.unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        studio.shutdown.cancel();
    }

    async fn test_studio(temp: &tempfile::TempDir) -> Arc<Studio> {
        Studio::new(
            Config {
                storage: temp.path().into(),
                runtime: temp.path().into(),
            },
            "127.0.0.1:3000".into(),
        )
        .await
        .unwrap()
    }

    fn local_request(method: &str, uri: String, body: Body) -> Request {
        Request::builder()
            .method(method)
            .uri(uri)
            .header("host", "127.0.0.1:3000")
            .header("content-type", "application/octet-stream")
            .body(body)
            .unwrap()
    }

    /// An upload that sends its first bytes and then never finishes.
    fn stalled_upload() -> Body {
        let first = futures_util::stream::once(async { Ok::<_, std::io::Error>("video") });
        Body::from_stream(first.chain(futures_util::stream::pending()))
    }

    fn stored_projects(temp: &tempfile::TempDir) -> usize {
        std::fs::read_dir(temp.path().join("projects"))
            .unwrap()
            .count()
    }

    async fn until(mut condition: impl FnMut() -> bool) {
        for _ in 0..200 {
            if condition() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("condition was not reached");
    }

    #[tokio::test]
    async fn cancelled_import_removes_its_files_and_releases_the_projects() {
        let temp = tempfile::tempdir().unwrap();
        let studio = test_studio(&temp).await;
        let app = studio.router();
        let id = Uuid::new_v4();
        let import = tokio::spawn(app.clone().oneshot(local_request(
            "POST",
            format!("/api/projects?name=A.mp4&importId={id}"),
            stalled_upload(),
        )));
        until(|| stored_projects(&temp) == 1).await;
        let status = || local_request("GET", format!("/api/imports/{id}"), Body::empty());
        let response = app.clone().oneshot(status()).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), 4096)
            .await
            .unwrap();
        let view: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(view["label"], "Copiando el video…");
        assert_eq!(view["progress"], Value::Null);

        let repeated = local_request(
            "POST",
            format!("/api/projects?name=A.mp4&importId={id}"),
            Body::empty(),
        );
        let repeated = app.clone().oneshot(repeated).await.unwrap();
        assert_eq!(repeated.status(), StatusCode::CONFLICT);

        let cancel = local_request("DELETE", format!("/api/imports/{id}"), Body::empty());
        let cancel = app.clone().oneshot(cancel).await.unwrap();
        let bytes = axum::body::to_bytes(cancel.into_body(), 4096)
            .await
            .unwrap();
        assert_eq!(&bytes[..], br#"{"cancelled":true}"#);
        let response = import.await.unwrap().unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT);
        assert_eq!(stored_projects(&temp), 0);
        assert!(studio.mutations.try_lock().is_ok());
        let response = app.oneshot(status()).await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        studio.shutdown.cancel();
    }

    #[tokio::test]
    async fn abandoned_import_removes_its_files_and_releases_the_projects() {
        let temp = tempfile::tempdir().unwrap();
        let studio = test_studio(&temp).await;
        let import = tokio::spawn(studio.router().oneshot(local_request(
            "POST",
            format!("/api/projects?name=A.mp4&importId={}", Uuid::new_v4()),
            stalled_upload(),
        )));
        until(|| stored_projects(&temp) == 1).await;
        import.abort();
        until(|| stored_projects(&temp) == 0 && studio.mutations.try_lock().is_ok()).await;
        assert!(studio.active_imports.read().await.is_empty());
        studio.shutdown.cancel();
    }

    #[tokio::test]
    async fn startup_removes_only_imports_that_never_became_projects() {
        let temp = tempfile::tempdir().unwrap();
        let projects = temp.path().join("projects");
        let folder = |files: &[&str]| {
            let directory = projects.join(Uuid::new_v4().to_string());
            std::fs::create_dir_all(&directory).unwrap();
            for name in files {
                std::fs::write(directory.join(name), "{}").unwrap();
            }
            directory
        };
        let interrupted = folder(&["import.partial", "source.media", "preview.mp4"]);
        let saved = folder(&["import.partial", "source.media", "project.json"]);
        let unmarked = folder(&["source.media"]);
        let studio = test_studio(&temp).await;
        assert!(!interrupted.exists());
        assert!(saved.join("source.media").exists());
        assert!(!saved.join("import.partial").exists());
        assert!(unmarked.join("source.media").exists());
        studio.shutdown.cancel();
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn interrupted_import_in_use_is_removed_by_a_later_startup() {
        use std::os::windows::fs::OpenOptionsExt;
        let temp = tempfile::tempdir().unwrap();
        let directory = temp
            .path()
            .join("projects")
            .join(Uuid::new_v4().to_string());
        std::fs::create_dir_all(&directory).unwrap();
        for name in ["import.partial", "preview.mp4", "source.media"] {
            std::fs::write(directory.join(name), "{}").unwrap();
        }
        let in_use = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(directory.join("preview.mp4"))
            .unwrap();
        test_studio(&temp).await.shutdown.cancel();
        assert!(directory.join("import.partial").exists());
        drop(in_use);
        test_studio(&temp).await.shutdown.cancel();
        assert!(!directory.exists());
    }

    #[tokio::test]
    async fn import_being_saved_can_no_longer_be_cancelled() {
        let temp = tempfile::tempdir().unwrap();
        let studio = test_studio(&temp).await;
        let control = Control {
            cancel: CancellationToken::new(),
            view: Arc::new(RwLock::new(JobView {
                project_id: String::new(),
                state: "saving".into(),
                label: String::new(),
                progress: None,
                result: Value::Null,
                error: None,
                download: false,
                model: None,
            })),
            duration: 1.,
        };
        studio
            .active_imports
            .write()
            .await
            .insert("saving".into(), control.clone());
        let cancel = local_request("DELETE", "/api/imports/saving".into(), Body::empty());
        let response = studio.router().oneshot(cancel).await.unwrap();
        let bytes = axum::body::to_bytes(response.into_body(), 4096)
            .await
            .unwrap();
        assert_eq!(&bytes[..], br#"{"cancelled":false}"#);
        assert!(!control.cancel.is_cancelled());
        studio.shutdown.cancel();
    }

    #[tokio::test]
    async fn export_accepts_every_project_that_can_be_saved_plus_its_lines() {
        let temp = tempfile::tempdir().unwrap();
        let app = test_studio(&temp).await.router();
        // As many characters as the usual limit allows, one line each.
        let text = "palabra ".repeat(62) + "cuat";
        let captions: Vec<_> = (0..10_200)
            .map(|_| json!({"start":0,"end":1,"text":text,"lines":"1:-17 ".repeat(500)}))
            .collect();
        let body = json!({"captions":captions,"style":{}}).to_string();
        assert!(body.len() > 5 * JSON_LIMIT && body.len() < EXPORT_LIMIT);
        for (action, status) in [
            ("export", StatusCode::UNPROCESSABLE_ENTITY),
            ("transcribe", StatusCode::PAYLOAD_TOO_LARGE),
        ] {
            let uri = format!("/api/projects/{}/{action}", Uuid::new_v4());
            let response = app
                .clone()
                .oneshot(local_request("POST", uri, Body::from(body.clone())))
                .await
                .unwrap();
            assert_eq!(response.status(), status, "{action}");
        }
    }

    #[tokio::test]
    async fn serves_editor_demo_and_rejects_cross_origin_writes() {
        let temp = tempfile::tempdir().unwrap();
        let studio = Studio::new(
            Config {
                storage: temp.path().into(),
                runtime: temp.path().into(),
            },
            "127.0.0.1:3000".into(),
        )
        .await
        .unwrap();
        let app = studio.router();
        for path in ["/", "/studio.js", "/api/status", "/api/projects/demo"] {
            let response = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(path)
                        .header("host", "127.0.0.1:3000")
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK, "{path}");
        }
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/projects/demo/video")
                    .header("host", "127.0.0.1:3000")
                    .header("range", "bytes=0-31")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(
            axum::body::to_bytes(response.into_body(), 100)
                .await
                .unwrap()
                .len(),
            32
        );
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/projects")
                    .header("host", "127.0.0.1:3000")
                    .header("origin", "https://other.invalid")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/status")
                    .header("host", "other.invalid")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        studio.shutdown.cancel();
    }

    const PARAKEET: &str = "sherpa-onnx-offline";

    /// A studio whose FFmpeg, Whisper and Parakeet are `examples/fake_engine.rs`.
    struct Bench {
        temp: tempfile::TempDir,
        studio: Arc<Studio>,
    }

    impl Bench {
        async fn new() -> Self {
            // As in the profile of a user whose name has an accent.
            let temp = tempfile::Builder::new().prefix("ñ").tempdir().unwrap();
            let config = Config {
                storage: temp.path().join("data"),
                runtime: temp.path().join("runtime"),
            };
            let shutdown = CancellationToken::new();
            let test = std::env::current_exe().unwrap();
            let name = format!("examples/fake_engine{}", std::env::consts::EXE_SUFFIX);
            // How deep the test program is depends on the version of Cargo.
            let engine = test
                .ancestors()
                .map(|folder| folder.join(&name))
                .find(|file| file.is_file())
                .expect("a filtered cargo test needs cargo build --examples before");
            let models = crate::models::tests::installed_models(
                &engine,
                config.storage.join("models"),
                &config.runtime,
                shutdown.clone(),
            );
            let studio =
                Studio::with_models(config, "127.0.0.1:3000".into(), models, shutdown.clone())
                    .await
                    .unwrap();
            let bench = Self { temp, studio };
            let base = bench.temp.path().join("runtime/models");
            std::fs::create_dir_all(&base).unwrap();
            std::fs::write(base.join(models::BASE_MODEL), "base").unwrap();
            std::fs::create_dir_all(bench.engine("ffmpeg").parent().unwrap()).unwrap();
            for name in ["ffmpeg", "ffprobe", "whisper-cli"] {
                std::fs::copy(&engine, bench.engine(name)).unwrap();
            }
            bench
        }

        /// The path that `Runtime` looks for in this system.
        fn engine(&self, name: &str) -> PathBuf {
            if name == PARAKEET {
                let package = self.temp.path().join("data/models/parakeet-1");
                return package.join(models::PARAKEET_ENGINE);
            }
            let os = match std::env::consts::OS {
                "windows" => "win32",
                "macos" => "darwin",
                other => other,
            };
            let arch = match std::env::consts::ARCH {
                "x86_64" => "x64",
                "aarch64" => "arm64",
                other => other,
            };
            self.temp
                .path()
                .join(format!("runtime/{os}-{arch}/{name}"))
                .with_extension(std::env::consts::EXE_EXTENSION)
        }

        /// Leaves an order for the next executions of an engine.
        fn order(&self, name: &str, order: &str) {
            std::fs::write(
                self.engine(name).with_file_name(format!("{name}.do")),
                order,
            )
            .unwrap();
        }

        /// Arguments of the last recognition.
        fn arguments(&self, name: &str) -> Vec<String> {
            let file = self.engine(name).with_extension("args");
            let text = std::fs::read_to_string(file).unwrap();
            text.lines().map(str::to_owned).collect()
        }

        async fn send(&self, method: &str, uri: &str, body: Value) -> (StatusCode, Value) {
            let request = local_request(method, uri.into(), Body::from(body.to_string()));
            let response = self.studio.router().oneshot(request).await.unwrap();
            let status = response.status();
            let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
                .await
                .unwrap();
            (status, serde_json::from_slice(&bytes).unwrap())
        }

        async fn transcribe(&self, project: &str, body: Value) -> (StatusCode, Value) {
            self.send("POST", &format!("/api/projects/{project}/transcribe"), body)
                .await
        }

        async fn start(&self, body: Value) -> String {
            let (status, answer) = self.transcribe("demo", body).await;
            assert_eq!(status, StatusCode::ACCEPTED, "{answer}");
            answer["id"].as_str().unwrap().into()
        }

        async fn reach(&self, id: &str, accept: impl Fn(&Value) -> bool) -> Value {
            for _ in 0..1000 {
                let (_, view) = self
                    .send("GET", &format!("/api/jobs/{id}"), json!({}))
                    .await;
                if accept(&view) {
                    return view;
                }
                assert!(view["state"] == "running", "{view}");
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            panic!("the job did not get there");
        }

        async fn finish(&self, id: &str) -> Value {
            self.reach(id, |view| view["state"] != "running").await
        }

        /// Windows does not delete the program of a running process.
        fn assert_ended(&self, name: &str) {
            let copy = self.temp.path().join("copy");
            std::fs::copy(self.engine(name), &copy).unwrap();
            std::fs::remove_file(self.engine(name)).unwrap();
            std::fs::rename(copy, self.engine(name)).unwrap();
        }

        async fn remove_turbo(&self) -> StatusCode {
            self.send("DELETE", "/api/models/turbo", json!({})).await.0
        }

        /// Copies the demo as another project.
        fn second_project(&self) -> String {
            let id = Uuid::new_v4().to_string();
            let data = self.temp.path().join("data");
            let folder = data.join("projects").join(&id);
            std::fs::create_dir_all(&folder).unwrap();
            let demo = std::fs::read(data.join("demo/demo.json")).unwrap();
            let mut project: Value = serde_json::from_slice(&demo).unwrap();
            project["id"] = json!(id);
            std::fs::write(folder.join("project.json"), project.to_string()).unwrap();
            std::fs::copy(data.join("demo/demo.mp4"), folder.join("demo.mp4")).unwrap();
            id
        }
    }

    fn value_of<'a>(arguments: &'a [String], option: &str) -> &'a str {
        let at = arguments.iter().position(|value| value == option).unwrap();
        &arguments[at + 1]
    }

    #[tokio::test]
    async fn transcribes_with_the_requested_model_and_base_when_none_is_named() {
        let bench = Bench::new().await;
        let mut uses = Vec::new();
        for (body, model, file, language) in [
            (json!({}), "base", models::BASE_MODEL, "auto"),
            (
                json!({"model":null,"language":"es"}),
                "base",
                models::BASE_MODEL,
                "es",
            ),
            (json!({"model":"base"}), "base", models::BASE_MODEL, "auto"),
            (
                json!({"model":"turbo"}),
                "turbo",
                models::TURBO_MODEL,
                "auto",
            ),
            (
                json!({"model":"turbo","language":"pt"}),
                "turbo",
                models::TURBO_MODEL,
                "pt",
            ),
        ] {
            let id = bench.start(body.clone()).await;
            let view = bench.finish(&id).await;
            assert_eq!(view["state"], "done", "{view}");
            assert_eq!(view["model"], model, "{body}");
            let caption = &view["result"][0];
            assert_eq!(caption["text"], "Hola avión");
            assert_eq!(caption["words"][1]["text"], "avión");
            assert_eq!(caption["words"][1]["start"], 0.5);
            assert_eq!(caption["words"][1]["end"], 1.2);
            let mut arguments = bench.arguments("whisper-cli");
            assert_eq!(value_of(&arguments, "-m"), file);
            assert_eq!(value_of(&arguments, "-l"), language);
            // Only the model, the language and the folder of the job change.
            for option in ["-m", "-l", "-of", "-f"] {
                let at = arguments.iter().position(|value| value == option).unwrap();
                arguments.remove(at + 1);
            }
            uses.push(arguments);
        }
        assert!(uses.windows(2).all(|pair| pair[0] == pair[1]), "{uses:?}");
        assert_eq!(bench.remove_turbo().await, StatusCode::OK);
        bench.studio.shutdown.cancel();
    }

    #[tokio::test]
    async fn refuses_models_that_cannot_transcribe_without_using_another() {
        let bench = Bench::new().await;
        for (model, expected) in [
            (json!("otro"), StatusCode::BAD_REQUEST),
            (json!("Turbo"), StatusCode::BAD_REQUEST),
            (json!(1), StatusCode::BAD_REQUEST),
        ] {
            let (status, answer) = bench.transcribe("demo", json!({"model":model})).await;
            assert_eq!(status, expected, "{model}");
            assert!(answer["error"].is_string());
        }
        // Altered with the same size: the first use discovers it.
        let file = bench.temp.path().join("data/models/turbo-1");
        std::fs::write(file.join(models::TURBO_MODEL), "MODELO").unwrap();
        let id = bench.start(json!({"model":"turbo"})).await;
        let view = bench.finish(&id).await;
        assert_eq!(view["state"], "failed");
        assert!(view["error"].as_str().unwrap().contains("dañado"));
        let (status, answer) = bench.transcribe("demo", json!({"model":"turbo"})).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(answer["error"].as_str().unwrap().contains("dañado"));

        assert_eq!(bench.remove_turbo().await, StatusCode::OK);
        let (status, answer) = bench.transcribe("demo", json!({"model":"turbo"})).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(answer["error"]
            .as_str()
            .unwrap()
            .contains("no está instalado"));
        assert!(!bench
            .engine("ffmpeg")
            .with_file_name("ffmpeg.args")
            .exists());
        let id = bench.start(json!({})).await;
        assert_eq!(bench.finish(&id).await["state"], "done");
        bench.studio.shutdown.cancel();
    }

    #[tokio::test]
    async fn cancelling_turbo_at_any_stage_ends_its_process_and_leaves_base_ready() {
        let bench = Bench::new().await;
        let editor = "/api/projects/demo/editor";
        let before = bench.send("GET", editor, json!({})).await.1;
        for (stage, engine) in [
            ("Comprobando el modelo…", None),
            ("Preparando el audio…", Some("ffmpeg")),
            (
                "Reconociendo la voz con Whisper Turbo…",
                Some("whisper-cli"),
            ),
        ] {
            let release = match engine {
                Some(name) => {
                    bench.order(name, "wait");
                    None
                }
                None => Some(crate::models::tests::hold_checks(&bench.studio.models)),
            };
            let id = bench.start(json!({"model":"turbo"})).await;
            bench.reach(&id, |view| view["label"] == stage).await;
            if let Some(name) = engine {
                let started = bench.engine(name).with_file_name(format!("{name}.args"));
                until(|| started.exists()).await;
                if name == "whisper-cli" {
                    // Unknown until the process reports it.
                    bench.reach(&id, |view| view["progress"] == 40.).await;
                }
            } else {
                // The use is taken by another thread, just after the label.
                for _ in 0..200 {
                    if bench.studio.models.view().await.unwrap().models[1].in_use {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            }
            assert_eq!(bench.remove_turbo().await, StatusCode::CONFLICT, "{stage}");
            bench
                .send("DELETE", &format!("/api/jobs/{id}"), json!({}))
                .await;
            let view = bench.finish(&id).await;
            assert_eq!(view["state"], "cancelled", "{stage}");
            assert_eq!(view["model"], "turbo");
            if let Some(name) = engine {
                bench.assert_ended(name);
                bench.order(name, "");
            }
            let id = bench.start(json!({})).await;
            let view = bench.finish(&id).await;
            assert_eq!(
                (&view["state"], &view["model"]),
                (&json!("done"), &json!("base"))
            );
            // Until here another package was being checked.
            if let Some(release) = release {
                release();
            }
        }
        assert_eq!(bench.send("GET", editor, json!({})).await.1, before);
        assert_eq!(bench.remove_turbo().await, StatusCode::OK);
        bench.studio.shutdown.cancel();
    }

    #[tokio::test]
    async fn a_failed_turbo_reports_why_and_leaves_base_ready() {
        let bench = Bench::new().await;
        let editor = "/api/projects/demo/editor";
        let before = bench.send("GET", editor, json!({})).await.1;
        bench.order("whisper-cli", "fail");
        let id = bench.start(json!({"model":"turbo"})).await;
        let view = bench.finish(&id).await;
        assert_eq!(view["state"], "failed");
        assert!(view["error"].as_str().unwrap().contains("sin memoria"));
        bench.order("whisper-cli", "");
        let id = bench.start(json!({"model":"base"})).await;
        assert_eq!(bench.finish(&id).await["state"], "done");
        assert_eq!(bench.send("GET", editor, json!({})).await.1, before);
        assert_eq!(bench.remove_turbo().await, StatusCode::OK);
        bench.studio.shutdown.cancel();
    }

    #[tokio::test]
    async fn closing_ends_the_conversion_of_an_import() {
        let bench = Bench::new().await;
        bench.order("ffmpeg", "wait");
        let import = tokio::spawn(bench.studio.router().oneshot(local_request(
            "POST",
            format!("/api/projects?name=A.webm&importId={}", Uuid::new_v4()),
            Body::from("video"),
        )));
        let started = bench.engine("ffmpeg").with_file_name("ffmpeg.args");
        until(|| started.exists()).await;
        bench.studio.stop().await;
        // Windows does not delete the program of a running process.
        std::fs::remove_file(bench.engine("ffmpeg")).unwrap();
        let projects = bench.temp.path().join("data/projects");
        assert_eq!(std::fs::read_dir(projects).unwrap().count(), 0);
        let response = import.await.unwrap().unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT);
    }

    #[tokio::test]
    async fn only_one_large_model_works_at_a_time_and_closing_ends_it() {
        let bench = Bench::new().await;
        let other = bench.second_project();
        bench.order("whisper-cli", "wait");
        let turbo = bench.start(json!({"model":"turbo"})).await;
        bench.reach(&turbo, |view| view["progress"] == 40.).await;
        let (status, answer) = bench.transcribe(&other, json!({"model":"turbo"})).await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
        assert!(answer["error"].as_str().unwrap().contains("modelo grande"));
        // Base keeps its place.
        bench.order("whisper-cli", "");
        let (status, answer) = bench.transcribe(&other, json!({})).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{answer}");
        bench.finish(answer["id"].as_str().unwrap()).await;

        // Trying again as soon as the cancellation is known is never refused.
        bench.order("whisper-cli", "wait");
        bench
            .send("DELETE", &format!("/api/jobs/{turbo}"), json!({}))
            .await;
        bench.finish(&turbo).await;
        let again = bench.start(json!({"model":"turbo"})).await;
        bench.reach(&again, |view| view["progress"] == 40.).await;
        bench.studio.stop().await;
        assert_eq!(bench.finish(&again).await["state"], "cancelled");
        assert!(std::fs::remove_file(bench.engine("whisper-cli")).is_ok());
    }

    #[tokio::test]
    async fn parakeet_joins_the_windows_of_a_long_video_and_reports_each_one() {
        let bench = Bench::new().await;
        let long = bench.second_project();
        let folder = bench.temp.path().join("data/projects").join(&long);
        let manifest = folder.join("project.json");
        let mut project: Value =
            serde_json::from_slice(&std::fs::read(&manifest).unwrap()).unwrap();
        // The audio lasts longer than the video.
        project["duration"] = json!(129.5);
        std::fs::write(&manifest, project.to_string()).unwrap();
        bench.order("ffmpeg", "135");
        let body = json!({"model":"parakeet","language":"auto"});
        let (status, answer) = bench.transcribe(&long, body).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{answer}");
        let id = answer["id"].as_str().unwrap();
        let seen = std::sync::Mutex::new(Vec::new());
        let view = bench
            .reach(id, |view| {
                if view["label"] == "Reconociendo la voz con Parakeet…" {
                    seen.lock().unwrap().push(view["progress"].as_f64());
                }
                view["state"] != "running"
            })
            .await;
        assert_eq!(view["state"], "done", "{view}");
        assert_eq!(view["model"], "parakeet");
        let seen = seen.into_inner().unwrap();
        assert!(seen.is_sorted(), "{seen:?}");
        let mut words = Vec::new();
        for caption in view["result"].as_array().unwrap() {
            let own = caption["words"].as_array().unwrap();
            assert_eq!(caption["start"], own[0]["start"]);
            assert_eq!(caption["end"], own[own.len() - 1]["end"]);
            words.extend(own.iter().cloned());
        }
        // One word for each second of audio, once and in its place.
        assert_eq!(words.len(), 130);
        for (second, word) in words.iter().enumerate() {
            assert_eq!(word["text"], format!("ñ{second}"));
            let start = word["start"].as_f64().unwrap();
            assert!((start - second as f64).abs() < 0.02, "{word}");
            assert!(word["end"].as_f64().unwrap() <= 129.5);
        }
        // The engine cannot open absolute paths with accents.
        let arguments = bench.arguments(PARAKEET);
        let job = format!("../../jobs/{id}/window-0.wav");
        assert!(arguments.contains(&job), "{arguments:?}");
        assert!(arguments.contains(&format!("--encoder={}", models::PARAKEET_ENCODER)));
        bench.studio.shutdown.cancel();
    }

    #[tokio::test]
    async fn parakeet_tries_again_the_windows_that_it_skipped() {
        let bench = Bench::new().await;
        // A long window is divided and a short one receives silence. The words of the first
        // attempt stay even if the second one does not recognize them.
        for (seconds, order) in [(17, "long"), (3, "shy"), (17, "partial")] {
            bench.order("ffmpeg", &seconds.to_string());
            bench.order(PARAKEET, order);
            let id = bench.start(json!({"model":"parakeet"})).await;
            let view = bench.finish(&id).await;
            let captions = view["result"].as_array().unwrap().iter();
            let words: Vec<_> = captions
                .flat_map(|caption| caption["words"].as_array().unwrap())
                .collect();
            assert_eq!(words.len(), seconds, "{view}");
            for (second, word) in words.iter().enumerate() {
                assert_eq!(word["text"], format!("ñ{second}"));
                assert!((word["start"].as_f64().unwrap() - second as f64).abs() < 0.02);
            }
        }
        bench.studio.shutdown.cancel();
    }

    #[tokio::test]
    async fn parakeet_refuses_a_language_and_accepts_silence() {
        let bench = Bench::new().await;
        for language in [json!("es"), json!("otro"), json!(1)] {
            let body = json!({"model":"parakeet","language":language});
            let (status, answer) = bench.transcribe("demo", body).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{language}");
            let message = answer["error"].as_str().unwrap();
            assert!(message.contains("idioma automáticamente"));
        }
        assert!(!bench.engine("ffmpeg").with_extension("args").exists());
        bench.order("ffmpeg", "silence");
        for body in [
            json!({"model":"parakeet"}),
            json!({"model":"parakeet","language":null}),
        ] {
            let id = bench.start(body).await;
            let view = bench.finish(&id).await;
            assert_eq!(
                (&view["state"], &view["result"]),
                (&json!("done"), &json!([]))
            );
        }
        let uri = "/api/models/parakeet";
        assert_eq!(bench.send("DELETE", uri, json!({})).await.0, StatusCode::OK);
        let body = json!({"model":"parakeet"});
        let (status, _) = bench.transcribe("demo", body).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        bench.studio.shutdown.cancel();
    }

    #[tokio::test]
    async fn parakeet_ends_with_its_job_and_failures_change_nothing() {
        let bench = Bench::new().await;
        let editor = "/api/projects/demo/editor";
        let before = bench.send("GET", editor, json!({})).await.1;
        let body = json!({"model":"parakeet"});
        for (order, reason) in [
            ("fail", "(sin memoria)"),
            ("corrupt", "no válida"),
            ("uneven", "no válida"),
            ("mute", "no válida"),
        ] {
            bench.order(PARAKEET, order);
            let id = bench.start(body.clone()).await;
            let view = bench.finish(&id).await;
            assert_eq!(view["state"], "failed", "{order}");
            let message = view["error"].as_str().unwrap();
            assert!(message.contains(reason), "{message}");
            assert!(message.contains("Whisper Base") && !message.contains("Config("));
        }
        bench.order(PARAKEET, "wait");
        let started = bench.engine(PARAKEET).with_extension("args");
        std::fs::remove_file(&started).unwrap();
        let id = bench.start(body.clone()).await;
        until(|| started.exists()).await;
        let uri = "/api/models/parakeet";
        let refused = bench.send("DELETE", uri, json!({})).await.0;
        assert_eq!(refused, StatusCode::CONFLICT);
        bench
            .send("DELETE", &format!("/api/jobs/{id}"), json!({}))
            .await;
        assert_eq!(bench.finish(&id).await["state"], "cancelled");
        bench.assert_ended(PARAKEET);
        // The date of the program changed, so this use checks it again.
        std::fs::remove_file(&started).unwrap();
        let id = bench.start(body).await;
        until(|| started.exists()).await;
        assert_eq!(bench.send("GET", editor, json!({})).await.1, before);
        bench.studio.stop().await;
        assert_eq!(bench.finish(&id).await["state"], "cancelled");
        bench.assert_ended(PARAKEET);
    }
}
