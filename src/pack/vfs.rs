//! Managed Staging VFS for RE4R runtime mod packs.
//!
//! Instead of patching `re4.exe`'s Denuvo-protected PE import table, this module projects
//! active pack virtual paths (`natives/stm/...`) into `<game_dir>/natives/stm/` using
//! private copies,
//! tracks every staged file, refuses to clobber unmanaged pre-existing files unless they
//! were staged by this VFS, and cleans up every staged entry on unequip or hot-reload.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{self, ErrorKind};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use windows::Win32::Storage::FileSystem::MoveFileW;
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::core::PCWSTR;

use super::file_identity::FileIdentity;

const MANIFEST_FILE: &str = ".re4r-pack-vfs.json";
const MANIFEST_VERSION: u32 = 1;

static STAGED_STATE: Mutex<Option<StagedState>> = Mutex::new(None);
static TRANSACTION_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Serialize, Deserialize, Default)]
struct PersistedManifest {
    version: u32,
    active: BTreeMap<String, String>,
    identities: BTreeMap<String, FileIdentity>,
    created_dirs: Vec<String>,
}

#[derive(Default)]
struct StagedState {
    game_natives_stm: Option<PathBuf>,
    manifest_loaded: bool,
    /// Virtual path -> staged absolute path inside `<game_dir>/natives/stm/` -> source path.
    active: HashMap<String, StagedEntry>,
    /// Directories we created so we can prune empty ones on cleanup.
    created_dirs: Vec<PathBuf>,
}

#[derive(Clone)]
struct StagedEntry {
    staged_path: PathBuf,
    source_path: PathBuf,
    identity: FileIdentity,
}

impl StagedEntry {
    fn owns_file(&self) -> bool {
        FileIdentity::read(&self.staged_path) == Some(self.identity)
    }
}

impl StagedState {
    fn ensure_manifest_loaded(&mut self, stm_root: &Path) {
        if self.manifest_loaded {
            return;
        }
        self.manifest_loaded = true;
        let manifest_path = stm_root.join(MANIFEST_FILE);
        let Ok(raw) = fs::read_to_string(&manifest_path) else {
            return;
        };
        let Ok(manifest) = serde_json::from_str::<PersistedManifest>(&raw) else {
            return;
        };
        if manifest.version != MANIFEST_VERSION {
            return;
        }
        for (vpath, src) in manifest.active {
            let Some(staged_path) = staging_path(stm_root, &vpath) else {
                continue;
            };
            let source_path = PathBuf::from(src);
            let Some(identity) = FileIdentity::read(&staged_path) else {
                continue;
            };
            if manifest.identities.get(&vpath) != Some(&identity) {
                continue;
            }
            self.active.insert(
                vpath,
                StagedEntry {
                    staged_path,
                    source_path,
                    identity,
                },
            );
        }
        for rel_dir in manifest.created_dirs {
            if let Some(dir) = staging_path(stm_root, &rel_dir) {
                self.created_dirs.push(dir);
            }
        }
        if !self.active.is_empty() {
            log::info!(
                "Pack VFS: recovered {} staged file(s) from previous session manifest.",
                self.active.len()
            );
        }
    }

    fn prune_created_dirs(&mut self) {
        let mut seen = HashSet::new();
        for dir in self.created_dirs.drain(..).rev() {
            if seen.insert(dir.clone()) {
                let _ = fs::remove_dir(&dir);
            }
        }
    }

