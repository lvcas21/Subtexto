//! Downloadable speech models: fixed catalogue, verified installation and use.
//!
//! Every package lives in `<storage>/models/<id>-<version>` and only appears there
//! complete, through a single rename. Work in progress and removals use sibling
//! folders whose names start with a dot. See `docs/MODELS.md`.
use anyhow::{Context, Result};
use serde::Serialize;
use std::{
    collections::HashMap,
    fmt, fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError},
    thread,
    time::{Duration, SystemTime},
};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

mod archive;
mod download;
#[cfg(test)]
pub(crate) mod tests;

/// Paths to use with [`Lease::path`].
pub const BASE_MODEL: &str = "ggml-base-q5_1.bin";
pub const TURBO_MODEL: &str = "ggml-large-v3-turbo-q5_0.bin";
pub const PARAKEET_ENGINE: &str = "engine/sherpa-onnx-offline.exe";
pub const PARAKEET_ENCODER: &str = "model/encoder.int8.onnx";
pub const PARAKEET_DECODER: &str = "model/decoder.int8.onnx";
pub const PARAKEET_JOINER: &str = "model/joiner.int8.onnx";
pub const PARAKEET_TOKENS: &str = "model/tokens.txt";

/// Room left on the disk after an installation.
const SPARE_BYTES: u64 = 100_000_000;
const PARTIAL: &str = ".partial-";
const REMOVED: &str = ".removed-";
/// Tells the folders of those operations apart from any other with a similar name.
const MARK: &str = ".subtexto";
/// Written inside a package by its installation, with the name of its folder.
const INSTALLED_MARK: &str = ".subtexto-modelo";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelId {
    Base,
    Turbo,
    Parakeet,
}

impl ModelId {
    pub fn parse(value: &str) -> Option<Self> {
        [Self::Base, Self::Turbo, Self::Parakeet]
            .into_iter()
            .find(|id| id.as_str() == value)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Base => "base",
            Self::Turbo => "turbo",
            Self::Parakeet => "parakeet",
        }
    }
}

struct Package {
    id: ModelId,
    name: &'static str,
    /// Names the installed folder: change it whenever any file changes.
    version: &'static str,
    /// Versions of earlier releases of Subtexto, whose folders are replaced.
    previous: &'static [&'static str],
    downloads: &'static [Download],
    licenses: &'static [License],
}

struct Download {
    url: &'static str,
    /// The site itself and the servers it redirects to.
    hosts: &'static [&'static str],
    size: u64,
    sha256: &'static str,
    content: Content,
}

