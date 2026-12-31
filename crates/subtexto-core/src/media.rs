use crate::captions::{self, Caption, Style};
use crate::models::{self, Lease, ModelId};
use crate::silence::{self, Plan, Settings};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    future::Future,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::{
    fs,
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
    sync::RwLock,
};
use tokio_util::sync::CancellationToken;

#[derive(Clone)]
pub struct Runtime {
    pub root: PathBuf,
    pub shutdown: CancellationToken,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Media {
    pub duration: f64,
    pub width: f64,
    pub height: f64,
    pub has_audio: bool,
    pub video_index: u64,
    pub audio_index: Option<u64>,
    pub browser_ready: bool,
    #[serde(default = "default_frame_rate")]
    pub frame_rate: f64,
}

fn default_frame_rate() -> f64 {
    30.
}

#[derive(Clone, Debug, Serialize)]
pub struct JobView {
    #[serde(rename = "projectId")]
    pub project_id: String,
    pub state: String,
    pub label: String,
    pub progress: Option<f64>,
    pub result: Value,
    pub error: Option<String>,
    pub download: bool,
    /// Only in transcriptions.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<ModelId>,
}

#[derive(Clone)]
pub struct Control {
    pub cancel: CancellationToken,
    pub view: Arc<RwLock<JobView>>,
    pub duration: f64,
}

impl Control {
    pub async fn label(&self, value: &str) {
        self.view.write().await.label = value.into();
    }

    /// Starts a stage whose progress is unknown until its process reports it.
    pub async fn stage(&self, value: &str) {
        let mut view = self.view.write().await;
        view.label = value.into();
        view.progress = None;
    }

