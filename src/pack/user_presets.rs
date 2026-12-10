use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use super::{GroupMode, PackManifest, PackSelection};

pub(super) const FILE_NAME: &str = "pack-presets.json";
const MAX_NAME_CHARS: usize = 80;

pub(crate) type UserPresets = BTreeMap<String, BTreeMap<String, PackSelection>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PresetEdit {
    Save(String),
    Rename { from: String, to: String },
    Overwrite(String),
    Delete(String),
}

pub(super) fn load(path: &Path) -> Result<UserPresets, String> {
    load_json(path, FILE_NAME)
}

pub(super) fn load_json<T: serde::de::DeserializeOwned + Default>(
    path: &Path,
    file_name: &str,
) -> Result<T, String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(T::default()),
        Err(error) => return Err(format!("Could not read {file_name}: {error}")),
    };
    serde_json::from_slice(&bytes).map_err(|error| format!("Invalid {file_name}: {error}"))
}

pub(super) fn save_json(
    path: &Path,
    value: &impl serde::Serialize,
    _file_name: &str,
) -> io::Result<()> {
    let mut json = serde_json::to_vec_pretty(value)?;
    json.push(b'\n');
    let dir = path.parent().expect("preset file has a parent");
    fs::create_dir_all(dir)?;
    crate::fs_util::replace_file(path, &json)
}

pub(super) fn checked_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    if name.is_empty()
        || name.chars().count() > MAX_NAME_CHARS
        || name.chars().any(char::is_control)
    {
        return Err(format!(
            "Enter a preset name of 1–{MAX_NAME_CHARS} characters."
        ));
    }
    Ok(name)
}

pub(super) fn edit(
    path: &Path,
    pack_id: &str,
    edit: PresetEdit,
    current: impl FnOnce() -> PackSelection,
) -> Result<(UserPresets, String), String> {
    let mut presets = load(path)?;
    let pack = presets.entry(pack_id.to_owned()).or_default();
    let notice = match edit {
        PresetEdit::Save(name) => {
            let name = checked_name(&name)?;
            if pack.contains_key(name) {
                return Err(format!(
                    "A preset named {name:?} already exists. Select it to overwrite."
                ));
            }
            pack.insert(name.to_owned(), current());
            format!("Saved preset {name:?}.")
        }
        PresetEdit::Rename { from, to } => {
            let to = checked_name(&to)?;
            if pack.contains_key(to) {
                return Err(format!("A preset named {to:?} already exists."));
            }
            let selection = pack
                .remove(&from)
                .ok_or_else(|| format!("Preset {from:?} is unavailable."))?;
            pack.insert(to.to_owned(), selection);
            format!("Renamed preset to {to:?}.")
        }
        PresetEdit::Overwrite(name) => {
            let selection = pack
                .get_mut(&name)
                .ok_or_else(|| format!("Preset {name:?} is unavailable."))?;
            *selection = current();
            format!("Overwrote preset {name:?}.")
        }
        PresetEdit::Delete(name) => {
            pack.remove(&name)
                .ok_or_else(|| format!("Preset {name:?} is unavailable."))?;
            format!("Deleted preset {name:?}.")
        }
    };
    if pack.is_empty() {
        presets.remove(pack_id);
    }
    save_json(path, &presets, FILE_NAME)
        .map_err(|error| format!("Could not write {FILE_NAME}: {error}"))?;
    Ok((presets, notice))
}