enum Content {
    /// Installed as it is, with this name.
    File(&'static str),
    TarBz2 {
        /// Everything the archive holds, including what is not installed.
        unpacked_limit: u64,
        members: &'static [Member],
    },
}

struct Member {
    source: &'static str,
    target: &'static str,
    size: u64,
    sha256: &'static str,
}

struct InstalledFile {
    name: &'static str,
    size: u64,
    sha256: &'static str,
}

struct License {
    name: &'static str,
    url: &'static str,
    file: &'static str,
    text: &'static str,
}

const HUGGING_FACE: &[&str] = &["huggingface.co", ".huggingface.co", ".hf.co"];
const GITHUB: &[&str] = &[
    "github.com",
    "release-assets.githubusercontent.com",
    "objects.githubusercontent.com",
];

const WHISPER_LICENSES: &[License] = &[
    License {
        name: "MIT (modelo Whisper, OpenAI)",
        url: "https://github.com/openai/whisper/blob/main/LICENSE",
        file: "whisper-model.txt",
        text: include_str!("../../../resources/runtime/LICENSE-WHISPER-MODEL.txt"),
    },
    License {
        name: "MIT (whisper.cpp)",
        url: "https://github.com/ggml-org/whisper.cpp/blob/v1.8.3/LICENSE",
        file: "whisper-cpp.txt",
        text: include_str!("../../../resources/runtime/LICENSE-WHISPER-CPP.txt"),
    },
];

static CATALOG: &[Package] = &[
    Package {
        id: ModelId::Turbo,
        name: "Whisper Turbo",
        version: "5359861c-q5_0",
        previous: &[],
        downloads: &[Download {
            url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-turbo-q5_0.bin",
            hosts: HUGGING_FACE,
            size: 574_041_195,
            sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
            content: Content::File(TURBO_MODEL),
        }],
        licenses: WHISPER_LICENSES,
    },
    Package {
        id: ModelId::Parakeet,
        name: "Parakeet v3",
        version: "2.0.4-v3-int8",
        previous: &[],
        downloads: &[
            Download {
                url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-win-x64-shared-MT-Release-no-tts.tar.bz2",
                hosts: GITHUB,
                size: 32_427_158,
                sha256: "156c0bc9d11c2e487988af145b1884e52b407930e4fbe5f0ff16fb65c7a639a8",
                content: Content::TarBz2 {
                    unpacked_limit: 100_000_000,
                    members: &[
                        Member {
                            source: "sherpa-onnx-v2.0.4-win-x64-shared-MT-Release-no-tts/bin/sherpa-onnx-offline.exe",
                            target: PARAKEET_ENGINE,
                            size: 3_924_480,
 sha256: "8baf09f5c71bf8b1b9553f65b81004cc2064101b617d9bc9f134932a0f80d64d",
                        },
                        Member {
                            source: "sherpa-onnx-v2.0.4-win-x64-shared-MT-Release-no-tts/bin/onnxruntime.dll",
                            target: "engine/onnxruntime.dll",
                            size: 17_799_168,
 sha256: "7f66f939a881baf4f46a2216496798edf4a1429878b646d12674aa62f27d8a25",
                        },
                        Member {
                            source: "sherpa-onnx-v2.0.4-win-x64-shared-MT-Release-no-tts/bin/onnxruntime_providers_shared.dll",
                            target: "engine/onnxruntime_providers_shared.dll",
                            size: 104_960,
 sha256: "551d0e1fe4c227d8542314ba718d52f4379e0c7bfe729a37c59833a884e27b4d",
                        },
                    ],
                },
            },
            Download {
                url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2",
                hosts: GITHUB,
                size: 488_140_948,
                sha256: "45894326b0394a80b928be7f80dad937e94275acd0ebbd8de356c95f4d539f9d",
                content: Content::TarBz2 {
                    unpacked_limit: 700_000_000,
                    members: &[
                        Member {
                            source: "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/encoder.int8.onnx",
                            target: PARAKEET_ENCODER,
                            size: 42_455_691,
 sha256: "d3b34b1c10a55f1346d8d7d9ab20e162ecda65dc128c3eb46cc80580d5e126ec",
                        },
                        Member {
                            source: "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/encoder.int8.weights",
                            target: "model/encoder.int8.weights",
                            size: 610_897_920,
 sha256: "20ae5418d9d0a91e0ebe711d1c308dc01b63995aa7e46da42ab2b4e53106e98f",
                        },
                        Member {
                            source: "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/decoder.int8.onnx",
                            target: PARAKEET_DECODER,
                            size: 11_845_274,
 sha256: "0222a86147299d4dee90edf95b6d13827edb42ad8b7c9cf0b2582f030937c0b5",
                        },
                        Member {
                            source: "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/joiner.int8.onnx",
                            target: PARAKEET_JOINER,
                            size: 6_355_277,
 sha256: "cbd02f3696e9944970111fb439d9c3fd365a80374565f13f2b9c7007d253fc98",
                        },
                        Member {
                            source: "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/tokens.txt",
                            target: PARAKEET_TOKENS,
                            size: 93_939,
 sha256: "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d",
                        },
                        Member {
                            source: "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/ort.config",
                            target: "model/ort.config",
                            size: 43,
 sha256: "50e7833bd35c72db4196a611dfa432ad0446a7c2fa06dbaa93b6d4ae2c864b14",
                        },
                        Member {
                            source: "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/README.md",
                            target: "model/README.md",
                            size: 7_693,
 sha256: "e17f8ee93f912ce4c55258d89d2d224d2a4a1c725b0317b857aedbb5b0efa1a8",
                        },
                    ],
                },
            },
        ],
        licenses: &[
            License {
                name: "CC BY 4.0 (Parakeet, NVIDIA)",
                url: "https://creativecommons.org/licenses/by/4.0/",
                file: "cc-by-4.0.txt",
                text: include_str!("../licenses/cc-by-4.0.txt"),
            },
            License {
                name: "Atribución de Parakeet",
                url: "https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3",
                file: "parakeet-atribucion.txt",
                text: include_str!("../licenses/parakeet-atribucion.txt"),
            },
            License {
                name: "Apache 2.0 (sherpa-onnx)",
                url: "https://github.com/k2-fsa/sherpa-onnx/blob/v2.0.4/LICENSE",
                file: "sherpa-onnx.txt",
                text: include_str!("../licenses/sherpa-onnx.txt"),
            },
            License {
                name: "Avisos de terceros de sherpa-onnx",
                url: "https://github.com/k2-fsa/sherpa-onnx/tree/v2.0.4/cmake",
                file: "sherpa-onnx-third-party.txt",
                text: include_str!("../licenses/sherpa-onnx-third-party.txt"),
            },
            License {
                name: "MIT (ONNX Runtime)",
                url: "https://github.com/microsoft/onnxruntime/blob/v1.28.2/LICENSE",
                file: "onnxruntime.txt",
                text: include_str!("../licenses/onnxruntime.txt"),
            },
            License {
                name: "Avisos de terceros de ONNX Runtime",
                url: "https://github.com/microsoft/onnxruntime/blob/v1.28.2/ThirdPartyNotices.txt",
                file: "onnxruntime-third-party.txt",
                text: include_str!("../licenses/onnxruntime-third-party.txt"),
            },
        ],
    },
];

impl Package {
    fn folder(&self) -> String {
        self.folder_of(self.version)
    }

    fn folder_of(&self, version: &str) -> String {
        format!("{}-{version}", self.id.as_str())
    }

    fn files(&self) -> Vec<InstalledFile> {
        self.downloads
            .iter()
            .flat_map(|download| match download.content {
                Content::File(name) => vec![InstalledFile {
                    name,
                    size: download.size,
                    sha256: download.sha256,
                }],
                Content::TarBz2 { members, .. } => members
                    .iter()
                    .map(|member| InstalledFile {
                        name: member.target,
                        size: member.size,
                        sha256: member.sha256,
                    })
                    .collect(),
            })
            .collect()
    }

