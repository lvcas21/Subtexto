use super::*;
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

const LOCAL: &[&str] = &["127.0.0.1"];

/// How the local site answers each request; the last answer repeats.
#[derive(Clone)]
enum Answer {
    Whole(Vec<u8>),
    /// Announces everything, sends half and closes.
    Cut(Vec<u8>),
    /// Announces everything, sends half and stays silent.
    Stalled(Vec<u8>),
    /// Does not announce its length.
    Unsized(Vec<u8>),
    Redirect(String),
    Status(u16),
}

struct Site {
    origin: String,
    requests: Arc<Mutex<Vec<String>>>,
}

async fn site(answers: Vec<Answer>) -> Site {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let requests = Arc::new(Mutex::new(Vec::new()));
    let (served, log) = (AtomicUsize::new(0), requests.clone());
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut request = vec![0; 4096];
            let read = stream.read(&mut request).await.unwrap_or(0);
            log.lock()
                .unwrap()
                .push(String::from_utf8_lossy(&request[..read]).into_owned());
            let index = served.fetch_add(1, Ordering::SeqCst).min(answers.len() - 1);
            let answer = answers[index].clone();
            tokio::spawn(async move {
                let length = |body: &[u8]| {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    )
                };
                let (head, body, silent) = match answer {
                    Answer::Whole(body) => (length(&body), body, false),
                    Answer::Cut(body) => (length(&body), body[..body.len() / 2].to_vec(), false),
                    Answer::Stalled(body) => (length(&body), body[..body.len() / 2].to_vec(), true),
                    Answer::Unsized(body) => ("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n".into(), body, false),
                    Answer::Redirect(to) => (format!("HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"), Vec::new(), false),
                    Answer::Status(code) => (format!("HTTP/1.1 {code} Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"), Vec::new(), false),
                };
                let _ = stream.write_all(head.as_bytes()).await;
                let _ = stream.write_all(&body).await;
                if silent {
                    std::future::pending::<()>().await;
                }
            });
        }
    });
    Site { origin, requests }
}

fn sha256(data: &[u8]) -> &'static str {
    format!("{:x}", Sha256::digest(data)).leak()
}

fn leak<T>(value: T) -> &'static T {
    Box::leak(Box::new(value))
}

fn package(id: ModelId, version: &'static str, downloads: Vec<Download>) -> Package {
    Package {
        id,
        name: "Modelo de prueba",
        version,
        previous: &["0"],
        downloads: downloads.leak(),
        licenses: &[License {
            name: "MIT",
            url: "https://example.com",
            file: "mit.txt",
            text: "Licencia",
        }],
    }
}

fn file(site: &Site, body: &[u8]) -> Download {
    Download {
        url: format!("{}/model.bin", site.origin).leak(),
        hosts: LOCAL,
        size: body.len() as u64,
        sha256: sha256(body),
        content: Content::File(TURBO_MODEL),
    }
}

fn origin() -> Origin {
    Origin {
        https_only: false,
        idle: Duration::from_secs(5),
        free: |_| Some(u64::MAX),
        room: u64::MAX,
        gate: None,
    }
}

struct Setup {
    temp: tempfile::TempDir,
    catalog: &'static [Package],
}

impl Setup {
    fn new(package: Package) -> Self {
        Self {
            temp: tempfile::tempdir().unwrap(),
            catalog: vec![package].leak(),
        }
    }

    /// Opening again behaves like restarting the application.
    fn open_with(&self, origin: Origin) -> Arc<Models> {
        Models::with_catalog(
            self.root(),
            self.temp.path(),
            CancellationToken::new(),
            self.catalog,
            origin,
        )
        .unwrap()
    }

    fn open(&self) -> Arc<Models> {
        self.open_with(origin())
    }

    fn root(&self) -> PathBuf {
        self.temp.path().join("models")
    }

    fn model(&self) -> PathBuf {
        self.root().join(self.catalog[0].folder()).join(TURBO_MODEL)
    }

    fn folders(&self) -> Vec<String> {
        fs::read_dir(self.root())
            .unwrap()
            .flatten()
            .filter(|entry| entry.path().is_dir())
            .map(|entry| entry.file_name().into_string().unwrap())
            .collect()
    }
}

/// Turbo with this content and Parakeet with this program already installed, for the
/// tests of other modules.
pub(crate) fn installed_models(
    engine: &Path,
    root: PathBuf,
    runtime: &Path,
    shutdown: CancellationToken,
) -> Arc<Models> {
    let body = b"modelo";
    let turbo = package(
        ModelId::Turbo,
        "1",
        vec![Download {
            url: "",
            hosts: LOCAL,
            size: body.len() as u64,
            sha256: sha256(body),
            content: Content::File(TURBO_MODEL),
        }],
    );
    let folder = root.join(turbo.folder());
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(TURBO_MODEL), body).unwrap();
    fs::write(folder.join(INSTALLED_MARK), turbo.folder()).unwrap();
    let body = fs::read(engine).unwrap();
    let parakeet = package(
        ModelId::Parakeet,
        "1",
        vec![Download {
            url: "",
            hosts: LOCAL,
            size: body.len() as u64,
            sha256: sha256(&body),
            content: Content::File(PARAKEET_ENGINE),
        }],
    );
    let folder = root.join(parakeet.folder());
    fs::create_dir_all(folder.join("engine")).unwrap();
    fs::copy(engine, folder.join(PARAKEET_ENGINE)).unwrap();
    fs::write(folder.join(INSTALLED_MARK), parakeet.folder()).unwrap();
    let catalog = vec![turbo, parakeet].leak();
    Models::with_catalog(root, runtime, shutdown, catalog, origin()).unwrap()
}

