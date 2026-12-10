use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::{Context, FontData, FontDefinitions, FontFamily};

use crate::config::FontPreset;

const MAX_FONT_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Clone, Debug)]
pub(crate) struct FontLoadStatus {
    pub(super) summary: String,
    pub(super) is_error: bool,
}

impl Default for FontLoadStatus {
    fn default() -> Self {
        Self {
            summary: "Loaded: egui default".to_string(),
            is_error: false,
        }
    }
}

pub(super) fn apply_font_preset(
    ctx: &Context,
    preset: FontPreset,
    custom_path: &str,
    data_dir: Option<&Path>,
) -> FontLoadStatus {
    let (defs, status) = build_font_definitions(preset, custom_path, data_dir);
    ctx.set_fonts(defs);
    status
}

fn build_font_definitions(
    preset: FontPreset,
    custom_path: &str,
    data_dir: Option<&Path>,
) -> (FontDefinitions, FontLoadStatus) {
    let mut defs = FontDefinitions::default();
    if preset == FontPreset::EguiDefault {
        egui_phosphor::add_to_fonts(&mut defs, egui_phosphor::Variant::Regular);
        return (
            defs,
            FontLoadStatus {
                summary: "Loaded: egui built-in default".to_string(),
                is_error: false,
            },
        );
    }

    let search_dirs = font_search_dirs(data_dir);

    let (mut defs, status) = match preset {
        FontPreset::EguiDefault => unreachable!(),
        FontPreset::SystemSegoe => {
            let mut prop_names: Vec<(&'static str, &'static str)> = Vec::new();
            let mut mono_names: Vec<(&'static str, &'static str)> = Vec::new();

            if try_insert_any(&mut defs, "sys_segoe", &["segoeui.ttf"], &search_dirs) {
                prop_names.push(("sys_segoe", "Segoe UI"));
            }
            if try_insert_any(
                &mut defs,
                "sys_yahei",
                &["msyh.ttc", "msyh.ttf"],
                &search_dirs,
            ) {
                prop_names.push(("sys_yahei", "YaHei"));
            }
            if try_insert_any(
                &mut defs,
                "sys_jhenghei",
                &["msjh.ttc", "msjh.ttf"],
                &search_dirs,
            ) {
                prop_names.push(("sys_jhenghei", "JhengHei"));
            }
            if try_insert_any(
                &mut defs,
                "sys_jp",
                &["YuGothM.ttc", "YuGothR.ttc", "meiryo.ttc", "msgothic.ttc"],
                &search_dirs,
            ) {
                prop_names.push(("sys_jp", "JP"));
            }
            if try_insert_any(&mut defs, "sys_kr", &["malgun.ttf"], &search_dirs) {
                prop_names.push(("sys_kr", "KR"));
            }
            if let Some(label) = try_insert_any_labeled(
                &mut defs,
                "sys_mono",
                &[
                    ("CascadiaMono.ttf", "Cascadia Mono"),
                    ("CascadiaCode.ttf", "Cascadia Code"),
                    ("consola.ttf", "Consolas"),
                ],
                &search_dirs,
            ) {
                mono_names.push(("sys_mono", label));
            }
            if defs.font_data.contains_key("sys_yahei") {
                mono_names.push(("sys_yahei", "YaHei"));
            }

            prepend_family(&mut defs, FontFamily::Proportional, &prop_names);
            prepend_family(&mut defs, FontFamily::Monospace, &mono_names);

            let status = format_preset_status(&prop_names, &mono_names);
            (defs, status)
        }
        FontPreset::YaHei => {
            let mut prop_names: Vec<(&'static str, &'static str)> = Vec::new();
            let mut mono_names: Vec<(&'static str, &'static str)> = Vec::new();

            if try_insert_any(
                &mut defs,
                "sys_yahei",
                &["msyh.ttc", "msyh.ttf"],
                &search_dirs,
            ) {
                prop_names.push(("sys_yahei", "YaHei"));
            }
            if try_insert_any(
                &mut defs,
                "sys_jhenghei",
                &["msjh.ttc", "msjh.ttf"],
                &search_dirs,
            ) {
                prop_names.push(("sys_jhenghei", "JhengHei"));
            }
            if try_insert_any(
                &mut defs,
                "sys_jp",
                &["YuGothM.ttc", "YuGothR.ttc", "meiryo.ttc", "msgothic.ttc"],
                &search_dirs,
            ) {
                prop_names.push(("sys_jp", "JP"));
            }
            if try_insert_any(&mut defs, "sys_kr", &["malgun.ttf"], &search_dirs) {
                prop_names.push(("sys_kr", "KR"));
            }
            if try_insert_any(&mut defs, "sys_segoe", &["segoeui.ttf"], &search_dirs) {
                prop_names.push(("sys_segoe", "Segoe UI"));
            }
            if let Some(label) = try_insert_any_labeled(
                &mut defs,
                "sys_mono",
                &[
                    ("CascadiaMono.ttf", "Cascadia Mono"),
                    ("consola.ttf", "Consolas"),
                ],
                &search_dirs,
            ) {
                mono_names.push(("sys_mono", label));
            }
            if defs.font_data.contains_key("sys_yahei") {
                mono_names.push(("sys_yahei", "YaHei"));
            }

            prepend_family(&mut defs, FontFamily::Proportional, &prop_names);
            prepend_family(&mut defs, FontFamily::Monospace, &mono_names);

            let status = format_preset_status(&prop_names, &mono_names);
            (defs, status)
        }
        FontPreset::Consolas => {
            let mut prop_names: Vec<(&'static str, &'static str)> = Vec::new();
            let mut mono_names: Vec<(&'static str, &'static str)> = Vec::new();

            if let Some(label) = try_insert_any_labeled(
                &mut defs,
                "sys_mono",
                &[
                    ("consola.ttf", "Consolas"),
                    ("CascadiaMono.ttf", "Cascadia Mono"),
                    ("CascadiaCode.ttf", "Cascadia Code"),
                ],
                &search_dirs,
            ) {
                prop_names.push(("sys_mono", label));
                mono_names.push(("sys_mono", label));
            }
            if try_insert_any(
                &mut defs,
                "sys_yahei",
                &["msyh.ttc", "msyh.ttf"],
                &search_dirs,
            ) {
                prop_names.push(("sys_yahei", "YaHei"));
                mono_names.push(("sys_yahei", "YaHei"));
            }

            prepend_family(&mut defs, FontFamily::Proportional, &prop_names);
            prepend_family(&mut defs, FontFamily::Monospace, &mono_names);

            let status = format_preset_status(&prop_names, &mono_names);
            (defs, status)
        }
        FontPreset::Custom => {
            let trimmed = custom_path.trim();
            if trimmed.is_empty() {
                return (
                    defs,
                    FontLoadStatus {
                        summary: "Custom path empty (using egui default)".to_string(),
                        is_error: true,
                    },
                );
            }
            let Some(resolved) = resolve_custom_font_path(trimmed, &search_dirs) else {
                return (
                    defs,
                    FontLoadStatus {
                        summary: format!("Font file not found: {trimmed} (using egui default)"),
                        is_error: true,
                    },
                );
            };
            let Some(bytes) = read_valid_font_bytes(&resolved) else {
                return (
                    defs,
                    FontLoadStatus {
                        summary: format!(
                            "Invalid font file: {} (need .ttf/.otf/.ttc)",
                            resolved.display()
                        ),
                        is_error: true,
                    },
                );
            };

            defs.font_data.insert(
                "custom_font".to_string(),
                Arc::new(FontData::from_owned(bytes)),
            );

            let mut prop_keys = vec!["custom_font"];
            let mut mono_keys = vec!["custom_font"];
            if try_insert_any(
                &mut defs,
                "sys_yahei",
                &["msyh.ttc", "msyh.ttf"],
                &search_dirs,
            ) {
                prop_keys.push("sys_yahei");
                mono_keys.push("sys_yahei");
            }

            prepend_keys(&mut defs, FontFamily::Proportional, &prop_keys);
            prepend_keys(&mut defs, FontFamily::Monospace, &mono_keys);

            let file_label = resolved
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(trimmed);
            (
                defs,
                FontLoadStatus {
                    summary: format!("Loaded custom: {file_label}"),
                    is_error: false,
                },
            )
        }
    };
    egui_phosphor::add_to_fonts(&mut defs, egui_phosphor::Variant::Regular);
    (defs, status)
}

