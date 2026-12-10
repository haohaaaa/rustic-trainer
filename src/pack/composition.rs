use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::v3;
use super::versions::{Requirement, Version};
use super::{ArchiveSnapshot, LoadedPack, PartSpec, PreviewSpec, ResolvedPackPlan, is_valid_id};

pub(super) const CHARACTER_OUTFIT: &str = "std.character_outfit.v5";
pub(crate) const CUSTOM_OUTFIT_ID: &str = "@custom";
pub(super) type Dependencies = BTreeMap<String, Vec<(String, Requirement)>>;
pub(super) type ResolvedFiles<'a> = HashMap<String, (PathBuf, &'a str)>;

impl ResolvedPackPlan {
    pub(super) fn set_resolved_files(&mut self, files: ResolvedFiles<'_>) {
        for (path, (source, owner)) in files {
            if !self.contributing_packs.contains(owner) {
                self.contributing_packs.insert(owner.to_owned());
            }
            self.vfs_files.insert(path, source);
        }
    }
}

pub(super) fn parse_dependencies(
    id: &str,
    dependencies: BTreeMap<String, Vec<String>>,
) -> Result<Dependencies, String> {
    dependencies.into_iter().map(|(pack, ranges)| {
        if !is_valid_id(&pack) || pack == id || ranges.is_empty() {
            return Err(format!("dependencies[{pack:?}]: expected another pack ID and at least one version range"));
        }
        let ranges = ranges.into_iter().map(|range| {
            let parsed = Requirement::parse(&range)
                .ok_or_else(|| format!("dependencies[{pack:?}]: invalid SemVer range {range:?}"))?;
            Ok((range, parsed))
        }).collect::<Result<_, String>>()?;
        Ok((pack, ranges))
    }).collect()
}

fn qualified<'a>(owner: &'a str, raw: &'a str) -> (&'a str, &'a str) {
    raw.split_once(':').unwrap_or((owner, raw))
}