/// Makes every check of a package wait until the result is called.
pub(crate) fn hold_checks(models: &Arc<Models>) -> impl FnOnce() {
    let (started, release) = (std::sync::mpsc::channel(), std::sync::mpsc::channel::<()>());
    let slow = std::thread::spawn({
        let models = models.clone();
        move || {
            let _checking = models.checking.lock().unwrap();
            started.0.send(()).unwrap();
            release.1.recv().unwrap();
        }
    });
    started.1.recv().unwrap();
    move || {
        release.0.send(()).unwrap();
        slow.join().unwrap();
    }
}

async fn view(models: &Arc<Models>, id: ModelId) -> ModelView {
    let views = models.view().await.unwrap().models;
    views.into_iter().find(|view| view.id == id).unwrap()
}

async fn until(
    models: &Arc<Models>,
    id: ModelId,
    accept: impl Fn(&ModelView) -> bool,
) -> ModelView {
    for _ in 0..1000 {
        let view = view(models, id).await;
        if accept(&view) {
            return view;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("state was not reached: {:?}", view(models, id).await);
}

async fn settle(models: &Arc<Models>, id: ModelId) -> ModelView {
    until(models, id, |view| {
        ["installed", "available", "damaged"].contains(&view.state)
    })
    .await
}

/// Downloads once and returns how it ended.
async fn attempt(models: &Arc<Models>, id: ModelId) -> ModelView {
    models.start(id).await.unwrap();
    settle(models, id).await
}

fn tar_entry(archive: &mut Vec<u8>, name: &str, kind: tar::EntryType, body: &[u8]) {
    let mut header = tar::Header::new_ustar();
    // Written directly: the library refuses to create the names tested here.
    header.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
    header.set_entry_type(kind);
    header.set_size(body.len() as u64);
    header.set_mode(0o644);
    if kind == tar::EntryType::Symlink {
        header.set_link_name("target").unwrap();
    }
    header.set_cksum();
    archive.extend_from_slice(header.as_bytes());
    archive.extend_from_slice(body);
    archive.resize(archive.len().next_multiple_of(512), 0);
}

fn bzip(mut archive: Vec<u8>) -> Vec<u8> {
    archive.resize(archive.len() + 1024, 0);
    let mut encoder = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::fast());
    io::Write::write_all(&mut encoder, &archive).unwrap();
    encoder.finish().unwrap()
}

const FILE: tar::EntryType = tar::EntryType::Regular;

fn good_archive() -> Vec<u8> {
    let mut archive = Vec::new();
    tar_entry(&mut archive, "p/", tar::EntryType::Directory, b"");
    tar_entry(&mut archive, "p/engine.exe", FILE, b"motor");
    tar_entry(&mut archive, "p/unused.txt", FILE, b"sin usar");
    tar_entry(&mut archive, "p/tokens.txt", FILE, b"tokens");
    archive
}

fn tar_package(site: &Site, body: &[u8]) -> Package {
    package(
        ModelId::Parakeet,
        "1",
        vec![Download {
            content: Content::TarBz2 {
                unpacked_limit: 20_000,
                members: vec![
                    Member {
                        source: "p/engine.exe",
                        target: PARAKEET_ENGINE,
                        size: 5,
                        sha256: sha256(b"motor"),
                    },
                    Member {
                        source: "p/tokens.txt",
                        target: PARAKEET_TOKENS,
                        size: 6,
                        sha256: sha256(b"tokens"),
                    },
                ]
                .leak(),
            },
            ..file(site, body)
        }],
    )
}

#[test]
fn the_catalogue_is_pinned_and_consistent() {
    for package in CATALOG {
        assert!(archive_safe(&package.folder()));
        assert!(!package.licenses.is_empty());
        for download in package.downloads {
            assert!(download.url.starts_with("https://"));
            assert_eq!(download.sha256.len(), 64);
        }
        for file in package.files() {
            assert!(file.name.split('/').all(archive_safe), "{}", file.name);
            assert!(file.size > 0 && file.sha256.len() == 64, "{}", file.name);
        }
        for license in package.licenses {
            assert!(license.text.len() > 100, "{}", license.name);
        }
    }
    let bytes = |index: usize| CATALOG[index].download_bytes();
    assert_eq!((bytes(0), bytes(1)), (574_041_195, 520_568_106));
    assert!(Origin::official().https_only);
}

/// Libraries linked into the engine according to its build files (docs/MODELS.md).
#[test]
fn the_engine_keeps_the_notices_of_its_libraries() {
    let parakeet = CATALOG.iter().find(|p| p.id == ModelId::Parakeet).unwrap();
    let texts: String = parakeet.licenses.iter().map(|l| l.text).collect();
    for notice in [
        "Public Software Group e. V.",
        "1991-2007 Unicode, Inc.",
        "Mark Borgerding",
        "Niels Lohmann",
        "Christoph Dalitz",
        "Susumu Yata",
        "Jakob Progsch",
        "LLVM Team",
        "Copyright 2005-2026 Google LLC.",
        "Mozilla Public License Version 2.0",
        "eigen-5.0.1.tar.gz",
        "kaldi-native-fbank 1.23.3",
        "kaldi-decoder 0.6.5",
        "kaldi-hmm-gmm 1.4.0",
        "kaldi_native_io 1.23.2",
        "kaldifst 1.9.2",
        "simple-sentencepiece 0.7",
    ] {
        assert!(texts.contains(notice), "{notice}");
    }
}

fn archive_safe(name: &str) -> bool {
    !name.is_empty() && !name.contains([':', '\\', '/']) && name != ".."
}

#[tokio::test]
async fn installs_reports_and_survives_a_restart() {
    let body = vec![7; 3_000_000];
    let site = site(vec![Answer::Whole(body.clone())]).await;
    let setup = Setup::new(package(ModelId::Turbo, "2", vec![file(&site, &body)]));
    // A version from an earlier application, replaced by the new one.
    let old = setup.root().join("turbo-0");
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join(TURBO_MODEL), "antiguo").unwrap();
    fs::write(old.join(INSTALLED_MARK), "turbo-0").unwrap();
    let foreign = setup.root().join("turbo-respaldo").join("notas.txt");
    fs::create_dir_all(foreign.parent().unwrap()).unwrap();
    fs::write(&foreign, "notas").unwrap();
    let models = setup.open();
    let before = view(&models, ModelId::Turbo).await;
    assert_eq!((before.state, before.installed_bytes), ("available", 14));

    let after = attempt(&models, ModelId::Turbo).await;
    assert_eq!((after.state, after.error), ("installed", None));
    assert_eq!(after.downloaded_bytes, 3_000_000);
    assert_eq!(after.installed_bytes, 3_000_015);
    assert_eq!(fs::read(setup.model()).unwrap(), body);
    assert_eq!(setup.folders(), ["turbo-2", "turbo-respaldo"]);
    let again = models.start(ModelId::Turbo).await.unwrap_err();
    assert_eq!(again.reason, Refusal::Busy);
    assert!(!models.cancel(ModelId::Turbo));

    let request = site.requests.lock().unwrap()[0].to_lowercase();
    assert!(request.starts_with("get /model.bin http/1.1\r\n"));
    let mut headers: Vec<_> = request
        .lines()
        .skip(1)
        .filter_map(|line| Some(line.split_once(':')?.0))
        .collect();
    headers.sort_unstable();
    assert_eq!(headers, ["accept", "host", "user-agent"]);
    assert!(request.contains("user-agent: model-downloader"));

    let models = setup.open();
    assert_eq!(view(&models, ModelId::Turbo).await.state, "installed");
    assert_eq!(site.requests.lock().unwrap().len(), 1);
    models.remove(ModelId::Turbo).await.unwrap();
    assert_eq!(setup.folders(), ["turbo-respaldo"]);
    assert_eq!(fs::read(foreign).unwrap(), b"notas");
}

