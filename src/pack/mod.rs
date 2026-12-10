//! Runtime Mod Pack manifest loader and additive resolver for Schema 3.

mod archive;
#[cfg(feature = "pack-cli")]
pub mod authoring;
pub(crate) mod composition;
mod file_identity;
#[cfg(all(feature = "core", not(feature = "loader")))]
mod presentation;
#[cfg(all(feature = "core", not(feature = "loader")))]
pub mod runtime;
#[cfg(all(feature = "core", not(feature = "loader")))]
mod share;
#[cfg(all(feature = "core", not(feature = "loader")))]
pub(crate) mod user_presets;
mod v3;
mod versions;
#[cfg(all(feature = "core", not(feature = "loader")))]
pub mod vfs;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use archive::ArchiveSnapshot;

pub const PACK_MANIFEST_FILE: &str = "pack.json";
pub const PACK_SCHEMA_V3: u32 = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackKind {
    Outfit,
    Overlay,
    Components,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub(crate) enum OutfitTarget {
    Player,
    Partner,
}

impl OutfitTarget {
    pub const ALL: [Self; 2] = [Self::Player, Self::Partner];

    pub fn name(self) -> &'static str {
        match self {
            Self::Player => "player",
            Self::Partner => "partner",
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RecommendedRig {
    pub skeleton: Option<String>,
    pub motion_bank: Option<String>,
    pub action_voice: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LayerSpec {
    pub files: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OutfitSpec {
    Compose,
    VanillaPreset(Option<u32>),
    BranchPatch(Vec<composition::PatchVariant>),
}

impl OutfitSpec {
    pub(crate) fn is_patch(&self) -> bool {
        matches!(self, Self::BranchPatch(_))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartSpec {
    pub label: Option<String>,
    pub pfb: String,
    pub key: Option<u32>,
    pub initial_parts_off: Vec<i32>,
    pub strands: Option<bool>,
    pub provides_profile: Option<String>,
    pub compatible_profiles: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupMode {
    Single,
    Multi,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OptionSpec {
    pub id: String,
    pub label: String,
    pub default: bool,
    pub parts: Vec<String>,
    pub layers: Vec<String>,
    dependencies: composition::Dependencies,
    pub(crate) previews: Vec<PreviewSpec>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PreviewSpec {
    root: Arc<Path>,
    relative: String,
    _archive: Option<Arc<ArchiveSnapshot>>,
}

impl PreviewSpec {
    pub(crate) fn resolve(&self) -> Result<PathBuf, String> {
        v3::contained_file(&self.root, &self.relative)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupSpec {
    pub id: String,
    pub label: String,
    pub mode: GroupMode,
    pub default: Option<String>,
    pub options: Vec<OptionSpec>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RuleSpec {
    pub when: BTreeMap<String, String>,
    pub parts: Vec<String>,
    pub layers: Vec<String>,
    dependencies: composition::Dependencies,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum PresetValue {
    Single(String),
    Multi(Vec<String>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PresetSpec {
    pub id: String,
    pub label: String,
    pub selections: BTreeMap<String, PresetValue>,
    pub reset_to_defaults: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackManifest {
    pub id: String,
    pub(crate) source_id: Option<String>,
    pub name: String,
    pub kind: PackKind,
    pub version: Option<String>,
    pub author: Option<String>,
    pub description: Option<String>,
    pub(crate) previews: Vec<PreviewSpec>,
    pub targets: Vec<OutfitTarget>,
    pub recommended: Option<RecommendedRig>,
    pub(crate) appearance: Option<Appearance>,
    pub layers: BTreeMap<String, LayerSpec>,
    pub base_layers: Vec<String>,
    entry_layers: Vec<String>,
    pub outfit: Option<OutfitSpec>,
    dependencies: composition::Dependencies,
    entry_dependencies: composition::Dependencies,
    composition: Option<composition::Composition>,
    pub groups: Vec<GroupSpec>,
    pub rules: Vec<RuleSpec>,
    pub presets: Vec<PresetSpec>,
    inherited_groups: usize,
    inherited_rules: usize,
    entries: Vec<PackManifest>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Appearance {
    pub kind: u32,
    pub profile: Option<String>,
}

/// User selections for a single pack's interactive `groups`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct PackSelection {
    pub single: BTreeMap<String, String>,
    pub multi: BTreeMap<String, BTreeSet<String>>,
}

impl PackSelection {
    pub fn from_defaults(manifest: &PackManifest) -> Self {
        let mut selection = Self::default();
        for group in &manifest.groups {
            match group.mode {
                GroupMode::Single => {
                    if let Some(default_id) = group
                        .default
                        .as_ref()
                        .filter(|id| group.options.iter().any(|opt| &opt.id == *id))
                    {
                        selection
                            .single
                            .insert(group.id.clone(), default_id.clone());
                    } else if let Some(first) = group.options.first() {
                        selection.single.insert(group.id.clone(), first.id.clone());
                    }
                }
                GroupMode::Multi => {
                    let chosen: BTreeSet<String> = group
                        .options
                        .iter()
                        .filter(|opt| opt.default)
                        .map(|opt| opt.id.clone())
                        .collect();
                    selection.multi.insert(group.id.clone(), chosen);
                }
            }
        }
        selection
    }

    pub fn apply_preset(&mut self, manifest: &PackManifest, preset_id: &str) -> bool {
        let Some(preset) = manifest.presets.iter().find(|p| p.id == preset_id) else {
            return false;
        };
        if preset.reset_to_defaults {
            *self = Self::from_defaults(manifest);
        }
        for group in &manifest.groups {
            let Some(val) = preset.selections.get(&group.id) else {
                continue;
            };
            match (group.mode, val) {
                (GroupMode::Single, PresetValue::Single(opt_id))
                    if group.options.iter().any(|o| o.id == *opt_id) =>
                {
                    self.single.insert(group.id.clone(), opt_id.clone());
                }
                (GroupMode::Multi, PresetValue::Multi(opt_ids)) => {
                    let valid: BTreeSet<String> = opt_ids
                        .iter()
                        .filter(|id| group.options.iter().any(|o| &o.id == *id))
                        .cloned()
                        .collect();
                    self.multi.insert(group.id.clone(), valid);
                }
                _ => {}
            }
        }
        true
    }

    pub fn is_option_active(&self, group: &GroupSpec, option_id: &str) -> bool {
        match group.mode {
            GroupMode::Single => self
                .single
                .get(&group.id)
                .is_some_and(|selected| selected == option_id),
            GroupMode::Multi => self
                .multi
                .get(&group.id)
                .is_some_and(|set| set.contains(option_id)),
        }
    }

    pub fn set_single(&mut self, group_id: &str, option_id: &str) {
        self.single
            .insert(group_id.to_owned(), option_id.to_owned());
    }

    pub fn set_multi(&mut self, group_id: &str, option_id: &str, enabled: bool) {
        let set = self.multi.entry(group_id.to_owned()).or_default();
        if enabled {
            set.insert(option_id.to_owned());
        } else {
            set.remove(option_id);
        }
    }
}

/// Loaded and validated pack ready for runtime use.
#[derive(Clone, Debug)]
pub struct LoadedPack {
    pub root: PathBuf,
    pub manifest: PackManifest,
    archive: Option<Arc<ArchiveSnapshot>>,
}

/// Resolved additive outfit + VFS mapping ready to apply to the game.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResolvedPackPlan {
    pub layers: Vec<String>,
    pub vfs_files: HashMap<String, PathBuf>,
    pub parts: Vec<PartSpec>,
    pub(crate) references: Vec<composition::PartRef>,
    pub(crate) contributing_packs: BTreeSet<String>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ScopeIssues {
    pub choices: BTreeMap<String, BTreeMap<String, String>>,
    pub variants: BTreeMap<String, String>,
    rules: Vec<String>,
}

impl ScopeIssues {
    fn messages(&self) -> impl Iterator<Item = &str> {
        self.choices
            .values()
            .flat_map(BTreeMap::values)
            .chain(self.variants.values())
            .chain(&self.rules)
            .map(String::as_str)
    }
}

fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

fn is_profile_id(profile: &str) -> bool {
    profile
        .split_once(':')
        .is_some_and(|(pack, id)| is_valid_id(pack) && is_valid_id(id))
}

impl PackManifest {
    fn owner(&self) -> &str {
        self.source_id.as_deref().unwrap_or(&self.id)
    }

    pub(crate) fn supports_outfit_target(&self, target: OutfitTarget) -> bool {
        self.kind == PackKind::Outfit && self.targets.contains(&target)
    }

    pub(crate) fn has_single_same_name_entry_for(&self, target: OutfitTarget) -> bool {
        matches!(&self.entries[..], [entry] if entry.name == self.name && entry.supports_outfit_target(target))
    }

    pub(crate) fn components(&self) -> impl Iterator<Item = (&str, &PartSpec)> {
        self.composition
            .iter()
            .filter(|_| self.source_id.is_none())
            .flat_map(|composition| {
                composition
                    .parts
                    .iter()
                    .map(|(id, part)| (id.as_str(), &part.model))
            })
    }

    pub(crate) fn part_reference(&self, raw: &str) -> Option<composition::PartRef> {
        Some(self.composition.as_ref()?.reference(raw))
    }

    pub(crate) fn component(&self, id: &str) -> Option<&PartSpec> {
        Some(&self.composition.as_ref()?.parts.get(id)?.model)
    }

    pub(crate) fn component_previews(&self, id: &str) -> &[PreviewSpec] {
        self.composition
            .as_ref()
            .and_then(|composition| composition.parts.get(id))
            .map_or(&[], |part| part.previews.as_slice())
    }

    pub(crate) fn provides_components_for(&self, target: OutfitTarget) -> bool {
        self.kind == PackKind::Components || self.supports_outfit_target(target)
    }

    fn active_choices<'a>(
        &'a self,
        selection: &'a PackSelection,
    ) -> impl Iterator<Item = &'a OptionSpec> {
        self.groups.iter().flat_map(move |group| {
            group
                .options
                .iter()
                .filter(move |option| selection.is_option_active(group, &option.id))
        })
    }

    fn active_rules<'a>(
        &'a self,
        selection: &'a PackSelection,
    ) -> impl Iterator<Item = &'a RuleSpec> {
        self.rules
            .iter()
            .filter(move |rule| rule_matches(rule, &self.groups, selection))
    }

    fn active_parts<'a>(&'a self, selection: &'a PackSelection) -> impl Iterator<Item = &'a str> {
        self.active_choices(selection)
            .flat_map(|option| &option.parts)
            .chain(self.active_rules(selection).flat_map(|rule| &rule.parts))
            .map(String::as_str)
    }

    pub(crate) fn outfit_part_refs(
        &self,
        selection: &PackSelection,
    ) -> Option<Vec<composition::PartRef>> {
        self.composition
            .as_ref()
            .filter(|_| matches!(self.outfit, Some(OutfitSpec::Compose)))
            .map(|outfit| outfit.author_refs(self.active_parts(selection)))
    }
}

impl LoadedPack {
    fn scope_issues(&self, resolver: &mut composition::Resolver<'_>) -> ScopeIssues {
        let mut issues = ScopeIssues::default();
        let id = &self.manifest.id;
        for group in &self.manifest.groups {
            for choice in &group.options {
                if let Err(error) = resolver.check_requirements(id, &choice.dependencies) {
                    issues.choices.entry(group.id.clone()).or_default().insert(
                        choice.id.clone(),
                        format!("{} / {}: {error}", group.label, choice.label),
                    );
                }
            }
        }
        for (index, rule) in self.manifest.rules.iter().enumerate() {
            if let Err(error) = resolver.check_requirements(id, &rule.dependencies) {
                issues.rules.push(format!("Rule {}: {error}", index + 1));
            }
        }
        if let Some(OutfitSpec::BranchPatch(variants)) = &self.manifest.outfit {
            for variant in variants {
                let check = composition::parse_dependencies(
                    self.manifest.owner(),
                    variant.dependencies.clone(),
                )
                .and_then(|requirements| resolver.check_requirements(id, &requirements));
                if let Err(error) = check {
                    issues
                        .variants
                        .insert(variant.id.clone(), format!("{}: {error}", variant.label));
                }
            }
        }
        issues
    }

    fn load_source(path: &Path, previous: Option<&Self>) -> Result<Self, String> {
        let metadata = fs::metadata(path).map_err(|err| format!("Could not access pack: {err}"))?;
        if metadata.is_dir() {
            Self::load_dir(path)
        } else if metadata.is_file() && is_zip_path(path) {
            ArchiveSnapshot::load(path, previous)
        } else {
            Err("Choose a pack folder or a ZIP file.".to_owned())
        }
    }

    pub(crate) fn load_dir(dir: &Path) -> Result<Self, String> {
        Self::load(dir, None)
    }

    fn load(dir: &Path, archive: Option<Arc<ArchiveSnapshot>>) -> Result<Self, String> {
        let manifest_path = dir.join(PACK_MANIFEST_FILE);
        let raw = fs::read_to_string(&manifest_path)
            .map_err(|err| format!("Failed to read {PACK_MANIFEST_FILE}: {err}"))?;
        Self::parse_with_archive(dir, &raw, archive)
            .map_err(|err| format!("{PACK_MANIFEST_FILE}: {err}"))
    }

    #[cfg(test)]
    fn parse(dir: &Path, raw: &str) -> Result<Self, String> {
        Self::parse_with_archive(dir, raw, None)
    }

    fn parse_with_archive(
        dir: &Path,
        raw: &str,
        archive: Option<Arc<ArchiveSnapshot>>,
    ) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Header {
            schema: u32,
            name: Option<String>,
        }
        let header: Header = serde_json::from_str(raw).map_err(|err| err.to_string())?;
        if header.schema != PACK_SCHEMA_V3 {
            return Err(format!(
                "Unsupported pack schema {} (expected {PACK_SCHEMA_V3})",
                header.schema
            ));
        }
        let manifest = v3::parse(dir, raw, archive.as_ref())
            .map_err(|err| format!("{}: {err}", header.name.as_deref().unwrap_or("Schema 3")))?;
        Ok(Self {
            root: dir.to_path_buf(),
            manifest,
            archive,
        })
    }

    fn source(&self) -> &Path {
        self.archive
            .as_ref()
            .map_or(self.root.as_path(), |archive| &archive.source)
    }

    fn entries(&self) -> impl Iterator<Item = Self> + '_ {
        self.manifest.entries.iter().map(|manifest| Self {
            root: self.root.clone(),
            manifest: manifest.clone(),
            archive: self.archive.clone(),
        })
    }

    /// Resolve active layers, additive parts, and virtual-to-disk file mappings for `selection`.
    #[cfg(test)]
    pub fn resolve(&self, selection: &PackSelection) -> Result<ResolvedPackPlan, String> {
        self.resolve_in(selection, std::slice::from_ref(self))
    }

    #[cfg(test)]
    pub(super) fn resolve_in(
        &self,
        selection: &PackSelection,
        library: &[Self],
    ) -> Result<ResolvedPackPlan, String> {
        self.resolve_entry(selection, library, None)
    }

    pub(super) fn resolve_entry(
        &self,
        selection: &PackSelection,
        library: &[Self],
        branch: Option<&composition::PatchVariant>,
    ) -> Result<ResolvedPackPlan, String> {
        let manifest = &self.manifest;
        let (pack_groups, entry_groups) = manifest.groups.split_at(manifest.inherited_groups);
        let (pack_rules, entry_rules) = manifest.rules.split_at(manifest.inherited_rules);
        let selection_layers = |groups: &[GroupSpec], rules: &[RuleSpec]| {
            groups
                .iter()
                .flat_map(|group| {
                    group
                        .options
                        .iter()
                        .filter(|option| selection.is_option_active(group, &option.id))
                })
                .flat_map(|option| &option.layers)
                .chain(
                    rules
                        .iter()
                        .filter(|rule| rule_matches(rule, &manifest.groups, selection))
                        .flat_map(|rule| &rule.layers),
                )
                .cloned()
                .collect::<Vec<_>>()
        };
        let active_layers: Vec<_> = manifest
            .base_layers
            .iter()
            .cloned()
            .chain(selection_layers(pack_groups, pack_rules))
            .chain(manifest.entry_layers.iter().cloned())
            .chain(selection_layers(entry_groups, entry_rules))
            .chain(
                branch
                    .into_iter()
                    .flat_map(|branch| branch.layers.iter().cloned()),
            )
            .collect();

        let mut resolver = composition::Resolver::new(library);
        resolver.check_dependencies(self)?;
        resolver.check_requirements(&self.manifest.id, &self.manifest.entry_dependencies)?;
        if let Some(branch) = branch {
            let dependencies =
                composition::parse_dependencies(manifest.owner(), branch.dependencies.clone())?;
            resolver.check_requirements(&manifest.id, &dependencies)?;
        }
        for scope in self
            .manifest
            .active_choices(selection)
            .map(|choice| &choice.dependencies)
            .chain(
                self.manifest
                    .active_rules(selection)
                    .map(|rule| &rule.dependencies),
            )
        {
            resolver.check_requirements(&self.manifest.id, scope)?;
        }
        let author_files = resolver.resolve_layers(self, &active_layers)?;
        let mut files = HashMap::new();
        let mut plan = ResolvedPackPlan {
            layers: active_layers,
            ..Default::default()
        };
        if let Some(references) = self.manifest.outfit_part_refs(selection) {
            resolver.resolve_author(self, references, &mut files, &mut plan)?;
        } else if let Some(branch) = branch {
            let catalog = manifest
                .composition
                .as_ref()
                .ok_or("Missing patch part catalog.")?;
            let parts = branch
                .edits
                .iter()
                .filter_map(composition::PatchEdit::part)
                .map(|part| catalog.reference(part))
                .collect();
            resolver.resolve_author(self, parts, &mut files, &mut plan)?;
        }
        files.extend(author_files);
        plan.set_resolved_files(files);

        Ok(plan)
    }

    fn append_layer<'a>(
        &'a self,
        layer_id: &str,
        files: &mut composition::ResolvedFiles<'a>,
    ) -> Result<(), String> {
        let layer = self
            .manifest
            .layers
            .get(layer_id)
            .ok_or_else(|| format!("Unknown resource layer {}:{layer_id}", self.manifest.id))?;
        let root = self
            .root
            .canonicalize()
            .map_err(|err| format!("{}: pack directory unavailable: {err}", self.manifest.name))?;
        for (path, source) in &layer.files {
            let disk = v3::contained_file(&root, source).map_err(|err| {
                format!(
                    "{}: layers[{layer_id:?}].files[{path:?}]: {err}",
                    self.manifest.name
                )
            })?;
            files.insert(path.clone(), (disk, self.manifest.owner()));
        }

        Ok(())
    }
}

pub(crate) fn is_zip_path(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
}

pub(super) fn validate_source(path: &Path, library: &[LoadedPack]) -> Result<String, String> {
    let pack = LoadedPack::load_source(path, None)?;
    let entries = pack.entries().collect::<Vec<_>>();
    let mut resolver = composition::Resolver::new(library);
    let mut report = format!("{} ({})", pack.manifest.name, pack.manifest.id);
    for entry in std::iter::once(&pack).chain(&entries) {
        if let Err(error) = resolver.validate_references(entry) {
            if entry.manifest.source_id.is_none() {
                return Err(error);
            }
            report.push_str(&format!("\n{}: {error}", entry.manifest.name));
        }
        for issue in entry.scope_issues(&mut resolver).messages() {
            report.push_str(&format!("\n{}: {issue}", entry.manifest.name));
        }
    }
    Ok(report)
}

fn rule_matches(rule: &RuleSpec, groups: &[GroupSpec], selection: &PackSelection) -> bool {
    if rule.when.is_empty() {
        return false;
    }
    rule.when.iter().all(|(group_id, expected_opt)| {
        groups
            .iter()
            .find(|g| &g.id == group_id)
            .is_some_and(|group| selection.is_option_active(group, expected_opt))
    })
}

/// Scan immediate child folders and ZIPs for `pack.json`.
/// Report an invalid pack without preventing other packs from being loaded.
pub(super) fn scan_pack_library(
    library_root: &Path,
    previous: &[LoadedPack],
) -> (Vec<LoadedPack>, Vec<String>) {
    let mut packs = Vec::new();
    let mut errors = Vec::new();
    if !library_root.is_dir() {
        return (packs, errors);
    }
    let Ok(entries) = fs::read_dir(library_root) else {
        errors.push(format!(
            "Could not read pack library directory: {}",
            library_root.display()
        ));
        return (packs, errors);
    };
    let cached: HashMap<_, _> = previous
        .iter()
        .filter(|pack| pack.manifest.source_id.is_none())
        .filter_map(|pack| Some((pack.archive.as_ref()?.source.as_path(), pack)))
        .collect();
    let mut paths: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort();

    let mut counts = BTreeMap::new();
    for path in paths {
        if !(path.is_dir() && path.join(PACK_MANIFEST_FILE).is_file()
            || is_zip_path(&path) && path.is_file())
        {
            continue;
        }
        match LoadedPack::load_source(&path, cached.get(path.as_path()).copied()) {
            Ok(pack) => {
                *counts.entry(pack.manifest.id.clone()).or_insert(0) += 1;
                packs.push(pack);
            }
            Err(err) => errors.push(format!("{}: {err}", path.display())),
        }
    }
    packs.retain(|pack| {
        if counts[&pack.manifest.id] == 1 {
            return true;
        }
        errors.push(format!(
            "Duplicate pack id {:?} in {}; all copies are unavailable",
            pack.manifest.id,
            pack.source().display()
        ));
        false
    });
    let entries = packs
        .iter()
        .flat_map(LoadedPack::entries)
        .collect::<Vec<_>>();
    packs.extend(entries);
    (packs, errors)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_three_keeps_entry_choices_and_dependencies_independent() {
        let library = tempfile::tempdir().unwrap();
        let pack_dir = library.path().join("wardrobe");
        fs::create_dir(&pack_dir).unwrap();
        fs::write(
            pack_dir.join(PACK_MANIFEST_FILE),
            r#"{
              "schema":3,"id":"wardrobe","name":"Wardrobe","version":"1.0.0",
              "extensionsUsed":["std.character_outfit.v5"],
              "extensionsRequired":["std.character_outfit.v5"],
              "extensions":{"official":{"std.character_outfit.v5":{
                "parts":{"school":{"pfb":"school.pfb","preview":[]},"party":{"pfb":"party.pfb","preview":[]}},
                "entries":[
                  {"id":"school","label":"School","targets":["player"],
                   "equip":{"mode":"compose","base_parts":["school"]},
                   "groups":[{"id":"style","label":"Style","mode":"single",
                              "options":[{"id":"blue","label":"Blue"}]}]},
                  {"id":"party","label":"Party","targets":["partner"],
                   "equip":{"mode":"compose","base_parts":["party"]},
                   "dependencies":{"tailor":["^1.0.0"]},
                   "groups":[{"id":"style","label":"Style","mode":"single",
                              "options":[{"id":"black","label":"Black"}]}]}
                ]
              }}}
            }"#,
        )
        .unwrap();
        let (packs, errors) = scan_pack_library(library.path(), &[]);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(
            packs
                .iter()
                .map(|pack| pack.manifest.id.as_str())
                .collect::<Vec<_>>(),
            ["wardrobe", "wardrobe#school", "wardrobe#party"]
        );
        let school = &packs[1];
        let party = &packs[2];
        let school_choice = PackSelection::from_defaults(&school.manifest);
        let party_choice = PackSelection::from_defaults(&party.manifest);
        assert_eq!(school_choice.single["style"], "blue");
        assert_eq!(party_choice.single["style"], "black");
        let plan = school.resolve_in(&school_choice, &packs).unwrap();
        assert_eq!(plan.parts[0].pfb, "school.pfb");
        assert_eq!(plan.references[0].pack, "wardrobe");
        assert!(
            party
                .resolve_in(&party_choice, &packs)
                .unwrap_err()
                .contains("tailor")
        );
        assert!(
            validate_source(&pack_dir, &packs)
                .unwrap()
                .contains("Wardrobe · Party")
        );
    }

    #[test]
    fn scoped_dependencies_only_apply_to_the_selected_choice_and_matched_rule() {
        let library = tempfile::tempdir().unwrap();
        let candidate = LoadedPack::parse(
            library.path(),
            r#"{
              "schema": 3, "id": "reticle", "name": "Reticle",
              "groups": [{"id":"style","label":"Style","mode":"single","options":[
                {"id":"default","label":"Default"},
                {"id":"mint","label":"Mint","dependencies":{"colors":["^1.0.0"]},
                 "layers":["colors:mint"]}
              ]}],
              "rules": [{"when":{"style":"mint"},"dependencies":{"colors":[">=1.2.0"]}}]
            }"#,
        )
        .unwrap();
        let mut selection = PackSelection::from_defaults(&candidate.manifest);
        assert!(candidate.resolve(&selection).is_ok());
        assert!(
            composition::Resolver::new(&[])
                .validate_references(&candidate)
                .is_ok()
        );

        selection.set_single("style", "mint");
        let missing = candidate.resolve(&selection).unwrap_err();
        assert!(missing.contains("missing pack \"colors\""), "{missing}");

        fs::write(library.path().join("mint.bin"), b"mint").unwrap();
        let provider = |version: &str| {
            let manifest = serde_json::json!({
                "schema": 3, "id": "colors", "name": "Colors", "version": version,
                "layers": { "mint": { "files": { "reticle.bin": "mint.bin" } } }
            });
            LoadedPack::parse(library.path(), &manifest.to_string()).unwrap()
        };
        let wrong_version = candidate
            .resolve_in(&selection, &[provider("1.1.0")])
            .unwrap_err();
        assert!(wrong_version.contains(">=1.2.0"), "{wrong_version}");
        let valid = candidate
            .resolve_in(&selection, &[provider("1.2.0")])
            .unwrap();
        assert!(valid.vfs_files.contains_key("reticle.bin"));
    }

    #[test]
    fn targeted_validation_checks_external_folders_and_zips_against_the_library() {
        let library = tempfile::tempdir().unwrap();
        let installed = library.path().join("base");
        fs::create_dir(&installed).unwrap();
        fs::write(
            installed.join(PACK_MANIFEST_FILE),
            br#"{
            "schema": 3, "id": "base", "name": "Base", "version": "1.0.0",
            "layers": {"asset": {"files": {"asset.bin": "asset.bin"}}}
        }"#,
        )
        .unwrap();
        fs::write(installed.join("asset.bin"), b"asset").unwrap();
        let (packs, errors) = scan_pack_library(library.path(), &[]);
        assert!(errors.is_empty(), "{errors:?}");

        let external = tempfile::tempdir().unwrap();
        let candidate = external.path().join("test-pack");
        fs::create_dir(&candidate).unwrap();
        let manifest = br#"{
            "schema": 3, "id": "candidate", "name": "Candidate",
            "dependencies": {"base": ["^1.0.0"]}, "base_layers": ["base:asset"],
            "layers": {"local": {"files": {"local.bin": "local.bin"}}}
        }"#;
        fs::write(candidate.join(PACK_MANIFEST_FILE), manifest).unwrap();
        assert!(
            validate_source(&candidate, &packs)
                .unwrap_err()
                .contains("local.bin")
        );
        fs::write(candidate.join("local.bin"), b"local").unwrap();
        assert_eq!(
            validate_source(&candidate, &packs).unwrap(),
            "Candidate (candidate)"
        );

        let zip = external.path().join("candidate.ZIP");
        archive::write_zip(
            &zip,
            &[
                ("wrapper/pack.json", manifest),
                ("wrapper/local.bin", b"local"),
            ],
        );
        assert_eq!(
            validate_source(&zip, &packs).unwrap(),
            "Candidate (candidate)"
        );
        assert!(validate_source(&zip, &[]).unwrap_err().contains("base"));
        fs::write(&zip, b"invalid archive").unwrap();
        assert!(
            validate_source(&zip, &packs)
                .unwrap_err()
                .contains("Failed to open ZIP")
        );
        assert_eq!(packs.len(), 1);
        assert_eq!(packs[0].manifest.id, "base");
    }

    #[test]
    fn preview_failures_do_not_make_the_pack_unusable() {
        let pack = LoadedPack::parse(
            &std::env::temp_dir(),
            r#"{
          "schema":3,"id":"test","name":"Test","preview":["missing-cover.jpg"],
          "groups":[{"id":"style","label":"Style","mode":"single","options":[
            {"id":"standard","label":"Standard","preview":["../outside.png"]}
          ]}]
        }"#,
        )
        .unwrap();
        assert!(pack.manifest.previews[0].resolve().is_err());
        let option = &pack.manifest.groups[0].options[0];
        assert!(
            option.previews[0]
                .resolve()
                .unwrap_err()
                .contains("Invalid relative path")
        );
        assert!(
            pack.resolve(&PackSelection::from_defaults(&pack.manifest))
                .is_ok()
        );
    }

    #[test]
    fn galleries_preserve_image_order_and_use_only_the_array_format() {
        let pack = LoadedPack::parse(
            &std::env::temp_dir(),
            r#"{
              "schema": 3, "id": "test", "name": "Test",
              "preview": ["cover.jpg", "back.png", "", "side.jpg", "back.png"],
              "groups": [{"id": "style", "label": "Style", "mode": "single", "options": [
                {"id": "gallery", "label": "Gallery", "preview": ["a.png", "b.jpg"]},
                {"id": "single", "label": "Single", "preview": ["one.jpg"]},
                {"id": "no-image", "label": "No image"}
              ]}]
            }"#,
        )
        .unwrap();
        let paths = |images: &[PreviewSpec]| {
            images
                .iter()
                .map(|image| image.relative.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            paths(&pack.manifest.previews),
            ["cover.jpg", "back.png", "side.jpg"]
        );
        let options = &pack.manifest.groups[0].options;
        assert_eq!(paths(&options[0].previews), ["a.png", "b.jpg"]);
        assert_eq!(paths(&options[1].previews), ["one.jpg"]);
        assert!(options[2].previews.is_empty());
        let old_manifest = r#"{"schema":3,"id":"test","name":"Test","preview":"old.jpg"}"#;
        assert!(LoadedPack::parse(&std::env::temp_dir(), old_manifest).is_err());
    }

    #[test]
    fn legacy_schema_is_reported_and_does_not_block_a_current_pack() {
        let root =
            std::env::temp_dir().join(format!("re4r_pack_schema_scan_{}", std::process::id()));
        let retired = root.join("retired");
        let current = root.join("current");
        fs::create_dir_all(&retired).unwrap();
        fs::create_dir_all(&current).unwrap();
        fs::write(
            retired.join(PACK_MANIFEST_FILE),
            r#"{"schema":1,"id":"sample","name":"Old","kind":"overlay"}"#,
        )
        .unwrap();
        fs::write(
            current.join(PACK_MANIFEST_FILE),
            r#"{"schema":3,"id":"sample","name":"Current"}"#,
        )
        .unwrap();

        let (packs, errors) = scan_pack_library(&root, &[]);
        assert_eq!(packs.len(), 1);
        assert_eq!(packs[0].manifest.name, "Current");
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("Unsupported pack schema 1 (expected 3)"));

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    #[ignore = "requires a locally exported Schema 3 library"]
    fn exported_schema_3_library_resolves_outfits_and_resources() {
        let root = PathBuf::from(std::env::var_os("RE4R_TEST_PACK_LIBRARY").unwrap());
        let (library, errors) = scan_pack_library(&root, &[]);
        assert!(!library.is_empty(), "No packs in {}", root.display());
        assert!(errors.is_empty(), "{errors:?}");
        let mut resolver = composition::Resolver::new(&library);
        for catalog in library
            .iter()
            .filter(|pack| pack.manifest.source_id.is_none())
        {
            let report = validate_source(catalog.source(), &library).unwrap();
            assert_eq!(report.lines().count(), 1, "{report}");
            if catalog.manifest.kind == PackKind::Overlay {
                catalog
                    .resolve_in(&PackSelection::from_defaults(&catalog.manifest), &library)
                    .unwrap_or_else(|error| panic!("{}: {error}", catalog.manifest.id));
            }
            for entry in catalog.entries() {
                let id = &entry.manifest.id;
                assert!(
                    entry
                        .scope_issues(&mut resolver)
                        .messages()
                        .next()
                        .is_none(),
                    "{id}"
                );
                let defaults = PackSelection::from_defaults(&entry.manifest);
                if let Some(OutfitSpec::BranchPatch(variants)) = &entry.manifest.outfit {
                    for variant in variants {
                        entry
                            .resolve_entry(&defaults, &library, Some(variant))
                            .unwrap_or_else(|error| panic!("{id}/{}: {error}", variant.id));
                    }
                } else {
                    entry
                        .resolve_in(&defaults, &library)
                        .unwrap_or_else(|error| panic!("{id}: {error}"));
                }
            }
        }

        let catalog = library
            .iter()
            .find(|pack| pack.manifest.id == "guanxiaoyu-ada")
            .unwrap();
        let pack = catalog.entries().next().unwrap();
        assert_eq!(pack.manifest.id, "guanxiaoyu-ada#default");
        for target in OutfitTarget::ALL {
            assert!(pack.manifest.supports_outfit_target(target));
        }
        let defaults = PackSelection::from_defaults(&pack.manifest);
        let default_plan = pack.resolve_in(&defaults, &library).unwrap();
        assert!(!default_plan.vfs_files.is_empty());
        assert_eq!(default_plan.parts[0].key, Some(935_285_574));

        for hairstyle in ["short", "twintails"] {
            for preset in &pack.manifest.presets {
                let mut selection = defaults.clone();
                selection.set_single("hair_style", hairstyle);
                assert!(selection.apply_preset(&pack.manifest, &preset.id));
                let expected_hairstyle = match preset.selections.get("hair_style") {
                    Some(PresetValue::Single(value)) => value.as_str(),
                    _ if preset.reset_to_defaults => defaults.single["hair_style"].as_str(),
                    _ => hairstyle,
                };
                let pfb = match expected_hairstyle {
                    "short" => "_Toxic/ada/20.pfb",
                    "twintails" => "_Toxic/ada/20_twintails.pfb",
                    other => panic!("unexpected Guanxiaoyu hairstyle {other}"),
                };
                let plan = pack.resolve_in(&selection, &library).unwrap();
                assert!(plan.parts.iter().any(|part| part.pfb == pfb));
                assert_eq!(plan.parts[0].key, Some(935_285_574));
                assert!(!plan.vfs_files.is_empty());
            }
        }
    }

    #[test]
    fn additive_resolution_applies_defaults_rules_and_presets() {
        let raw = r#"{
          "schema": 3,
          "id": "test_outfit",
          "name": "Test Outfit",
          "version": "1.0.0",
          "layers": {
            "base": { "files": {} }, "jacket": { "files": {} },
            "stockings_heels": { "files": {} }, "stockings_barefoot": { "files": {} }
          },
          "base_layers": ["base"],
          "extensionsUsed": ["std.character_outfit.v5"],
          "extensionsRequired": ["std.character_outfit.v5"],
          "extensions": { "official": { "std.character_outfit.v5": {
            "parts": {"body":{"pfb":"body.pfb","preview":[]},"jacket":{"pfb":"jacket.pfb","preview":[]},"stockings":{"pfb":"stockings.pfb","preview":[]}},
            "entries": [{
            "id": "default", "label": "Test Outfit",
            "targets": ["player", "partner"],
            "equip": {"mode": "compose", "base_parts": ["body"]},
          "groups": [
            {"id":"wear","label":"Wear","mode":"multi","default":["jacket"],"options":[
              {"id":"jacket","label":"Jacket","layers":["jacket"],
                "extensions":{"official":{"std.character_outfit.v5":{"parts":["jacket"]}}}}
            ]},
            {"id":"stockings","label":"Stockings","mode":"single","default":"stockings","options":[
              {"id":"none","label":"None"},
              {"id":"stockings","label":"Stockings",
                "extensions":{"official":{"std.character_outfit.v5":{"parts":["stockings"]}}}}
            ]},
            {"id":"footwear","label":"Footwear","mode":"single","default":"heels","options":[
              {"id":"heels","label":"Heels"},{"id":"barefoot","label":"Barefoot"}
            ]}
          ],
          "rules": [
            {"when":{"stockings":"stockings","footwear":"heels"},"layers":["stockings_heels"]},
            {"when":{"stockings":"stockings","footwear":"barefoot"},"layers":["stockings_barefoot"]}
          ],
          "presets": [
            {"id":"base_only","label":"Base Only","selections":{"wear":[],"stockings":"none"}}
          ]
          }] } } }
        }"#;
        let catalog = LoadedPack::parse(&std::env::temp_dir(), raw).unwrap();
        let pack = catalog.entries().next().unwrap();
        let mut selection = PackSelection::from_defaults(&pack.manifest);
        let plan = pack.resolve(&selection).unwrap();
        assert_eq!(plan.layers, ["base", "jacket", "stockings_heels"]);
        assert_eq!(plan.parts.len(), 3);

        selection.set_single("footwear", "barefoot");
        assert_eq!(
            pack.resolve(&selection).unwrap().layers,
            ["base", "jacket", "stockings_barefoot"]
        );

        assert!(selection.apply_preset(&pack.manifest, "base_only"));
        let plan = pack.resolve(&selection).unwrap();
        assert_eq!(plan.layers, ["base"]);
        assert_eq!(plan.parts.len(), 1);
        assert_eq!(selection.single["footwear"], "barefoot");
    }

    #[test]
    fn resource_patches_reuse_a_declared_layer_and_override_only_the_named_file() {
        let root = std::env::temp_dir().join(format!("re4r-patch-{}", std::process::id()));
        for (id, data) in [
            (
                "body",
                r#"{
                "schema":3,"id":"body","name":"Original","version":"1.1.0",
                "layers":{"base":{"files":{"body.mesh.1":"mesh","body.tex.2":"tex"}}},
                "base_layers":["base"]}"#,
            ),
            (
                "patch",
                r#"{
                "schema":3,"id":"patch","name":"Patch",
                "dependencies":{"body":["^1.1.0"]},
                "layers":{"patch":{"files":{"body.tex.2":"tex"}}},
                "base_layers":["body:base","patch"]}"#,
            ),
        ] {
            let dir = root.join(id);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("pack.json"), data).unwrap();
            fs::write(dir.join("mesh"), id).unwrap();
            fs::write(dir.join("tex"), id).unwrap();
        }
        let (library, errors) = scan_pack_library(&root, &[]);
        assert!(errors.is_empty(), "{errors:?}");
        let plan = library[1]
            .resolve_in(&PackSelection::default(), &library)
            .unwrap();
        assert_eq!(fs::read(&plan.vfs_files["body.mesh.1"]).unwrap(), b"body");
        assert_eq!(fs::read(&plan.vfs_files["body.tex.2"]).unwrap(), b"patch");
        assert_eq!(
            plan.contributing_packs,
            BTreeSet::from(["body".into(), "patch".into()])
        );
        let missing = composition::Resolver::new(&library[1..])
            .validate_references(&library[1])
            .unwrap_err();
        assert!(missing.contains("requires missing pack"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    #[ignore = "requires a locally generated Fluffy character library"]
    fn converted_fluffy_library_resolves_defaults_and_each_option() {
        let root = PathBuf::from(std::env::var_os("RE4R_TEST_FLUFFY_LIBRARY").unwrap());
        let (packs, errors) = scan_pack_library(&root, &[]);
        assert!(errors.is_empty(), "{errors:?}");
        assert!(!packs.is_empty());
        let mut validator = composition::Resolver::new(&packs);
        for pack in &packs {
            validator.validate_references(pack).unwrap();
            let defaults = PackSelection::from_defaults(&pack.manifest);
            let resolve = |selection: &PackSelection| {
                let plan = pack
                    .resolve_in(selection, &packs)
                    .unwrap_or_else(|error| panic!("Pack {}: {error}", pack.manifest.id));
                if matches!(pack.manifest.outfit, Some(OutfitSpec::Compose)) {
                    assert!(!plan.parts.is_empty());
                }
            };
            resolve(&defaults);
            for group in &pack.manifest.groups {
                for option in &group.options {
                    let mut selection = defaults.clone();
                    match group.mode {
                        GroupMode::Single => selection.set_single(&group.id, &option.id),
                        GroupMode::Multi => selection.set_multi(
                            &group.id,
                            &option.id,
                            !defaults.is_option_active(group, &option.id),
                        ),
                    }
                    resolve(&selection);
                }
            }
        }
    }
}