pub(super) fn check_references<T>(
    owner: &str,
    refs: &[String],
    local: &BTreeMap<String, T>,
    dependencies: &Dependencies,
) -> Result<(), String> {
    for (index, raw) in refs.iter().enumerate() {
        let (pack, item) = qualified(owner, raw);
        if !is_valid_id(pack) || !is_valid_id(item) {
            return Err(format!("[{index}]: invalid reference {raw:?}"));
        }
        if pack == owner {
            if !local.contains_key(item) {
                return Err(format!("[{index}]: unknown local item {raw:?}"));
            }
        } else if !dependencies.contains_key(pack) {
            return Err(format!(
                "[{index}]: {raw:?} requires a declared dependency on {pack:?}"
            ));
        }
    }
    Ok(())
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub(crate) struct PartRef {
    pub pack: String,
    pub part: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Component {
    pub model: PartSpec,
    pub layers: Vec<String>,
    pub previews: Vec<PreviewSpec>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Composition {
    id: String,
    pub parts: BTreeMap<String, Component>,
    base_parts: Vec<String>,
    pub part_sets: BTreeMap<String, Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    #[serde(default)]
    parts: BTreeMap<String, Map<String, Value>>,
    #[serde(default)]
    part_sets: BTreeMap<String, Vec<String>>,
}

#[derive(Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Equip {
    Compose {
        #[serde(default)]
        base_parts: Vec<String>,
    },
    VanillaPreset {
        preset_id: Option<u32>,
    },
    Patch(PatchVariants),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PatchVariants {
    pub variants: Vec<PatchVariant>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PatchMatch {
    #[serde(default)]
    pub character_kinds: Vec<u32>,
    #[serde(default)]
    pub appearance_kinds: Vec<u32>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PatchSlot {
    pub key: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pfb: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum PatchEdit {
    Add { part: String },
    Hide { slot: PatchSlot },
    Replace { slot: PatchSlot, part: String },
}

impl PatchEdit {
    pub(super) fn part(&self) -> Option<&String> {
        match self {
            Self::Add { part } | Self::Replace { part, .. } => Some(part),
            Self::Hide { .. } => None,
        }
    }

    fn slot(&self) -> Option<&PatchSlot> {
        match self {
            Self::Hide { slot } | Self::Replace { slot, .. } => Some(slot),
            Self::Add { .. } => None,
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PatchVariant {
    pub id: String,
    pub label: String,
    #[serde(default, rename = "match")]
    pub matcher: PatchMatch,
    #[serde(default)]
    pub compatible_profiles: Vec<String>,
    #[serde(default)]
    pub dependencies: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub layers: Vec<String>,
    pub edits: Vec<PatchEdit>,
}

impl PatchVariant {
    pub(super) fn check(
        &self,
        pack: &str,
        catalog: &Composition,
        dependencies: &Dependencies,
        layers: &BTreeMap<String, super::LayerSpec>,
    ) -> Result<(), String> {
        let kinds = [
            &self.matcher.character_kinds,
            &self.matcher.appearance_kinds,
        ];
        if !is_valid_id(&self.id)
            || self.label.trim().is_empty()
            || self.edits.is_empty()
            || kinds.iter().any(|ids| {
                ids.contains(&0) || ids.iter().collect::<BTreeSet<_>>().len() != ids.len()
            })
            || self
                .compatible_profiles
                .iter()
                .any(|profile| !super::is_profile_id(profile))
            || self
                .compatible_profiles
                .iter()
                .collect::<BTreeSet<_>>()
                .len()
                != self.compatible_profiles.len()
        {
            return Err(
                "Expected a valid ID, label, edits and distinct character/body selectors."
                    .to_owned(),
            );
        }
        let mut allowed = dependencies.clone();
        allowed.extend(parse_dependencies(pack, self.dependencies.clone())?);
        check_references(pack, &self.layers, layers, &allowed)?;
        for edit in &self.edits {
            if let Some(part) = edit.part() {
                catalog.check_refs(std::slice::from_ref(part), &allowed)?;
                let (owner, id) = qualified(pack, part);
                if matches!(edit, PatchEdit::Add { .. })
                    && owner == pack
                    && catalog.parts[id].model.key.is_none()
                {
                    return Err(format!("Added part {part:?} must declare a slot key."));
                }
            }
            if let Some(pfb) = edit.slot().and_then(|slot| slot.pfb.as_deref()) {
                v3::check_prefab_path(pfb, "slot.pfb")?;
            }
        }
        Ok(())
    }
}

pub(super) fn parse_catalog(
    id: &str,
    data: Value,
    has_entries: bool,
    root: &Arc<Path>,
    archive: Option<&Arc<ArchiveSnapshot>>,
) -> Result<Composition, String> {
    let Manifest { parts, part_sets } =
        serde_json::from_value(data).map_err(|err| err.to_string())?;
    if parts.is_empty() && !has_entries {
        return Err("Declare reusable parts or equipment entries.".to_owned());
    }
    let parts = parts
        .into_iter()
        .map(|(id, mut data)| {
            let path = format!("parts[{id:?}]");
            if !is_valid_id(&id) {
                return Err(format!("{path}: invalid part ID"));
            }
            let layers = data
                .remove("layers")
                .map(serde_json::from_value)
                .transpose()
                .map_err(|err| format!("{path}.layers: {err}"))?
                .unwrap_or_default();
            let preview = data
                .remove("preview")
                .ok_or_else(|| format!("{path}.preview: required array"))?;
            let preview =
                serde_json::from_value(preview).map_err(|err| format!("{path}.preview: {err}"))?;
            let part: v3::Part = serde_json::from_value(Value::Object(data))
                .map_err(|err| format!("{path}: {err}"))?;
            Ok((
                id,
                Component {
                    model: part.into_spec(&path)?,
                    layers,
                    previews: v3::previews(root, preview, archive),
                },
            ))
        })
        .collect::<Result<BTreeMap<_, _>, String>>()?;
    for (set, members) in &part_sets {
        if !is_valid_id(set)
            || members.len() < 2
            || members.iter().collect::<BTreeSet<_>>().len() != members.len()
            || members.iter().any(|part| !parts.contains_key(part))
        {
            return Err(format!(
                "part_sets[{set:?}]: expected two or more distinct local parts"
            ));
        }
    }
    Ok(Composition {
        id: id.to_owned(),
        parts,
        base_parts: Vec::new(),
        part_sets,
    })
}

impl Composition {
    pub(super) fn select_base(
        &self,
        base_parts: Vec<String>,
        dependencies: &Dependencies,
    ) -> Result<Self, String> {
        self.check_refs(&base_parts, dependencies)?;
        let mut selected = self.clone();
        selected.base_parts = base_parts;
        Ok(selected)
    }

    pub(super) fn reference(&self, raw: &str) -> PartRef {
        let (pack, part) = qualified(&self.id, raw);
        PartRef {
            pack: pack.to_owned(),
            part: part.to_owned(),
        }
    }

    pub(super) fn author_refs<'a>(&'a self, active: impl Iterator<Item = &'a str>) -> Vec<PartRef> {
        let mut seen = BTreeSet::new();
        self.base_parts
            .iter()
            .map(String::as_str)
            .chain(active)
            .map(|id| self.reference(id))
            .filter(|reference| seen.insert(reference.clone()))
            .collect()
    }

    pub(super) fn check_refs(
        &self,
        refs: &[String],
        dependencies: &Dependencies,
    ) -> Result<(), String> {
        check_references(&self.id, refs, &self.parts, dependencies)
    }
}

pub(super) struct Resolver<'a> {
    library: BTreeMap<&'a str, &'a LoadedPack>,
    checked: BTreeSet<&'a str>,
    visiting: Vec<&'a str>,
}

impl<'a> Resolver<'a> {
    pub(super) fn new(library: &'a [LoadedPack]) -> Self {
        Self {
            library: library
                .iter()
                .map(|pack| (pack.manifest.id.as_str(), pack))
                .collect(),
            checked: BTreeSet::new(),
            visiting: Vec::new(),
        }
    }

    pub(super) fn check_dependencies(&mut self, pack: &'a LoadedPack) -> Result<(), String> {
        let id = pack.manifest.id.as_str();
        if self.checked.contains(id) {
            return Ok(());
        }
        if self.visiting.contains(&id) {
            self.visiting.push(id);
            return Err(format!(
                "Pack dependency cycle: {}",
                self.visiting.join(" -> ")
            ));
        }
        if self.visiting.len() >= 128 {
            return Err(format!(
                "Pack dependency chain exceeds 128 entries at {id:?}"
            ));
        }
        self.visiting.push(id);
        let result = self.check_requirements(id, &pack.manifest.dependencies);
        self.visiting.pop();
        result?;
        self.checked.insert(id);
        Ok(())
    }

    pub(super) fn check_requirements(
        &mut self,
        id: &str,
        dependencies: &Dependencies,
    ) -> Result<(), String> {
        for (dependency, ranges) in dependencies {
            let provider = self
                .library
                .get(dependency.as_str())
                .copied()
                .ok_or_else(|| format!("Pack {id:?} requires missing pack {dependency:?}"))?;
            let raw_version = provider.manifest.version.as_deref();
            let version = raw_version.and_then(Version::parse);
            if !version
                .as_ref()
                .is_some_and(|version| ranges.iter().any(|(_, range)| range.matches(version)))
            {
                let expected = ranges
                    .iter()
                    .map(|(raw, _)| raw.as_str())
                    .collect::<Vec<_>>()
                    .join(" or ");
                return Err(format!(
                    "Pack {id:?} requires {dependency:?} at {expected}; installed version is {}",
                    raw_version.unwrap_or("(unspecified)")
                ));
            }
            self.check_dependencies(provider)?;
        }
        Ok(())
    }

    pub(super) fn resolve_layers(
        &self,
        owner: &'a LoadedPack,
        layers: &[String],
    ) -> Result<ResolvedFiles<'a>, String> {
        let mut files = HashMap::new();
        for raw in layers {
            let (pack_id, layer) = qualified(owner.manifest.owner(), raw);
            let provider = if pack_id == owner.manifest.owner() {
                owner
            } else {
                self.library
                    .get(pack_id)
                    .copied()
                    .ok_or_else(|| format!("Layer {raw:?} requires missing pack {pack_id:?}"))?
            };
            provider.append_layer(layer, &mut files)?;
        }
        Ok(files)
    }

    pub(super) fn validate_references(&mut self, owner: &'a LoadedPack) -> Result<(), String> {
        self.visiting.clear();
        self.library.insert(&owner.manifest.id, owner);
        self.check_dependencies(owner)?;
        self.check_requirements(&owner.manifest.id, &owner.manifest.entry_dependencies)?;
        let manifest = &owner.manifest;
        let options = manifest.groups.iter().flat_map(|group| &group.options);
        let component_layers = manifest
            .composition
            .iter()
            .flat_map(|outfit| outfit.parts.values().flat_map(|part| &part.layers));
        let layer_refs = manifest
            .base_layers
            .iter()
            .chain(&manifest.entry_layers)
            .chain(options.clone().flat_map(|option| {
                option.layers.iter().filter(|raw| {
                    !option
                        .dependencies
                        .contains_key(qualified(manifest.owner(), raw).0)
                })
            }))
            .chain(manifest.rules.iter().flat_map(|rule| {
                rule.layers.iter().filter(|raw| {
                    !rule
                        .dependencies
                        .contains_key(qualified(manifest.owner(), raw).0)
                })
            }))
            .chain(component_layers);
        for raw in layer_refs {
            let (pack_id, id) = qualified(manifest.owner(), raw);
            if pack_id != manifest.owner()
                && !self
                    .library
                    .get(pack_id)
                    .is_some_and(|pack| pack.manifest.layers.contains_key(id))
            {
                return Err(format!(
                    "Pack {:?} references unknown resource layer {raw:?}",
                    manifest.id
                ));
            }
        }
        if let Some(outfit) = &manifest.composition {
            let parts = outfit
                .base_parts
                .iter()
                .chain(options.flat_map(|option| {
                    option.parts.iter().filter(|raw| {
                        !option
                            .dependencies
                            .contains_key(qualified(manifest.owner(), raw).0)
                    })
                }))
                .chain(manifest.rules.iter().flat_map(|rule| {
                    rule.parts.iter().filter(|raw| {
                        !rule
                            .dependencies
                            .contains_key(qualified(manifest.owner(), raw).0)
                    })
                }));
            for raw in parts {
                let (pack_id, id) = qualified(manifest.owner(), raw);
                if pack_id != manifest.owner()
                    && !self
                        .library
                        .get(pack_id)
                        .and_then(|pack| pack.manifest.composition.as_ref())
                        .is_some_and(|outfit| outfit.parts.contains_key(id))
                {
                    return Err(format!(
                        "Pack {:?} references unknown outfit part {raw:?}",
                        manifest.id
                    ));
                }
            }
        }
        Ok(())
    }

    fn add_parts(
        &mut self,
        references: impl IntoIterator<Item = PartRef>,
        files: &mut ResolvedFiles<'a>,
        plan: &mut ResolvedPackPlan,
    ) -> Result<(), String> {
        let mut seen = BTreeSet::new();
        for reference in references {
            if !seen.insert(reference.clone()) {
                continue;
            }
            let pack = self
                .library
                .get(reference.pack.as_str())
                .copied()
                .ok_or_else(|| {
                    format!(
                        "Part {}:{} requires missing pack {:?}",
                        reference.pack, reference.part, reference.pack
                    )
                })?;
            self.check_dependencies(pack)?;
            let part = pack
                .manifest
                .composition
                .as_ref()
                .and_then(|composition| composition.parts.get(&reference.part))
                .ok_or_else(|| format!("Unknown part {}:{}", reference.pack, reference.part))?;
            let part_files = self.resolve_layers(pack, &part.layers)?;
            if let Some((path, source)) = part_files
                .iter()
                .filter(|(path, (source, _))| {
                    files
                        .get(*path)
                        .is_some_and(|(current, _)| current != source)
                })
                .min_by_key(|(path, _)| *path)
            {
                return Err(format!(
                    "Resource conflict at {path} while adding {}:{}: {} and {}",
                    reference.pack,
                    reference.part,
                    files[path].0.display(),
                    source.0.display()
                ));
            }
            files.extend(part_files);
            plan.parts.push(part.model.clone());
            plan.contributing_packs.insert(reference.pack.clone());
            plan.references.push(reference);
        }
        Ok(())
    }
    pub(super) fn resolve_author(
        &mut self,
        pack: &'a LoadedPack,
        references: Vec<PartRef>,
        files: &mut ResolvedFiles<'a>,
        plan: &mut ResolvedPackPlan,
    ) -> Result<(), String> {
        self.library.entry(pack.manifest.owner()).or_insert(pack);
        self.add_parts(references, files, plan)
    }
}

pub(super) fn resolve_custom(
    library: &[LoadedPack],
    references: &[PartRef],
) -> Result<ResolvedPackPlan, String> {
    if references.is_empty() {
        return Err("Select at least one outfit part.".to_owned());
    }
    let mut plan = ResolvedPackPlan::default();
    let mut files = HashMap::new();
    Resolver::new(library).add_parts(references.iter().cloned(), &mut files, &mut plan)?;
    plan.set_resolved_files(files);
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::{PackKind, PackSelection, scan_pack_library};
    use serde_json::json;
    use std::fs;
    use std::path::Path;

    fn write_pack(root: &Path, id: &str, mut payload: Value, files: &[(&str, &str)]) {
        let dir = root.join(id);
        fs::create_dir_all(&dir).unwrap();
        for (_, file) in files {
            fs::write(dir.join(file), id).unwrap();
        }
        let map: BTreeMap<_, _> = files.iter().copied().collect();
        let dependencies = payload
            .as_object_mut()
            .unwrap()
            .remove("dependencies")
            .unwrap_or_else(|| json!({}));
        let pack = json!({
            "schema": 3, "id": id, "name": id, "version": "0.4.2",
            "layers": {"assets": {"files": map}},
            "dependencies": dependencies,
            "extensionsUsed": [CHARACTER_OUTFIT], "extensionsRequired": [CHARACTER_OUTFIT],
            "extensions": {"official": { (CHARACTER_OUTFIT): payload }}
        });
        fs::write(dir.join("pack.json"), pack.to_string()).unwrap();
    }

    fn reference(pack: &str, part: &str) -> PartRef {
        PartRef {
            pack: pack.into(),
            part: part.into(),
        }
    }

    #[test]
    fn author_and_custom_compositions_resolve_parts_without_equipping_dependencies() {
        let root =
            std::env::temp_dir().join(format!("re4r-pack-composition-{}", std::process::id()));
        write_pack(
            &root,
            "base",
            json!({
                "entries": [{"id":"default","label":"Base","targets":["partner"],
                    "equip":{"mode":"compose","base_parts":["body","hair"]}}],
                "parts": {
                    "body": {"pfb":"body.pfb", "preview":[], "layers":["assets"]},
                    "hair": {"pfb":"hair.pfb", "preview":[]}
                }
            }),
            &[("body.pfb.17", "body.bin")],
        );
        write_pack(
            &root,
            "dress",
            json!({
                "dependencies": {"base": ["0.3.0", "^0.4.0"]},
                "parts": {"dress": {"pfb":"dress.pfb", "preview":[], "layers":["assets"]}}
            }),
            &[("dress.pfb.17", "dress.bin")],
        );
        write_pack(
            &root,
            "look",
            json!({
                "dependencies": {"base": [">=0.4.0 <0.5.0"], "dress": ["0.4.2"]},
                "entries": [{"id":"default","label":"Look","targets":["partner"],
                    "equip":{"mode":"compose","base_parts":["base:body","dress:dress","base:body"]}}]
            }),
            &[],
        );

        let (library, errors) = scan_pack_library(&root, &[]);
        assert!(errors.is_empty(), "{errors:?}");
        let get = |id| library.iter().find(|pack| pack.manifest.id == id).unwrap();
        assert_eq!(get("dress").manifest.kind, PackKind::Components);
        assert_eq!(
            get("base#default")
                .resolve(&PackSelection::default())
                .unwrap()
                .parts
                .len(),
            2
        );
        let author = get("look#default")
            .resolve_in(&PackSelection::default(), &library)
            .unwrap();
        let custom = resolve_custom(
            &library,
            &[reference("base", "body"), reference("dress", "dress")],
        )
        .unwrap();
        assert_eq!(author.parts, custom.parts);
        assert_eq!(author.parts.len(), 2);
        assert_eq!(author.vfs_files, custom.vfs_files);
        assert_eq!(author.vfs_files.len(), 2);
        assert_eq!(
            author.contributing_packs,
            BTreeSet::from(["base".into(), "dress".into()])
        );
        assert_eq!(author.contributing_packs, custom.contributing_packs);
        let dress = resolve_custom(&library, &[reference("dress", "dress")]).unwrap();
        assert_eq!(dress.vfs_files.len(), 1);
        assert_eq!(dress.contributing_packs, BTreeSet::from(["dress".into()]));
        assert!(!dress.vfs_files.contains_key("body.pfb.17"));
        assert!(
            resolve_custom(&library, &[reference("base", "missing")])
                .unwrap_err()
                .contains("Unknown part")
        );
        let mut missing = library.clone();
        missing.retain(|pack| pack.manifest.id != "base");
        assert!(
            resolve_custom(&missing, &[reference("dress", "dress")])
                .unwrap_err()
                .contains("requires missing pack")
        );
        let mut mismatched = library.clone();
        mismatched[0].manifest.version = Some("0.5.0".to_owned());
        assert!(
            resolve_custom(&mismatched, &[reference("dress", "dress")])
                .unwrap_err()
                .contains("installed version is 0.5.0")
        );

        write_pack(
            &root,
            "conflict",
            json!({
                "parts": {"other": {"pfb":"body.pfb", "preview":[], "layers":["assets"]}}
            }),
            &[("body.pfb.17", "different.bin")],
        );
        let (mut library, errors) = scan_pack_library(&root, &[]);
        assert!(errors.is_empty());
        let err = resolve_custom(
            &library,
            &[reference("base", "body"), reference("conflict", "other")],
        )
        .unwrap_err();
        assert!(err.contains("Resource conflict at body.pfb.17"), "{err}");

        let base = library
            .iter_mut()
            .find(|pack| pack.manifest.id == "base")
            .unwrap();
        base.manifest.dependencies.insert(
            "dress".to_owned(),
            vec![("0.4.2".to_owned(), Requirement::parse("0.4.2").unwrap())],
        );
        let err = resolve_custom(&library, &[reference("base", "body")]).unwrap_err();
        assert!(err.contains("base -> dress -> base"), "{err}");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    #[ignore = "requires the locally generated Reshape and Iberis v3 packs"]
    fn actual_ashley_library_resolves_and_reuses_the_standalone_assets() {
        let path = PathBuf::from(std::env::var_os("RE4R_TEST_PACK_V3").unwrap());
        let (packs, errors) = scan_pack_library(&path, &[]);
        assert!(errors.is_empty(), "{errors:?}");
        let plan = |id| {
            let pack = packs.iter().find(|pack| pack.manifest.id == id).unwrap();
            let defaults = PackSelection::from_defaults(&pack.manifest);
            pack.resolve_in(&defaults, &packs).unwrap()
        };
        let base = plan("ashley-reshape");
        let dress = plan("ashley-reshape-iberis");
        let references_only = plan("ashley-iberis-combination");
        assert_eq!(base.parts.len(), 3);
        assert_eq!(dress.parts.len(), 4);
        assert!(
            dress
                .vfs_files
                .keys()
                .any(|path| path.ends_with(".chain.53"))
        );
        assert!(
            base.vfs_files
                .iter()
                .all(|(path, file)| dress.vfs_files.get(path) == Some(file))
        );
        assert_eq!(dress.parts, references_only.parts);
        assert_eq!(dress.vfs_files, references_only.vfs_files);
        let custom = resolve_custom(
            &packs,
            &[
                reference("ashley-reshape", "body"),
                reference("ashley-reshape", "head"),
                reference("ashley-reshape", "hair"),
                reference("ashley-reshape-iberis", "dress"),
            ],
        )
        .unwrap();
        assert_eq!(dress.parts, custom.parts);
        assert_eq!(dress.vfs_files, custom.vfs_files);
    }
}
