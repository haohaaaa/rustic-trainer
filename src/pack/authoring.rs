//! Offline pack authoring using the runtime manifest reader and resolver.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use super::{
    GroupMode, LoadedPack, OutfitSpec, PackManifest, PackSelection, ResolvedPackPlan,
    composition::Resolver, is_valid_id, scan_pack_library,
};

type Result<T> = std::result::Result<T, String>;

fn io_error(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn load_library(path: Option<&Path>) -> Result<Vec<LoadedPack>> {
    let Some(path) = path else {
        return Ok(Vec::new());
    };
    if !path.is_dir() {
        return Err(format!("Library is not a directory: {}", path.display()));
    }
    let (packs, errors) = scan_pack_library(path, &[]);
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    Ok(packs)
}

fn add_candidate(packs: &mut Vec<LoadedPack>, path: &Path) -> Result<String> {
    let pack = LoadedPack::load_source(path, None)?;
    let id = pack.manifest.id.clone();
    packs.retain(|existing| existing.manifest.owner() != id);
    packs.extend(pack.entries());
    packs.push(pack);
    Ok(id)
}

fn diagnostics(packs: &[LoadedPack], owner: Option<&str>) -> Vec<String> {
    let mut resolver = Resolver::new(packs);
    let mut issues = Vec::new();
    for pack in packs {
        if owner.is_some_and(|id| pack.manifest.owner() != id) {
            continue;
        }
        if let Err(error) = resolver.validate_references(pack) {
            issues.push(format!("{}: {error}", pack.manifest.id));
        }
        issues.extend(
            pack.scope_issues(&mut resolver)
                .messages()
                .map(|issue| format!("{}: {issue}", pack.manifest.id)),
        );
    }
    issues
}

fn ensure_valid(packs: &[LoadedPack], owner: Option<&str>) -> Result<()> {
    let issues = diagnostics(packs, owner);
    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues.join("\n"))
    }
}

pub fn validate(path: &Path, library: Option<&Path>) -> Result<Value> {
    let mut packs = load_library(library)?;
    let id = add_candidate(&mut packs, path)?;
    ensure_valid(&packs, Some(&id))?;
    Ok(json!({"valid": true, "id": id, "path": path}))
}

pub fn validate_library(path: &Path) -> Result<Value> {
    if !path.is_dir() {
        return Err(format!("Library is not a directory: {}", path.display()));
    }
    let (packs, mut errors) = scan_pack_library(path, &[]);
    errors.extend(diagnostics(&packs, None));
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    let ids: Vec<_> = packs
        .iter()
        .filter(|pack| pack.manifest.source_id.is_none())
        .map(|pack| &pack.manifest.id)
        .collect();
    Ok(json!({"valid": true, "packs": ids, "count": ids.len()}))
}

fn manifest_info(manifest: &PackManifest) -> Value {
    json!({
        "id": manifest.id,
        "name": manifest.name,
        "version": manifest.version,
        "kind": format!("{:?}", manifest.kind).to_lowercase(),
        "targets": manifest.targets,
        "layers": manifest.layers.iter().map(|(id, layer)| (id, &layer.files)).collect::<BTreeMap<_, _>>(),
        "parts": manifest.components().map(|(id, part)| json!({"id": id, "pfb": part.pfb, "key": part.key})).collect::<Vec<_>>(),
        "groups": manifest.groups.iter().map(|group| json!({"id": group.id, "mode": format!("{:?}", group.mode).to_lowercase(), "options": group.options.iter().map(|option| &option.id).collect::<Vec<_>>() })).collect::<Vec<_>>(),
        "presets": manifest.presets.iter().map(|preset| &preset.id).collect::<Vec<_>>(),
        "variants": match &manifest.outfit {
            Some(OutfitSpec::BranchPatch(variants)) => variants.iter().map(|variant| &variant.id).collect::<Vec<_>>(),
            _ => Vec::new(),
        },
        "entries": manifest.entries.iter().map(manifest_info).collect::<Vec<_>>(),
    })
}

pub fn inspect(path: &Path) -> Result<Value> {
    let pack = LoadedPack::load_source(path, None)?;
    Ok(manifest_info(&pack.manifest))
}

const TEMPLATES: &[(&str, &str)] = &[
    (
        "resource",
        include_str!("../../examples/packs/resource/pack.json"),
    ),
    (
        "outfit",
        include_str!("../../examples/packs/outfit/pack.json"),
    ),
    (
        "parts",
        include_str!("../../examples/packs/parts/pack.json"),
    ),
    (
        "patch",
        include_str!("../../examples/packs/patch/pack.json"),
    ),
    (
        "dependency",
        include_str!("../../examples/packs/dependency/pack.json"),
    ),
    (
        "options",
        include_str!("../../examples/packs/options/pack.json"),
    ),
];

