use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::composition::{PartRef, PatchSlot};
use super::runtime::{
    ComponentPatch, PresentationItem, SavedCurrentOutfit, SavedOutfit, SavedOutfitBase, SavedPack,
    SavedReplacement,
};
use super::{LoadedPack, PackSelection, is_valid_id, user_presets, versions::Version};

const MAX_SHARE_BYTES: u64 = 4 * 1024 * 1024;
const FORMAT: &str = "re4r-outfit";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Share {
    format: String,
    version: u32,
    name: String,
    packs: BTreeMap<String, String>,
    base: Option<ShareBase>,
    patches: Vec<SharePatch>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    presentation: Vec<PresentationItem>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not", rename = "unsafe")]
    requires_confirmation: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ShareEntry {
    pack: String,
    entry: String,
    selections: BTreeMap<String, Choice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    variant: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    presentation: Vec<PresentationItem>,
}

#[derive(Deserialize, Serialize)]
#[serde(untagged)]
enum Choice {
    Single(String),
    Multi(Vec<String>),
}

#[derive(Deserialize, Serialize)]
#[serde(untagged, deny_unknown_fields)]
enum ShareBase {
    Entry(ShareEntry),
    Parts { parts: Vec<PartRef> },
}

#[derive(Deserialize, Serialize)]
#[serde(untagged, deny_unknown_fields)]
enum SharePatch {
    Entry(ShareEntry),
    Part { part: PartRef, slot: PatchSlot },
}

impl ShareEntry {
    fn from_saved(saved: &SavedPack) -> Result<Self, String> {
        let (pack, entry) = saved
            .id
            .split_once('#')
            .filter(|(pack, entry)| is_valid_id(pack) && is_valid_id(entry))
            .ok_or_else(|| format!("Expected outfit entry {:?} to use pack#entry.", saved.id))?;
        Ok(Self {
            pack: pack.to_owned(),
            entry: entry.to_owned(),
            selections: saved
                .selection
                .single
                .iter()
                .map(|(group, option)| (group.clone(), Choice::Single(option.clone())))
                .chain(saved.selection.multi.iter().map(|(group, options)| {
                    (
                        group.clone(),
                        Choice::Multi(options.iter().cloned().collect()),
                    )
                }))
                .collect(),
            variant: saved.variant.clone(),
            presentation: saved.presentation.clone(),
        })
    }

    fn into_saved(self) -> Result<SavedPack, String> {
        if !is_valid_id(&self.pack)
            || !is_valid_id(&self.entry)
            || self.variant.as_ref().is_some_and(|id| !is_valid_id(id))
        {
            return Err("Invalid outfit entry or variant ID.".to_owned());
        }
        let mut selection = PackSelection::default();
        for (group, choice) in self.selections {
            if !(is_valid_id(&group) || group.strip_prefix("@pack/").is_some_and(is_valid_id)) {
                return Err(format!("Invalid option group {group:?}."));
            }
            match choice {
                Choice::Single(id) if is_valid_id(&id) => selection.set_single(&group, &id),
                Choice::Multi(ids) if ids.iter().all(|id| is_valid_id(id)) => {
                    let unique: BTreeSet<_> = ids.iter().cloned().collect();
                    if unique.len() != ids.len() {
                        return Err(format!("Duplicate options in {group:?}."));
                    }
                    selection.multi.insert(group, unique);
                }
                _ => return Err(format!("Invalid options in {group:?}.")),
            }
        }
        if self.presentation.iter().collect::<BTreeSet<_>>().len() != self.presentation.len() {
            return Err("Duplicate presentation options.".to_owned());
        }
        Ok(SavedPack {
            id: format!("{}#{}", self.pack, self.entry),
            selection,
            variant: self.variant,
            presentation: self.presentation,
        })
    }
}

pub(super) fn resolve_entry<'a>(
    pack: &SavedPack,
    library: &'a [LoadedPack],
) -> Option<&'a LoadedPack> {
    library
        .iter()
        .find(|item| item.manifest.id == pack.id && item.manifest.outfit.is_some())
}