    fn save_manifest(
        stm_root: &Path,
        entries: &HashMap<String, StagedEntry>,
        directories: impl IntoIterator<Item = impl AsRef<Path>>,
    ) -> io::Result<()> {
        let manifest_path = stm_root.join(MANIFEST_FILE);
        let mut active = BTreeMap::new();
        let mut identities = BTreeMap::new();
        for (vpath, entry) in entries {
            active.insert(
                vpath.clone(),
                entry.source_path.to_string_lossy().into_owned(),
            );
            identities.insert(vpath.clone(), entry.identity);
        }
        let mut seen_dirs = HashSet::new();
        let mut created_dirs = Vec::new();
        for dir in directories {
            if let Ok(rel) = dir.as_ref().strip_prefix(stm_root) {
                let rel_str = rel.to_string_lossy().replace('\\', "/");
                if !rel_str.is_empty() && seen_dirs.insert(rel_str.clone()) {
                    created_dirs.push(rel_str);
                }
            }
        }
        if active.is_empty() && created_dirs.is_empty() {
            return match fs::remove_file(&manifest_path) {
                Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
                result => result,
            };
        }
        let manifest = PersistedManifest {
            version: MANIFEST_VERSION,
            active,
            identities,
            created_dirs,
        };
        super::user_presets::save_json(&manifest_path, &manifest, MANIFEST_FILE)
    }
}

fn staging_path(root: &Path, relative: &str) -> Option<PathBuf> {
    super::v3::check_relative(relative).then(|| root.join(relative))
}

fn resolve_game_natives_stm() -> Option<PathBuf> {
    let mut buf = [0u16; 1024];
    let len = unsafe { GetModuleFileNameW(None, &mut buf) } as usize;
    if len == 0 || len >= buf.len() {
        return None;
    }
    let exe_path = PathBuf::from(String::from_utf16_lossy(&buf[..len]));
    let game_dir = exe_path.parent()?;
    // Respect existing casing (`Natives/STM` vs `natives/stm`).
    let natives = if game_dir.join("Natives").is_dir() {
        game_dir.join("Natives")
    } else {
        game_dir.join("natives")
    };
    let stm = if natives.join("STM").is_dir() {
        natives.join("STM")
    } else {
        natives.join("stm")
    };
    Some(stm)
}

/// Publish prepared mappings, restoring displaced files if staging fails.
pub fn set_mappings(files: &HashMap<String, PathBuf>) -> Result<(), String> {
    let mut guard = STAGED_STATE
        .lock()
        .map_err(|_| "Pack VFS lock unavailable.")?;
    let state = guard.get_or_insert_with(StagedState::default);
    let stm_root = state
        .game_natives_stm
        .clone()
        .or_else(resolve_game_natives_stm)
        .ok_or("Could not resolve game natives/stm directory.")?;
    state.game_natives_stm = Some(stm_root.clone());
    apply_mappings_in_root(state, &stm_root, files)
}

pub fn check_mappings(files: &HashMap<String, PathBuf>) -> Result<(), String> {
    let mut guard = STAGED_STATE
        .lock()
        .map_err(|_| "Pack VFS lock unavailable.")?;
    let state = guard.get_or_insert_with(StagedState::default);
    let root = state
        .game_natives_stm
        .clone()
        .or_else(resolve_game_natives_stm)
        .ok_or("Could not resolve game natives/stm directory.")?;
    state.ensure_manifest_loaded(&root);
    preflight(state, &root, files).map(|_| ())
}