pub fn init(path: &Path, id: &str, name: Option<&str>, template: &str) -> Result<Value> {
    if !is_valid_id(id) {
        return Err(
            "Pack ID must contain lowercase ASCII letters, digits, underscores or hyphens.".into(),
        );
    }
    if name.is_some_and(|name| name.trim().is_empty()) {
        return Err("Pack name must not be empty.".into());
    }
    let (_, raw) = TEMPLATES
        .iter()
        .find(|(key, _)| *key == template)
        .ok_or_else(|| format!("Unknown template {template:?}"))?;
    let mut manifest: Value = serde_json::from_str(raw).map_err(io_error)?;
    let old_id = manifest["id"]
        .as_str()
        .ok_or("Template ID missing")?
        .to_owned();
    // Rewrite only the template's own qualified identifiers, keeping provider IDs intact.
    let rewritten = raw.replace(&format!("\"{old_id}:"), &format!("\"{id}:"));
    manifest = serde_json::from_str(&rewritten).map_err(io_error)?;
    manifest["id"] = json!(id);
    manifest["name"] = json!(name.unwrap_or(id));
    if path.exists() {
        return Err(format!("Target already exists: {}", path.display()));
    }
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let staging = tempfile::Builder::new()
        .prefix(".re4r-pack-init-")
        .tempdir_in(parent)
        .map_err(io_error)?;
    let root = staging.path();
    fs::create_dir(root.join("assets")).map_err(io_error)?;
    fs::write(
        root.join("assets/placeholder.txt"),
        "Replace with an actual game resource before publishing.\n",
    )
    .map_err(io_error)?;
    if template == "options" {
        fs::write(
            root.join("assets/alternate.txt"),
            "Replace with the alternate game resource.\n",
        )
        .map_err(io_error)?;
    }
    fs::write(
        root.join("pack.json"),
        serde_json::to_string_pretty(&manifest).map_err(io_error)? + "\n",
    )
    .map_err(io_error)?;
    fs::rename(root, path).map_err(io_error)?;
    Ok(json!({"id": id, "path": path, "template": template}))
}

fn collect_files(root: &Path, directory: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(directory).map_err(io_error)? {
        let path = entry.map_err(io_error)?.path();
        let metadata = fs::symlink_metadata(&path).map_err(io_error)?;
        // Refuse links and reparse points even when the target is inside this pack.
        if metadata.file_attributes() & 0x400 != 0 {
            return Err(format!(
                "Unsupported link or reparse point: {}",
                path.display()
            ));
        }
        if metadata.is_dir() {
            collect_files(root, &path, files)?;
        } else if metadata.is_file() {
            files.push(path.strip_prefix(root).map_err(io_error)?.to_owned());
        } else {
            return Err(format!("Unsupported file: {}", path.display()));
        }
    }
    Ok(())
}

pub fn build(path: &Path, output: &Path, library: Option<&Path>) -> Result<Value> {
    if !path.is_dir() || !super::is_zip_path(output) {
        return Err("Build requires a pack directory and an output .zip file.".into());
    }
    let root = path.canonicalize().map_err(io_error)?;
    let parent = output
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let parent = parent.canonicalize().map_err(io_error)?;
    let target = parent.join(output.file_name().ok_or("Output file name missing")?);
    if target.starts_with(&root) || target.exists() {
        return Err("Output must be a new ZIP outside the input pack.".into());
    }
    validate(&root, library)?;
    let mut files = Vec::new();
    collect_files(&root, &root, &mut files)?;
    files.sort();
    let staging = tempfile::Builder::new()
        .prefix(".re4r-pack-")
        .tempdir_in(&parent)
        .map_err(io_error)?;
    let temp = tempfile::Builder::new()
        .suffix(".zip")
        .tempfile_in(staging.path())
        .map_err(io_error)?;
    {
        let mut zip = ZipWriter::new(temp.reopen().map_err(io_error)?);
        for relative in files {
            let mut file = File::open(root.join(&relative)).map_err(io_error)?;
            let name = relative
                .to_str()
                .ok_or("Pack contains a non-Unicode path")?
                .replace('\\', "/");
            let options = SimpleFileOptions::default()
                .compression_method(CompressionMethod::Deflated)
                .large_file(file.metadata().map_err(io_error)?.len() >= u64::from(u32::MAX));
            zip.start_file(name, options).map_err(io_error)?;
            io::copy(&mut file, &mut zip).map_err(io_error)?;
        }
        zip.finish()
            .map_err(io_error)?
            .sync_all()
            .map_err(io_error)?;
    }
    let temp = temp.into_temp_path();
    validate(&temp, library)?;
    temp.persist_noclobber(&target).map_err(io_error)?;
    Ok(json!({"valid": true, "path": target}))
}