pub(super) fn save(
    path: &Path,
    name: &str,
    saved: &SavedOutfit,
    library: &[LoadedPack],
) -> Result<(), String> {
    let mut packs = BTreeMap::new();
    let mut record_pack = |id: &str| {
        let pack = library
            .iter()
            .find(|candidate| candidate.manifest.id == id)
            .ok_or_else(|| format!("Missing pack {id:?}."))?;
        let version = pack
            .manifest
            .version
            .as_deref()
            .filter(|version| Version::parse(version).is_some())
            .ok_or_else(|| format!("Pack {id:?} has no valid version."))?;
        packs.insert(pack.manifest.owner().to_owned(), version.to_owned());
        Ok::<(), String>(())
    };
    let (base, patches, presentation, requires_confirmation) = match saved {
        SavedOutfit::Parts(parts) => {
            for part in parts {
                record_pack(&part.pack)?;
            }
            (
                Some(ShareBase::Parts {
                    parts: parts.clone(),
                }),
                Vec::new(),
                Vec::new(),
                false,
            )
        }
        SavedOutfit::Current(saved) => {
            let base = match &saved.base {
                Some(SavedOutfitBase::Pack(pack)) => {
                    Some(ShareBase::Entry(ShareEntry::from_saved(pack)?))
                }
                Some(SavedOutfitBase::Parts(parts)) => {
                    for part in parts {
                        record_pack(&part.pack)?;
                    }
                    Some(ShareBase::Parts {
                        parts: parts.clone(),
                    })
                }
                None => None,
            };
            let mut patches = Vec::new();
            for patch in &saved.replacements {
                patches.push(match patch {
                    SavedReplacement::Pack(pack) => {
                        SharePatch::Entry(ShareEntry::from_saved(pack)?)
                    }
                    SavedReplacement::Part(patch) => {
                        record_pack(&patch.part.pack)?;
                        let key = library
                            .iter()
                            .find(|pack| pack.manifest.id == patch.part.pack)
                            .and_then(|pack| pack.manifest.component(&patch.part.part))
                            .and_then(|part| part.key)
                            .ok_or_else(|| {
                                format!("Missing slot for {}:{}.", patch.part.pack, patch.part.part)
                            })?;
                        SharePatch::Part {
                            part: patch.part.clone(),
                            slot: PatchSlot {
                                key: patch.slot_key.unwrap_or(key),
                                pfb: patch.match_pfb.clone(),
                            },
                        }
                    }
                });
            }
            let entry_ids = match &saved.base {
                Some(SavedOutfitBase::Pack(pack)) => Some(pack),
                _ => None,
            };
            for saved_pack in entry_ids
                .into_iter()
                .chain(saved.replacements.iter().filter_map(|patch| match patch {
                    SavedReplacement::Pack(pack) => Some(pack),
                    SavedReplacement::Part(_) => None,
                }))
            {
                let pack = resolve_entry(saved_pack, library)
                    .ok_or_else(|| format!("Missing outfit {:?}.", saved_pack.id))?;
                record_pack(pack.manifest.owner())?;
                let variant = match &pack.manifest.outfit {
                    Some(super::OutfitSpec::BranchPatch(variants)) => Some(
                        variants
                            .iter()
                            .find(|variant| Some(&variant.id) == saved_pack.variant.as_ref())
                            .ok_or("Saved variant is unavailable.")?,
                    ),
                    _ => None,
                };
                let plan = pack.resolve_entry(&saved_pack.selection, library, variant)?;
                for provider in plan.contributing_packs {
                    record_pack(&provider)?;
                }
            }
            (
                base,
                patches,
                saved.presentation.clone(),
                saved.requires_confirmation,
            )
        }
    };
    let share = Share {
        format: FORMAT.to_owned(),
        version: 1,
        name: name.to_owned(),
        packs,
        base,
        patches,
        presentation,
        requires_confirmation,
    };
    let mut bytes = serde_json::to_vec_pretty(&share).map_err(|error| error.to_string())?;
    bytes.push(b'\n');
    let mut file = File::options()
        .create_new(true)
        .write(true)
        .open(path)
        .map_err(|error| format!("Could not create {}: {error}", path.display()))?;
    if let Err(error) = file.write_all(&bytes).and_then(|()| file.sync_all()) {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(format!("Could not write {}: {error}", path.display()));
    }
    Ok(())
}