fn preflight<'a>(
    state: &StagedState,
    root: &Path,
    files: &'a HashMap<String, PathBuf>,
) -> Result<BTreeMap<&'a str, &'a Path>, String> {
    let wanted: BTreeMap<_, _> = files
        .iter()
        .map(|(key, path)| (key.as_str(), path.as_path()))
        .collect();
    let resolved_root = root.canonicalize().ok();
    for (&path, &source) in &wanted {
        for (boundary, _) in path.match_indices('/') {
            if wanted.contains_key(&path[..boundary]) {
                return Err(format!(
                    "Conflicting staged file and directory: {:?} and {path:?}",
                    &path[..boundary]
                ));
            }
        }
        if !source.is_file() {
            return Err(format!("Missing source for {path:?}: {}", source.display()));
        }
        let target =
            staging_path(root, path).ok_or_else(|| format!("Invalid staged path {path:?}"))?;
        if path
            .split('/')
            .next()
            .is_some_and(|segment| segment.starts_with(".re4r-pack-vfs"))
        {
            return Err(format!("Reserved staged path {path:?}"));
        }
        let target_exists = match fs::symlink_metadata(&target) {
            Ok(_) => true,
            Err(err) if err.kind() == ErrorKind::NotFound => false,
            Err(err) => return Err(format!("Could not inspect {path:?}: {err}")),
        };
        if target_exists && !state.active.get(path).is_some_and(StagedEntry::owns_file) {
            return Err(format!(
                "External file already occupies natives/stm/{path}."
            ));
        }
        for parent in target
            .ancestors()
            .skip(1)
            .take_while(|parent| *parent != root)
        {
            match fs::symlink_metadata(parent) {
                Err(err) if err.kind() == ErrorKind::NotFound => continue,
                Err(err) => return Err(format!("Could not inspect {}: {err}", parent.display())),
                Ok(_) => {}
            }
            if !parent.is_dir()
                || !parent.canonicalize().is_ok_and(|real| {
                    resolved_root
                        .as_ref()
                        .is_some_and(|root| real.starts_with(root))
                })
            {
                return Err(format!(
                    "Invalid staged parent for {path:?}: {}",
                    parent.display()
                ));
            }
            break; // Resolving this directory also resolves all of its ancestors.
        }
    }
    Ok(wanted)
}

fn apply_mappings_in_root(
    state: &mut StagedState,
    stm_root: &Path,
    files: &HashMap<String, PathBuf>,
) -> Result<(), String> {
    state.ensure_manifest_loaded(stm_root);
    let wanted = preflight(state, stm_root, files)?;
    let mut next = state.active.clone();
    let removed: Vec<_> = state
        .active
        .iter()
        .filter(|(vpath, entry)| {
            wanted.get(vpath.as_str()).copied() != Some(entry.source_path.as_path())
                || !entry.owns_file()
        })
        .map(|(path, entry)| (path.as_str(), entry))
        .collect();
    let mut backups = Vec::new();
    let mut staged = Vec::new();
    let mut created_dirs = Vec::new();
    let mut transaction_dir = None;
    let result = (|| -> Result<(), String> {
        for (path, entry) in removed {
            next.remove(path);
            if !entry.owns_file() {
                continue;
            }
            let directory = staging_transaction_dir(stm_root, &mut transaction_dir)?;
            let backup = directory.join(format!("old-{}", backups.len()));
            move_without_replacement(&entry.staged_path, &backup)
                .map_err(|err| format!("Could not move {path:?}: {err}"))?;
            backups.push((entry.staged_path.clone(), backup));
        }
        for (path, source_path) in &wanted {
            if next.contains_key(*path) {
                continue;
            }
            let target = stm_root.join(path);
            if let Some(parent) = target.parent() {
                record_and_create_dirs(stm_root, parent, &mut created_dirs);
            }
            let directory = staging_transaction_dir(stm_root, &mut transaction_dir)?;
            let pending = directory.join(format!("new-{}", staged.len()));
            let identity = stage_file(source_path, &pending, &target)
                .map_err(|err| format!("Could not stage {path:?}: {err}"))?;
            staged.push((target.clone(), identity));
            next.insert(
                (*path).to_owned(),
                StagedEntry {
                    staged_path: target,
                    source_path: (*source_path).to_path_buf(),
                    identity,
                },
            );
        }
        StagedState::save_manifest(
            stm_root,
            &next,
            state.created_dirs.iter().chain(&created_dirs),
        )
        .map_err(|err| format!("Could not commit the pack staging index: {err}"))?;
        Ok(())
    })();
    if let Err(err) = result {
        let mut errors = vec![err];
        for (path, identity) in staged.iter().rev() {
            if FileIdentity::read(path) == Some(*identity)
                && let Err(err) = fs::remove_file(path)
            {
                errors.push(format!("Could not remove {}: {err}", path.display()));
            }
        }
        for (target, backup) in backups.iter().rev() {
            if let Err(err) = move_without_replacement(backup, target) {
                errors.push(format!(
                    "Could not restore {}; backup at {}: {err}",
                    target.display(),
                    backup.display()
                ));
            }
        }
        for dir in created_dirs.iter().rev() {
            let _ = fs::remove_dir(dir);
        }
        if let Some(dir) = transaction_dir {
            let _ = fs::remove_dir(dir);
        }
        return Err(errors.join(". "));
    }

    for (_, backup) in backups {
        let _ = fs::remove_file(backup);
    }
    if let Some(dir) = transaction_dir {
        let _ = fs::remove_dir(dir);
    }
    state.active = next;
    state.created_dirs.extend(created_dirs);
    if state.active.is_empty() {
        state.prune_created_dirs();
        if let Err(err) = StagedState::save_manifest(stm_root, &state.active, &state.created_dirs) {
            log::warn!("Pack VFS: could not remove the empty staging index: {err}");
        }
    }
    if !staged.is_empty() {
        log::info!(
            "Pack VFS: {} active staged file(s) ({} newly staged).",
            state.active.len(),
            staged.len()
        );
    }
    Ok(())
}