/// Bring an absolute selection onto the current manifest while retaining explicit empty groups.
pub(super) fn resolve(
    saved: &PackSelection,
    manifest: &PackManifest,
) -> (PackSelection, Vec<String>) {
    let mut selection = PackSelection::from_defaults(manifest);
    let mut missing = Vec::new();
    for (group_id, option) in &saved.single {
        if manifest.groups.iter().any(|group| {
            group.id == *group_id
                && group.mode == GroupMode::Single
                && group.options.iter().any(|item| item.id == *option)
        }) {
            selection.set_single(group_id, option);
        } else {
            missing.push(format!("{group_id}/{option}"));
        }
    }
    for (group_id, options) in &saved.multi {
        let Some(group) = manifest
            .groups
            .iter()
            .find(|group| group.id == *group_id && group.mode == GroupMode::Multi)
        else {
            missing.push(group_id.clone());
            continue;
        };
        let valid = options
            .iter()
            .filter(|option| {
                let available = group.options.iter().any(|item| &item.id == *option);
                if !available {
                    missing.push(format!("{group_id}/{option}"));
                }
                available
            })
            .cloned()
            .collect();
        selection.multi.insert(group_id.clone(), valid);
    }
    (selection, missing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn edits_persist_per_pack_and_invalid_file_survives() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("re4r-pack-presets-{}-{nonce}", std::process::id()));
        let file = path.join(FILE_NAME);
        let mut first = PackSelection::default();
        first.set_single("skirt", "long");
        first.multi.insert("wear".to_owned(), Default::default());
        edit(&file, "ada", PresetEdit::Save("Look".into()), || {
            first.clone()
        })
        .unwrap();
        edit(
            &file,
            "ashley",
            PresetEdit::Save("Look".into()),
            PackSelection::default,
        )
        .unwrap();
        assert!(
            edit(
                &file,
                "ada",
                PresetEdit::Save(" Look ".into()),
                PackSelection::default
            )
            .is_err()
        );
        edit(
            &file,
            "ada",
            PresetEdit::Rename {
                from: "Look".into(),
                to: "Renamed".into(),
            },
            || unreachable!(),
        )
        .unwrap();
        let saved = load(&file).unwrap();
        assert_eq!(saved["ada"]["Renamed"], first);
        assert!(saved["ashley"].contains_key("Look"));
        edit(
            &file,
            "ada",
            PresetEdit::Overwrite("Renamed".into()),
            PackSelection::default,
        )
        .unwrap();
        assert_eq!(
            load(&file).unwrap()["ada"]["Renamed"],
            PackSelection::default()
        );
        edit(
            &file,
            "ada",
            PresetEdit::Delete("Renamed".into()),
            || unreachable!(),
        )
        .unwrap();
        assert!(!load(&file).unwrap().contains_key("ada"));
        fs::write(&file, b"broken JSON").unwrap();
        assert!(
            edit(
                &file,
                "ada",
                PresetEdit::Save("Look".into()),
                PackSelection::default
            )
            .is_err()
        );
        assert_eq!(fs::read(&file).unwrap(), b"broken JSON");
        fs::remove_file(file).unwrap();
        fs::remove_dir(path).unwrap();
    }

    #[test]
    fn saved_options_survive_manifest_changes_with_explicit_empty_groups() {
        let manifest = super::super::v3::parse(&std::env::temp_dir(), r#"{
            "schema": 3, "id": "outfit", "name": "Outfit",
            "groups": [
                {"id": "skirt", "label": "Skirt", "mode": "single", "default": "short", "options": [{"id": "short", "label": "Short"}]},
                {"id": "extras", "label": "Extras", "mode": "multi", "default": ["bow"], "options": [{"id": "bow", "label": "Bow"}]},
                {"id": "face", "label": "Face", "mode": "multi", "options": [{"id": "alt", "label": "Alt"}]}
            ]
        }"#, None).unwrap();
        let mut saved = PackSelection::default();
        saved.set_single("skirt", "removed");
        saved.set_single("old_group", "choice");
        saved.multi.insert("extras".to_owned(), Default::default());
        saved.set_multi("face", "alt", true);
        saved.set_multi("face", "removed", true);
        let (resolved, missing) = resolve(&saved, &manifest);
        assert_eq!(resolved.single["skirt"], "short");
        assert!(!resolved.single.contains_key("old_group"));
        assert!(resolved.multi["extras"].is_empty());
        assert_eq!(resolved.multi["face"].iter().collect::<Vec<_>>(), ["alt"]);
        assert_eq!(
            missing,
            ["old_group/choice", "skirt/removed", "face/removed"]
        );
    }
}
