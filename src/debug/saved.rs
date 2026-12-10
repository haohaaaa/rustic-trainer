//! Persistent Lua script library. All operations run on its dedicated worker.
use std::fs;
use std::io::{self, Read};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{MAX_SOURCE, pipe};

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Entry {
    pub id: String,
    pub name: String,
    pub description: String,
    pub created_at: u64,
}

pub(super) struct Request {
    pub method: String,
    pub params: Value,
    pub reply: Sender<Result<Value, String>>,
}

#[derive(Clone)]
pub(super) struct Library(Arc<LibraryWorker>);

struct LibraryWorker {
    sender: Option<Sender<Request>>,
    worker: Option<JoinHandle<()>>,
}

impl Drop for LibraryWorker {
    fn drop(&mut self) {
        self.sender.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Library {
    pub fn start(data_dir: &Path) -> io::Result<Self> {
        let directory = data_dir.join("saved-lua");
        let (tx, rx) = mpsc::channel::<Request>();
        let worker = std::thread::Builder::new()
            .name("re4r-saved-lua".into())
            .spawn(move || {
                let store = Store(directory);
                while let Ok(request) = rx.recv() {
                    let result = store
                        .call(&request.method, &request.params)
                        .map_err(|error| error.to_string());
                    let _ = request.reply.send(result);
                }
            })?;
        Ok(Self(Arc::new(LibraryWorker {
            sender: Some(tx),
            worker: Some(worker),
        })))
    }

    pub fn request(
        &self,
        method: &str,
        params: Value,
    ) -> Result<Receiver<Result<Value, String>>, String> {
        let (tx, rx) = mpsc::channel();
        self.0
            .sender
            .as_ref()
            .expect("live library sender")
            .send(Request {
                method: method.into(),
                params,
                reply: tx,
            })
            .map_err(|_| "Script library worker stopped".to_owned())?;
        Ok(rx)
    }

    pub fn call(&self, method: &str, params: Value) -> Result<Value, String> {
        self.request(method, params)?
            .recv()
            .map_err(|_| "Script library worker stopped".to_owned())?
    }
}

struct Store(PathBuf);

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn required<'a>(params: &'a Value, field: &str) -> io::Result<&'a str> {
    params
        .get(field)
        .and_then(Value::as_str)
        .ok_or_else(|| invalid(&format!("{field} must be a string")))
}

fn validate_source(source: &str) -> io::Result<()> {
    if source.trim().is_empty() || source.len() > MAX_SOURCE {
        return Err(invalid("source must contain 1–65536 UTF-8 bytes"));
    }
    Ok(())
}

fn validate_entry(entry: &Entry) -> io::Result<()> {
    if entry.name.trim().is_empty() || entry.name.len() > 256 || entry.description.len() > 4096 {
        return Err(invalid(
            "name must contain 1–256 bytes; description must be at most 4096 bytes",
        ));
    }
    Ok(())
}

