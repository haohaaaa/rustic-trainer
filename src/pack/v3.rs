use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Map, Value};

use super::composition::{self, CHARACTER_OUTFIT, Composition, Dependencies, Equip};
use super::{
    GroupMode, GroupSpec, LayerSpec, OptionSpec, OutfitSpec, PACK_SCHEMA_V3, PackKind,
    PackManifest, PartSpec, PresetValue, RuleSpec, is_valid_id,
};

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Namespaces<T> {
    #[serde(default)]
    official: BTreeMap<String, T>,
    #[serde(default)]
    vendor: BTreeMap<String, T>,
}

type Extensions = Namespaces<Map<String, Value>>;
type Extras = Namespaces<Value>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: u32,
    id: String,
    name: String,
    version: Option<String>,
    author: Option<String>,
    description: Option<String>,
    #[serde(default)]
    preview: Vec<String>,
    #[serde(default)]
    layers: BTreeMap<String, Layer>,
    #[serde(default)]
    dependencies: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    base_layers: Vec<String>,
    #[serde(default)]
    groups: Vec<Group>,
    #[serde(default)]
    rules: Vec<Rule>,
    #[serde(default)]
    presets: Vec<Preset>,
    #[serde(default, rename = "extensionsUsed")]
    extensions_used: Vec<String>,
    #[serde(default, rename = "extensionsRequired")]
    extensions_required: Vec<String>,
    #[serde(default)]
    extensions: Extensions,
    #[serde(default)]
    extras: Extras,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Layer {
    mount: Option<String>,
    files: Option<BTreeMap<String, String>>,
    #[serde(default)]
    extras: Extras,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Group {
    id: String,
    label: String,
    mode: GroupMode,
    default: Option<PresetValue>,
    options: Vec<Choice>,
    #[serde(default)]
    extras: Extras,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Choice {
    id: String,
    label: String,
    #[serde(default)]
    preview: Vec<String>,
    #[serde(default)]
    layers: Vec<String>,
    #[serde(default)]
    dependencies: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    extensions: Extensions,
    #[serde(default)]
    extras: Extras,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    when: BTreeMap<String, String>,
    #[serde(default)]
    layers: Vec<String>,
    #[serde(default)]
    dependencies: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    extensions: Extensions,
    #[serde(default)]
    extras: Extras,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Preset {
    id: String,
    label: String,
    selections: BTreeMap<String, PresetValue>,
    #[serde(default)]
    reset_to_defaults: bool,
    #[serde(default)]
    extras: Extras,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Part {
    label: Option<String>,
    pfb: String,
    key: Option<u32>,
    #[serde(default)]
    initial_parts_off: Vec<i32>,
    strands: Option<bool>,
    provides_profile: Option<String>,
    #[serde(default)]
    compatible_profiles: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PartReferences {
    parts: Vec<String>,
}

fn decode<T: serde::de::DeserializeOwned>(
    data: Map<String, Value>,
    path: &str,
) -> Result<T, String> {
    serde_json::from_value(Value::Object(data)).map_err(|err| format!("{path}: {err}"))
}

fn check_id(id: &str, path: &str) -> Result<(), String> {
    if is_valid_id(id) {
        Ok(())
    } else {
        Err(format!("{path}: invalid ID {id:?}"))
    }
}

fn check_name(id: &str, official: bool, version_required: bool) -> bool {
    let mut segments: Vec<&str> = id.split('.').collect();
    let has_version = segments.last().is_some_and(|segment| {
        segment.strip_prefix('v').is_some_and(|digits| {
            !digits.is_empty()
                && !digits.starts_with('0')
                && digits.bytes().all(|byte| byte.is_ascii_digit())
        })
    });
    if has_version {
        segments.pop();
    } else if version_required {
        return false;
    }
    let Some(name) = segments.pop() else {
        return false;
    };
    let mut bytes = name.bytes();
    if !bytes.next().is_some_and(|byte| byte.is_ascii_lowercase())
        || !bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    {
        return false;
    }
    if official {
        return matches!(segments.as_slice(), ["core"] | ["std"]);
    }
    segments.len() >= 2
        && !matches!(segments[0], "core" | "std" | "sys" | "internal")
        && segments.iter().all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        })
}

impl<T> Namespaces<T> {
    fn check_keys(&self, path: &str, version_required: bool) -> Result<(), String> {
        for (name, entries, official) in [
            ("official", &self.official, true),
            ("vendor", &self.vendor, false),
        ] {
            for id in entries.keys() {
                if !check_name(id, official, version_required) {
                    return Err(format!("{path}.{name}[{id:?}]: invalid namespace or name"));
                }
            }
        }
        Ok(())
    }
}

pub(super) fn previews(
    root: &Arc<Path>,
    paths: Vec<String>,
    archive: Option<&Arc<super::ArchiveSnapshot>>,
) -> Vec<super::PreviewSpec> {
    let mut seen = BTreeSet::new();
    paths
        .into_iter()
        .filter(|path| !path.is_empty() && seen.insert(path.clone()))
        .map(|relative| super::PreviewSpec {
            root: root.clone(),
            relative,
            _archive: archive.cloned(),
        })
        .collect()
}

impl Extensions {
    fn take_outfit(
        mut self,
        path: &str,
        used: &mut BTreeSet<String>,
    ) -> Result<Option<Map<String, Value>>, String> {
        self.check_keys(path, true)?;
        used.extend(self.official.keys().chain(self.vendor.keys()).cloned());
        Ok(self.official.remove(CHARACTER_OUTFIT))
    }
}

pub(super) fn check_relative(path: &str) -> bool {
    path.split('/').all(|segment| {
        !segment.is_empty()
            && !segment.ends_with([' ', '.'])
            && !segment.chars().any(|c| {
                c.is_control() || matches!(c, '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
            })
            && !matches!(
                segment
                    .split('.')
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase()
                    .as_str(),
                "con"
                    | "prn"
                    | "aux"
                    | "nul"
                    | "conin$"
                    | "conout$"
                    | "com1"
                    | "com2"
                    | "com3"
                    | "com4"
                    | "com5"
                    | "com6"
                    | "com7"
                    | "com8"
                    | "com9"
                    | "lpt1"
                    | "lpt2"
                    | "lpt3"
                    | "lpt4"
                    | "lpt5"
                    | "lpt6"
                    | "lpt7"
                    | "lpt8"
                    | "lpt9"
                    | "com¹"
                    | "com²"
                    | "com³"
                    | "lpt¹"
                    | "lpt²"
                    | "lpt³"
            )
    })
}

fn contained_path(root: &Path, rel: &str) -> Result<PathBuf, String> {
    if !check_relative(rel) {
        return Err(format!("Invalid relative path {rel:?}"));
    }
    let resolved = root
        .join(rel)
        .canonicalize()
        .map_err(|err| format!("{rel:?}: {err}"))?;
    if !resolved.starts_with(root) {
        return Err(format!("{rel:?} resolves outside the pack"));
    }
    Ok(resolved)
}

pub(super) fn contained_file(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let resolved = contained_path(root, rel)?;
    if !resolved.is_file() {
        return Err(format!("{rel:?} is not a file"));
    }
    Ok(resolved)
}

fn collect_mount(
    root: &Path,
    mount: &str,
    relative: &str,
    ancestors: &mut Vec<PathBuf>,
    files: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    let disk = if relative.is_empty() {
        mount.to_owned()
    } else {
        format!("{mount}/{relative}")
    };
    let real = contained_path(root, &disk)?;
    if !real.is_dir() {
        if relative.is_empty() || !real.is_file() {
            return Err(format!(
                "Expected a mount directory or regular file at {disk:?}"
            ));
        }
        let key = relative.to_ascii_lowercase();
        if let Some(previous) = files.insert(key.clone(), disk.clone()) {
            return Err(format!("{previous:?} and {disk:?} both map to {key:?}"));
        }
        return Ok(());
    }
    if ancestors.contains(&real) {
        return Err(format!("Directory cycle at {disk:?}"));
    }
    ancestors.push(real.clone());
    for entry in fs::read_dir(&real).map_err(|err| format!("{disk:?}: {err}"))? {
        let name = entry
            .map_err(|err| format!("{disk:?}: {err}"))?
            .file_name()
            .into_string()
            .map_err(|_| format!("{disk:?}: filename is not UTF-8"))?;
        let child = if relative.is_empty() {
            name
        } else {
            format!("{relative}/{name}")
        };
        collect_mount(root, mount, &child, ancestors, files)?;
    }
    ancestors.pop();
    Ok(())
}

fn parse_layer(root: &Path, layer: Layer, path: &str) -> Result<LayerSpec, String> {
    layer.extras.check_keys(&format!("{path}.extras"), false)?;
    if layer.mount.is_none() && layer.files.is_none() {
        return Err(format!("{path}: expected mount or files"));
    }
    let mut files = BTreeMap::new();
    if let Some(mount) = layer.mount {
        collect_mount(root, &mount, "", &mut Vec::new(), &mut files)
            .map_err(|err| format!("{path}.mount: {err}"))?;
    }
    for (virtual_path, disk) in layer.files.into_iter().flatten() {
        let field = format!("{path}.files[{virtual_path:?}]");
        if !check_relative(&virtual_path) || virtual_path != virtual_path.to_ascii_lowercase() {
            return Err(format!("{field}: invalid lowercase virtual path"));
        }
        contained_file(root, &disk).map_err(|err| format!("{field}: {err}"))?;
        files.insert(virtual_path, disk);
    }
    Ok(LayerSpec { files })
}

pub(super) fn check_prefab_path(pfb: &str, path: &str) -> Result<(), String> {
    if check_relative(pfb) && pfb.ends_with(".pfb") {
        Ok(())
    } else {
        Err(format!("{path}: invalid logical prefab path"))
    }
}

impl Part {
    pub(super) fn into_spec(self, path: &str) -> Result<PartSpec, String> {
        check_prefab_path(&self.pfb, &format!("{path}.pfb"))?;
        if self.initial_parts_off.iter().any(|index| *index < 0) {
            return Err(format!(
                "{path}.initial_parts_off: expected nonnegative indices"
            ));
        }
        if self
            .provides_profile
            .as_deref()
            .is_some_and(|profile| !super::is_profile_id(profile))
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
            return Err(format!("{path}: invalid or duplicate body profile"));
        }
        Ok(PartSpec {
            label: self.label,
            pfb: self.pfb,
            key: self.key,
            initial_parts_off: self.initial_parts_off,
            strands: self.strands,
            provides_profile: self.provides_profile,
            compatible_profiles: self.compatible_profiles,
        })
    }
}

fn part_refs(
    extensions: Extensions,
    used: &mut BTreeSet<String>,
    outfit: Option<&OutfitSpec>,
    composition: Option<&Composition>,
    dependencies: &Dependencies,
    path: &str,
) -> Result<Vec<String>, String> {
    let Some(data) = extensions.take_outfit(&format!("{path}.extensions"), used)? else {
        return Ok(Vec::new());
    };
    let field = format!("{path}.extensions.official[{CHARACTER_OUTFIT:?}]");
    let composition = composition
        .filter(|_| matches!(outfit, Some(OutfitSpec::Compose)))
        .ok_or_else(|| format!("{field}: requires equip.mode = compose"))?;
    let refs = decode::<PartReferences>(data, &field)?.parts;
    composition
        .check_refs(&refs, dependencies)
        .map_err(|err| format!("{field}: {err}"))?;
    Ok(refs)
}

fn check_selection(
    mode: GroupMode,
    options: &BTreeSet<&str>,
    value: &PresetValue,
    path: &str,
) -> Result<(), String> {
    match (mode, value) {
        (GroupMode::Single, PresetValue::Single(id)) if options.contains(id.as_str()) => Ok(()),
        (GroupMode::Multi, PresetValue::Multi(ids))
            if ids.iter().all(|id| options.contains(id.as_str()))
                && ids.iter().collect::<BTreeSet<_>>().len() == ids.len() =>
        {
            Ok(())
        }
        _ => Err(format!("{path}: invalid selection for {mode:?} group")),
    }
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct SelectionInput {
    #[serde(default)]
    groups: Vec<Group>,
    #[serde(default)]
    rules: Vec<Rule>,
    #[serde(default)]
    presets: Vec<Preset>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    label: String,
    targets: Vec<super::OutfitTarget>,
    equip: Equip,
    appearance: Option<super::Appearance>,
    recommended: Option<super::RecommendedRig>,
    #[serde(default)]
    preview: Vec<String>,
    #[serde(default)]
    dependencies: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    base_layers: Vec<String>,
    #[serde(default)]
    groups: Vec<Group>,
    #[serde(default)]
    rules: Vec<Rule>,
    #[serde(default)]
    presets: Vec<Preset>,
}

type ParsedSelections = (Vec<GroupSpec>, Vec<RuleSpec>, Vec<super::PresetSpec>);

struct SelectionContext<'a> {
    id: &'a str,
    dependencies: &'a Dependencies,
    layers: &'a BTreeMap<String, LayerSpec>,
    outfit: Option<&'a OutfitSpec>,
    composition: Option<&'a Composition>,
    root: &'a Arc<Path>,
    archive: Option<&'a Arc<super::ArchiveSnapshot>>,
}

fn parse_selections(
    input: SelectionInput,
    context: SelectionContext<'_>,
    used: &mut BTreeSet<String>,
) -> Result<ParsedSelections, String> {
    let mut groups = Vec::with_capacity(input.groups.len());
    let mut group_ids = BTreeSet::new();
    for (index, group) in input.groups.into_iter().enumerate() {
        let path = format!("groups[{index}]");
        check_id(&group.id, &format!("{path}.id"))?;
        group.extras.check_keys(&format!("{path}.extras"), false)?;
        if !group_ids.insert(group.id.clone()) {
            return Err(format!("{path}.id: duplicate group {:?}", group.id));
        }
        if group.options.is_empty() {
            return Err(format!("{path}.options: expected at least one option"));
        }
        let option_ids: BTreeSet<_> = group.options.iter().map(|opt| opt.id.as_str()).collect();
        if option_ids.len() != group.options.len() {
            return Err(format!("{path}.options: duplicate option ID"));
        }
        if let Some(default) = &group.default {
            check_selection(group.mode, &option_ids, default, &format!("{path}.default"))?;
        }
        let mut options = Vec::with_capacity(group.options.len());
        for (choice_index, choice) in group.options.into_iter().enumerate() {
            let field = format!("{path}.options[{choice_index}]");
            check_id(&choice.id, &format!("{field}.id"))?;
            choice
                .extras
                .check_keys(&format!("{field}.extras"), false)?;
            let scoped = composition::parse_dependencies(context.id, choice.dependencies)
                .map_err(|err| format!("{field}.{err}"))?;
            let mut allowed = context.dependencies.clone();
            allowed.extend(scoped.clone());
            composition::check_references(context.id, &choice.layers, context.layers, &allowed)
                .map_err(|err| format!("{field}.layers{err}"))?;
            let parts = part_refs(
                choice.extensions,
                used,
                context.outfit,
                context.composition,
                &allowed,
                &field,
            )?;
            let default =
                matches!(&group.default, Some(PresetValue::Multi(ids)) if ids.contains(&choice.id));
            options.push(OptionSpec {
                id: choice.id,
                label: choice.label,
                default,
                parts,
                layers: choice.layers,
                dependencies: scoped,
                previews: previews(context.root, choice.preview, context.archive),
            });
        }
        groups.push(GroupSpec {
            id: group.id,
            label: group.label,
            mode: group.mode,
            default: match group.default {
                Some(PresetValue::Single(default)) => Some(default),
                _ => None,
            },
            options,
        });
    }
    let group_index: BTreeMap<_, _> = groups
        .iter()
        .map(|group| {
            (
                group.id.as_str(),
                (
                    group.mode,
                    group
                        .options
                        .iter()
                        .map(|opt| opt.id.as_str())
                        .collect::<BTreeSet<_>>(),
                ),
            )
        })
        .collect();
    let mut rules = Vec::with_capacity(input.rules.len());
    for (index, rule) in input.rules.into_iter().enumerate() {
        let path = format!("rules[{index}]");
        rule.extras.check_keys(&format!("{path}.extras"), false)?;
        if rule.when.is_empty() {
            return Err(format!("{path}.when: expected at least one condition"));
        }
        for (group, option) in &rule.when {
            if !group_index
                .get(group.as_str())
                .is_some_and(|(_, ids)| ids.contains(option.as_str()))
            {
                return Err(format!(
                    "{path}.when[{group:?}]: unknown group or option {option:?}"
                ));
            }
        }
        let scoped = composition::parse_dependencies(context.id, rule.dependencies)
            .map_err(|err| format!("{path}.{err}"))?;
        let mut allowed = context.dependencies.clone();
        allowed.extend(scoped.clone());
        composition::check_references(context.id, &rule.layers, context.layers, &allowed)
            .map_err(|err| format!("{path}.layers{err}"))?;
        let parts = part_refs(
            rule.extensions,
            used,
            context.outfit,
            context.composition,
            &allowed,
            &path,
        )?;
        rules.push(RuleSpec {
            when: rule.when,
            layers: rule.layers,
            parts,
            dependencies: scoped,
        });
    }
    let mut presets = Vec::with_capacity(input.presets.len());
    let mut preset_ids = BTreeSet::new();
    for (index, preset) in input.presets.into_iter().enumerate() {
        let path = format!("presets[{index}]");
        check_id(&preset.id, &format!("{path}.id"))?;
        preset.extras.check_keys(&format!("{path}.extras"), false)?;
        if !preset_ids.insert(preset.id.clone()) {
            return Err(format!("{path}.id: duplicate preset {:?}", preset.id));
        }
        for (group, value) in &preset.selections {
            let field = format!("{path}.selections[{group:?}]");
            let (mode, ids) = group_index
                .get(group.as_str())
                .ok_or_else(|| format!("{field}: unknown group"))?;
            check_selection(*mode, ids, value, &field)?;
        }
        presets.push(super::PresetSpec {
            id: preset.id,
            label: preset.label,
            selections: preset.selections,
            reset_to_defaults: preset.reset_to_defaults,
        });
    }
    Ok((groups, rules, presets))
}

pub(super) fn parse(
    dir: &Path,
    raw: &str,
    archive: Option<&Arc<super::ArchiveSnapshot>>,
) -> Result<PackManifest, String> {
    let manifest: Manifest = serde_json::from_str(raw).map_err(|err| err.to_string())?;
    check_id(&manifest.id, "id")?;
    if manifest.name.trim().is_empty() {
        return Err("name: expected a nonempty string".to_owned());
    }
    let dependencies = composition::parse_dependencies(&manifest.id, manifest.dependencies)?;
    let root = dir
        .canonicalize()
        .map_err(|err| format!("Pack directory: {err}"))?;
    let preview_root: Arc<Path> = Arc::from(root.as_path());
    let mut used = BTreeSet::new();
    let (composition, entries) =
        if let Some(mut data) = manifest.extensions.take_outfit("extensions", &mut used)? {
            let path = format!("extensions.official[{CHARACTER_OUTFIT:?}]");
            if manifest
                .version
                .as_deref()
                .and_then(super::versions::Version::parse)
                .is_none()
            {
                return Err(format!(
                    "version: {CHARACTER_OUTFIT} requires a SemVer version"
                ));
            }
            let entries: Vec<Entry> = data
                .remove("entries")
                .map(|value| {
                    let entries: Vec<Entry> = serde_json::from_value(value)
                        .map_err(|err| format!("{path}.entries: {err}"))?;
                    if entries.is_empty() {
                        return Err(format!("{path}.entries: expected at least one entry"));
                    }
                    if data.contains_key("equip")
                        || data.contains_key("targets")
                        || data.contains_key("recommended")
                    {
                        return Err(format!(
                            "{path}: each equip, targets and recommended must belong to an entry"
                        ));
                    }
                    Ok(entries)
                })
                .transpose()?
                .unwrap_or_default();
            let catalog = composition::parse_catalog(
                &manifest.id,
                Value::Object(data),
                !entries.is_empty(),
                &preview_root,
                archive,
            )
            .map_err(|err| format!("{path}: {err}"))?;
            (Some(catalog), entries)
        } else {
            (None, Vec::new())
        };
    let declared_used: BTreeSet<_> = manifest.extensions_used.iter().cloned().collect();
    if declared_used.len() != manifest.extensions_used.len() {
        return Err("extensionsUsed: duplicate ID".to_owned());
    }
    let mut required = BTreeSet::new();
    for (index, id) in manifest.extensions_required.iter().enumerate() {
        if !check_name(id, true, true)
            || !declared_used.contains(id)
            || !required.insert(id.as_str())
        {
            return Err(format!(
                "extensionsRequired[{index}]: invalid required ID {id:?}"
            ));
        }
    }

    if composition.is_some() && !required.contains(CHARACTER_OUTFIT) {
        return Err(format!(
            "extensionsRequired: {CHARACTER_OUTFIT} must be required"
        ));
    }
    manifest.extras.check_keys("extras", false)?;
    let layers = manifest
        .layers
        .into_iter()
        .map(|(id, layer)| {
            let path = format!("layers[{id:?}]");
            check_id(&id, &path)?;
            Ok((id, parse_layer(&root, layer, &path)?))
        })
        .collect::<Result<BTreeMap<_, _>, String>>()?;
    let check_layer_refs = |refs: &[String], path: &str| {
        composition::check_references(&manifest.id, refs, &layers, &dependencies)
            .map_err(|err| format!("{path}{err}"))
    };
    check_layer_refs(&manifest.base_layers, "base_layers")?;
    if let Some(composition) = &composition {
        for (id, part) in &composition.parts {
            check_layer_refs(
                &part.layers,
                &format!("{CHARACTER_OUTFIT}.parts[{id:?}].layers"),
            )?;
        }
    }

    let (groups, rules, presets) = parse_selections(
        SelectionInput {
            groups: manifest.groups,
            rules: manifest.rules,
            presets: manifest.presets,
        },
        SelectionContext {
            id: &manifest.id,
            dependencies: &dependencies,
            layers: &layers,
            outfit: None,
            composition: composition.as_ref(),
            root: &preview_root,
            archive,
        },
        &mut used,
    )?;
    let mut entry_ids = BTreeSet::new();
    let child_manifests = entries
        .into_iter()
        .enumerate()
        .map(|(index, entry)| {
            let path = format!("{CHARACTER_OUTFIT}.entries[{index}]");
            check_id(&entry.id, &format!("{path}.id"))?;
            if !entry_ids.insert(entry.id.clone()) {
                return Err(format!("{path}.id: duplicate entry ID {:?}", entry.id));
            }
            if entry.label.trim().is_empty()
                || entry.targets.is_empty()
                || entry.targets.iter().collect::<BTreeSet<_>>().len() != entry.targets.len()
            {
                return Err(format!("{path}: expected a label and distinct targets"));
            }
            if let Some(appearance) = &entry.appearance
                && (appearance.kind == 0
                    || appearance.profile.as_deref().is_some_and(|profile| {
                        !profile
                            .split_once(':')
                            .is_some_and(|(pack, id)| is_valid_id(pack) && is_valid_id(id))
                    }))
            {
                return Err(format!(
                    "{path}.appearance: invalid character kind or body profile"
                ));
            }
            let scoped = composition::parse_dependencies(&manifest.id, entry.dependencies)
                .map_err(|err| format!("{path}.{err}"))?;
            let mut allowed = dependencies.clone();
            allowed.extend(scoped.clone());
            composition::check_references(&manifest.id, &entry.base_layers, &layers, &allowed)
                .map_err(|err| format!("{path}.base_layers{err}"))?;
            let catalog = composition.as_ref().ok_or("Missing outfit components")?;
            let (outfit, base_parts) = match entry.equip {
                Equip::Compose { base_parts } => (OutfitSpec::Compose, base_parts),
                Equip::VanillaPreset { preset_id } => {
                    (OutfitSpec::VanillaPreset(preset_id), Vec::new())
                }
                Equip::Patch(definition) => {
                    let variants = definition.variants;
                    if variants.is_empty()
                        || variants
                            .iter()
                            .map(|variant| &variant.id)
                            .collect::<BTreeSet<_>>()
                            .len()
                            != variants.len()
                    {
                        return Err(format!("{path}.equip.variants: expected distinct variants"));
                    }
                    for (index, variant) in variants.iter().enumerate() {
                        variant
                            .check(&manifest.id, catalog, &allowed, &layers)
                            .map_err(|err| format!("{path}.equip.variants[{index}]: {err}"))?;
                    }
                    (OutfitSpec::BranchPatch(variants), Vec::new())
                }
            };
            let composition = catalog
                .select_base(base_parts, &allowed)
                .map_err(|error| format!("{path}.equip.base_parts{error}"))?;
            let (entry_groups, entry_rules, entry_presets) = parse_selections(
                SelectionInput {
                    groups: entry.groups,
                    rules: entry.rules,
                    presets: entry.presets,
                },
                SelectionContext {
                    id: &manifest.id,
                    dependencies: &allowed,
                    layers: &layers,
                    outfit: Some(&outfit),
                    composition: Some(&composition),
                    root: &preview_root,
                    archive,
                },
                &mut used,
            )
            .map_err(|err| format!("{path}.{err}"))?;
            let pack_key = |id: &str| format!("@pack/{id}");
            let mut combined_groups = groups.clone();
            for group in &mut combined_groups {
                group.id = pack_key(&group.id);
            }
            combined_groups.extend(entry_groups);
            let mut combined_rules = rules.clone();
            for rule in &mut combined_rules {
                rule.when = std::mem::take(&mut rule.when)
                    .into_iter()
                    .map(|(group, option)| (pack_key(&group), option))
                    .collect();
            }
            combined_rules.extend(entry_rules);
            let mut combined_presets = presets.clone();
            for preset in &mut combined_presets {
                preset.id = pack_key(&preset.id);
                preset.selections = std::mem::take(&mut preset.selections)
                    .into_iter()
                    .map(|(group, selection)| (pack_key(&group), selection))
                    .collect();
            }
            combined_presets.extend(entry_presets);
            Ok(PackManifest {
                id: format!("{}#{}", manifest.id, entry.id),
                source_id: Some(manifest.id.clone()),
                name: if manifest.name == entry.label {
                    entry.label
                } else {
                    format!("{} · {}", manifest.name, entry.label)
                },
                kind: PackKind::Outfit,
                version: manifest.version.clone(),
                author: manifest.author.clone(),
                description: manifest.description.clone(),
                previews: previews(&preview_root, entry.preview, archive),
                targets: entry.targets,
                recommended: entry.recommended,
                appearance: entry.appearance,
                layers: layers.clone(),
                base_layers: manifest.base_layers.clone(),
                entry_layers: entry.base_layers,
                outfit: Some(outfit),
                dependencies: dependencies.clone(),
                entry_dependencies: scoped,
                composition: Some(composition),
                groups: combined_groups,
                rules: combined_rules,
                presets: combined_presets,
                inherited_groups: groups.len(),
                inherited_rules: rules.len(),
                entries: Vec::new(),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    if used != declared_used {
        return Err(format!(
            "extensionsUsed: missing {:?}, unused {:?}",
            used.difference(&declared_used).collect::<Vec<_>>(),
            declared_used.difference(&used).collect::<Vec<_>>()
        ));
    }
    let unsupported: Vec<_> = required
        .into_iter()
        .filter(|id| *id != CHARACTER_OUTFIT)
        .collect();
    if !unsupported.is_empty() {
        return Err(format!(
            "Unsupported required extensions: {}",
            unsupported.join(", ")
        ));
    }
    debug_assert_eq!(manifest.schema, PACK_SCHEMA_V3);
    Ok(PackManifest {
        id: manifest.id,
        source_id: None,
        name: manifest.name,
        kind: if composition.is_some() {
            PackKind::Components
        } else {
            PackKind::Overlay
        },
        version: manifest.version,
        author: manifest.author,
        description: manifest.description,
        previews: previews(&preview_root, manifest.preview, archive),
        targets: Vec::new(),
        recommended: None,
        appearance: None,
        layers,
        base_layers: manifest.base_layers,
        entry_layers: Vec::new(),
        outfit: None,
        dependencies,
        entry_dependencies: BTreeMap::new(),
        composition,
        groups,
        rules,
        presets,
        inherited_groups: 0,
        inherited_rules: 0,
        entries: child_manifests,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::{LoadedPack, OutfitTarget, PackSelection};
    use serde_json::json;

    #[test]
    fn outfit_extension_validates_entry_targets_and_selection_scope() {
        let path = std::env::temp_dir();
        let mut input = json!({
            "schema": 3, "id": "outfit", "name": "Outfit", "version": "1.0.0",
            "extensionsUsed": [CHARACTER_OUTFIT], "extensionsRequired": [CHARACTER_OUTFIT],
            "extensions": {"official": {CHARACTER_OUTFIT: {
                "parts":{"body":{"pfb":"body.pfb","preview":[]},"hat":{"pfb":"hat.pfb","preview":[]}},
                "entries":[{"id":"default","label":"Outfit","targets":["player","partner"],
                    "equip":{"mode":"compose","base_parts":["body"]},
                    "groups":[{"id":"wear","label":"Wear","mode":"single","options":[{
                        "id":"hat","label":"Hat", "extensions":{"official":{CHARACTER_OUTFIT:{"parts":["hat"]}}}
                    }]}]
                }]
            }}}
        });
        let pack = LoadedPack::parse(&path, &input.to_string())
            .unwrap()
            .entries()
            .next()
            .unwrap();
        assert!(pack.manifest.supports_outfit_target(OutfitTarget::Player));
        assert!(pack.manifest.supports_outfit_target(OutfitTarget::Partner));
        input["extensions"]["official"][CHARACTER_OUTFIT]["entries"][0]["targets"] =
            json!(["partner", "partner"]);
        assert!(
            parse(&path, &input.to_string(), None)
                .unwrap_err()
                .contains("distinct targets")
        );
        input["extensions"]["official"][CHARACTER_OUTFIT]["entries"][0]["targets"] =
            json!(["partner"]);
        let partner = LoadedPack::parse(&path, &input.to_string())
            .unwrap()
            .entries()
            .next()
            .unwrap();
        assert!(
            !partner
                .manifest
                .supports_outfit_target(OutfitTarget::Player)
        );
        assert!(
            partner
                .manifest
                .supports_outfit_target(OutfitTarget::Partner)
        );

        input["groups"] =
            input["extensions"]["official"][CHARACTER_OUTFIT]["entries"][0]["groups"].clone();
        assert!(
            parse(&path, &input.to_string(), None)
                .unwrap_err()
                .contains("requires equip.mode = compose")
        );
    }

    #[test]
    fn patch_add_requires_a_key_and_validates_character_ids() {
        let path = std::env::temp_dir();
        let mut input = json!({
            "schema": 3, "id": "patch", "name": "Patch", "version": "1.0.0",
            "extensionsUsed": [CHARACTER_OUTFIT], "extensionsRequired": [CHARACTER_OUTFIT],
            "extensions": {"official": {CHARACTER_OUTFIT: {
                "parts": {"hair": {"pfb": "hair.pfb", "preview": [], "key": 42}},
                "entries":[{"id":"default","label":"Hair","targets":["partner"],
                    "equip":{"mode":"patch","variants":[{"id":"ashley","label":"Ashley",
                        "match":{"character_kinds":[200030]},"edits":[{"op":"add","part":"hair"}]
                    }]}
                }]
            }}}
        });
        let catalog = LoadedPack::parse(&path, &input.to_string()).unwrap();
        let pack = catalog.entries().next().unwrap();
        let Some(OutfitSpec::BranchPatch(branches)) = &pack.manifest.outfit else {
            panic!()
        };
        assert_eq!(
            pack.resolve_entry(&PackSelection::default(), &[catalog], branches.first())
                .unwrap()
                .parts[0]
                .key,
            Some(42)
        );
        let outfit = &mut input["extensions"]["official"][CHARACTER_OUTFIT];
        outfit["parts"]["hair"]
            .as_object_mut()
            .unwrap()
            .remove("key");
        assert!(
            parse(&path, &input.to_string(), None)
                .unwrap_err()
                .contains("slot key")
        );
        let outfit = &mut input["extensions"]["official"][CHARACTER_OUTFIT];
        outfit["parts"]["hair"]["key"] = json!(42);
        outfit["entries"][0]["equip"]["variants"][0]["match"]["character_kinds"] = json!([0]);
        assert!(
            parse(&path, &input.to_string(), None)
                .unwrap_err()
                .contains("character/body selectors")
        );
    }

    #[test]
    fn unsupported_optional_extensions_fall_back_and_required_extensions_block() {
        let path = std::env::temp_dir();
        let vendor = "com.example.weather.v1";
        let official = "std.future_weather.v1";
        let mut input = json!({
            "schema": 3, "id": "weather", "name": "Weather",
            "extensionsUsed": [vendor, official],
            "extensions": {
                "vendor": {vendor: {"weather": "rain"}},
                "official": {official: {"some_future_option": true}}
            },
            "extras": {"vendor": {"com.example.notes": ["data"]}}
        });
        let plan = LoadedPack::parse(&path, &input.to_string()).unwrap();
        assert_eq!(plan.manifest.kind, PackKind::Overlay);
        input["extensionsRequired"] = json!([vendor]);
        assert!(
            parse(&path, &input.to_string(), None)
                .unwrap_err()
                .contains("extensionsRequired[0]")
        );
        input["extensionsRequired"] = json!([official]);
        assert!(
            parse(&path, &input.to_string(), None)
                .unwrap_err()
                .contains("Unsupported required extensions")
        );
        input["extensionsRequired"] = json!([]);
        input["unexpected"] = json!(true);
        assert!(
            parse(&path, &input.to_string(), None)
                .unwrap_err()
                .contains("unexpected")
        );
    }

    #[test]
    fn presets_apply_only_listed_groups_unless_reset_is_explicit() {
        let input = json!({
            "schema": 3, "id": "style", "name": "Style",
            "groups": [
                {"id": "hair", "label": "Hair", "mode": "single", "options": [
                    {"id": "short", "label": "Short"}, {"id": "long", "label": "Long"}
                ]},
                {"id": "extras", "label": "Extras", "mode": "multi", "default": ["bow"], "options": [
                    {"id": "bow", "label": "Bow"}
                ]}
            ],
            "presets": [
                {"id": "patch", "label": "Patch", "selections": {"extras": []}},
                {"id": "reset", "label": "Reset", "reset_to_defaults": true, "selections": {"extras": []}}
            ]
        });
        let manifest = parse(&std::env::temp_dir(), &input.to_string(), None).unwrap();
        let mut selection = PackSelection::from_defaults(&manifest);
        assert!(selection.multi["extras"].contains("bow"));
        selection.set_single("hair", "long");
        assert!(selection.apply_preset(&manifest, "patch"));
        assert_eq!(selection.single["hair"], "long");
        assert!(selection.multi["extras"].is_empty());
        assert!(selection.apply_preset(&manifest, "reset"));
        assert_eq!(selection.single["hair"], "short");
        assert!(selection.multi["extras"].is_empty());
    }

    #[test]
    fn mount_is_overridden_by_explicit_files_and_checks_paths() {
        let root = std::env::temp_dir().join(format!("re4r_pack_v2_mount_{}", std::process::id()));
        fs::create_dir_all(root.join("assets/a")).unwrap();
        fs::write(root.join("assets/a/Base.bin"), b"mounted").unwrap();
        fs::write(root.join("explicit.bin"), b"explicit").unwrap();
        let mut input = json!({
            "schema": 3, "id": "test_pack", "name": "Test Pack",
            "layers": {"base": {"mount": "assets", "files": {"a/base.bin": "explicit.bin"}}},
            "base_layers": ["base"]
        });
        let pack = LoadedPack::parse(&root, &input.to_string()).unwrap();
        let plan = pack.resolve(&PackSelection::default()).unwrap();
        assert_eq!(
            fs::read(&plan.vfs_files["a/base.bin"]).unwrap(),
            b"explicit"
        );
        input["layers"]["base"]["files"]["a/base.bin"] = json!("../outside.bin");
        assert!(
            parse(&root, &input.to_string(), None)
                .unwrap_err()
                .contains(r#"layers["base"].files["a/base.bin"]"#)
        );
        fs::remove_dir_all(&root).unwrap();
    }
}