    fn download_bytes(&self) -> u64 {
        self.downloads.iter().map(|download| download.size).sum()
    }

    fn unpack_bytes(&self) -> u64 {
        self.downloads
            .iter()
            .map(|download| match download.content {
                Content::File(_) => 0,
                Content::TarBz2 { members, .. } => members.iter().map(|m| m.size).sum(),
            })
            .sum()
    }

    fn required_bytes(&self) -> u64 {
        self.download_bytes() + self.unpack_bytes() + SPARE_BYTES
    }
}

/// How downloads behave. Only tests build one different from `official`.
struct Origin {
    https_only: bool,
    /// Longest time without receiving data.
    idle: Duration,
    free: fn(&Path) -> Option<u64>,
    /// Simulates a disk that fills up after these bytes.
    #[cfg(test)]
    room: u64,
    /// Makes every check of a whole package wait for a message.
    #[cfg(test)]
    gate: Option<Mutex<std::sync::mpsc::Receiver<()>>>,
}

impl Origin {
    fn official() -> Self {
        Self {
            https_only: true,
            idle: download::IDLE,
            free: free_bytes,
            #[cfg(test)]
            room: u64::MAX,
            #[cfg(test)]
            gate: None,
        }
    }
}

#[derive(Debug)]
struct Cancelled;
impl fmt::Display for Cancelled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("La descarga se canceló.")
    }
}
impl std::error::Error for Cancelled {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Another operation, a transcription or an update prevents this one.
    Busy,
    Missing,
    NoSpace,
    Failed,
}

#[derive(Debug)]
pub struct ModelError {
    pub reason: Refusal,
    pub message: String,
}

impl ModelError {
    fn new(reason: Refusal, message: impl Into<String>) -> Self {
        Self {
            reason,
            message: message.into(),
        }
    }

    fn failed(error: &anyhow::Error) -> Self {
        Self::new(Refusal::Failed, describe(error))
    }
}
impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for ModelError {}
impl From<io::Error> for ModelError {
    fn from(error: io::Error) -> Self {
        Self::failed(&error.into())
    }
}