    /// Adds the minutes elapsed to the label of a process that can go a long time
    /// without reporting progress.
    async fn timed<T>(&self, label: &str, work: impl Future<Output = T>) -> T {
        const MINUTE: Duration = Duration::from_secs(60);
        self.stage(label).await;
        let started = tokio::time::Instant::now();
        tokio::pin!(work);
        loop {
            tokio::select! {
                result = &mut work => return result,
                _ = tokio::time::sleep(MINUTE) => {
                    let minutes = started.elapsed().as_secs() / 60;
                    self.label(&format!("{label} ({minutes} min)")).await;
                }
            }
        }
    }
}

impl Runtime {
    fn executable(&self, name: &str) -> PathBuf {
        let key = format!(
            "SUBTEXTO_{}",
            if name == "whisper-cli" {
                "WHISPER"
            } else {
                name
            }
        );
        if let Some(path) = std::env::var_os(key.to_uppercase()) {
            return path.into();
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
        let binary = format!("{name}{}", std::env::consts::EXE_SUFFIX);
        let path = self.root.join(format!("{os}-{arch}")).join(&binary);
        if path.is_file() {
            path
        } else {
            binary.into()
        }
    }

    pub async fn run(
        &self,
        name: &str,
        args: &[String],
        cwd: Option<&Path>,
        control: Option<&Control>,
    ) -> Result<Vec<u8>> {
        self.execute(&self.executable(name), name, args, cwd, control)
            .await
    }

    /// Runs a program that errors call `name`.
    pub(crate) async fn execute(
        &self,
        program: &Path,
        name: &str,
        args: &[String],
        cwd: Option<&Path>,
        control: Option<&Control>,
    ) -> Result<Vec<u8>> {
        let cancel = control
            .map(|c| c.cancel.clone())
            .unwrap_or_else(|| self.shutdown.clone());
        if cancel.is_cancelled() {
            bail!("El proceso se canceló.")
        }
        let mut command = Command::new(program);
        command
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        if let Some(cwd) = cwd {
            command.current_dir(cwd);
        }
        #[cfg(windows)]
        command.creation_flags(0x08000000);
        let mut child = command.spawn().with_context(|| {
            format!("No se pudo iniciar {name}. Comprueba los componentes de runtime.")
        })?;
        let stdout = child.stdout.take().unwrap();
        let mut stderr = child.stderr.take().unwrap();
        let output_task = tokio::spawn(async move {
            let mut output = Vec::new();
            let mut limited = stdout.take(8 * 1024 * 1024);
            limited.read_to_end(&mut output).await?;
            tokio::io::copy(&mut limited.into_inner(), &mut tokio::io::sink()).await?;
            Ok::<_, std::io::Error>(output)
        });
        let progress = control.cloned();
        let error_task = tokio::spawn(async move {
            let mut buffer = [0; 4096];
            let mut diagnostic = String::new();
            let mut pending = String::new();
            loop {
                let count = stderr.read(&mut buffer).await?;
                if count == 0 {
                    break;
                }
                let text = String::from_utf8_lossy(&buffer[..count]);
                diagnostic.push_str(&text);
                if diagnostic.len() > 12_000 {
                    diagnostic = diagnostic
                        .chars()
                        .rev()
                        .take(6000)
                        .collect::<String>()
                        .chars()
                        .rev()
                        .collect();
                }
                pending.push_str(&text);
                if let Some(control) = &progress {
                    for line in pending.split(['\r', '\n']) {
                        let value = if let Some((_, rest)) = line.split_once("progress") {
                            rest.split_once('=')
                                .and_then(|(_, n)| {
                                    n.trim().trim_end_matches('%').trim().parse::<f64>().ok()
                                })
                                .map(|n| n.clamp(2., 99.))
                        } else if let Some(n) = line.strip_prefix("out_time_us=") {
                            n.parse::<f64>()
                                .ok()
                                .map(|n| (n / 10_000. / control.duration).clamp(0., 99.))
                        } else {
                            None
                        };
                        if let Some(value) = value {
                            control.view.write().await.progress = Some(value);
                        }
                    }
                }
                pending = pending
                    .rsplit(['\r', '\n'])
                    .next()
                    .unwrap_or("")
                    .chars()
                    .take(8192)
                    .collect();
            }
            Ok::<_, std::io::Error>(diagnostic)
        });
        let status = tokio::select! {
            result = child.wait() => result?,
            _ = cancel.cancelled() => {
                let _ = child.kill().await;
                let _ = child.wait().await;
                let _ = output_task.await;
                let _ = error_task.await;
                bail!("El proceso se canceló.")
            }
        };
        let output = output_task.await??;
        let error = error_task.await??;
        if !status.success() {
            bail!("{name}: {}", diagnostic(&error))
        }
        Ok(output)
    }

    pub async fn analyze_silence(
        &self,
        media: &Media,
        source: &Path,
        directory: &Path,
        settings: Settings,
        control: &Control,
    ) -> Result<Plan> {
        if !media.has_audio {
            bail!("Este video no tiene audio para detectar silencios.")
        }
        control.label("Detectando silencios en el audio…").await;
        // Older saved projects do not carry a frame rate. Read it from the
        // immutable source so those projects retain their actual frame grid.
        let actual = Runtime {
            root: self.root.clone(),
            shutdown: control.cancel.clone(),
        }
        .probe(source)
        .await?;
        let filter=format!("aresample=async=1:first_pts=0,silencedetect=noise={}dB:d={},ametadata=mode=print:file=silences.txt",settings.threshold_db,settings.minimum_silence);
        self.run(
            "ffmpeg",
            &strings(&[
                "-v",
                "error",
                "-nostdin",
                "-y",
                "-progress",
                "pipe:2",
                "-i",
                &source.to_string_lossy(),
                "-map",
                &format!("0:{}", media.audio_index.unwrap_or(0)),
                "-vn",
                "-af",
                &filter,
                "-f",
                "null",
                "-",
            ]),
            Some(directory),
            Some(control),
        )
        .await?;
        let metadata = fs::read_to_string(directory.join("silences.txt")).await?;
        silence::plan(
            &silence::parse_metadata(&metadata, media.duration),
            media.duration,
            actual.frame_rate,
            settings,
        )
    }

    pub async fn cut_silence(
        &self,
        media: &Media,
        source: &Path,
        output: &Path,
        directory: &Path,
        plan: &Plan,
        control: &Control,
    ) -> Result<()> {
        if plan.kept.is_empty() || plan.duration < 0.1 {
            bail!("El audio completo se considera silencio. Reduce el umbral y vuelve a analizar.")
        }
        if plan.removed.is_empty() {
            bail!("No hay silencios para eliminar con estos ajustes.")
        }
        let count = plan.kept.len();
        let mut graph = format!(
            "[0:{}]fps=fps={:.9}:start_time=0,scale=ceil(iw/2)*2:ceil(ih/2)*2,split={count}",
            media.video_index, plan.frame_rate
        );
        for i in 0..count {
            graph.push_str(&format!("[vi{i}]"));
        }
        graph.push_str(&format!(
            ";[0:{}]aresample=async=1:first_pts=0,asplit={count}",
            media.audio_index.unwrap_or(0)
        ));
        for i in 0..count {
            graph.push_str(&format!("[ai{i}]"));
        }
        for (i, span) in plan.kept.iter().enumerate() {
            graph.push_str(&format!(";[vi{i}]trim=start={:.9}:end={:.9},setpts=PTS-STARTPTS[v{i}];[ai{i}]atrim=start={:.9}:end={:.9},asetpts=PTS-STARTPTS[a{i}]",span.start,span.end,span.start,span.end));
        }
        graph.push(';');
        for i in 0..count {
            graph.push_str(&format!("[v{i}][a{i}]"));
        }
        graph.push_str(&format!("concat=n={count}:v=1:a=1[v][a]\n"));
        fs::write(directory.join("cut.ffgraph"), graph).await?;
        control.label("Uniendo los fragmentos sin silencios…").await;
        let rendering = Control {
            duration: plan.duration,
            ..control.clone()
        };
        self.run(
            "ffmpeg",
            &strings(&[
                "-v",
                "error",
                "-nostdin",
                "-y",
                "-progress",
                "pipe:2",
                "-i",
                &source.to_string_lossy(),
                "-filter_complex_script",
                "cut.ffgraph",
                "-map",
                "[v]",
                "-map",
                "[a]",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-crf",
                "19",
                "-pix_fmt",
                "yuv420p",
                "-fps_mode",
                "cfr",
                "-c:a",
                "aac",
                "-b:a",
                "192k",
                "-movflags",
                "+faststart",
                &output.to_string_lossy(),
            ]),
            Some(directory),
            Some(&rendering),
        )
        .await?;
        Ok(())
    }

    pub async fn probe(&self, file: &Path) -> Result<Media> {
        let output = self
            .run(
                "ffprobe",
                &strings(&[
                    "-v",
                    "error",
                    "-show_streams",
                    "-show_format",
                    "-of",
                    "json",
                    &file.to_string_lossy(),
                ]),
                None,
                None,
            )
            .await?;
        let value: Value = serde_json::from_slice(&output)?;
        let streams = value["streams"]
            .as_array()
            .context("El archivo no contiene pistas de video.")?;
        let video = streams
            .iter()
            .find(|s| s["codec_type"] == "video" && s["disposition"]["attached_pic"] != 1)
            .context("El archivo no contiene video.")?;
        let audio = streams.iter().find(|s| s["codec_type"] == "audio");
        let duration = number(&value["format"]["duration"])
            .or_else(|| number(&video["duration"]))
            .context("No se pudo leer la duración del video.")?;
        let width = number(&video["width"]).unwrap_or(0.);
        let height = number(&video["height"]).unwrap_or(0.);
        if !duration.is_finite() || duration < 0.1 || width <= 0. || height <= 0. {
            bail!("El archivo debe contener un video reproducible.")
        }
        let rotation = video["side_data_list"]
            .as_array()
            .and_then(|items| items.iter().find_map(|item| number(&item["rotation"])))
            .or_else(|| number(&video["tags"]["rotate"]))
            .unwrap_or(0.)
            .abs()
            % 180.;
        let sar = video["sample_aspect_ratio"]
            .as_str()
            .and_then(|s| s.split_once(':'))
            .and_then(|(a, b)| Some((a.parse::<f64>().ok()?, b.parse::<f64>().ok()?)))
            .filter(|(a, b)| *a > 0. && *b > 0.);
        let width = sar.map(|(a, b)| (width * a / b).round()).unwrap_or(width);
        let (width, height) = if rotation == 90. {
            (height, width)
        } else {
            (width, height)
        };
        Ok(Media {
            duration,
            width,
            height,
            has_audio: audio.is_some(),
            video_index: video["index"].as_u64().unwrap_or(0),
            audio_index: audio.and_then(|a| a["index"].as_u64()),
            frame_rate: video["avg_frame_rate"]
                .as_str()
                .and_then(|s| s.split_once('/'))
                .and_then(|(a, b)| Some(a.parse::<f64>().ok()? / b.parse::<f64>().ok()?))
                .filter(|v| v.is_finite() && *v > 0.)
                .unwrap_or(30.)
                .clamp(1., 120.),
            browser_ready: video["codec_name"] == "h264"
                && video["pix_fmt"] == "yuv420p"
                && value["format"]["format_name"]
                    .as_str()
                    .unwrap_or("")
                    .split(',')
                    .any(|s| s == "mov")
                && audio.is_none_or(|a| a["codec_name"] == "aac" || a["codec_name"] == "mp3"),
        })
    }

    pub async fn proxy(
        &self,
        media: &Media,
        source: &Path,
        output: &Path,
        control: &Control,
    ) -> Result<()> {
        let converting = Control {
            duration: media.duration,
            ..control.clone()
        };
        let mut args = input_args(media, source);
        args.extend(strings(&[
            "-progress",
            "pipe:2",
            "-vf",
            "scale=w=1280:h=720:force_original_aspect_ratio=decrease:force_divisible_by=2",
            "-c:v",
            "libx264",
            "-crf",
            "23",
            "-preset",
            "veryfast",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-movflags",
            "+faststart",
            &output.to_string_lossy(),
        ]));
        self.run("ffmpeg", &args, None, Some(&converting)).await?;
        Ok(())
    }

    pub async fn visuals(&self, media: &Media, source: &Path, directory: &Path) -> Result<Value> {
        let sprite = directory.join("sprite.jpg");
        let raw = directory.join("waveform.raw");
        let filter = format!("fps=fps={}:start_time=0:round=up,scale=160:90:force_original_aspect_ratio=increase,crop=160:90,setsar=1,tile=12x1:nb_frames=12", 12. / media.duration);
        let sprite_args = strings(&[
            "-v",
            "error",
            "-nostdin",
            "-y",
            "-i",
            &source.to_string_lossy(),
            "-map",
            &format!("0:{}", media.video_index),
            "-an",
            "-vf",
            &filter,
            "-vframes",
            "1",
            "-q:v",
            "4",
            &sprite.to_string_lossy(),
        ]);
        let wave_args = strings(&[
            "-v",
            "error",
            "-nostdin",
            "-y",
            "-i",
            &source.to_string_lossy(),
            "-map",
            &format!("0:{}", media.audio_index.unwrap_or(0)),
            "-af",
            "aresample=async=1:first_pts=0",
            "-ac",
            "1",
            "-ar",
            "2000",
            "-f",
            "s16le",
            &raw.to_string_lossy(),
        ]);
        let sprite_task = self.run("ffmpeg", &sprite_args, None, None);
        let wave_task = async {
            if media.has_audio {
                self.run("ffmpeg", &wave_args, None, None).await.map(|_| ())
            } else {
                Ok(())
            }
        };
        let (_, wave_result) = tokio::join!(sprite_task, wave_task);
        let mut peaks = vec![0_f64; 1400];
        if media.has_audio && wave_result.is_ok() {
            let mut file = fs::File::open(&raw).await?;
            let mut buffer = [0; 8192];
            let mut pending = Vec::new();
            let mut index = 0_u64;
            let expected = (media.duration * 2000.).ceil().max(1.) as u64;
            loop {
                let count = file.read(&mut buffer).await?;
                if count == 0 {
                    break;
                }
                pending.extend_from_slice(&buffer[..count]);
                for sample in pending.chunks_exact(2) {
                    let bucket = (index * 1400 / expected).min(1399) as usize;
                    let value = (i16::from_le_bytes([sample[0], sample[1]]) as f64 / 32768.).abs();
                    peaks[bucket] = peaks[bucket].max(value);
                    index += 1;
                }
                let consumed = pending.len() / 2 * 2;
                pending.drain(..consumed);
            }
        }
        let _ = fs::remove_file(raw).await;
        let high = peaks.iter().copied().fold(0.12_f64, f64::max);
        let waveform: Vec<f64> = peaks
            .iter()
            .map(|p| (1000. * (p / high).sqrt()).round() / 1000.)
            .collect();
        Ok(json!({ "waveform": waveform, "hasSprite": sprite.is_file(), "spriteCount": 12 }))
    }

    /// Recognizes the speech with the engine of the leased model. Every process that
    /// reads its files has ended when this returns, also after a cancellation.
    pub async fn transcribe(
        &self,
        media: &Media,
        source: &Path,
        directory: &Path,
        language: &str,
        lease: &Lease,
        control: &Control,
    ) -> Result<Vec<Caption>> {
        match lease.id() {
            ModelId::Base => {
                let model = std::env::var_os("SUBTEXTO_MODEL")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| lease.path(models::BASE_MODEL));
                if !model.is_file() {
                    bail!("No se encontró el modelo de voz en runtime/models.")
                }
                let audio = self.speech(media, source, directory, control).await?;
                control.label("Reconociendo la voz…").await;
                control.view.write().await.progress = Some(2.);
                self.whisper(&model, &audio, media, directory, language, control)
                    .await
            }
            ModelId::Turbo => {
                let model = lease.path(models::TURBO_MODEL);
                let audio = self.speech(media, source, directory, control).await?;
                // Whisper only reports progress after each 30 seconds of audio, and
                // without a graphics card that can take several minutes.
                control
                    .timed(
                        "Reconociendo la voz con Whisper Turbo…",
                        self.whisper(&model, &audio, media, directory, language, control),
                    )
                    .await
            }
            ModelId::Parakeet => {
                let audio = self.speech(media, source, directory, control).await?;
                control
                    .timed(
                        "Reconociendo la voz con Parakeet…",
                        self.parakeet(lease, &audio, media.duration, directory, control),
                    )
                    .await
            }
        }
    }

