use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, Read};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tempfile::TempDir;
use windows::Win32::Storage::FileSystem::{FILE_SHARE_DELETE, FILE_SHARE_READ};
use zip::{CompressionMethod, ZipArchive};

use super::{LoadedPack, PACK_MANIFEST_FILE, file_identity::FileIdentity};

const MAX_ENTRIES: usize = 100_000;
const MAX_UNPACKED_BYTES: u64 = 32 * 1024 * 1024 * 1024;
const MAX_MANIFEST_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug)]
pub(super) struct ArchiveSnapshot {
    pub(super) source: PathBuf,
    identity: FileIdentity,
    directory: TempDir,
}

impl PartialEq for ArchiveSnapshot {
    fn eq(&self, other: &Self) -> bool {
        self.directory.path() == other.directory.path()
    }
}

impl Eq for ArchiveSnapshot {}

impl ArchiveSnapshot {
    pub(super) fn load(path: &Path, previous: Option<&LoadedPack>) -> Result<LoadedPack, String> {
        // Deny in-place writes during this scan. Atomic replacement remains possible.
        let file = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_DELETE.0)
            .open(path)
            .map_err(|error| error.to_string())?;
        let identity = FileIdentity::from_file(&file).map_err(|error| error.to_string())?;
        if let Some(pack) = previous
            && pack
                .archive
                .as_ref()
                .is_some_and(|archive| archive.identity == identity)
            && pack.root.join(PACK_MANIFEST_FILE).is_file()
        {
            return Ok(pack.clone());
        }

        let mut zip = ZipArchive::new(BufReader::new(file))
            .map_err(|error| format!("Failed to open ZIP: {error}"))?;
        let (entries, manifest) = inspect(&zip)?;
        let directory = tempfile::Builder::new()
            .prefix("re4r-pack-")
            .tempdir()
            .map_err(|error| error.to_string())?;
        let root = directory
            .path()
            .canonicalize()
            .map_err(|error| error.to_string())?;
        for (index, entry) in entries.iter().enumerate() {
            unpack(&mut zip, index, entry, &root)
                .map_err(|error| format!("{}: {error}", entry.path.display()))?;
        }
        let pack_root = root.join(
            entries[manifest]
                .path
                .parent()
                .expect("manifest has a parent"),
        );
        let snapshot = Arc::new(Self {
            source: path.to_path_buf(),
            identity,
            directory,
        });
        LoadedPack::load(&pack_root, Some(snapshot))
    }
}

struct Entry {
    path: PathBuf,
    directory: bool,
    size: u64,
}

fn valid_component(name: &str) -> bool {
    if name.is_empty()
        || name.ends_with(['.', ' '])
        || name
            .chars()
            .any(|ch| ch.is_ascii_control() || "\\:*?\"<>|".contains(ch))
    {
        return false;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    !matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) && !stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|port| {
            matches!(
                port,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
}

fn inspect<R: io::Read + io::Seek>(zip: &ZipArchive<R>) -> Result<(Vec<Entry>, usize), String> {
    if zip.len() > MAX_ENTRIES {
        return Err("ZIP exceeds the entry count limit".to_owned());
    }
    if zip.has_duplicate_names() {
        return Err("ZIP contains duplicate entry names".to_owned());
    }
    let mut entries = Vec::with_capacity(zip.len());
    let mut paths = HashSet::new();
    let mut top_level = HashSet::new();
    let mut root_manifest = None;
    let mut wrapped_manifest = None;
    let mut total = 0_u64;
    for index in 0..zip.len() {
        let entry = zip
            .by_index_data(index)
            .map_err(|error| error.to_string())?;
        let name = entry.name().map_err(|error| error.to_string())?;
        let directory = entry.is_dir();
        let relative = name
            .strip_suffix('/')
            .filter(|_| directory)
            .unwrap_or(&name);
        if !relative.split('/').all(valid_component) {
            return Err(format!("Invalid ZIP path: {name:?}"));
        }
        if !paths.insert(relative.to_lowercase()) {
            return Err(format!("Duplicate ZIP path: {name:?}"));
        }
        let file_type = entry.unix_mode().unwrap_or_default() & 0o170000;
        if file_type != 0 && file_type != if directory { 0o040000 } else { 0o100000 } {
            return Err(format!("Unsupported ZIP entry type: {name:?}"));
        }
        if entry.encrypted()
            || !matches!(
                entry.compression(),
                CompressionMethod::Stored | CompressionMethod::Deflated
            )
        {
            return Err(format!(
                "Unsupported ZIP compression or encryption: {name:?}"
            ));
        }
        let size = entry.size();
        if directory && size != 0 {
            return Err(format!("ZIP directory has file data: {name:?}"));
        }
        total = total.saturating_add(size);
        if total > MAX_UNPACKED_BYTES {
            return Err("ZIP exceeds the 32 GiB unpacked size limit".to_owned());
        }

        let path = PathBuf::from(relative);
        top_level.insert(relative.split('/').next().unwrap_or_default().to_owned());
        if !directory
            && path
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case(PACK_MANIFEST_FILE))
        {
            match path.components().count() {
                1 => root_manifest = Some(index),
                2 => wrapped_manifest = Some(index),
                _ => (),
            }
        }
        entries.push(Entry {
            path,
            directory,
            size,
        });
    }
    let manifest = root_manifest
        .or(wrapped_manifest.filter(|_| top_level.len() == 1))
        .ok_or_else(|| {
            "Expected pack.json at the ZIP root or in a single outer directory".to_owned()
        })?;
    if entries[manifest].size > MAX_MANIFEST_BYTES {
        return Err("ZIP pack.json exceeds the 4 MiB size limit".to_owned());
    }
    Ok((entries, manifest))
}

fn unpack(
    zip: &mut ZipArchive<BufReader<File>>,
    index: usize,
    entry: &Entry,
    root: &Path,
) -> io::Result<()> {
    let target = root.join(&entry.path);
    let mut source = zip.by_index(index)?.take(entry.size + 1);
    let written = if entry.directory {
        fs::create_dir_all(target)?;
        io::copy(&mut source, &mut io::sink())?
    } else {
        fs::create_dir_all(target.parent().expect("entry has a parent"))?;
        io::copy(&mut source, &mut File::create_new(target)?)?
    };
    if written != entry.size {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "ZIP entry size mismatch",
        ));
    }
    Ok(())
}