fn describe(error: &anyhow::Error) -> String {
    let full = error.chain().any(|cause| {
        cause
            .downcast_ref::<io::Error>()
            .is_some_and(|e| e.kind() == io::ErrorKind::StorageFull)
    });
    if full {
        "El disco se llenó durante la instalación. Libera espacio y vuelve a intentarlo.".into()
    } else if error.is::<io::Error>() {
        format!("No se pudo preparar el paquete. Vuelve a intentarlo. ({error})")
    } else {
        error.to_string()
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Phase {
    #[default]
    Idle,
    Downloading,
    Extracting,
    Activating,
    Cancelling,
    Removing,
}

/// What is in the place of an installed package.
#[derive(Clone, Copy, PartialEq)]
enum Slot {
    Free,
    Owned,
    /// Not created by an installation: never used, changed nor deleted.
    Foreign,
}

/// Result of reading a whole package, valid while its files keep these dates.
struct Check {
    dates: Vec<SystemTime>,
    intact: bool,
}

#[derive(Default)]
struct Entry {
    phase: Phase,
    check: Option<Check>,
    verifying: bool,
    cancel: CancellationToken,
    downloaded: u64,
    unpacked: u64,
    error: Option<String>,
    uses: usize,
}

#[derive(Default)]
struct State {
    entries: HashMap<ModelId, Entry>,
    paused: bool,
}

impl State {
    fn entry(&mut self, id: ModelId) -> &mut Entry {
        self.entries.entry(id).or_default()
    }

    /// Reserves the package for an operation that changes its files.
    fn reserve(&mut self, id: ModelId, phase: Phase) -> Result<(), ModelError> {
        if self.paused {
            return Err(ModelError::new(Refusal::Busy, UPDATING));
        }
        let entry = self.entry(id);
        let message = match entry.phase {
            Phase::Idle if entry.uses > 0 => IN_USE,
            Phase::Idle => {
                entry.phase = phase;
                entry.error = None;
                return Ok(());
            }
            Phase::Cancelling => "La descarga anterior se está cancelando.",
            Phase::Removing => "Este modelo se está retirando.",
            _ => "Este modelo ya se está descargando.",
        };
        Err(ModelError::new(Refusal::Busy, message))
    }
}

/// #37 adds its engine.
pub const NOT_USABLE: &str = "Parakeet todavía no se puede usar para transcribir.";
const IN_USE: &str = "Este modelo se está usando. Espera a que termine la transcripción.";
const UPDATING: &str = "Se está instalando una actualización de Subtexto.";
const OTHER_PROCESS: &str = "Otra ventana de Subtexto está usando o instalando este modelo.";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LicenseView {
    pub name: &'static str,
    pub url: &'static str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelView {
    pub id: ModelId,
    pub name: &'static str,
    pub version: &'static str,
    /// `installed`, `verifying`, `available`, `damaged`, `downloading`,
    /// `extracting`, `activating`, `cancelling` or `removing`.
    pub state: &'static str,
    /// Part of the application: never downloaded nor removed.
    pub included: bool,
    pub in_use: bool,
    pub download_bytes: u64,
    pub downloaded_bytes: u64,
    pub unpack_bytes: u64,
    pub unpacked_bytes: u64,
    /// Actual size on disk, including versions this application no longer uses.
    pub installed_bytes: u64,
    pub required_bytes: u64,
    pub licenses: Vec<LicenseView>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelsView {
    pub models: Vec<ModelView>,
    pub free_bytes: Option<u64>,
}

pub struct Models {
    root: PathBuf,
    /// Folder of the model included in the application.
    base: PathBuf,
    shutdown: CancellationToken,
    catalog: &'static [Package],
    origin: Origin,
    state: Mutex<State>,
    /// Held while reading a whole package. Never taken together with `state`.
    checking: Mutex<()>,
}

impl Models {
    pub fn open(root: PathBuf, runtime: &Path, shutdown: CancellationToken) -> Result<Arc<Self>> {
        Self::with_catalog(root, runtime, shutdown, CATALOG, Origin::official())
    }

    fn with_catalog(
        root: PathBuf,
        runtime: &Path,
        shutdown: CancellationToken,
        catalog: &'static [Package],
        origin: Origin,
    ) -> Result<Arc<Self>> {
        fs::create_dir_all(&root)?;
        let models = Arc::new(Self {
            root,
            base: runtime.join("models"),
            shutdown,
            catalog,
            origin,
            state: Mutex::default(),
            checking: Mutex::default(),
        });
        models.discard_leftovers();
        Ok(models)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn package(&self, id: ModelId) -> Result<&'static Package, ModelError> {
        self.catalog
            .iter()
            .find(|package| package.id == id)
            .ok_or_else(|| {
                ModelError::new(
                    Refusal::Busy,
                    "Este modelo viene incluido en Subtexto y siempre está disponible.",
                )
            })
    }

    fn target(&self, package: &Package) -> PathBuf {
        self.root.join(package.folder())
    }

    fn slot(folder: &Path) -> Slot {
        match fs::symlink_metadata(folder) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Slot::Free,
            _ if !real_folder(folder) => return Slot::Foreign,
            _ => {}
        }
        let mark = folder.join(INSTALLED_MARK);
        let name = folder.file_name().and_then(|name| name.to_str());
        if real_file(&mark) && fs::read_to_string(mark).ok().as_deref() == name {
            Slot::Owned
        } else {
            Slot::Foreign
        }
    }

    fn foreign(folder: &Path) -> ModelError {
        ModelError::new(
            Refusal::Busy,
            format!(
                "Este modelo necesita una carpeta que ya existe y que Subtexto no creó: {}. Muévela a otro lugar y vuelve a intentarlo.",
                folder.display()
            ),
        )
    }

    /// Dates of the files, or `None` if any is missing or has another size.
    fn dates(&self, package: &Package) -> Option<Vec<SystemTime>> {
        let target = self.target(package);
        let date = |file: &InstalledFile| {
            let meta = fs::metadata(target.join(file.name)).ok()?;
            (meta.is_file() && meta.len() == file.size)
                .then(|| meta.modified().ok())
                .flatten()
        };
        package.files().iter().map(date).collect()
    }

    /// The last check, if the files have not changed since.
    fn known(&self, id: ModelId, dates: &[SystemTime]) -> Option<bool> {
        let mut state = self.state();
        let check = state.entry(id).check.as_ref()?;
        (check.dates == dates).then_some(check.intact)
    }

    /// Reads and compares every file the first time and whenever one changes.
    /// It takes long: call it without `state` and keep the package reserved.
    fn intact(&self, package: &Package, cancel: &CancellationToken) -> Result<bool> {
        // Waiting for the check of another package can also be cancelled.
        let _checking = loop {
            if cancel.is_cancelled() {
                return Err(Cancelled.into());
            }
            match self.checking.try_lock() {
                Ok(guard) => break guard,
                Err(TryLockError::Poisoned(error)) => break error.into_inner(),
                Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(20)),
            }
        };
        let Some(dates) = self.dates(package) else {
            return Ok(false);
        };
        if let Some(intact) = self.known(package.id, &dates) {
            return Ok(intact);
        }
        // Only whoever holds `checking` changes the indicator.
        self.state().entry(package.id).verifying = true;
        let result = self.matches(package, cancel);
        let mut state = self.state();
        let entry = state.entry(package.id);
        entry.verifying = false;
        let intact = result? && self.dates(package).as_ref() == Some(&dates);
        entry.check = Some(Check { dates, intact });
        Ok(intact)
    }

    fn matches(&self, package: &Package, cancel: &CancellationToken) -> Result<bool> {
        #[cfg(test)]
        if let Some(gate) = &self.origin.gate {
            gate.lock().unwrap().recv()?;
        }
        let target = self.target(package);
        for file in package.files() {
            if download::digest(&target.join(file.name), cancel)? != file.sha256 {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Installed folders of this package: the current one and those it replaces.
    fn folders(&self, package: &Package) -> Vec<PathBuf> {
        package
            .previous
            .iter()
            .chain([&package.version])
            .map(|version| self.root.join(package.folder_of(version)))
            .filter(|folder| Self::slot(folder) == Slot::Owned)
            .collect()
    }

    fn leftovers(&self, id: ModelId) -> Vec<PathBuf> {
        let own = |name: &str| {
            [PARTIAL, REMOVED].iter().any(|prefix| {
                name.strip_prefix(prefix)
                    .and_then(|rest| rest.strip_prefix(id.as_str()))
                    .and_then(|rest| rest.strip_prefix('-'))
                    .is_some_and(|rest| Uuid::parse_str(rest).is_ok())
            })
        };
        fs::read_dir(&self.root)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.file_name().to_str().is_some_and(own))
            .map(|entry| entry.path())
            .filter(|folder| real_folder(folder) && real_file(&folder.join(MARK)))
            .collect()
    }

    fn sibling(&self, prefix: &str, id: ModelId) -> PathBuf {
        self.root
            .join(format!("{prefix}{}-{}", id.as_str(), Uuid::new_v4()))
    }

    /// An operation interrupted by closing the application leaves its folder.
    /// The lock tells it apart from one that another process is still running.
    fn discard_leftovers(&self) {
        for package in self.catalog {
            let leftovers = self.leftovers(package.id);
            if leftovers.is_empty() {
                continue;
            }
            if let Ok(Some(_lock)) = FileLock::exclusive(&self.lock_path(package.id)) {
                for folder in leftovers {
                    let _ = delete_marked(&folder);
                }
            }
        }
    }

    fn lock_path(&self, id: ModelId) -> PathBuf {
        self.root.join(format!("{}.lock", id.as_str()))
    }

    fn lock(&self, id: ModelId) -> Result<FileLock, ModelError> {
        FileLock::exclusive(&self.lock_path(id))?
            .ok_or_else(|| ModelError::new(Refusal::Busy, OTHER_PROCESS))
    }

    pub async fn view(self: &Arc<Self>) -> Result<ModelsView, ModelError> {
        self.blocking(|models| Ok(models.read_view())).await
    }

    fn read_view(&self) -> ModelsView {
        let base = fs::metadata(self.base.join(BASE_MODEL)).map_or(0, |meta| meta.len());
        let mut views = vec![ModelView {
            id: ModelId::Base,
            name: "Whisper Base",
            version: "q5_1",
            state: "installed",
            included: true,
            in_use: false,
            download_bytes: 0,
            downloaded_bytes: 0,
            unpack_bytes: 0,
            unpacked_bytes: 0,
            installed_bytes: base,
            required_bytes: 0,
            licenses: license_views(WHISPER_LICENSES),
            error: None,
        }];
        for package in self.catalog {
            let (phase, verifying, downloaded_bytes, unpacked_bytes, error, in_use) = {
                let mut state = self.state();
                let entry = state.entry(package.id);
                (
                    entry.phase,
                    entry.verifying,
                    entry.downloaded,
                    entry.unpacked,
                    entry.error.clone(),
                    entry.uses > 0,
                )
            };
            let target = self.target(package);
            let slot = Self::slot(&target);
            let state = match phase {
                Phase::Downloading => "downloading",
                Phase::Extracting => "extracting",
                Phase::Activating => "activating",
                Phase::Cancelling => "cancelling",
                Phase::Removing => "removing",
                Phase::Idle if verifying => "verifying",
                Phase::Idle if slot != Slot::Owned => "available",
                Phase::Idle => match self.dates(package) {
                    Some(dates) if self.known(package.id, &dates) != Some(false) => "installed",
                    _ => "damaged",
                },
            };
            let error = if slot == Slot::Foreign {
                Some(Self::foreign(&target).message)
            } else {
                error
            };
            views.push(ModelView {
                id: package.id,
                name: package.name,
                version: package.version,
                state,
                included: false,
                in_use,
                download_bytes: package.download_bytes(),
                downloaded_bytes,
                unpack_bytes: package.unpack_bytes(),
                unpacked_bytes,
                installed_bytes: self.folders(package).iter().map(|f| size_of(f)).sum(),
                required_bytes: package.required_bytes(),
                licenses: license_views(package.licenses),
                error,
            });
        }
        ModelsView {
            models: views,
            free_bytes: (self.origin.free)(&self.root),
        }
    }

    /// Runs apart from the request: abandoning it cannot leave a phase half changed.
    async fn blocking<T: Send + 'static>(
        self: &Arc<Self>,
        work: impl FnOnce(&Arc<Self>) -> Result<T, ModelError> + Send + 'static,
    ) -> Result<T, ModelError> {
        let models = self.clone();
        tokio::task::spawn_blocking(move || work(&models))
            .await
            .map_err(|error| ModelError::failed(&error.into()))?
    }

    /// Checks the request, answers and continues in the background.
    pub async fn start(self: &Arc<Self>, id: ModelId) -> Result<(), ModelError> {
        let package = self.package(id)?;
        self.blocking(move |models| {
            let cancel = models.shutdown.child_token();
            {
                let mut state = models.state();
                state.reserve(id, Phase::Downloading)?;
                let entry = state.entry(id);
                entry.cancel = cancel.clone();
                entry.downloaded = 0;
                entry.unpacked = 0;
            }
            match models.prepare(package, &cancel) {
                Ok((lock, staging)) => {
                    tokio::spawn(models.clone().run(package, staging, cancel, lock));
                    Ok(())
                }
                Err(error) => {
                    models.state().entry(id).phase = Phase::Idle;
                    Err(error)
                }
            }
        })
        .await
    }

    fn prepare(
        &self,
        package: &'static Package,
        cancel: &CancellationToken,
    ) -> Result<(FileLock, PathBuf), ModelError> {
        let lock = self.lock(package.id)?;
        let target = self.target(package);
        match Self::slot(&target) {
            Slot::Free => {}
            Slot::Foreign => return Err(Self::foreign(&target)),
            // An altered package can be downloaded again even if nobody has used it yet.
            Slot::Owned => {
                if self
                    .intact(package, cancel)
                    .map_err(|error| ModelError::failed(&error))?
                {
                    return Err(ModelError::new(
                        Refusal::Busy,
                        "Este modelo ya está instalado.",
                    ));
                }
                self.discard(package.id, &target)?;
            }
        }
        let required = package.required_bytes();
        if let Some(free) = (self.origin.free)(&self.root).filter(|free| *free < required) {
            return Err(ModelError::new(
                Refusal::NoSpace,
                format!(
                    "No hay espacio suficiente: se necesitan {} MB libres y hay {} MB.",
                    required.div_ceil(1_000_000),
                    free / 1_000_000
                ),
            ));
        }
        let staging = self.sibling(PARTIAL, package.id);
        fs::create_dir(&staging)?;
        if let Err(error) = fs::write(staging.join(MARK), "") {
            let _ = fs::remove_dir(&staging);
            return Err(error.into());
        }
        Ok((lock, staging))
    }

    async fn run(
        self: Arc<Self>,
        package: &'static Package,
        staging: PathBuf,
        cancel: CancellationToken,
        lock: FileLock,
    ) {
        // A separate task, so that even a panic ends in the cleaning below.
        let work = tokio::spawn({
            let (models, staging, cancel) = (self.clone(), staging.clone(), cancel.clone());
            async move { models.install(package, &staging, &cancel).await }
        });
        let result = work.await.unwrap_or_else(|error| {
            Err(anyhow::Error::from(error).context("La instalación del modelo falló."))
        });
        let _ = self
            .blocking(move |models| {
                if result.is_ok() {
                    let target = models.target(package);
                    for folder in models.folders(package) {
                        if folder != target {
                            let _ = models.discard(package.id, &folder);
                        }
                    }
                }
                remove_folder(&staging);
                drop(lock);
                let mut state = models.state();
                let entry = state.entry(package.id);
                entry.phase = Phase::Idle;
                entry.check = None;
                entry.error = match result {
                    Err(error) if !cancel.is_cancelled() => Some(describe(&error)),
                    _ => None,
                };
                Ok(())
            })
            .await;
    }

    async fn install(
        self: &Arc<Self>,
        package: &'static Package,
        staging: &Path,
        cancel: &CancellationToken,
    ) -> Result<()> {
        let id = package.id;
        let archive = |index: usize| staging.join(format!("{index}.download"));
        for (index, download) in package.downloads.iter().enumerate() {
            download::fetch(download, archive(index), &self.origin, cancel, |count| {
                self.state().entry(id).downloaded += count;
            })
            .await?;
        }
        {
            let mut state = self.state();
            if cancel.is_cancelled() {
                return Err(Cancelled.into());
            }
            state.entry(id).phase = Phase::Extracting;
        }
        let content = staging.join("package");
        let models = self.clone();
        let (cancel, staging) = (cancel.clone(), staging.to_owned());
        tokio::task::spawn_blocking(move || {
            fs::create_dir(&content)?;
            for (index, download) in package.downloads.iter().enumerate() {
                let archive = staging.join(format!("{index}.download"));
                match download.content {
                    Content::File(name) => fs::rename(archive, content.join(name))?,
                    Content::TarBz2 {
                        unpacked_limit,
                        members,
                    } => {
                        archive::extract(
                            &archive,
                            &content,
                            members,
                            unpacked_limit,
                            &cancel,
                            |count| models.state().entry(id).unpacked += count,
                        )?;
                        fs::remove_file(archive)?;
                    }
                }
            }
            let licenses = content.join("licenses");
            fs::create_dir(&licenses)?;
            for license in package.licenses {
                let mut file = fs::File::create(licenses.join(license.file))?;
                io::Write::write_all(&mut file, license.text.as_bytes())?;
                file.sync_all()?;
            }
            let mut mark = fs::File::create(content.join(INSTALLED_MARK))?;
            io::Write::write_all(&mut mark, package.folder().as_bytes())?;
            mark.sync_all()?;
            drop(mark);
            models.activate(package, &content, &cancel)
        })
        .await
        .context("La instalación del modelo falló.")?
    }

    /// Decides against `cancel` under one lock: the package is installed or cancelled.
    fn activate(
        &self,
        package: &Package,
        content: &Path,
        cancel: &CancellationToken,
    ) -> Result<()> {
        let mut attempts = 0;
        loop {
            {
                let mut state = self.state();
                if cancel.is_cancelled() {
                    return Err(Cancelled.into());
                }
                let target = self.target(package);
                if Self::slot(&target) != Slot::Free {
                    return Err(Self::foreign(&target).into());
                }
                match fs::rename(content, target) {
                    Ok(()) => {
                        state.entry(package.id).phase = Phase::Activating;
                        return Ok(());
                    }
                    // An antivirus may still be reading the new files.
                    Err(error)
                        if error.kind() == io::ErrorKind::PermissionDenied && attempts < 50 => {}
                    Err(error) => return Err(error.into()),
                }
            }
            attempts += 1;
            thread::sleep(Duration::from_millis(200));
        }
    }

    /// Answers whether the download was stopped. Once activated it stays installed.
    pub fn cancel(&self, id: ModelId) -> bool {
        let mut state = self.state();
        let entry = state.entry(id);
        match entry.phase {
            Phase::Downloading | Phase::Extracting => {
                entry.cancel.cancel();
                entry.phase = Phase::Cancelling;
                true
            }
            Phase::Cancelling => true,
            Phase::Idle | Phase::Activating | Phase::Removing => false,
        }
    }

    pub async fn remove(self: &Arc<Self>, id: ModelId) -> Result<(), ModelError> {
        let package = self.package(id)?;
        self.blocking(move |models| {
            models.state().reserve(id, Phase::Removing)?;
            let result = models.remove_reserved(package);
            models.state().entry(id).phase = Phase::Idle;
            result
        })
        .await
    }

    fn remove_reserved(&self, package: &Package) -> Result<(), ModelError> {
        let _lock = self.lock(package.id)?;
        let folders = self.folders(package);
        if folders.is_empty() {
            let target = self.target(package);
            if Self::slot(&target) == Slot::Foreign {
                return Err(Self::foreign(&target));
            }
            return Err(ModelError::new(
                Refusal::Missing,
                "Este modelo no está instalado.",
            ));
        }
        for folder in folders {
            self.discard(package.id, &folder)?;
        }
        Ok(())
    }

    /// Renaming first makes the removal complete even if deleting is interrupted.
    fn discard(&self, id: ModelId, folder: &Path) -> Result<(), ModelError> {
        if Self::slot(folder) != Slot::Owned {
            return Err(Self::foreign(folder));
        }
        let removed = self.sibling(REMOVED, id);
        fs::write(folder.join(MARK), "")?;
        fs::rename(folder, &removed).map_err(|error| match error.kind() {
            io::ErrorKind::PermissionDenied => ModelError::new(
                Refusal::Busy,
                "Otro programa está usando los archivos de este modelo. Ciérralo y vuelve a intentarlo.",
            ),
            _ => error.into(),
        })?;
        remove_folder(&removed);
        Ok(())
    }

    /// Keeps an installed package in place while it is being used. Hold the lease
    /// until the process that reads its files has ended, also when cancelling it.
    /// The first use in each run, or after a change, waits until the files are checked;
    /// `cancel` stops that check.
    pub async fn acquire(
        self: &Arc<Self>,
        id: ModelId,
        cancel: &CancellationToken,
    ) -> Result<Lease, ModelError> {
        if id == ModelId::Base {
            return Ok(Lease {
                root: self.base.clone(),
                usage: None,
            });
        }
        let package = self.package(id)?;
        let cancel = cancel.clone();
        self.blocking(move |models| {
            let usage = {
                let mut state = models.state();
                if state.paused {
                    return Err(ModelError::new(Refusal::Busy, UPDATING));
                }
                let entry = state.entry(id);
                if entry.phase != Phase::Idle {
                    return Err(ModelError::new(
                        Refusal::Busy,
                        "Este modelo se está instalando o retirando.",
                    ));
                }
                let lock = FileLock::shared(&models.lock_path(id))?
                    .ok_or_else(|| ModelError::new(Refusal::Busy, OTHER_PROCESS))?;
                entry.uses += 1;
                Usage {
                    models: models.clone(),
                    id,
                    _lock: lock,
                }
            };
            // The use already protects the files, so `state` stays free meanwhile.
            models.verify(package, &cancel)?;
            Ok(Lease {
                root: models.target(package),
                usage: Some(usage),
            })
        })
        .await
    }

    /// Refuses at once a model that cannot be used. It does not read the files, so
    /// `acquire` still has the last word.
    pub async fn usable(self: &Arc<Self>, id: ModelId) -> Result<(), ModelError> {
        if id == ModelId::Base {
            return Ok(());
        }
        let package = self.package(id)?;
        self.blocking(move |models| models.installed(package).map(drop))
            .await
    }

    /// Dates of a package that is complete and, as far as is known, not altered.
    fn installed(&self, package: &Package) -> Result<Vec<SystemTime>, ModelError> {
        let target = self.target(package);
        if Self::slot(&target) == Slot::Foreign {
            return Err(Self::foreign(&target));
        }
        match self.dates(package) {
            None => Err(unusable(
                package,
                "no está instalado o está incompleto. Descárgalo",
            )),
            Some(dates) if self.known(package.id, &dates) == Some(false) => {
                Err(unusable(package, DAMAGED))
            }
            Some(dates) => Ok(dates),
        }
    }

    fn verify(&self, package: &Package, cancel: &CancellationToken) -> Result<(), ModelError> {
        let dates = self.installed(package)?;
        let intact = match self.known(package.id, &dates) {
            Some(intact) => intact,
            None => self
                .intact(package, cancel)
                .map_err(|error| ModelError::failed(&error))?,
        };
        if intact {
            Ok(())
        } else {
            Err(unusable(package, DAMAGED))
        }
    }

    /// Prevents downloads, removals and uses, also from other processes, while an
    /// application update is installed.
    pub async fn pause(self: &Arc<Self>) -> Result<Pause, ModelError> {
        self.blocking(|models| {
            {
                let mut state = models.state();
                if state.entries.values().any(|e| e.phase != Phase::Idle) {
                    return Err(ModelError::new(
                        Refusal::Busy,
                        "Hay un modelo descargándose o retirándose. Espera a que termine o cancela la descarga antes de instalar.",
                    ));
                }
                state.paused = true;
            }
            let mut pause = Pause {
                models: models.clone(),
                locks: Vec::new(),
            };
            for package in models.catalog {
                pause.locks.push(models.lock(package.id)?);
            }
            Ok(pause)
        })
        .await
    }
}

const DAMAGED: &str = "está dañado. Descárgalo de nuevo";

fn unusable(package: &Package, problem: &str) -> ModelError {
    ModelError::new(
        Refusal::Missing,
        format!("{} {problem} o usa Whisper Base.", package.name),
    )
}

/// Access to the files of a model that stays installed until this is dropped.
pub struct Lease {
    root: PathBuf,
    usage: Option<Usage>,
}

impl Lease {
    /// Resolves one of the paths declared at the top of this module.
    pub fn path(&self, file: &str) -> PathBuf {
        self.root.join(file)
    }

    pub fn id(&self) -> ModelId {
        self.usage.as_ref().map_or(ModelId::Base, |usage| usage.id)
    }
}

struct Usage {
    models: Arc<Models>,
    id: ModelId,
    _lock: FileLock,
}

impl Drop for Usage {
    fn drop(&mut self) {
        self.models.state().entry(self.id).uses -= 1;
    }
}

pub struct Pause {
    models: Arc<Models>,
    locks: Vec<FileLock>,
}
impl Drop for Pause {
    fn drop(&mut self) {
        self.locks.clear();
        self.models.state().paused = false;
    }
}

/// Coordinates processes that share a data folder. Windows releases it when the
/// process ends, however it ends. Other systems only coordinate one process.
struct FileLock(#[allow(dead_code)] fs::File);

impl FileLock {
    /// `None` when another process, or a lease, holds it.
    fn exclusive(path: &Path) -> io::Result<Option<Self>> {
        let mut options = fs::OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        Self::open(path, options, 0)
    }

    fn shared(path: &Path) -> io::Result<Option<Self>> {
        const FILE_SHARE_READ: u32 = 1;
        if !path.exists() {
            drop(Self::exclusive(path)?);
        }
        let mut options = fs::OpenOptions::new();
        options.read(true);
        Self::open(path, options, FILE_SHARE_READ)
    }

    #[cfg_attr(not(windows), allow(unused_mut, unused_variables))]
    fn open(path: &Path, mut options: fs::OpenOptions, share: u32) -> io::Result<Option<Self>> {
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, share);
        const ERROR_SHARING_VIOLATION: i32 = 32;
        // Other programs, such as an indexer, may open it for an instant.
        for _ in 0..5 {
            match options.open(path) {
                Ok(file) => return Ok(Some(Self(file))),
                Err(error)
                    if cfg!(windows) && error.raw_os_error() == Some(ERROR_SHARING_VIOLATION) => {}
                Err(error) => return Err(error),
            }
            thread::sleep(Duration::from_millis(40));
        }
        Ok(None)
    }
}

fn license_views(licenses: &[License]) -> Vec<LicenseView> {
    licenses
        .iter()
        .map(|license| LicenseView {
            name: license.name,
            url: license.url,
        })
        .collect()
}

/// Neither a link nor a junction, which lead to files outside the models folder.
fn real_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir() && !redirected(&meta))
}