fn format_preset_status(
    prop: &[(&'static str, &'static str)],
    mono: &[(&'static str, &'static str)],
) -> FontLoadStatus {
    if prop.is_empty() && mono.is_empty() {
        return FontLoadStatus {
            summary: "System fonts unavailable (using egui default)".to_string(),
            is_error: true,
        };
    }
    let prop_str = if prop.is_empty() {
        "egui default".to_string()
    } else {
        prop.iter().map(|(_, l)| *l).collect::<Vec<_>>().join(" + ")
    };
    let mono_first = mono.first().map(|(_, l)| *l).unwrap_or("egui default");
    FontLoadStatus {
        summary: format!("Loaded: {prop_str}  |  Mono: {mono_first}"),
        is_error: false,
    }
}

fn prepend_family(
    defs: &mut FontDefinitions,
    family: FontFamily,
    entries: &[(&'static str, &'static str)],
) {
    let keys: Vec<&str> = entries.iter().map(|(k, _)| *k).collect();
    prepend_keys(defs, family, &keys);
}

fn prepend_keys(defs: &mut FontDefinitions, family: FontFamily, keys: &[&str]) {
    if keys.is_empty() {
        return;
    }
    let list = defs.families.entry(family).or_default();
    for (idx, &key) in keys.iter().enumerate() {
        list.insert(idx, key.to_string());
    }
}