fn apply_selection(
    manifest: &PackManifest,
    selection: &mut PackSelection,
    raw: &str,
) -> Result<()> {
    let values: BTreeMap<String, Value> = serde_json::from_str(raw).map_err(io_error)?;
    for (id, value) in values {
        let group = manifest
            .groups
            .iter()
            .find(|group| group.id == id)
            .ok_or_else(|| format!("Unknown group {id:?}"))?;
        let choices = |choice: &str| group.options.iter().any(|option| option.id == choice);
        match group.mode {
            GroupMode::Single => {
                let choice = value
                    .as_str()
                    .filter(|choice| choices(choice))
                    .ok_or_else(|| format!("Invalid single selection for {id:?}"))?;
                selection.set_single(&id, choice);
            }
            GroupMode::Multi => {
                let selected = value
                    .as_array()
                    .ok_or_else(|| format!("Expected option array for {id:?}"))?;
                let mut ids = std::collections::BTreeSet::new();
                for choice in selected {
                    let option = choice
                        .as_str()
                        .filter(|choice| choices(choice))
                        .ok_or_else(|| format!("Invalid multi selection for {id:?}"))?;
                    if !ids.insert(option.to_owned()) {
                        return Err(format!("Duplicate option {option:?}"));
                    }
                }
                selection.multi.insert(id, ids);
            }
        }
    }
    Ok(())
}

fn resolve_plan(
    pack: &LoadedPack,
    library: &[LoadedPack],
    branch: Option<&str>,
    preset: Option<&str>,
    raw: Option<&str>,
) -> Result<ResolvedPackPlan> {
    let manifest = &pack.manifest;
    let mut selection = PackSelection::from_defaults(manifest);
    if let Some(preset) = preset
        && !selection.apply_preset(manifest, preset)
    {
        return Err(format!("Unknown preset {preset:?}"));
    }
    if let Some(raw) = raw {
        apply_selection(manifest, &mut selection, raw)?;
    }
    let chosen = match &manifest.outfit {
        Some(OutfitSpec::BranchPatch(variants)) => Some(match branch {
            Some(id) => variants
                .iter()
                .find(|variant| variant.id == id)
                .ok_or_else(|| format!("Unknown branch {id:?}"))?,
            None if variants.len() == 1 => &variants[0],
            None => return Err("Multiple patch branches; specify --branch.".into()),
        }),
        _ if branch.is_some() => return Err("This entry has no patch branches.".into()),
        _ => None,
    };
    pack.resolve_entry(&selection, library, chosen)
}

fn source_label(source: &Path, library: &[LoadedPack]) -> String {
    for pack in library
        .iter()
        .filter(|pack| pack.manifest.source_id.is_none())
    {
        if let Ok(root) = pack.root.canonicalize()
            && let Ok(relative) = source.strip_prefix(root)
        {
            return format!(
                "{}:{}",
                pack.manifest.id,
                relative.to_string_lossy().replace('\\', "/")
            );
        }
    }
    source.display().to_string()
}

pub struct PlanOptions<'a> {
    pub library: Option<&'a Path>,
    pub entry: Option<&'a str>,
    pub branch: Option<&'a str>,
    pub preset: Option<&'a str>,
    pub selection: Option<&'a str>,
    pub with: &'a [String],
}

pub fn plan(path: &Path, options: PlanOptions<'_>) -> Result<Value> {
    let mut library = load_library(options.library)?;
    let id = add_candidate(&mut library, path)?;
    let owner = library
        .iter()
        .find(|pack| pack.manifest.id == id)
        .ok_or("Pack not found")?;
    let primary = if let Some(entry) = options.entry {
        format!("{id}#{entry}")
    } else {
        match owner.manifest.entries.as_slice() {
            [entry] => entry.id.clone(),
            [] => id,
            _ => return Err("Multiple outfit entries; specify --entry.".into()),
        }
    };
    let ids = std::iter::once(primary.as_str()).chain(options.with.iter().map(String::as_str));
    let mut mappings = BTreeMap::<String, (PathBuf, String)>::new();
    let mut plans = Vec::new();
    for (index, id) in ids.enumerate() {
        let pack = library
            .iter()
            .find(|pack| pack.manifest.id == id)
            .ok_or_else(|| format!("Unknown pack or entry {id:?}"))?;
        if pack.manifest.source_id.is_none() && !pack.manifest.entries.is_empty() {
            return Err(format!("Specify an entry as {id}#<entry-id>"));
        }
        let result = if index == 0 {
            resolve_plan(
                pack,
                &library,
                options.branch,
                options.preset,
                options.selection,
            )?
        } else {
            resolve_plan(pack, &library, None, None, None)?
        };
        for (path, source) in &result.vfs_files {
            if let Some((existing, owner)) = mappings.get(path)
                && existing != source
            {
                return Err(format!(
                    "Resource conflict at {path}: {owner} ({}) and {id} ({})",
                    source_label(existing, &library),
                    source_label(source, &library)
                ));
            }
            mappings.insert(path.clone(), (source.clone(), id.to_owned()));
        }
        plans.push(json!({"id": id, "layers": result.layers, "parts": result.references.iter().zip(&result.parts).map(|(reference, part)| json!({"pack": reference.pack, "id": reference.part, "pfb": part.pfb})).collect::<Vec<_>>()}));
    }
    let mappings = mappings
        .into_iter()
        .map(|(path, (source, _))| (path, source_label(&source, &library)))
        .collect::<BTreeMap<_, _>>();
    Ok(json!({"plans": plans, "files": mappings}))
}