pub(super) fn load(path: &Path) -> Result<(String, SavedOutfit), String> {
    let mut data = Vec::new();
    File::open(path)
        .and_then(|file| file.take(MAX_SHARE_BYTES + 1).read_to_end(&mut data))
        .map_err(|error| format!("Could not read {}: {error}", path.display()))?;
    if data.len() as u64 > MAX_SHARE_BYTES {
        return Err("Outfit share exceeds 4 MiB.".to_owned());
    }
    let share: Share =
        serde_json::from_slice(&data).map_err(|error| format!("Invalid outfit share: {error}"))?;
    if share.format != FORMAT || share.version != 1 {
        return Err("Unsupported outfit share format or version.".to_owned());
    }
    let name = user_presets::checked_name(&share.name)?.to_owned();
    for (id, version) in &share.packs {
        if !is_valid_id(id) || Version::parse(version).is_none() {
            return Err(format!(
                "Invalid Pack requirement {id:?} at version {version:?}."
            ));
        }
    }
    if share.presentation.iter().collect::<BTreeSet<_>>().len() != share.presentation.len() {
        return Err("Duplicate presentation options.".to_owned());
    }
    let check_part = |part: &PartRef| {
        if !share.packs.contains_key(&part.pack) || !is_valid_id(&part.part) {
            return Err(format!(
                "Invalid or undeclared part {}:{}.",
                part.pack, part.part
            ));
        }
        Ok(())
    };
    let check_entry = |entry: ShareEntry| {
        if !share.packs.contains_key(&entry.pack) {
            return Err(format!("Undeclared Pack {:?}.", entry.pack));
        }
        entry.into_saved()
    };
    let base = match share.base {
        Some(ShareBase::Entry(entry)) if entry.variant.is_none() => {
            Some(SavedOutfitBase::Pack(check_entry(entry)?))
        }
        Some(ShareBase::Entry(_)) => {
            return Err("An outfit base cannot select a patch variant.".to_owned());
        }
        Some(ShareBase::Parts { parts }) if !parts.is_empty() => {
            for part in &parts {
                check_part(part)?;
            }
            Some(SavedOutfitBase::Parts(parts))
        }
        Some(ShareBase::Parts { .. }) => {
            return Err("An outfit base part list cannot be empty.".to_owned());
        }
        None => None,
    };
    let replacements = share
        .patches
        .into_iter()
        .map(|patch| match patch {
            SharePatch::Entry(entry) => Ok(SavedReplacement::Pack(check_entry(entry)?)),
            SharePatch::Part { part, slot } => {
                check_part(&part)?;
                if let Some(pfb) = &slot.pfb {
                    super::v3::check_prefab_path(pfb, "slot.pfb")?;
                }
                Ok(SavedReplacement::Part(ComponentPatch {
                    part,
                    match_pfb: slot.pfb,
                    slot_key: Some(slot.key),
                }))
            }
        })
        .collect::<Result<Vec<_>, String>>()?;
    if base.is_none() && replacements.is_empty() {
        return Err("Outfit share is empty.".to_owned());
    }
    Ok((
        name,
        SavedOutfit::Current(SavedCurrentOutfit {
            base,
            replacements,
            requires_confirmation: share.requires_confirmation,
            versions: share.packs,
            presentation: share.presentation,
        }),
    ))
}