fn staging_transaction_dir<'a>(
    root: &Path,
    directory: &'a mut Option<PathBuf>,
) -> Result<&'a Path, String> {
    if directory.is_none() {
        loop {
            let number = TRANSACTION_ID.fetch_add(1, Ordering::Relaxed);
            let path = root.join(format!(".re4r-pack-vfs-{}-{number}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => {
                    *directory = Some(path);
                    break;
                }
                Err(err) if err.kind() == ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(format!("Could not create pack staging workspace: {err}")),
            }
        }
    }
    Ok(directory.as_deref().unwrap())
}

fn move_without_replacement(from: &Path, to: &Path) -> windows::core::Result<()> {
    let from: Vec<_> = from.as_os_str().encode_wide().chain([0]).collect();
    let to: Vec<_> = to.as_os_str().encode_wide().chain([0]).collect();
    // MoveFileW fails if the destination exists, including if another tool installed it meanwhile.
    unsafe { MoveFileW(PCWSTR(from.as_ptr()), PCWSTR(to.as_ptr())) }
}

fn record_and_create_dirs(root: &Path, target: &Path, created: &mut Vec<PathBuf>) {
    if target.is_dir() {
        return;
    }
    let mut missing = Vec::new();
    let mut cur = target;
    while !cur.exists() && cur != root {
        missing.push(cur.to_path_buf());
        let Some(parent) = cur.parent() else {
            break;
        };
        cur = parent;
    }
    if fs::create_dir_all(target).is_ok() {
        for dir in missing.into_iter().rev() {
            created.push(dir);
        }
    }
}

/// Publish the complete private copy without replacing an existing file.
fn stage_file(source: &Path, pending: &Path, target: &Path) -> io::Result<FileIdentity> {
    let mut input = fs::File::open(source)?;
    let mut output = fs::File::create_new(pending)?;
    let result = io::copy(&mut input, &mut output);
    drop(output);
    let result = result.and_then(|_| {
        let identity = FileIdentity::read(pending)
            .ok_or_else(|| io::Error::other("Could not identify staged copy"))?;
        move_without_replacement(pending, target).map_err(io::Error::other)?;
        Ok(identity)
    });
    if result.is_err() {
        let _ = fs::remove_file(pending);
    }
    result
}

/// Remove all files staged by this VFS and prune empty directories we created.
pub fn clear_mappings() {
    let Ok(mut guard) = STAGED_STATE.lock() else {
        return;
    };
    let state = guard.get_or_insert_with(StagedState::default);
    let Some(stm_root) = state
        .game_natives_stm
        .clone()
        .or_else(resolve_game_natives_stm)
    else {
        return;
    };
    state.game_natives_stm = Some(stm_root.clone());
    clear_mappings_in_root(state, &stm_root);
}

fn clear_mappings_in_root(state: &mut StagedState, stm_root: &Path) {
    if let Err(err) = apply_mappings_in_root(state, stm_root, &HashMap::new()) {
        log::warn!("Pack VFS cleanup failed: {err}");
    }
}