fn real_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file() && !redirected(&meta))
}

#[cfg(windows)]
fn redirected(meta: &fs::Metadata) -> bool {
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    std::os::windows::fs::MetadataExt::file_attributes(meta) & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn redirected(meta: &fs::Metadata) -> bool {
    meta.file_type().is_symlink()
}

/// Deletes the mark last, so that a later startup can finish an interrupted deletion.
fn delete_marked(folder: &Path) -> io::Result<()> {
    if !real_folder(folder) {
        return Ok(());
    }
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_name() == MARK {
            continue;
        }
        if entry.file_type()?.is_dir() {
            fs::remove_dir_all(entry.path())?;
        } else {
            fs::remove_file(entry.path())?;
        }
    }
    fs::remove_dir_all(folder)
}

/// What cannot be deleted now is deleted by a later startup.
fn remove_folder(folder: &Path) {
    for _ in 0..10 {
        match delete_marked(folder) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                thread::sleep(Duration::from_millis(100));
            }
            _ => return,
        }
    }
}

fn size_of(folder: &Path) -> u64 {
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => size_of(&entry.path()),
            Ok(kind) if kind.is_file() => entry.metadata().map_or(0, |meta| meta.len()),
            _ => 0,
        })
        .sum()
}

#[cfg(windows)]
fn free_bytes(folder: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    let path: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0;
    // SAFETY: `path` ends in NUL and `free` outlives the call; the rest is optional.
    let done = unsafe {
        windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
            path.as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (done != 0).then_some(free)
}

#[cfg(not(windows))]
fn free_bytes(_: &Path) -> Option<u64> {
    None
}