pub(super) fn diagnostics(saved: &SavedOutfit, library: &[LoadedPack]) -> Vec<String> {
    let SavedOutfit::Current(saved) = saved else {
        return Vec::new();
    };
    let mut issues = Vec::new();
    for (id, expected) in &saved.versions {
        match library.iter().find(|pack| pack.manifest.id == *id) {
            None => issues.push(format!("Missing Pack {id:?} ({expected}).")),
            Some(pack) if pack.manifest.version.as_ref() != Some(expected) => {
                issues.push(format!(
                    "Pack {id:?} expects {expected}, installed {}.",
                    pack.manifest
                        .version
                        .as_deref()
                        .unwrap_or("version unspecified")
                ));
            }
            Some(_) => {}
        }
    }
    let mut check_part = |part: &PartRef| {
        if library
            .iter()
            .find(|pack| pack.manifest.id == part.pack)
            .is_some_and(|pack| pack.manifest.component(&part.part).is_none())
        {
            issues.push(format!("Missing part {}:{}.", part.pack, part.part));
        }
    };
    if let Some(SavedOutfitBase::Parts(parts)) = &saved.base {
        for part in parts {
            check_part(part);
        }
    }
    for patch in &saved.replacements {
        if let SavedReplacement::Part(part) = patch {
            check_part(&part.part);
        }
    }
    for entry in saved
        .base
        .iter()
        .filter_map(|base| match base {
            SavedOutfitBase::Pack(entry) => Some(entry),
            SavedOutfitBase::Parts(_) => None,
        })
        .chain(saved.replacements.iter().filter_map(|patch| match patch {
            SavedReplacement::Pack(entry) => Some(entry),
            SavedReplacement::Part(_) => None,
        }))
    {
        let Some(pack) = resolve_entry(entry, library) else {
            issues.push(format!("Missing outfit entry {:?}.", entry.id));
            continue;
        };
        let (_, missing) = user_presets::resolve(&entry.selection, &pack.manifest);
        if !missing.is_empty() {
            issues.push(format!(
                "Entry {:?} has missing options: {}.",
                entry.id,
                missing.join(", ")
            ));
        }
        if let Some(id) = &entry.variant
            && !matches!(&pack.manifest.outfit, Some(super::OutfitSpec::BranchPatch(variants)) if variants.iter().any(|variant| variant.id == *id))
        {
            issues.push(format!(
                "Entry {:?} no longer provides variant {id:?}.",
                entry.id
            ));
        }
    }
    issues
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_outfit_requires_an_explicit_entry_id() {
        let folder = tempfile::tempdir().unwrap();
        let manifest = r#"{
          "schema":3,"id":"outfit","name":"Outfit","version":"1.0.0",
          "extensionsUsed":["std.character_outfit.v5"],
          "extensionsRequired":["std.character_outfit.v5"],
          "extensions":{"official":{"std.character_outfit.v5":{"entries":[
            {"id":"default","label":"Default","targets":["player"],"equip":{"mode":"vanilla_preset"}}
          ]}}}
        }"#;
        let catalog = LoadedPack::parse(folder.path(), manifest).unwrap();
        let library: Vec<_> = std::iter::once(catalog.clone())
            .chain(catalog.entries())
            .collect();
        let mut saved = SavedPack {
            id: "outfit#default".into(),
            selection: PackSelection::default(),
            variant: None,
            presentation: Vec::new(),
        };
        assert!(resolve_entry(&saved, &library).is_some());
        let shared = ShareEntry::from_saved(&saved).unwrap();
        assert_eq!(shared.into_saved().unwrap().id, saved.id);

        saved.id = "outfit".into();
        assert!(resolve_entry(&saved, &library).is_none());
        assert!(
            ShareEntry::from_saved(&saved)
                .err()
                .unwrap()
                .contains("pack#entry")
        );
    }

    #[test]
    fn share_round_trip_preserves_references_and_reports_missing_sources() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("outfit.json");
        let manifest = r#"{
          "schema":3,"id":"hair","name":"Hair","version":"1.0.0",
          "extensionsUsed":["std.character_outfit.v5"],
          "extensionsRequired":["std.character_outfit.v5"],
          "extensions":{"official":{"std.character_outfit.v5":{
            "parts":{"tail":{"pfb":"tail.pfb","preview":[],"key":42}}
          }}}
        }"#;
        let library = [LoadedPack::parse(folder.path(), manifest).unwrap()];
        let reference = PartRef {
            pack: "hair".into(),
            part: "tail".into(),
        };
        save(
            &path,
            "My outfit",
            &SavedOutfit::Parts(vec![reference.clone()]),
            &library,
        )
        .unwrap();
        assert!(
            save(
                &path,
                "Overwrite",
                &SavedOutfit::Parts(vec![reference]),
                &library
            )
            .is_err()
        );
        let (name, imported) = load(&path).unwrap();
        assert_eq!(name, "My outfit");
        assert!(diagnostics(&imported, &library).is_empty());
        assert!(diagnostics(&imported, &[])[0].contains("Missing Pack"));
        let updated =
            [LoadedPack::parse(folder.path(), &manifest.replace("1.0.0", "1.1.0")).unwrap()];
        assert!(diagnostics(&imported, &updated)[0].contains("installed 1.1.0"));
    }
}