#[tokio::test]
async fn failed_downloads_leave_nothing_and_can_be_retried() {
    let body = vec![7; 200_000];
    let other = vec![8; 200_000];
    let long = vec![7; 200_001];
    for (answer, message) in [
        (Answer::Cut(body.clone()), "se interrumpió"),
        (Answer::Whole(other), "no coincide con el original"),
        (Answer::Whole(long.clone()), "tamaño esperado"),
        (Answer::Unsized(long), "tamaño esperado"),
        (Answer::Unsized(vec![7; 10]), "incompleta"),
        (Answer::Status(404), "(404)"),
    ] {
        let site = site(vec![answer, Answer::Whole(body.clone())]).await;
        let setup = Setup::new(package(ModelId::Turbo, "1", vec![file(&site, &body)]));
        let models = setup.open();
        let failed = attempt(&models, ModelId::Turbo).await;
        assert_eq!(failed.state, "available");
        let error = failed.error.unwrap();
        assert!(error.contains(message), "{message}: {error}");
        assert!(setup.folders().is_empty());
        assert!(models
            .acquire(ModelId::Turbo, &CancellationToken::new())
            .await
            .is_err());

        let retried = attempt(&models, ModelId::Turbo).await;
        assert_eq!((retried.state, retried.error), ("installed", None));
        assert_eq!(retried.downloaded_bytes, 200_000);
    }
}

#[tokio::test]
async fn a_silent_connection_expires() {
    let body = vec![7; 1000];
    let site = site(vec![Answer::Stalled(body.clone())]).await;
    let setup = Setup::new(package(ModelId::Turbo, "1", vec![file(&site, &body)]));
    let models = setup.open_with(Origin {
        idle: Duration::from_millis(200),
        ..origin()
    });
    let error = attempt(&models, ModelId::Turbo).await.error.unwrap();
    assert!(error.contains("dejó de recibir datos"), "{error}");
}

#[tokio::test]
async fn redirects_only_reach_listed_hosts() {
    let body = vec![7; 1000];
    let content = site(vec![Answer::Whole(body.clone())]).await;
    let port = content.origin.rsplit(':').next().unwrap();
    for (host, state) in [("127.0.0.1", "installed"), ("localhost", "available")] {
        let site = site(vec![Answer::Redirect(format!("http://{host}:{port}/x"))]).await;
        let setup = Setup::new(package(ModelId::Turbo, "1", vec![file(&site, &body)]));
        let result = attempt(&setup.open(), ModelId::Turbo).await;
        assert_eq!(result.state, state);
        if let Some(error) = result.error {
            assert!(error.contains("sitios autorizados"), "{error}");
        }
    }
    assert_eq!(content.requests.lock().unwrap().len(), 1);
    // The published configuration refuses plain HTTP, even to a listed host.
    let setup = Setup::new(package(ModelId::Turbo, "1", vec![file(&content, &body)]));
    let models = setup.open_with(Origin {
        free: |_| None,
        ..Origin::official()
    });
    let error = attempt(&models, ModelId::Turbo).await.error.unwrap();
    assert!(error.contains("no está autorizado"), "{error}");
}