    /// Mono audio at 16 kHz, the input of every engine.
    async fn speech(
        &self,
        media: &Media,
        source: &Path,
        directory: &Path,
        control: &Control,
    ) -> Result<PathBuf> {
        if !media.has_audio {
            bail!("Este video no tiene una pista de audio.")
        }
        let audio = directory.join("speech.wav");
        control.label("Preparando el audio…").await;
        self.run(
            "ffmpeg",
            &strings(&[
                "-v",
                "error",
                "-nostdin",
                "-y",
                "-i",
                &source.to_string_lossy(),
                "-map",
                &format!("0:{}", media.audio_index.unwrap_or(0)),
                "-af",
                "aresample=async=1:first_pts=0",
                "-ac",
                "1",
                "-ar",
                "16000",
                "-c:a",
                "pcm_s16le",
                &audio.to_string_lossy(),
            ]),
            None,
            Some(control),
        )
        .await?;
        Ok(audio)
    }

    async fn whisper(
        &self,
        model: &Path,
        audio: &Path,
        media: &Media,
        directory: &Path,
        language: &str,
        control: &Control,
    ) -> Result<Vec<Caption>> {
        let output = directory.join("transcript");
        // Whisper copies this path to its file without using UTF-8, so a folder with an
        // accent would damage it. From its folder, the name of the model is enough.
        let (Some(folder), Some(name)) = (model.parent(), model.file_name()) else {
            bail!("No se encontró el modelo de voz.")
        };
        let folder = std::path::absolute(folder.join("."))?;
        let threads = std::thread::available_parallelism()
            .map(|n| n.get().saturating_sub(1).clamp(1, 6))
            .unwrap_or(1)
            .to_string();
        self.run(
            "whisper-cli",
            &strings(&[
                "-m",
                &name.to_string_lossy(),
                "-l",
                language,
                "-ng",
                "-t",
                &threads,
                "-sow",
                "-ml",
                "43",
                "-ojf",
                "-pp",
                "-of",
                &output.to_string_lossy(),
                "-f",
                &audio.to_string_lossy(),
            ]),
            Some(&folder),
            Some(control),
        )
        .await?;
        captions::read_whisper(
            &fs::read(directory.join("transcript.json")).await?,
            media.duration,
        )
    }