#[cfg(test)]
pub(super) fn write_zip(path: &Path, entries: &[(&str, &[u8])]) {
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for &(name, bytes) in entries {
        zip.start_file(name, options).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::{PackSelection, scan_pack_library};

    const MANIFEST: &[u8] = br#"{
        "schema": 3, "id": "assets", "name": "Assets", "version": "1.0.0",
        "preview": ["preview.png"], "layers": {"asset": {"mount": "assets"}}, "base_layers": ["asset"]
    }"#;

    #[test]
    fn part_previews_preserve_order_in_directories_and_zips() {
        let library = tempfile::tempdir().unwrap();
        let dir = library.path().join("directory");
        let manifest = br#"{
            "schema": 3, "id": "parts", "name": "Parts", "version": "1.0.0",
            "extensionsUsed": ["std.character_outfit.v5"],
            "extensionsRequired": ["std.character_outfit.v5"],
            "extensions": {"official": {"std.character_outfit.v5": {"parts": {
                "hair": {"pfb": "hair.pfb", "preview": ["side.png", "front.png", "side.png"]},
                "head": {"pfb": "head.pfb", "preview": []}
            }}}}
        }"#;
        let files: [(&str, &[u8]); 3] = [
            (PACK_MANIFEST_FILE, manifest),
            ("side.png", b"side"),
            ("front.png", b"front"),
        ];
        fs::create_dir(&dir).unwrap();
        for (name, contents) in files {
            fs::write(dir.join(name), contents).unwrap();
        }
        let assert_previews = |pack: &LoadedPack| {
            let images: Vec<_> = pack
                .manifest
                .component_previews("hair")
                .iter()
                .map(|preview| fs::read(preview.resolve().unwrap()).unwrap())
                .collect();
            assert_eq!(images, [b"side".to_vec(), b"front".to_vec()]);
            assert!(pack.manifest.component_previews("head").is_empty());
        };
        assert_previews(&LoadedPack::load_dir(&dir).unwrap());

        for (name, prefix) in [("root.zip", ""), ("wrapped.zip", "pack/")] {
            let entries = files.map(|(name, bytes)| (format!("{prefix}{name}"), bytes));
            let zip = library.path().join(name);
            write_zip(
                &zip,
                &entries
                    .each_ref()
                    .map(|(name, bytes)| (name.as_str(), *bytes)),
            );
            assert_previews(&LoadedPack::load_source(&zip, None).unwrap());
        }

        let mut missing_preview: serde_json::Value = serde_json::from_slice(manifest).unwrap();
        missing_preview["extensions"]["official"]["std.character_outfit.v5"]["parts"]["head"]
            .as_object_mut()
            .unwrap()
            .remove("preview");
        fs::write(dir.join(PACK_MANIFEST_FILE), missing_preview.to_string()).unwrap();
        let error = LoadedPack::load_dir(&dir).expect_err("required preview");
        assert!(
            error.contains("parts[\"head\"].preview: required array"),
            "{error}"
        );
    }

    #[test]
    fn zip_pack_layouts_resolve_the_same_assets_as_a_directory() {
        let library = tempfile::tempdir().unwrap();
        let dir = library.path().join("directory");
        fs::create_dir_all(dir.join("assets")).unwrap();
        fs::write(dir.join(PACK_MANIFEST_FILE), MANIFEST).unwrap();
        fs::write(dir.join("preview.png"), b"preview").unwrap();
        fs::write(dir.join("assets/file.bin"), b"asset").unwrap();

        let (directory_packs, errors) = scan_pack_library(library.path(), &[]);
        assert!(errors.is_empty(), "{errors:?}");
        let [directory] = directory_packs.as_slice() else {
            panic!("expected a folder pack")
        };
        let expected = directory.resolve(&PackSelection::default()).unwrap();
        let archives = tempfile::tempdir().unwrap();
        for prefix in ["", "wrapper/"] {
            let zip = archives.path().join("assets.ZIP");
            write_zip(
                &zip,
                &[
                    (&format!("{prefix}{PACK_MANIFEST_FILE}"), MANIFEST),
                    (&format!("{prefix}assets/file.bin"), b"asset"),
                    (&format!("{prefix}preview.png"), b"preview"),
                ],
            );
            let (packs, errors) = scan_pack_library(archives.path(), &[]);
            assert!(errors.is_empty(), "{errors:?}");
            let [pack] = packs.as_slice() else {
                panic!("expected a ZIP pack")
            };
            assert_eq!(pack.manifest.id, directory.manifest.id);
            let assets = pack.resolve(&PackSelection::default()).unwrap();
            assert_eq!(assets.vfs_files.len(), expected.vfs_files.len());
            assert_eq!(
                fs::read(&assets.vfs_files["file.bin"]).unwrap(),
                fs::read(&expected.vfs_files["file.bin"]).unwrap()
            );
            assert_eq!(
                fs::read(pack.manifest.previews[0].resolve().unwrap()).unwrap(),
                b"preview"
            );
            let (rescanned, errors) = scan_pack_library(archives.path(), &packs);
            assert!(errors.is_empty(), "{errors:?}");
            assert_eq!(rescanned[0].root, pack.root);
        }
        let zip = archives.path().join("assets.ZIP");
        fs::rename(zip, library.path().join("assets.zip")).unwrap();
        let (packs, errors) = scan_pack_library(library.path(), &[]);
        assert!(packs.is_empty());
        assert_eq!(errors.len(), 2);
        assert!(
            errors
                .iter()
                .all(|error| error.contains("Duplicate pack id"))
        );
        assert!(errors.iter().any(|error| error.contains("assets.zip")));
    }

    #[test]
    fn invalid_zip_packs_are_reported_without_blocking_the_library() {
        let library = tempfile::tempdir().unwrap();
        let root = library.path();
        write_zip(
            &root.join("good.zip"),
            &[(PACK_MANIFEST_FILE, MANIFEST), ("assets/a", b"payload")],
        );
        fs::write(root.join("broken.zip"), b"not an archive").unwrap();
        let traversal = root.join("traversal.zip");
        write_zip(
            &traversal,
            &[
                (PACK_MANIFEST_FILE, MANIFEST),
                ("aa/outside.bin", b"escape"),
            ],
        );
        let mut bytes = fs::read(&traversal).unwrap();
        let names: Vec<_> = bytes
            .windows(14)
            .enumerate()
            .filter_map(|(idx, bytes)| (bytes == b"aa/outside.bin").then_some(idx))
            .collect();
        assert_eq!(names.len(), 2);
        for name in names {
            bytes[name..name + 2].copy_from_slice(b"..");
        }
        fs::write(&traversal, bytes).unwrap();
        write_zip(
            &root.join("ambiguous.zip"),
            &[("a/pack.json", MANIFEST), ("b/pack.json", MANIFEST)],
        );
        write_zip(
            &root.join("duplicate.zip"),
            &[(PACK_MANIFEST_FILE, MANIFEST), ("PACK.JSON", MANIFEST)],
        );
        let (packs, errors) = scan_pack_library(root, &[]);
        assert_eq!(packs.len(), 1);
        assert_eq!(errors.len(), 4, "{errors:?}");
        for (file, diagnostic) in [
            ("broken.zip", "ZIP"),
            ("traversal.zip", "Invalid ZIP path"),
            ("ambiguous.zip", "Expected pack.json"),
            ("duplicate.zip", "Duplicate ZIP path"),
        ] {
            assert!(
                errors
                    .iter()
                    .any(|message| message.contains(file) && message.contains(diagnostic)),
                "{errors:?}"
            );
        }
    }
}