#[tokio::test]
async fn cancels_once_and_starts_again_from_zero() {
    let body = vec![7; 200_000];
    let site = site(vec![
        Answer::Stalled(body.clone()),
        Answer::Whole(body.clone()),
    ])
    .await;
    let setup = Setup::new(package(ModelId::Turbo, "1", vec![file(&site, &body)]));
    let models = setup.open();
    let (first, second) = tokio::join!(models.start(ModelId::Turbo), models.start(ModelId::Turbo));
    assert_eq!(first.is_ok() as u8 + second.is_ok() as u8, 1);
    until(&models, ModelId::Turbo, |v| v.downloaded_bytes == 100_000).await;
    let update = models.pause().await.err().unwrap().to_string();
    assert!(update.contains("cancela la descarga"));
    let removal = models.remove(ModelId::Turbo).await.unwrap_err();
    assert_eq!(removal.reason, Refusal::Busy);

    assert!(models.cancel(ModelId::Turbo));
    let cancelled = settle(&models, ModelId::Turbo).await;
    assert_eq!((cancelled.state, cancelled.error), ("available", None));
    assert!(setup.folders().is_empty());
    assert!(!models.cancel(ModelId::Turbo));

    let retried = attempt(&models, ModelId::Turbo).await;
    assert_eq!(retried.state, "installed");
    assert_eq!(retried.downloaded_bytes, 200_000);
}

#[tokio::test]
async fn activation_and_cancellation_exclude_each_other() {
    let site = site(vec![Answer::Status(404)]).await;
    let setup = Setup::new(package(ModelId::Turbo, "1", vec![file(&site, b"modelo")]));
    let models = setup.open();
    let content = setup.root().join("contenido");
    let reserve = || {
        models
            .state()
            .reserve(ModelId::Turbo, Phase::Extracting)
            .unwrap();
        fs::create_dir(&content).unwrap();
        fs::write(content.join(TURBO_MODEL), "modelo").unwrap();
        models.state().entry(ModelId::Turbo).cancel.clone()
    };
    let cancel = reserve();
    assert!(models.cancel(ModelId::Turbo));
    let error = models.activate(&setup.catalog[0], &content, &cancel);
    assert!(error.unwrap_err().is::<Cancelled>());
    assert!(!setup.model().exists());

    fs::remove_dir_all(&content).unwrap();
    *models.state() = State::default();
    let cancel = reserve();
    models
        .activate(&setup.catalog[0], &content, &cancel)
        .unwrap();
    assert!(!models.cancel(ModelId::Turbo));
    assert!(!cancel.is_cancelled());
    assert!(setup.model().exists());
}