fn read_bounded(path: &Path, max: usize) -> io::Result<String> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || meta.file_attributes() & 0x400 != 0 || meta.len() > max as u64 {
        return Err(invalid("not a regular file or file is too large"));
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(max as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > max {
        return Err(invalid("file is too large"));
    }
    String::from_utf8(bytes).map_err(|_| invalid("file is not UTF-8"))
}

fn replace(path: &Path, content: &[u8]) -> io::Result<()> {
    crate::fs_util::replace_file(path, content)
}

impl Store {
    fn recovery_dir(&self) -> io::Result<PathBuf> {
        let recovery = self.0.join("recovery");
        fs::create_dir_all(&recovery)?;
        let metadata = fs::symlink_metadata(&recovery)?;
        if !metadata.is_dir() || metadata.file_attributes() & 0x400 != 0 {
            return Err(invalid("invalid recovery directory"));
        }
        Ok(recovery)
    }
    fn entry_dir(&self, id: &str) -> io::Result<PathBuf> {
        if id.len() != 32
            || !id
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            return Err(invalid("invalid script ID"));
        }
        let dir = self.0.join(id);
        let metadata = fs::symlink_metadata(&dir)?;
        if !metadata.is_dir() || metadata.file_attributes() & 0x400 != 0 {
            return Err(invalid("invalid script directory"));
        }
        Ok(dir)
    }

    fn get(&self, id: &str) -> io::Result<(Entry, String)> {
        let dir = self.entry_dir(id)?;
        let entry: Entry =
            serde_json::from_str(&read_bounded(&dir.join(format!("{id}.json")), 16 * 1024)?)?;
        if entry.id != id {
            return Err(invalid("script metadata ID does not match"));
        }
        validate_entry(&entry)?;
        let source = read_bounded(&dir.join(format!("{id}.lua")), MAX_SOURCE)?;
        validate_source(&source)?;
        Ok((entry, source))
    }

    fn call(&self, method: &str, params: &Value) -> io::Result<Value> {
        fs::create_dir_all(&self.0)?;
        let root = fs::symlink_metadata(&self.0)?;
        if !root.is_dir() || root.file_attributes() & 0x400 != 0 {
            return Err(invalid("invalid script library directory"));
        }
        match method {
            "list" => {
                let mut entries = Vec::new();
                let mut errors = Vec::new();
                for item in fs::read_dir(&self.0)? {
                    let item = item?;
                    let id = item.file_name().to_string_lossy().into_owned();
                    if id == "recovery" {
                        continue;
                    }
                    match self.get(&id) {
                        Ok((entry, _)) => entries.push(entry),
                        Err(error) => errors.push(format!("{id}: {error}")),
                    }
                }
                entries.sort_by(|a, b| {
                    a.name
                        .to_lowercase()
                        .cmp(&b.name.to_lowercase())
                        .then(a.id.cmp(&b.id))
                });
                Ok(json!({"items": entries, "errors": errors}))
            }
            "get" => {
                let id = required(params, "id")?;
                let (entry, source) = self.get(id)?;
                let source_path = self.entry_dir(id)?.join(format!("{id}.lua"));
                Ok(json!({"entry": entry, "source": source, "source_path": source_path.to_str()}))
            }
            "save" => {
                let source = required(params, "source")?;
                validate_source(source)?;
                let id = pipe::new_session_id()?;
                let entry = Entry {
                    id: id.clone(),
                    name: required(params, "name")?.to_owned(),
                    description: params
                        .get("description")
                        .map(|value| {
                            value
                                .as_str()
                                .ok_or_else(|| invalid("description must be a string"))
                        })
                        .transpose()?
                        .unwrap_or("")
                        .to_owned(),
                    created_at: SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs(),
                };
                validate_entry(&entry)?;
                let dir = self.0.join(&id);
                fs::create_dir(&dir)?;
                let write = || -> io::Result<()> {
                    replace(&dir.join(format!("{id}.lua")), source.as_bytes())?;
                    replace(
                        &dir.join(format!("{id}.json")),
                        &serde_json::to_vec_pretty(&entry)?,
                    )?;
                    Ok(())
                };
                if let Err(error) = write() {
                    let recovery = self.recovery_dir()?;
                    fs::rename(&dir, recovery.join(format!("{id}-failed")))?;
                    return Err(error);
                }
                Ok(json!(entry))
            }
            "update" => {
                let id = required(params, "id")?;
                let (mut entry, old_source) = self.get(id)?;
                if let Some(name) = params.get("name") {
                    entry.name = name
                        .as_str()
                        .ok_or_else(|| invalid("name must be a string"))?
                        .to_owned();
                }
                if let Some(description) = params.get("description") {
                    entry.description = description
                        .as_str()
                        .ok_or_else(|| invalid("description must be a string"))?
                        .to_owned();
                }
                validate_entry(&entry)?;
                let source = params
                    .get("source")
                    .map(|v| v.as_str().ok_or_else(|| invalid("source must be a string")))
                    .transpose()?;
                if let Some(source) = source {
                    validate_source(source)?;
                }
                let dir = self.entry_dir(id)?;
                let source_path = dir.join(format!("{id}.lua"));
                if let Some(source) = source {
                    replace(&source_path, source.as_bytes())?;
                }
                if let Err(error) = replace(
                    &dir.join(format!("{id}.json")),
                    &serde_json::to_vec_pretty(&entry)?,
                ) {
                    if source.is_some() {
                        replace(&source_path, old_source.as_bytes()).map_err(|rollback| {
                            io::Error::other(format!("{error}; source rollback failed: {rollback}"))
                        })?;
                    }
                    return Err(error);
                }
                Ok(json!(entry))
            }
            "delete" => {
                let id = required(params, "id")?;
                let dir = self.entry_dir(id)?;
                let recovery = self.recovery_dir()?;
                let destination = recovery.join(format!("{id}-{}", pipe::new_session_id()?));
                fs::rename(dir, destination)?;
                Ok(json!({"id": id, "deleted": true}))
            }
            _ => Err(invalid("unknown library method")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_persists_validates_and_recovers_deleted_entries()
    -> Result<(), Box<dyn std::error::Error>> {
        let root =
            std::env::temp_dir().join(format!("re4r-saved-test-{}", pipe::new_session_id()?));
        fs::create_dir(&root)?;
        let library = Library::start(&root)?;
        let saved = library.call(
            "save",
            json!({"name":"Location", "description":"Read position", "source":"return 1"}),
        )?;
        let id = saved["id"].as_str().ok_or("missing id")?.to_owned();
        let loaded = library.call("get", json!({"id":id}))?;
        assert_eq!(loaded["source"], "return 1");
        assert!(library.call("get", json!({"id":"../escape"})).is_err());
        assert!(
            library
                .call(
                    "update",
                    json!({"id":id,"source":"x".repeat(MAX_SOURCE + 1)})
                )
                .is_err()
        );
        assert_eq!(library.call("get", json!({"id":id}))?["source"], "return 1");
        library.call(
            "update",
            json!({"id":id,"name":"Renamed", "description":"changed"}),
        )?;
        let path = loaded["source_path"].as_str().ok_or("missing path")?;
        fs::write(path, "return 2")?;
        let second = Library::start(&root)?;
        let revised = second.call("get", json!({"id":id}))?;
        assert_eq!(revised["source"], "return 2");
        assert_eq!(revised["entry"]["name"], "Renamed");
        {
            use std::os::windows::fs::OpenOptionsExt;
            use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;
            let metadata_path = root.join("saved-lua").join(&id).join(format!("{id}.json"));
            let locked = fs::OpenOptions::new()
                .read(true)
                .share_mode(FILE_SHARE_READ.0)
                .open(metadata_path)?;
            assert!(
                library
                    .call(
                        "update",
                        json!({"id":id,"name":"Failed", "source":"return 3"})
                    )
                    .is_err()
            );
            drop(locked);
            let after_failure = library.call("get", json!({"id":id}))?;
            assert_eq!(after_failure["source"], "return 2");
            assert_eq!(after_failure["entry"]["name"], "Renamed");
        }
        library.call("delete", json!({"id":id}))?;
        assert!(library.call("get", json!({"id":id})).is_err());
        assert_eq!(
            library.call("list", json!({}))?["items"]
                .as_array()
                .ok_or("invalid list")?
                .len(),
            0
        );
        assert_eq!(fs::read_dir(root.join("saved-lua/recovery"))?.count(), 1);
        drop(second);
        drop(library);
        let _ = std::process::Command::new("trash").arg(&root).status();
        Ok(())
    }

    #[test]
    fn library_serializes_concurrent_writes_and_reports_corrupt_entries()
    -> Result<(), Box<dyn std::error::Error>> {
        let root =
            std::env::temp_dir().join(format!("re4r-saved-test-{}", pipe::new_session_id()?));
        fs::create_dir(&root)?;
        let library = Library::start(&root)?;
        let threads: Vec<_> = (0..8)
            .map(|n| {
                let library = library.clone();
                std::thread::spawn(move || {
                    library.call(
                        "save",
                        json!({"name":format!("Script {n}"),"source":"return 1"}),
                    )
                })
            })
            .collect();
        for thread in threads {
            thread.join().map_err(|_| "worker panic")??;
        }
        let dir = root.join("saved-lua").join("bad-entry");
        fs::create_dir(&dir)?;
        let list = library.call("list", json!({}))?;
        assert_eq!(list["items"].as_array().ok_or("invalid list")?.len(), 8);
        assert_eq!(list["errors"].as_array().ok_or("invalid errors")?.len(), 1);
        drop(library);
        let _ = std::process::Command::new("trash").arg(&root).status();
        Ok(())
    }
}