fn font_search_dirs(data_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = data_dir {
        dirs.push(dir.to_path_buf());
    }
    if let Some(local_app_data) = env::var_os("LOCALAPPDATA") {
        dirs.push(
            PathBuf::from(local_app_data)
                .join("Microsoft")
                .join("Windows")
                .join("Fonts"),
        );
    }
    let win_dir = env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    dirs.push(win_dir.join("Fonts"));
    dirs
}

fn resolve_custom_font_path(input: &str, search_dirs: &[PathBuf]) -> Option<PathBuf> {
    let candidate = PathBuf::from(input);
    if candidate.is_file() {
        return Some(candidate);
    }
    if !candidate.is_absolute() {
        for dir in search_dirs {
            let joined = dir.join(input);
            if joined.is_file() {
                return Some(joined);
            }
        }
    }
    None
}

fn try_insert_any(
    defs: &mut FontDefinitions,
    key: &str,
    filenames: &[&str],
    search_dirs: &[PathBuf],
) -> bool {
    for &name in filenames {
        for dir in search_dirs {
            let path = dir.join(name);
            if let Some(bytes) = read_valid_font_bytes(&path) {
                defs.font_data
                    .insert(key.to_string(), Arc::new(FontData::from_owned(bytes)));
                return true;
            }
        }
    }
    false
}

fn try_insert_any_labeled(
    defs: &mut FontDefinitions,
    key: &str,
    candidates: &[(&str, &'static str)],
    search_dirs: &[PathBuf],
) -> Option<&'static str> {
    for &(name, label) in candidates {
        for dir in search_dirs {
            let path = dir.join(name);
            if let Some(bytes) = read_valid_font_bytes(&path) {
                defs.font_data
                    .insert(key.to_string(), Arc::new(FontData::from_owned(bytes)));
                return Some(label);
            }
        }
    }
    None
}

fn read_valid_font_bytes(path: &Path) -> Option<Vec<u8>> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() < 12 || meta.len() > MAX_FONT_BYTES {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    if !has_valid_font_header(&bytes) {
        return None;
    }
    Some(bytes)
}

fn has_valid_font_header(bytes: &[u8]) -> bool {
    if bytes.len() < 4 {
        return false;
    }
    matches!(
        &bytes[..4],
        [0x00, 0x01, 0x00, 0x00] // TrueType
            | b"OTTO"            // OpenType CFF
            | b"ttcf"            // TrueType Collection (.ttc)
            | b"true" // Apple TrueType
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_header_validation_accepts_ttf_otf_ttc_and_rejects_garbage() {
        assert!(has_valid_font_header(&[0x00, 0x01, 0x00, 0x00, 0x00]));
        assert!(has_valid_font_header(b"OTTO1234"));
        assert!(has_valid_font_header(b"ttcf\x00\x01"));
        assert!(!has_valid_font_header(b"not a font"));
        assert!(!has_valid_font_header(b""));
    }

    #[test]
    fn build_font_definitions_handles_presets_and_missing_custom() {
        let (defs_default, status_default) =
            build_font_definitions(FontPreset::EguiDefault, "", None);
        assert!(!status_default.is_error);
        assert!(!defs_default.font_data.is_empty());

        let (_defs_missing, status_missing) =
            build_font_definitions(FontPreset::Custom, "definitely_missing_font_xyz.ttf", None);
        assert!(status_missing.is_error);
    }

    #[test]
    fn system_segoe_preset_loads_on_windows() {
        let (defs, status) = build_font_definitions(FontPreset::SystemSegoe, "", None);
        assert!(
            !status.is_error,
            "expected Windows system fonts: {status:?}"
        );
        assert!(
            defs.font_data.contains_key("sys_segoe") || defs.font_data.contains_key("sys_yahei")
        );
    }
}