#[tokio::test]
async fn extracts_only_the_listed_files() {
    let body = bzip(good_archive());
    let site = site(vec![Answer::Whole(body.clone())]).await;
    let setup = Setup::new(tar_package(&site, &body));
    let models = setup.open();
    let view = attempt(&models, ModelId::Parakeet).await;
    assert_eq!((view.state, view.error), ("installed", None));
    assert_eq!((view.unpacked_bytes, view.unpack_bytes), (11, 11));
    assert_eq!(view.installed_bytes, 11 + 8 + 10);
    let lease = models
        .acquire(ModelId::Parakeet, &CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(fs::read(lease.path(PARAKEET_ENGINE)).unwrap(), b"motor");
    assert_eq!(fs::read(lease.path(PARAKEET_TOKENS)).unwrap(), b"tokens");
    assert_eq!(
        fs::read(lease.path("licenses/mit.txt")).unwrap(),
        b"Licencia"
    );
    assert!(!lease.path("unused.txt").exists());
}

#[tokio::test]
async fn hostile_or_incomplete_archives_are_never_installed() {
    let with = |name: &str, kind, body: &[u8]| {
        let mut archive = good_archive();
        tar_entry(&mut archive, name, kind, body);
        bzip(archive)
    };
    let mut missing = Vec::new();
    tar_entry(&mut missing, "p/engine.exe", FILE, b"motor");
    let mut wrong_size = Vec::new();
    tar_entry(&mut wrong_size, "p/engine.exe", FILE, b"motores");
    let mut truncated = bzip(good_archive());
    truncated.truncate(truncated.len() / 2);
    for (body, message) in [
        (with("../fuera.txt", FILE, b"x"), "ruta no permitida"),
        (with("/fuera.txt", FILE, b"x"), "ruta no permitida"),
        (with("C:/fuera.txt", FILE, b"x"), "ruta no permitida"),
        (with("p\\..\\fuera.txt", FILE, b"x"), "ruta no permitida"),
        (with("p/nul.txt", FILE, b"x"), "ruta no permitida"),
        (with("p/Tokens.txt", FILE, b"tokens"), "duplicados"),
        (with("p/link", tar::EntryType::Symlink, b""), "enlace"),
        (with("p/link", tar::EntryType::Link, b""), "enlace"),
        (with("p/huge", FILE, &[0; 30_000]), "más de lo previsto"),
        (bzip(missing), "faltan archivos"),
        (bzip(wrong_size), "tamaño esperado"),
        (truncated, "No se pudo preparar el paquete"),
        (
            b"no es un archivo comprimido".to_vec(),
            "No se pudo preparar el paquete",
        ),
    ] {
        let site = site(vec![Answer::Whole(body.clone())]).await;
        let setup = Setup::new(tar_package(&site, &body));
        let models = setup.open();
        let view = attempt(&models, ModelId::Parakeet).await;
        assert_eq!(view.state, "available", "{message}");
        let error = view.error.unwrap();
        assert!(error.contains(message), "{message}: {error}");
        assert!(setup.folders().is_empty(), "{message}");
        assert!(!setup.temp.path().join("fuera.txt").exists());
        assert!(!setup.root().join("fuera.txt").exists());
    }
}

#[tokio::test]
async fn cancels_while_extracting() {
    let mut archive = good_archive();
    tar_entry(&mut archive, "p/more", FILE, &[1; 15_000]);
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("a.tar.bz2");
    fs::write(&path, bzip(archive)).unwrap();
    let cancel = CancellationToken::new();
    let members = &[Member {
        source: "p/engine.exe",
        target: "engine.exe",
        size: 5,
        sha256: "",
    }];
    let result = archive::extract(
        &path,
        &temp.path().join("x"),
        members,
        1 << 20,
        &cancel,
        |_| cancel.cancel(),
    );
    assert!(result.is_err());
}

#[tokio::test]
async fn requires_free_space_and_reports_a_full_disk() {
    let body = vec![7; 3_000_000];
    let site = site(vec![Answer::Whole(body.clone())]).await;
    let setup = Setup::new(package(ModelId::Turbo, "1", vec![file(&site, &body)]));
    let models = setup.open_with(Origin {
        free: |_| Some(50_000_000),
        ..origin()
    });
    let refused = models.start(ModelId::Turbo).await.unwrap_err();
    assert_eq!(refused.reason, Refusal::NoSpace);
    assert!(refused.message.contains("103 MB") && refused.message.contains("50 MB"));
    assert_eq!(view(&models, ModelId::Turbo).await.state, "available");
    assert!(site.requests.lock().unwrap().is_empty());

    let models = setup.open_with(Origin {
        room: 1_500_000,
        ..origin()
    });
    let full = attempt(&models, ModelId::Turbo).await;
    assert_eq!(full.state, "available");
    assert!(full.error.unwrap().contains("El disco se llenó"));
    assert!(setup.folders().is_empty());
    #[cfg(windows)]
    {
        let error = anyhow::Error::from(io::Error::from_raw_os_error(112));
        assert!(describe(&error).contains("El disco se llenó"));
        assert!(free_bytes(setup.temp.path()).unwrap() > 0);
    }
}

#[tokio::test]
async fn startup_removes_only_its_own_leftovers() {
    let site = site(vec![Answer::Status(404)]).await;
    let setup = Setup::new(package(ModelId::Turbo, "1", vec![file(&site, b"modelo")]));
    let id = Uuid::new_v4();
    let own = [
        format!(".partial-turbo-{id}"),
        format!(".removed-turbo-{id}"),
    ];
    // The second one has the exact name of a leftover, but not its mark.
    let foreign = [
        ".partial-turbo-notas".to_owned(),
        format!(".removed-turbo-{}", Uuid::new_v4()),
        format!(".partial-otro-{id}"),
        "mis modelos".into(),
        "turbo-1".into(),
    ];
    for name in own.iter().chain(&foreign) {
        fs::create_dir_all(setup.root().join(name)).unwrap();
        fs::write(setup.root().join(name).join("0.download"), "x").unwrap();
    }
    for name in &own {
        fs::write(setup.root().join(name).join(MARK), "").unwrap();
    }
    fs::write(setup.root().join("turbo-1").join(INSTALLED_MARK), "turbo-1").unwrap();
    let models = setup.open();
    let mut left = setup.folders();
    left.sort_unstable();
    let mut expected = foreign.to_vec();
    expected.sort_unstable();
    assert_eq!(left, expected);
    // An incomplete folder is never usable, and removing it recovers the space.
    assert_eq!(view(&models, ModelId::Turbo).await.state, "damaged");
    assert!(models
        .acquire(ModelId::Turbo, &CancellationToken::new())
        .await
        .is_err());
    models.remove(ModelId::Turbo).await.unwrap();
    assert_eq!(view(&models, ModelId::Turbo).await.state, "available");
}

#[tokio::test]
async fn a_model_in_use_stays_until_every_lease_ends() {
    let body = b"modelo".to_vec();
    let site = site(vec![Answer::Whole(body.clone())]).await;
    let setup = Setup::new(package(ModelId::Turbo, "1", vec![file(&site, &body)]));
    let models = setup.open();
    let missing = models
        .acquire(ModelId::Turbo, &CancellationToken::new())
        .await
        .err()
        .unwrap();
    assert_eq!(missing.reason, Refusal::Missing);
    let missing = models.remove(ModelId::Turbo).await.unwrap_err();
    assert_eq!(missing.reason, Refusal::Missing);
    attempt(&models, ModelId::Turbo).await;

    let first = models
        .acquire(ModelId::Turbo, &CancellationToken::new())
        .await
        .unwrap();
    let second = models
        .acquire(ModelId::Turbo, &CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(first.id(), ModelId::Turbo);
    drop(first);
    assert!(view(&models, ModelId::Turbo).await.in_use);
    let refused = models.remove(ModelId::Turbo).await.unwrap_err();
    assert_eq!(refused.reason, Refusal::Busy);
    assert_eq!(fs::read(second.path(TURBO_MODEL)).unwrap(), body);
    drop(second);
    models.remove(ModelId::Turbo).await.unwrap();
    assert!(setup.folders().is_empty());
}

#[tokio::test]
async fn altered_files_of_the_same_size_are_never_used_and_can_be_replaced() {
    let body = b"modelo".to_vec();
    let site = site(vec![Answer::Whole(body.clone())]).await;
    let setup = Setup::new(package(ModelId::Turbo, "1", vec![file(&site, &body)]));
    let models = setup.open();
    attempt(&models, ModelId::Turbo).await;
    drop(
        models
            .acquire(ModelId::Turbo, &CancellationToken::new())
            .await
            .unwrap(),
    );

    let change = |content: &str, date: SystemTime| {
        fs::write(setup.model(), content).unwrap();
        let file = fs::OpenOptions::new()
            .write(true)
            .open(setup.model())
            .unwrap();
        file.set_modified(date).unwrap();
    };
    let checked = fs::metadata(setup.model()).unwrap().modified().unwrap();
    // The same date proves that a later use does not read the file again.
    change("MODELO", checked);
    drop(
        models
            .acquire(ModelId::Turbo, &CancellationToken::new())
            .await
            .unwrap(),
    );
    change("MODELO", checked + Duration::from_secs(5));
    let refused = models
        .acquire(ModelId::Turbo, &CancellationToken::new())
        .await
        .err()
        .unwrap();
    assert_eq!(refused.reason, Refusal::Missing);
    assert!(refused.message.contains("dañado"));
    let damaged = view(&models, ModelId::Turbo).await;
    assert_eq!((damaged.state, damaged.in_use), ("damaged", false));
    assert_eq!(attempt(&models, ModelId::Turbo).await.state, "installed");
    drop(
        models
            .acquire(ModelId::Turbo, &CancellationToken::new())
            .await
            .unwrap(),
    );

    // Altered between two runs: neither a use nor a new download trusts it.
    change("MODELO", checked);
    let models = setup.open();
    assert!(models
        .acquire(ModelId::Turbo, &CancellationToken::new())
        .await
        .is_err());
    let models = setup.open();
    assert_eq!(attempt(&models, ModelId::Turbo).await.state, "installed");
    assert_eq!(fs::read(setup.model()).unwrap(), body);
}

/// Neither its name nor the mark of temporary folders makes a folder ours.
#[tokio::test]
async fn a_foreign_folder_with_the_package_name_is_explained_and_kept() {
    let body = b"modelo".to_vec();
    let site = site(vec![Answer::Whole(body.clone())]).await;
    let setup = Setup::new(package(ModelId::Turbo, "1", vec![file(&site, &body)]));
    let folder = setup.root().join("turbo-1");
    for (name, content) in [
        (TURBO_MODEL, "modelo"),
        ("notas.txt", "notas"),
        (MARK, ""),
        (INSTALLED_MARK, "turbo-0"),
    ] {
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(name), content).unwrap();
    }
    let models = setup.open();
    refuses_foreign_folder(&models).await;
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 4);
    assert!(site.requests.lock().unwrap().is_empty());
    fs::rename(&folder, setup.temp.path().join("movida")).unwrap();
    let installed = attempt(&models, ModelId::Turbo).await;
    assert_eq!((installed.state, installed.error), ("installed", None));
}