    pub async fn export(
        &self,
        media: &Media,
        source: &Path,
        directory: &Path,
        captions: &[Caption],
        style: &Style,
        control: &Control,
    ) -> Result<PathBuf> {
        let mut file = fs::File::create(directory.join("subtitles.ass")).await?;
        let font = crate::fonts::prepare(style.font, directory).await?;
        file.write_all(
            captions::to_ass(captions, style, &font, media.width, media.height).as_bytes(),
        )
        .await?;
        file.flush().await?;
        drop(file);
        let output = directory.join("export.mp4");
        control.label("Integrando subtítulos en el video…").await;
        let mut args = input_args(media, source);
        args.extend(strings(&[
            "-progress",
            "pipe:2",
            "-vf",
            "scale=ceil(iw/2)*2:ceil(ih/2)*2,ass=subtitles.ass:fontsdir=fonts",
            "-c:v",
            "libx264",
            "-crf",
            "19",
            "-preset",
            "veryfast",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-b:a",
            "192k",
            "-movflags",
            "+faststart",
            &output.to_string_lossy(),
        ]));
        let exported = self
            .run("ffmpeg", &args, Some(directory), Some(control))
            .await;
        font.remove_system_copy().await;
        exported?;
        Ok(output)
    }
}

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|s| (*s).into()).collect()
}
/// Drops the `key=value` lines of `-progress` so errors only keep the diagnostic.
fn diagnostic(output: &str) -> String {
    output
        .lines()
        .map(str::trim)
        .filter(|line| {
            !line.is_empty()
                && !line.split_once('=').is_some_and(|(key, _)| {
                    key.chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
                })
        })
        .collect::<Vec<_>>()
        .join("\n")
}
fn number(value: &Value) -> Option<f64> {
    value.as_f64().or_else(|| value.as_str()?.parse().ok())
}
fn input_args(media: &Media, source: &Path) -> Vec<String> {
    let mut args = strings(&[
        "-v",
        "error",
        "-nostdin",
        "-y",
        "-i",
        &source.to_string_lossy(),
        "-map",
        &format!("0:{}", media.video_index),
    ]);
    if let Some(index) = media.audio_index {
        args.extend(strings(&["-map", &format!("0:{index}")]));
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn long_stages_show_the_minutes_elapsed() {
        let control = Control {
            cancel: CancellationToken::new(),
            view: Arc::new(RwLock::new(JobView {
                project_id: String::new(),
                state: "running".into(),
                label: String::new(),
                progress: Some(50.),
                result: Value::Null,
                error: None,
                download: false,
                model: None,
            })),
            duration: 1.,
        };
        let view = control.view.clone();
        let work = async {
            assert_eq!(view.read().await.label, "Reconociendo…");
            assert_eq!(view.read().await.progress, None);
            tokio::time::sleep(Duration::from_secs(150)).await;
            view.read().await.label.clone()
        };
        assert_eq!(
            control.timed("Reconociendo…", work).await,
            "Reconociendo… (2 min)"
        );
    }

    #[test]
    fn process_errors_omit_progress_reports() {
        assert_eq!(
            diagnostic("frame=12\nout_time_us=400000\nprogress=continue\n[h264 @ 0x1] Invalid data: size=0\nprogress=end\n"),
            "[h264 @ 0x1] Invalid data: size=0"
        );
    }
}