/// Number of currently staged virtual file mappings.
pub fn mapped_count() -> usize {
    STAGED_STATE
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| s.active.len()))
        .unwrap_or(0)
}

/// Clean up all staged files before DLL unload / hot-reload.
pub fn uninstall() {
    clear_mappings();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staging_creates_updates_preserves_unmanaged_and_cleans_up() {
        let base = std::env::temp_dir().join(format!("re4r_vfs_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let src_dir = base.join("src");
        let stm_dir = base.join("stm");
        fs::create_dir_all(&src_dir).unwrap();
        fs::create_dir_all(stm_dir.join("_toxic")).unwrap();

        let src_a = src_dir.join("a.bin");
        let src_b = src_dir.join("b.bin");
        fs::write(&src_a, b"alpha").unwrap();
        fs::write(&src_b, b"beta").unwrap();

        // Pre-existing unmanaged file must not be overwritten or deleted.
        let unmanaged = stm_dir.join("_toxic/keep.bin");
        fs::write(&unmanaged, b"keep").unwrap();

        let mut state = StagedState::default();
        let mut map = HashMap::new();
        map.insert("_toxic/sub/a.bin".to_owned(), src_a.clone());
        map.insert("_toxic/keep.bin".to_owned(), src_b.clone());

        let error = apply_mappings_in_root(&mut state, &stm_dir, &map).unwrap_err();
        assert!(error.contains("_toxic/keep.bin"));
        assert!(state.active.is_empty());
        map.remove("_toxic/keep.bin");
        apply_mappings_in_root(&mut state, &stm_dir, &map).unwrap();
        assert_eq!(state.active.len(), 1);
        assert_eq!(
            fs::read(stm_dir.join("_toxic/sub/a.bin")).unwrap(),
            b"alpha"
        );
        assert_eq!(fs::read(&unmanaged).unwrap(), b"keep");

        // Update mapping to src_b
        map.insert("_toxic/sub/a.bin".to_owned(), src_b.clone());
        apply_mappings_in_root(&mut state, &stm_dir, &map).unwrap();
        assert_eq!(fs::read(stm_dir.join("_toxic/sub/a.bin")).unwrap(), b"beta");

        // Failure after displacing an old file restores it and removes new staged files.
        let broken = HashMap::from([
            ("_toxic/sub/a.bin".to_owned(), src_a.clone()),
            ("alias".to_owned(), src_a.clone()),
            ("alias/nested.bin".to_owned(), src_b.clone()),
        ]);
        assert!(apply_mappings_in_root(&mut state, &stm_dir, &broken).is_err());
        assert_eq!(fs::read(stm_dir.join("_toxic/sub/a.bin")).unwrap(), b"beta");
        assert!(!stm_dir.join("alias").exists());
        assert_eq!(state.active.len(), 1);

        // Disabling the last pack clears its files, directories, and index.
        apply_mappings_in_root(&mut state, &stm_dir, &HashMap::new()).unwrap();
        assert!(!stm_dir.join("_toxic/sub/a.bin").exists());
        assert!(!stm_dir.join("_toxic/sub").exists());
        assert!(!stm_dir.join(MANIFEST_FILE).exists());
        assert_eq!(fs::read(&unmanaged).unwrap(), b"keep");

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn staging_recovers_manifest_across_restart_and_overwrites_own_files() {
        let base =
            std::env::temp_dir().join(format!("re4r_vfs_restart_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let src_dir = base.join("src");
        let stm_dir = base.join("stm");
        fs::create_dir_all(&src_dir).unwrap();
        fs::create_dir_all(stm_dir.join("_toxic")).unwrap();

        let src_a = src_dir.join("a.bin");
        let src_b = src_dir.join("b.bin");
        fs::write(&src_a, b"base-body").unwrap();
        fs::write(&src_b, b"full-outfit").unwrap();

        let unmanaged = stm_dir.join("_toxic/unmanaged.bin");
        fs::write(&unmanaged, b"keep").unwrap();

        // Session 1: stage base-body and exit without calling clear_mappings.
        {
            let mut state1 = StagedState::default();
            let mut map1 = HashMap::new();
            map1.insert("_toxic/sub/a.bin".to_owned(), src_a.clone());
            apply_mappings_in_root(&mut state1, &stm_dir, &map1).unwrap();
            assert_eq!(state1.active.len(), 1);
            assert!(stm_dir.join(MANIFEST_FILE).exists());
        }

        // Session 2: fresh StagedState recovers manifest and overwrites its own previous file.
        {
            let mut state2 = StagedState::default();
            let mut map2 = HashMap::new();
            map2.insert("_toxic/sub/a.bin".to_owned(), src_b.clone());
            map2.insert("_toxic/unmanaged.bin".to_owned(), src_b.clone());
            let error = apply_mappings_in_root(&mut state2, &stm_dir, &map2).unwrap_err();
            assert!(error.contains("_toxic/unmanaged.bin"));
            assert_eq!(
                fs::read(stm_dir.join("_toxic/sub/a.bin")).unwrap(),
                b"base-body"
            );
            map2.remove("_toxic/unmanaged.bin");
            apply_mappings_in_root(&mut state2, &stm_dir, &map2).unwrap();
            assert_eq!(state2.active.len(), 1);
            assert_eq!(
                fs::read(stm_dir.join("_toxic/sub/a.bin")).unwrap(),
                b"full-outfit"
            );
            assert_eq!(fs::read(&unmanaged).unwrap(), b"keep");
        }

        // Another installer may rewrite a staged file without replacing its NTFS record.
        let replaced = stm_dir.join("_toxic/sub/a.bin");
        fs::write(&replaced, b"external replacement").unwrap();
        assert_eq!(fs::read(&src_b).unwrap(), b"full-outfit");

        // Session 3: fresh StagedState can clean up everything from session 2.
        {
            let mut state3 = StagedState::default();
            clear_mappings_in_root(&mut state3, &stm_dir);
            assert_eq!(fs::read(&replaced).unwrap(), b"external replacement");
            assert!(!stm_dir.join(MANIFEST_FILE).exists());
            assert_eq!(fs::read(&unmanaged).unwrap(), b"keep");
        }

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn staging_treats_files_without_recorded_identities_as_unmanaged() {
        let base = tempfile::tempdir().unwrap();
        let stm = base.path().join("stm");
        fs::create_dir(&stm).unwrap();
        let source = base.path().join("source.bin");
        let staged = stm.join("asset.bin");
        fs::write(&source, b"unmanaged hard link").unwrap();
        fs::hard_link(&source, &staged).unwrap();
        let index = serde_json::json!({
            "version": MANIFEST_VERSION,
            "active": { "asset.bin": source },
            "created_dirs": []
        });
        fs::write(stm.join(MANIFEST_FILE), index.to_string()).unwrap();

        let mut state = StagedState::default();
        state.ensure_manifest_loaded(&stm);
        assert!(state.active.is_empty());
        clear_mappings_in_root(&mut state, &stm);
        assert_eq!(fs::read(staged).unwrap(), b"unmanaged hard link");
    }

    #[test]
    fn staging_index_failure_removes_the_new_copy() {
        let base = std::env::temp_dir().join(format!("re4r_vfs_index_test_{}", std::process::id()));
        let stm = base.join("stm");
        fs::create_dir_all(stm.join(MANIFEST_FILE)).unwrap();
        let source = base.join("asset.bin");
        fs::write(&source, b"local asset").unwrap();
        let mut state = StagedState::default();
        let wanted = HashMap::from([("new/asset.bin".to_owned(), source)]);
        let error = apply_mappings_in_root(&mut state, &stm, &wanted).unwrap_err();
        assert!(error.contains("Could not commit the pack staging index"));
        assert!(state.active.is_empty());
        assert!(!stm.join("new").exists());
        assert!(stm.join(MANIFEST_FILE).is_dir());
        fs::remove_dir_all(base).unwrap();
    }
}