async fn refuses_foreign_folder(models: &Arc<Models>) {
    let found = view(models, ModelId::Turbo).await;
    assert_eq!((found.state, found.installed_bytes), ("available", 0));
    for message in [
        found.error,
        models.start(ModelId::Turbo).await.err().map(|e| e.message),
        models.remove(ModelId::Turbo).await.err().map(|e| e.message),
        models
            .acquire(ModelId::Turbo, &CancellationToken::new())
            .await
            .err()
            .map(|e| e.message),
    ] {
        let message = message.unwrap();
        assert!(message.contains("turbo-1. Muévela"), "{message}");
    }
}

#[cfg(windows)]
#[tokio::test]
async fn junctions_are_never_followed() {
    let site = site(vec![Answer::Status(404)]).await;
    let setup = Setup::new(package(ModelId::Turbo, "1", vec![file(&site, b"modelo")]));
    let outside = setup.temp.path().join("fuera");
    fs::create_dir_all(setup.root()).unwrap();
    fs::create_dir(&outside).unwrap();
    // Even with every mark inside, a junction leads to files of someone else.
    for (name, content) in [
        (TURBO_MODEL, "modelo"),
        (MARK, ""),
        (INSTALLED_MARK, "turbo-1"),
    ] {
        fs::write(outside.join(name), content).unwrap();
    }
    let id = Uuid::new_v4();
    let links = [
        "turbo-1".to_owned(),
        format!(".partial-turbo-{id}"),
        format!(".removed-turbo-{id}"),
    ];
    for link in &links {
        let created = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([&setup.root().join(link), &outside])
            .output()
            .unwrap();
        assert!(created.status.success(), "{created:?}");
    }
    let models = setup.open();
    refuses_foreign_folder(&models).await;
    remove_folder(&setup.root().join(&links[1]));
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 3);
    for link in &links {
        assert!(fs::symlink_metadata(setup.root().join(link)).is_ok());
    }
}

