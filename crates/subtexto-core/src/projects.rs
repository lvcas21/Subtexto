//! Durable editor documents. Media manifests remain immutable and independently addressable.
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::{fs, io::AsyncWriteExt, sync::Mutex};
use uuid::Uuid;

#[derive(Debug)]
pub struct Conflict(pub &'static str);
impl std::fmt::Display for Conflict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for Conflict {}

pub struct Store {
    root: PathBuf,
    gate: Mutex<()>,
}

fn valid_id(id: &str) -> Result<()> {
    if id != "demo" && Uuid::parse_str(id).is_err() {
        bail!("Proyecto no válido.")
    }
    // Require the canonical spelling to prevent aliases of the same directory.
    if id != "demo" && Uuid::parse_str(id)?.to_string() != id {
        bail!("Proyecto no válido.")
    }
    Ok(())
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn valid_document(value: &Value, id: &str) -> bool {
    value["schemaVersion"] == 1
        && value["projectId"] == id
        && value["revision"].as_u64().is_some()
        && value["mediaId"]
            .as_str()
            .is_some_and(|s| valid_id(s).is_ok())
        && value["name"].is_string()
        && value["captions"].is_array()
        && value["style"].is_object()
        && value["language"].is_string()
        && value["current"].as_f64().is_some()
        && value["createdAt"].as_u64().is_some()
        && value["updatedAt"].as_u64().is_some()
        && value["mediaRevisions"].as_array().is_some_and(|items| {
            items
                .iter()
                .all(|v| v.as_str().is_some_and(|s| valid_id(s).is_ok()))
        })
}

async fn atomic(path: &Path, value: &Value) -> Result<()> {
    let temporary = path.with_extension(format!("{}.tmp", Uuid::new_v4()));
    let result = async {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .await?;
        file.write_all(&serde_json::to_vec(value)?).await?;
        file.sync_all().await?;
        drop(file);
        fs::rename(&temporary, path).await?;
        Ok::<_, anyhow::Error>(())
    }
    .await;
    if result.is_err() {
        let _ = fs::remove_file(&temporary).await;
    }
    result
}

impl Store {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            gate: Mutex::new(()),
        }
    }
    fn directory(&self, id: &str) -> Result<PathBuf> {
        valid_id(id)?;
        Ok(if id == "demo" {
            self.root.join("demo")
        } else {
            self.root.join("projects").join(id)
        })
    }
    async fn metadata(&self, id: &str) -> Result<Value> {
        let path = self.directory(id)?.join(if id == "demo" {
            "demo.json"
        } else {
            "project.json"
        });
        let value: Value = serde_json::from_slice(&fs::read(path).await?)?;
        if value["id"] != id {
            bail!("El manifiesto no corresponde al proyecto.")
        }
        Ok(value)
    }
    async fn identity(&self, media_id: &str) -> Result<String> {
        let mut id = media_id.to_owned();
        let mut visited = HashSet::new();
        for _ in 0..64 {
            if !visited.insert(id.clone()) {
                bail!("Relación circular entre versiones de medios.")
            }
            let meta = self.metadata(&id).await?;
            match meta["original"]["id"].as_str() {
                Some(parent) => {
                    valid_id(parent)?;
                    id = parent.into();
                }
                None => return Ok(id),
            }
        }
        bail!("Demasiadas versiones encadenadas del proyecto.")
    }
    async fn read_document(&self, path: &Path, id: &str) -> Result<Option<Value>> {
        let bytes = match fs::read(path).await {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let backup = path.with_extension("json.bak");
                if !fs::try_exists(&backup).await? {
                    return Ok(None);
                }
                let value: Value = serde_json::from_slice(&fs::read(backup).await?)?;
                if !valid_document(&value, id) {
                    bail!("Respaldo no válido.")
                }
                return Ok(Some(self.restore_document(path, value).await?));
            }
            Err(e) => return Err(e.into()),
        };
        let parsed = serde_json::from_slice::<Value>(&bytes);
        if let Ok(ref v) = parsed {
            if v["schemaVersion"].as_u64().is_some_and(|n| n > 1) {
                bail!(Conflict(
                    "Este proyecto requiere una versión más reciente de Subtexto."
                ));
            }
            if valid_document(v, id) {
                return Ok(Some(v.clone()));
            }
        }
        let backup: Value = serde_json::from_slice(&fs::read(path.with_extension("json.bak")).await
            .context("El guardado está dañado y no hay un respaldo disponible. Se conservaron los archivos.")?)?;
        if !valid_document(&backup, id) {
            bail!("Respaldo no válido.")
        }
        fs::copy(
            path,
            path.with_extension(format!("corrupt-{}.json", Uuid::new_v4())),
        )
        .await?;
        Ok(Some(self.restore_document(path, backup).await?))
    }
    async fn restore_document(&self, path: &Path, mut backup: Value) -> Result<Value> {
        // A backup can have an older revision number. Invalidate every pre-recovery
        // client generation so that the same revision cannot be reused accidentally.
        let generation = backup["generation"].as_u64().unwrap_or(0);
        backup["generation"] = json!(generation
            .checked_add(1)
            .context("Se agotó el contador de recuperación.")?);
        atomic(path, &backup).await?;
        Ok(backup)
    }
    async fn load_inner(&self, media_id: &str) -> Result<Value> {
        let id = self.identity(media_id).await?;
        let path = self.directory(&id)?.join("editor.json");
        if let Some(value) = self.read_document(&path, &id).await? {
            return Ok(value);
        }
        let meta = self.metadata(media_id).await?;
        let value = json!({
            "schemaVersion":1, "projectId":id, "mediaId":media_id, "revision":0, "generation":0,
            "createdAt":now(), "updatedAt":now(), "name":meta["name"],
            "captions":meta.get("captions").cloned().unwrap_or(json!([])),
            "style":{}, "language":"es", "current":0, "selected":null,
            "mediaRevisions": if id == media_id { vec![id.as_str()] } else { vec![id.as_str(),media_id] }
        });
        // The original project.json is left intact as the migration source.
        atomic(&path, &value).await?;
        Ok(value)
    }
    pub async fn load(&self, media_id: &str) -> Result<Value> {
        let _guard = self.gate.lock().await;
        self.load_inner(media_id).await
    }
    pub async fn save(&self, media_id: &str, body: &Value) -> Result<Value> {
        let _guard = self.gate.lock().await;
        if body["schemaVersion"].as_u64().is_some_and(|v| v > 1) {
            bail!(Conflict("La versión del documento no está admitida."));
        }
        let old = self.load_inner(media_id).await?;
        if old["deleted"] == true || old["archived"] == true {
            bail!(Conflict("Restaura el proyecto antes de editarlo."));
        }
        // Keep the supplied legacy draft even when a newer durable edit wins.
        if body["migration"] == true {
            let directory = self.directory(old["projectId"].as_str().unwrap())?;
            let mut draft = body.clone();
            if let Some(object) = draft.as_object_mut() {
                for field in ["migration", "revision", "mediaId"] {
                    object.remove(field);
                }
            }
            let mut backup = directory.join("legacy-browser.json");
            if fs::try_exists(&backup).await? {
                let prior = fs::read(&backup).await?;
                if serde_json::from_slice::<Value>(&prior).ok().as_ref() != Some(&draft) {
                    backup = directory.join(format!("legacy-browser-{}.json", Uuid::new_v4()));
                    atomic(&backup, &draft).await?;
                }
            } else {
                atomic(&backup, &draft).await?;
            }
            if old["revision"].as_u64().unwrap_or(0) > 0
                || old["generation"].as_u64().unwrap_or(0) > 0
            {
                return Ok(old);
            }
        }
        if body["revision"].as_u64() != old["revision"].as_u64()
            || body["generation"].as_u64().unwrap_or(0) != old["generation"].as_u64().unwrap_or(0)
        {
            bail!(Conflict("El proyecto cambió desde el último guardado. Reabre el proyecto antes de sobrescribirlo."));
        }
        let target = body["mediaId"].as_str().unwrap_or(media_id);
        if self.identity(target).await? != old["projectId"].as_str().unwrap() {
            bail!("El video pertenece a otro proyecto.")
        }
        let meta = self.metadata(target).await?;
        let duration = meta["duration"].as_f64().context("Duración no válida.")?;
        let captions = body["captions"]
            .as_array()
            .context("Subtítulos no válidos.")?;
        if captions.len() > 20_000 {
            bail!("Demasiados subtítulos.")
        }
        let mut normalized = Vec::new();
        for (index, cue) in captions.iter().enumerate() {
            let start = cue["start"].as_f64().context("Inicio no válido.")?;
            let end = cue["end"].as_f64().context("Final no válido.")?;
            let text = cue["text"].as_str().context("Texto no válido.")?;
            if start < 0. || end < start || end > duration + 0.001 || text.chars().count() > 10_000
            {
                bail!("Subtítulo fuera de los límites del video.")
            }
            let id = cue["id"]
                .as_str()
                .filter(|s| s.len() <= 128)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("caption-{index}"));
            let mut value = json!({"id":id,"start":start,"end":end,"text":text});
            if let Some(words) = cue.get("words") {
                // Preserve recognized timing only when it is valid for the displayed text.
                let checked = crate::captions::normalize_captions(&json!([cue]), duration)?;
                if checked.first().is_some_and(|c| !c.words.is_empty()) {
                    value["words"] = words.clone();
                }
            }
            normalized.push(value);
        }
        let language = body["language"]
            .as_str()
            .filter(|s| ["auto", "es", "en", "pt", "fr", "it", "de"].contains(s))
            .unwrap_or("es");
        let current = body["current"].as_f64().unwrap_or(0.).clamp(0., duration);
        let style = crate::captions::normalize_style(&body["style"]);
        let font = crate::fonts::id(style.font);
        let mut value = old.clone();
        value["mediaId"] = json!(target);
        value["revision"] = json!(old["revision"]
            .as_u64()
            .unwrap()
            .checked_add(1)
            .context("Se agotó el contador de revisiones.")?);
        value["updatedAt"] = json!(now());
        value["writerId"] = body["writerId"]
            .as_str()
            .filter(|s| s.len() <= 128)
            .map(|s| json!(s))
            .unwrap_or(Value::Null);
        value["sequence"] = body["sequence"]
            .as_u64()
            .map(|n| json!(n))
            .unwrap_or(Value::Null);
        value["name"] = json!(body["name"]
            .as_str()
            .unwrap_or("Proyecto")
            .chars()
            .take(250)
            .collect::<String>());
        value["captions"] = json!(normalized);
        value["style"] = json!({"preset":style.preset,"size":style.size,"font":font,"mode":style.mode,"highlight":style.highlight,"x":style.x,"y":style.y,"position":"custom"});
        value["language"] = json!(language);
        // Optional and kept as it comes, also if it is of a later version. Version 1.5.0 does
        // not send it, and the stored one stays; null leaves the project without a model.
        match body.get("model") {
            Some(Value::Null) => {
                if let Some(fields) = value.as_object_mut() {
                    fields.remove("model");
                }
            }
            Some(Value::String(model)) if !model.is_empty() && model.len() <= 128 => {
                value["model"] = json!(model);
            }
            _ => {}
        }
        value["current"] = json!(current);
        value["selected"] = body["selected"]
            .as_str()
            .filter(|s| s.len() <= 128)
            .map(|s| json!(s))
            .unwrap_or(Value::Null);
        let revisions = value["mediaRevisions"]
            .as_array_mut()
            .context("Versiones no válidas.")?;
        if !revisions.contains(&json!(target)) {
            revisions.push(json!(target));
        }
        let path = self
            .directory(old["projectId"].as_str().unwrap())?
            .join("editor.json");
        atomic(&path.with_extension("json.bak"), &old).await?;
        atomic(&path, &value).await?;
        Ok(value)
    }
    pub async fn list(&self) -> Result<Value> {
        let _guard = self.gate.lock().await;
        let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut entries = fs::read_dir(self.root.join("projects")).await?;
        while let Some(entry) = entries.next_entry().await? {
            let id = entry.file_name().to_string_lossy().to_string();
            if valid_id(&id).is_err() || !entry.file_type().await?.is_dir() {
                continue;
            }
            // Ignore incomplete imports. Invalid existing manifests remain on disk.
            if let Ok(root) = self.identity(&id).await {
                groups.entry(root).or_default().push(id);
            }
        }
        let mut projects = Vec::new();
        for (id, revisions) in groups {
            let mut value = self.load_inner(&id).await?;
            let mut known = value["mediaRevisions"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            for revision in revisions {
                if !known.contains(&json!(revision)) {
                    known.push(json!(revision));
                }
            }
            value["mediaRevisions"] = json!(known);
            projects.push(value);
        }
        projects.sort_by_key(|p| std::cmp::Reverse(p["updatedAt"].as_u64().unwrap_or(0)));
        Ok(json!(projects))
    }
    pub async fn create_empty(&self, name: &str) -> Result<Value> {
        let id = Uuid::new_v4().to_string();
        let directory = self.directory(&id)?;
        fs::create_dir(&directory).await?;
        atomic(
            &directory.join("project.json"),
            &json!({
                "id":id,"name":name.chars().take(80).collect::<String>(),"empty":true,
                "duration":0,"width":16,"height":9,"frameRate":30,"hasAudio":false,
                "hasSprite":false,"waveform":[]
            }),
        )
        .await?;
        self.load(&id).await
    }

    pub async fn manage(&self, id: &str, body: &Value) -> Result<Value> {
        let _guard = self.gate.lock().await;
        let old = self.load_inner(id).await?;
        if body["revision"] != old["revision"]
            || body["generation"].as_u64().unwrap_or(0) != old["generation"].as_u64().unwrap_or(0)
        {
            bail!(Conflict("El proyecto cambió. Actualiza la biblioteca."));
        }
        let mut value = old.clone();
        if let Some(name) = body["name"].as_str() {
            if name.trim().is_empty() {
                bail!("El nombre no puede estar vacío.")
            }
            value["name"] = json!(name.trim().chars().take(80).collect::<String>());
        }
        if let Some(state) = body["state"].as_str() {
            if !["active", "archived", "trash"].contains(&state) {
                bail!("Estado no válido.")
            }
            value["archived"] = json!(state == "archived");
            value["deleted"] = json!(state == "trash");
        }
        value["revision"] = json!(old["revision"]
            .as_u64()
            .unwrap()
            .checked_add(1)
            .context("Contador agotado.")?);
        value["updatedAt"] = json!(now());
        let path = self
            .directory(old["projectId"].as_str().unwrap())?
            .join("editor.json");
        atomic(&path.with_extension("json.bak"), &old).await?;
        atomic(&path, &value).await?;
        Ok(value)
    }

    pub async fn duplicate(&self, id: &str) -> Result<Value> {
        let mut document = self.load(id).await?;
        let media_id = document["mediaId"].as_str().unwrap().to_owned();
        let mut metadata = self.metadata(&media_id).await?;
        let source = self.directory(&media_id)?;
        let new_id = Uuid::new_v4().to_string();
        let directory = self.directory(&new_id)?;
        fs::create_dir(&directory).await?;
        let result = async {
            let mut files = HashSet::new();
            for key in ["source", "preview"] {
                if let Some(name) = metadata[key].as_str() {
                    if Path::new(name).file_name().and_then(|s| s.to_str()) != Some(name) {
                        bail!("Archivo de medios no válido.")
                    }
                    if files.insert(name.to_owned()) {
                        fs::copy(source.join(name), directory.join(name)).await?;
                    }
                }
            }
            if metadata["hasSprite"] == true {
                fs::copy(
                    source.join(if media_id == "demo" {
                        "demo-sprite.jpg"
                    } else {
                        "sprite.jpg"
                    }),
                    directory.join("sprite.jpg"),
                )
                .await?;
            }
            for key in ["original", "silenceCut"] {
                metadata.as_object_mut().unwrap().remove(key);
            }
            metadata["id"] = json!(new_id);
            atomic(&directory.join("project.json"), &metadata).await?;
            document["projectId"] = json!(new_id);
            document["mediaId"] = json!(new_id);
            document["mediaRevisions"] = json!([new_id]);
            document["revision"] = json!(0);
            document["generation"] = json!(0);
            document["createdAt"] = json!(now());
            document["updatedAt"] = json!(now());
            document["name"] = json!(format!(
                "{} (copia)",
                document["name"].as_str().unwrap_or("Proyecto")
            ));
            document["archived"] = json!(false);
            document["deleted"] = json!(false);
            document["writerId"] = Value::Null;
            document["sequence"] = Value::Null;
            atomic(&directory.join("editor.json"), &document).await?;
            Ok::<_, anyhow::Error>(document)
        }
        .await;
        if result.is_err() {
            let _ = fs::remove_dir_all(directory).await;
        }
        result
    }

    pub async fn session(&self, id: Option<&str>) -> Result<Value> {
        let _guard = self.gate.lock().await;
        let path = self.root.join("session.json");
        if let Some(id) = id {
            self.metadata(id).await?;
            atomic(&path, &json!({"id":id})).await?;
        }
        match fs::read(path).await {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Ok(json!({"id":"demo","persisted":false}))
            }
            Err(e) => Err(e.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn fixture(root: &Path, id: &str, original: Option<&str>) {
        let directory = root.join("projects").join(id);
        fs::create_dir_all(&directory).await.unwrap();
        let mut meta = json!({"id":id,"name":"Video.mp4","duration":10,"source":"source.mp4","preview":"source.mp4"});
        if let Some(parent) = original {
            meta["original"] = json!({"id":parent,"captions":[]});
        }
        fs::write(
            directory.join("project.json"),
            serde_json::to_vec(&meta).unwrap(),
        )
        .await
        .unwrap();
    }
    fn draft(revision: u64, text: &str) -> Value {
        json!({"revision":revision,"name":text,"captions":[{"id":"cue-a","start":1.,"end":4.,"text":text}],"style":{"font":"georgia","mode":"word","x":34,"y":61},"language":"en","current":2.5,"selected":"cue-a"})
    }

    #[tokio::test]
    async fn every_bundled_font_survives_durable_normalization() {
        let temp = tempfile::tempdir().unwrap();
        let id = Uuid::new_v4().to_string();
        fixture(temp.path(), &id, None).await;
        let store = Store::new(temp.path().into());
        for (revision, font) in crate::fonts::catalog().iter().enumerate() {
            let mut document = draft(revision as u64, "Español: ¡qué emoción!");
            document["style"]["font"] = json!(font.id);
            let saved = store.save(&id, &document).await.unwrap();
            assert_eq!(saved["style"]["font"], font.id);
            assert_eq!(
                crate::captions::normalize_style(&saved["style"]).font,
                font.family
            );
        }
    }

    #[tokio::test]
    async fn the_model_is_optional_and_survives_clients_that_do_not_know_it() {
        let temp = tempfile::tempdir().unwrap();
        let id = Uuid::new_v4().to_string();
        fixture(temp.path(), &id, None).await;
        let store = Store::new(temp.path().into());
        // A document of version 1.5.0 has no model, and saving it adds none.
        let saved = store.save(&id, &draft(0, "Uno")).await.unwrap();
        assert!(saved.get("model").is_none());
        let mut chosen = draft(1, "Dos");
        chosen["model"] = json!("parakeet");
        let saved = store.save(&id, &chosen).await.unwrap();
        assert_eq!(saved["model"], "parakeet");
        assert_eq!(saved["language"], "en");
        // Version 1.5.0 sends no model.
        let saved = store.save(&id, &draft(2, "Tres")).await.unwrap();
        assert_eq!(saved["model"], "parakeet");
        // Neither archiving, restoring nor duplicating lose it.
        for (revision, state) in [(3, "archived"), (4, "trash"), (5, "active")] {
            let change = json!({"revision":revision,"state":state});
            let changed = store.manage(&id, &change).await.unwrap();
            assert_eq!(changed["model"], "parakeet", "{state}");
        }
        let folder = temp.path().join("projects").join(&id);
        fs::write(folder.join("source.mp4"), "video").await.unwrap();
        assert_eq!(store.duplicate(&id).await.unwrap()["model"], "parakeet");
        // The one of a later version is kept as it is, and only null removes it.
        for (revision, model, expected) in [
            (6, json!("futuro"), json!("futuro")),
            (7, json!(""), json!("futuro")),
            (8, json!("x".repeat(129)), json!("futuro")),
            (9, json!(7), json!("futuro")),
        ] {
            chosen["revision"] = json!(revision);
            chosen["model"] = model;
            assert_eq!(store.save(&id, &chosen).await.unwrap()["model"], expected);
        }
        chosen["revision"] = json!(10);
        chosen["model"] = Value::Null;
        let saved = store.save(&id, &chosen).await.unwrap();
        assert!(saved.get("model").is_none());
    }

    #[tokio::test]
    async fn library_lifecycle_is_recoverable_and_copies_media_independently() {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir(temp.path().join("projects")).await.unwrap();
        let store = Store::new(temp.path().into());
        let empty = store.create_empty("Vacío").await.unwrap();
        let id = empty["projectId"].as_str().unwrap();
        assert!(store.metadata(id).await.unwrap()["empty"] == true);
        let archived = store
            .manage(id, &json!({"revision":0,"state":"archived"}))
            .await
            .unwrap();
        assert!(store
            .save(id, &archived)
            .await
            .unwrap_err()
            .is::<Conflict>());
        assert!(store
            .manage(id, &json!({"revision":0,"state":"active"}))
            .await
            .unwrap_err()
            .is::<Conflict>());
        let restored = store
            .manage(id, &json!({"revision":1,"state":"active"}))
            .await
            .unwrap();
        assert_eq!(restored["archived"], false);
        let media_id = Uuid::new_v4().to_string();
        fixture(temp.path(), &media_id, None).await;
        let source = temp
            .path()
            .join("projects")
            .join(&media_id)
            .join("source.mp4");
        fs::write(&source, b"original media").await.unwrap();
        let saved = store
            .save(&media_id, &draft(0, "Subtítulos"))
            .await
            .unwrap();
        let copy = store.duplicate(&media_id).await.unwrap();
        let copy_id = copy["mediaId"].as_str().unwrap();
        assert_ne!(copy_id, media_id);
        assert_eq!(copy["captions"], saved["captions"]);
        fs::write(&source, b"changed original").await.unwrap();
        assert_eq!(
            fs::read(
                temp.path()
                    .join("projects")
                    .join(copy_id)
                    .join("source.mp4")
            )
            .await
            .unwrap(),
            b"original media"
        );
        store
            .manage(&media_id, &json!({"revision":1,"state":"trash"}))
            .await
            .unwrap();
        assert!(fs::try_exists(source).await.unwrap());
        assert_eq!(store.load(copy_id).await.unwrap()["deleted"], false);
    }

    #[tokio::test]
    async fn projects_survive_restart_without_mixing_edits_and_reject_stale_saves() {
        let temp = tempfile::tempdir().unwrap();
        let a = Uuid::new_v4().to_string();
        let b = Uuid::new_v4().to_string();
        fixture(temp.path(), &a, None).await;
        fixture(temp.path(), &b, None).await;
        let store = Store::new(temp.path().into());
        let saved = store.save(&a, &draft(0, "Project A")).await.unwrap();
        assert_eq!(saved["revision"], 1);
        assert_eq!(saved["style"]["font"], "georgia");
        store.save(&b, &draft(0, "Project B")).await.unwrap();
        assert!(store
            .save(&a, &draft(0, "Stale"))
            .await
            .unwrap_err()
            .is::<Conflict>());
        drop(store);
        let store = Store::new(temp.path().into());
        assert_eq!(store.load(&a).await.unwrap()["name"], "Project A");
        assert_eq!(store.load(&b).await.unwrap()["name"], "Project B");
        assert_eq!(store.list().await.unwrap().as_array().unwrap().len(), 2);
        let mut wrong = draft(1, "Other video");
        wrong["mediaId"] = json!(b);
        assert!(store.save(&a, &wrong).await.is_err());
        assert!(store.load("../private").await.is_err());
        let meta: Value = serde_json::from_slice(
            &fs::read(temp.path().join("projects").join(&a).join("project.json"))
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(meta["name"], "Video.mp4");
    }

    #[tokio::test]
    async fn legacy_draft_migrates_once_and_retains_empty_cues_and_recognized_words() {
        let temp = tempfile::tempdir().unwrap();
        let id = Uuid::new_v4().to_string();
        fixture(temp.path(), &id, None).await;
        let store = Store::new(temp.path().into());
        let mut body = draft(0, "Hola mundo");
        body["migration"] = json!(true);
        body["captions"] = json!([
            {"id":"words","start":1,"end":4,"text":"Hola mundo","words":[{"text":"Hola","start":1.2,"end":2.},{"text":"mundo","start":3.,"end":3.8}]},
            {"id":"blank","start":5,"end":6,"text":""}
        ]);
        let first = store.save(&id, &body).await.unwrap();
        assert_eq!(first["captions"][0]["words"][1]["start"], 3.);
        assert_eq!(first["captions"][1]["text"], "");
        assert_eq!(store.save(&id, &body).await.unwrap(), first);
        let invalid = json!({"revision":1,"captions":[{"start":9,"end":11,"text":"Outside"}]});
        assert!(store.save(&id, &invalid).await.is_err());
        assert_eq!(store.load(&id).await.unwrap(), first);
    }

    #[tokio::test]
    async fn cuts_are_revisions_of_one_project_and_original_can_be_restored() {
        let temp = tempfile::tempdir().unwrap();
        let a = Uuid::new_v4().to_string();
        let cut = Uuid::new_v4().to_string();
        fixture(temp.path(), &a, None).await;
        fixture(temp.path(), &cut, Some(&a)).await;
        let store = Store::new(temp.path().into());
        store.save(&a, &draft(0, "Original")).await.unwrap();
        let saved = store.save(&cut, &draft(1, "Cut")).await.unwrap();
        assert_eq!(saved["projectId"], a);
        assert_eq!(saved["mediaId"], cut);
        let list = store.list().await.unwrap();
        assert_eq!(list.as_array().unwrap().len(), 1);
        assert_eq!(list[0]["mediaRevisions"].as_array().unwrap().len(), 2);
        drop(store);
        let store = Store::new(temp.path().into());
        assert_eq!(store.load(&a).await.unwrap()["mediaId"], cut);
        store.save(&a, &draft(2, "Restored")).await.unwrap();
        drop(store);
        let store = Store::new(temp.path().into());
        let restored = store.load(&cut).await.unwrap();
        assert_eq!(restored["mediaId"], a);
        assert_eq!(restored["name"], "Restored");
    }

    #[tokio::test]
    async fn corrupt_primary_recovers_backup_and_future_schema_is_preserved() {
        let temp = tempfile::tempdir().unwrap();
        let id = Uuid::new_v4().to_string();
        fixture(temp.path(), &id, None).await;
        let store = Store::new(temp.path().into());
        let first = store.save(&id, &draft(0, "First")).await.unwrap();
        store.save(&id, &draft(1, "Second")).await.unwrap();
        let path = temp.path().join("projects").join(&id).join("editor.json");
        fs::write(&path, b"{interrupted").await.unwrap();
        let recovered = store.load(&id).await.unwrap();
        assert_eq!(recovered["captions"], first["captions"]);
        assert_eq!(recovered["generation"], 1);
        assert!(store
            .save(&id, &draft(1, "Old browser after recovery"))
            .await
            .unwrap_err()
            .is::<Conflict>());
        fs::remove_file(&path).await.unwrap();
        assert_eq!(
            store.load(&id).await.unwrap()["captions"],
            first["captions"]
        );
        let future = json!({"schemaVersion":99,"projectId":id,"revision":100});
        fs::write(&path, serde_json::to_vec(&future).unwrap())
            .await
            .unwrap();
        assert!(store.load(&id).await.unwrap_err().is::<Conflict>());
        assert_eq!(
            serde_json::from_slice::<Value>(&fs::read(path).await.unwrap()).unwrap(),
            future
        );
    }

    #[tokio::test]
    async fn failed_backup_write_keeps_primary_and_cleans_temporary_files() {
        let temp = tempfile::tempdir().unwrap();
        let id = Uuid::new_v4().to_string();
        fixture(temp.path(), &id, None).await;
        let store = Store::new(temp.path().into());
        let initial = store.load(&id).await.unwrap();
        let dir = temp.path().join("projects").join(&id);
        fs::create_dir(dir.join("editor.json.bak")).await.unwrap();
        assert!(store.save(&id, &draft(0, "Cannot commit")).await.is_err());
        assert_eq!(store.load(&id).await.unwrap(), initial);
        let mut entries = fs::read_dir(dir).await.unwrap();
        while let Some(entry) = entries.next_entry().await.unwrap() {
            assert!(!entry.file_name().to_string_lossy().ends_with(".tmp"));
        }
    }

    #[tokio::test]
    async fn simultaneous_writers_cannot_silently_overwrite_each_other() {
        let temp = tempfile::tempdir().unwrap();
        let id = Uuid::new_v4().to_string();
        fixture(temp.path(), &id, None).await;
        let store = Store::new(temp.path().into());
        let a = draft(0, "A");
        let b = draft(0, "B");
        let (first, second) = tokio::join!(store.save(&id, &a), store.save(&id, &b));
        assert_ne!(first.is_ok(), second.is_ok());
        let name = store.load(&id).await.unwrap()["name"].clone();
        assert!(name == "A" || name == "B");
        assert_eq!(store.session(None).await.unwrap()["id"], "demo");
        store.session(Some(&id)).await.unwrap();
        drop(store);
        assert_eq!(
            Store::new(temp.path().into()).session(None).await.unwrap()["id"],
            id
        );
    }
}