#[tokio::test]
async fn checking_a_package_does_not_block_the_rest() {
    let body = b"modelo".to_vec();
    let site = site(vec![Answer::Whole(body.clone())]).await;
    let setup = Setup::new(package(ModelId::Turbo, "1", vec![file(&site, &body)]));
    let (allow, gate) = std::sync::mpsc::channel();
    let models = setup.open_with(Origin {
        gate: Some(Mutex::new(gate)),
        ..origin()
    });
    attempt(&models, ModelId::Turbo).await;
    let use_it = || {
        let models = models.clone();
        tokio::spawn(async move {
            models
                .acquire(ModelId::Turbo, &CancellationToken::new())
                .await
        })
    };
    let first = use_it();
    until(&models, ModelId::Turbo, |view| view.state == "verifying").await;
    let refused = models.remove(ModelId::Turbo).await.unwrap_err();
    assert_eq!(refused.reason, Refusal::Busy);

    // A change makes the second one check again after the first one ends.
    let second = use_it();
    while models.state().entry(ModelId::Turbo).uses < 2 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    fs::OpenOptions::new()
        .write(true)
        .open(setup.model())
        .unwrap()
        .set_modified(SystemTime::now() + Duration::from_secs(5))
        .unwrap();
    allow.send(()).unwrap();
    assert!(first.await.unwrap().is_err());
    until(&models, ModelId::Turbo, |view| view.state == "verifying").await;
    assert!(!second.is_finished());
    allow.send(()).unwrap();
    let lease = second.await.unwrap().unwrap();
    let used = view(&models, ModelId::Turbo).await;
    assert_eq!((used.state, used.in_use), ("installed", true));
    drop(lease);
}

#[tokio::test]
async fn a_cancelled_check_frees_the_model_and_decides_nothing() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("models");
    let any = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"));
    let models = installed_models(any, root, temp.path(), CancellationToken::new());
    let cancel = CancellationToken::new();
    cancel.cancel();
    assert!(models.acquire(ModelId::Turbo, &cancel).await.is_err());
    let after = view(&models, ModelId::Turbo).await;
    assert_eq!((after.state, after.in_use), ("installed", false));
    let lease = models
        .acquire(ModelId::Turbo, &CancellationToken::new())
        .await;
    assert_eq!(lease.unwrap().id(), ModelId::Turbo);
}

#[tokio::test]
async fn usable_answers_without_reading_the_files() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("models");
    let any = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"));
    let models = installed_models(any, root.clone(), temp.path(), CancellationToken::new());
    let release = hold_checks(&models);
    models.usable(ModelId::Turbo).await.unwrap();
    models.usable(ModelId::Base).await.unwrap();
    release();
    // Altered, but unknown until the first use reads it.
    fs::write(root.join("turbo-1").join(TURBO_MODEL), "MODELO").unwrap();
    models.usable(ModelId::Turbo).await.unwrap();
    let refused = models
        .acquire(ModelId::Turbo, &CancellationToken::new())
        .await;
    assert!(refused.err().unwrap().message.contains("dañado"));
    let refused = models.usable(ModelId::Turbo).await.unwrap_err();
    assert!(refused.message.contains("dañado"));
    models.remove(ModelId::Turbo).await.unwrap();
    let refused = models.usable(ModelId::Turbo).await.unwrap_err();
    assert!(refused.message.contains("no está instalado"));
}

#[tokio::test]
async fn an_update_blocks_changes_until_it_ends() {
    let body = b"modelo".to_vec();
    let site = site(vec![Answer::Whole(body.clone())]).await;
    let setup = Setup::new(package(ModelId::Turbo, "1", vec![file(&site, &body)]));
    let models = setup.open();
    let pause = models.pause().await.unwrap();
    for refused in [
        models.start(ModelId::Turbo).await,
        models.remove(ModelId::Turbo).await,
    ] {
        assert_eq!(refused.unwrap_err().reason, Refusal::Busy);
    }
    drop(pause);
    assert_eq!(attempt(&models, ModelId::Turbo).await.state, "installed");
}

/// Two instances over one folder hold separate locks, like two processes.
#[cfg(windows)]
#[tokio::test]
async fn processes_sharing_the_folder_do_not_interfere() {
    let body = vec![7; 200_000];
    let site = site(vec![
        Answer::Stalled(body.clone()),
        Answer::Whole(body.clone()),
    ])
    .await;
    let setup = Setup::new(package(ModelId::Turbo, "1", vec![file(&site, &body)]));
    let first = setup.open();
    first.start(ModelId::Turbo).await.unwrap();
    until(&first, ModelId::Turbo, |v| v.downloaded_bytes == 100_000).await;
    let second = setup.open();
    assert_eq!(setup.folders().len(), 1, "the running download is kept");
    let refused = second.start(ModelId::Turbo).await.unwrap_err();
    assert_eq!(refused.message, OTHER_PROCESS);
    first.cancel(ModelId::Turbo);
    settle(&first, ModelId::Turbo).await;

    assert_eq!(attempt(&second, ModelId::Turbo).await.state, "installed");
    let lease = first
        .acquire(ModelId::Turbo, &CancellationToken::new())
        .await
        .unwrap();
    let shared = second
        .acquire(ModelId::Turbo, &CancellationToken::new())
        .await
        .unwrap();
    drop(shared);
    let refused = second.remove(ModelId::Turbo).await.unwrap_err();
    assert_eq!(refused.message, OTHER_PROCESS);
    drop(lease);

    // An update also reaches the other process, and waits for its use.
    let lease = first
        .acquire(ModelId::Turbo, &CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(second.pause().await.err().unwrap().message, OTHER_PROCESS);
    drop(lease);
    let pause = first.pause().await.unwrap();
    for refused in [
        second.remove(ModelId::Turbo).await.err(),
        second
            .acquire(ModelId::Turbo, &CancellationToken::new())
            .await
            .err(),
    ] {
        assert_eq!(refused.unwrap().message, OTHER_PROCESS);
    }
    drop(pause);
    second.remove(ModelId::Turbo).await.unwrap();
    assert_eq!(view(&first, ModelId::Turbo).await.state, "available");
}

/// A program that holds a file prevents the removal without breaking the model.
#[cfg(windows)]
#[tokio::test]
async fn files_open_elsewhere_keep_the_model_whole() {
    use std::os::windows::fs::OpenOptionsExt;
    let body = b"modelo".to_vec();
    let site = site(vec![Answer::Whole(body.clone())]).await;
    let setup = Setup::new(package(ModelId::Turbo, "1", vec![file(&site, &body)]));
    let models = setup.open();
    attempt(&models, ModelId::Turbo).await;
    let open = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(setup.model())
        .unwrap();
    let refused = models.remove(ModelId::Turbo).await.unwrap_err();
    assert_eq!(refused.reason, Refusal::Busy);
    assert_eq!(view(&models, ModelId::Turbo).await.state, "installed");
    drop(open);
    models.remove(ModelId::Turbo).await.unwrap();
}

#[tokio::test]
async fn base_is_always_available_and_cannot_change() {
    let setup = Setup::new(package(ModelId::Turbo, "1", vec![]));
    let models = setup.open();
    let base = view(&models, ModelId::Base).await;
    assert_eq!((base.state, base.included), ("installed", true));
    let lease = models
        .acquire(ModelId::Base, &CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(
        lease.path(BASE_MODEL),
        setup.temp.path().join("models").join(BASE_MODEL)
    );
    for refused in [
        models.start(ModelId::Base).await,
        models.remove(ModelId::Base).await,
    ] {
        assert_eq!(refused.unwrap_err().reason, Refusal::Busy);
    }
    assert!(!models.cancel(ModelId::Base));
}

/// Installs the published packages from files already on this computer:
/// `SUBTEXTO_PACKAGES=<folder> cargo test -p subtexto-core published -- --ignored`
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the published packages"]
async fn published_packages_install_from_local_files() {
    let folder = PathBuf::from(std::env::var_os("SUBTEXTO_PACKAGES").unwrap());
    let engine = |lease: &Lease, arguments: &[String]| {
        let output = std::process::Command::new(lease.path(PARAKEET_ENGINE))
            .args(arguments)
            .output()
            .unwrap();
        String::from_utf8_lossy(&[output.stdout, output.stderr].concat()).into_owned()
    };
    for published in CATALOG {
        let mut downloads = Vec::new();
        for download in published.downloads {
            let name = download.url.rsplit('/').next().unwrap();
            let site = site(vec![Answer::Whole(fs::read(folder.join(name)).unwrap())]).await;
            downloads.push(Download {
                url: format!("{}/{name}", site.origin).leak(),
                hosts: LOCAL,
                size: download.size,
                sha256: download.sha256,
                content: match download.content {
                    Content::File(name) => Content::File(name),
                    Content::TarBz2 {
                        unpacked_limit,
                        members,
                    } => Content::TarBz2 {
                        unpacked_limit,
                        members,
                    },
                },
            });
        }
        let setup = Setup::new(Package {
            downloads: leak(downloads),
            ..*published
        });
        let models = setup.open_with(Origin {
            free: free_bytes,
            ..origin()
        });
        let started = std::time::Instant::now();
        models.start(published.id).await.unwrap();
        for _ in 0..3000 {
            let current = view(&models, published.id).await;
            if ["installed", "available"].contains(&current.state) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let result = view(&models, published.id).await;
        println!("{:.1?} {result:#?}", started.elapsed());
        assert_eq!(result.state, "installed");
        for name in ["first", "second"] {
            let started = std::time::Instant::now();
            drop(
                models
                    .acquire(published.id, &CancellationToken::new())
                    .await
                    .unwrap(),
            );
            println!(
                "{name} use of {:?}: {:.1?}",
                published.id,
                started.elapsed()
            );
        }
        if published.id == ModelId::Parakeet {
            let lease = models
                .acquire(ModelId::Parakeet, &CancellationToken::new())
                .await
                .unwrap();
            let help = engine(&lease, &["--help".into()]);
            assert!(
                help.contains("--nemo-ctc-model") || help.contains("--encoder"),
                "{help}"
            );
            // Optional: a recording and the result expected from this engine.
            let (sample, expected) = (folder.join("sample.wav"), folder.join("sample.json"));
            if !sample.exists() || !expected.exists() {
                continue;
            }
            let option =
                |name: &str, file: &str| format!("--{name}={}", lease.path(file).display());
            let output = engine(
                &lease,
                &[
                    option("encoder", PARAKEET_ENCODER),
                    option("decoder", PARAKEET_DECODER),
                    option("joiner", PARAKEET_JOINER),
                    option("tokens", PARAKEET_TOKENS),
                    option("provider", "model/ort.config").replace("provider=", "provider=cpu:"),
                    "--model-type=nemo_transducer".into(),
                    "--num-threads=6".into(),
                    sample.display().to_string(),
                ],
            );
            let line = output.lines().find(|line| line.starts_with('{'));
            let result: serde_json::Value = serde_json::from_str(line.expect(&output)).unwrap();
            let expected: serde_json::Value =
                serde_json::from_slice(&fs::read(expected).unwrap()).unwrap();
            println!("{}", result["text"]);
            for field in ["text", "tokens"] {
                assert_eq!(result[field], expected[field], "{field}");
            }
            // As numbers: one tool writes 6.0 and another 6.
            let numbers = |value: &serde_json::Value| -> Vec<f64> {
                let values = value.as_array().unwrap().iter();
                values.map(|value| value.as_f64().unwrap()).collect()
            };
            for field in ["timestamps", "durations"] {
                assert!(!numbers(&expected[field]).is_empty());
                assert_eq!(
                    numbers(&result[field]),
                    numbers(&expected[field]),
                    "{field}"
                );
            }
        }
    }
}
