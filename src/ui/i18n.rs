use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant, UNIX_EPOCH};

use egui::{Context, Id, Ui};
use serde::{Deserialize, Serialize};

use crate::config::{normalize_language_code, resolve_data_dir};

const LOCALE_SCHEMA_JSON: &str = include_str!("../../docs/locale.schema.json");

const DEFAULT_AI_PROMPT_WITH_DIR: &str = "Please read the Rustic Trainer pack-authoring skill and docs at \"{root}\" (including skills\\re4r-pack-authoring\\SKILL.md and docs\\) and convert an existing RE4 Remake mod into our pack format inside \"{library_dir}\", validating it with re4r-pack.exe; first ask me where the existing mod folder or archive is located.";
const DEFAULT_AI_PROMPT_NO_DIR: &str = "Please read the Rustic Trainer pack-authoring skill and docs at \"{root}\" (including skills\\re4r-pack-authoring\\SKILL.md and docs\\) and convert an existing RE4 Remake mod into our pack format, validating it with re4r-pack.exe; first ask me where the existing mod folder or archive is located.";
const DEFAULT_TRANSLATE_PROMPT: &str = "Please create a translation file for Rustic Trainer using the template at \"{template}\" and schema at \"{schema}\", and save the completed JSON as \"{locales_dir}\\<code>.json\" (validating against the schema); first ask me which target language I want to translate into.";

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
struct LocaleBundle {
    meta: LocaleMeta,
    strings: HashMap<String, String>,
    search: HashMap<String, Vec<String>>,
    prompts: LocalePrompts,
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
struct LocaleMeta {
    code: String,
    name: String,
    short: String,
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
struct LocalePrompts {
    ai_pack_with_dir: Option<String>,
    ai_pack_no_dir: Option<String>,
    ai_translate: Option<String>,
}

#[derive(Serialize)]
struct LocaleTemplate<'a> {
    #[serde(rename = "$schema")]
    schema: &'a str,
    meta: LocaleMeta,
    strings: BTreeMap<String, String>,
    search: BTreeMap<String, Vec<String>>,
    prompts: LocalePrompts,
}

#[derive(Clone)]
pub(crate) struct LanguageOption {
    pub(crate) code: String,
    pub(crate) name: String,
}

fn lang_id() -> Id {
    Id::unique("re4r_ui_language_code")
}

pub(crate) fn set_lang(ctx: &Context, code: &str) {
    let normalized = normalize_language_code(code);
    ctx.data_mut(|d| d.insert_temp(lang_id(), normalized));
}

pub(crate) fn lang_code(ui: &Ui) -> String {
    ui.ctx()
        .data(|d| d.get_temp::<String>(lang_id()))
        .unwrap_or_else(|| "en".to_owned())
}

pub(crate) fn t(ui: &Ui, en: &str) -> String {
    tr(&lang_code(ui), en)
}

/// Translates an English UI string using discovered `<data_dir>/locales/*.json`
/// bundles, falling back to English (`en`).
pub(crate) fn tr(code: &str, en: &str) -> String {
    if code.eq_ignore_ascii_case("en") {
        return en.to_owned();
    }
    locale_store()
        .read()
        .ok()
        .and_then(|map| {
            find_locale(&map, code).and_then(|entry| entry.bundle.strings.get(en).cloned())
        })
        .unwrap_or_else(|| en.to_owned())
}

/// Returns localized search aliases (native text + Latin-script keywords) for `key`.
pub(crate) fn search_aliases(code: &str, key: &str) -> Vec<String> {
    if code.eq_ignore_ascii_case("en") {
        return Vec::new();
    }
    locale_store()
        .read()
        .ok()
        .and_then(|map| {
            find_locale(&map, code).and_then(|entry| entry.bundle.search.get(key).cloned())
        })
        .unwrap_or_default()
}

pub(crate) fn ai_pack_prompt(code: &str, root: &str, library_dir: &str) -> String {
    let custom_template = locale_store().read().ok().and_then(|map| {
        find_locale(&map, code).and_then(|entry| {
            if library_dir.trim().is_empty() {
                entry.bundle.prompts.ai_pack_no_dir.clone()
            } else {
                entry.bundle.prompts.ai_pack_with_dir.clone()
            }
        })
    });

    if library_dir.trim().is_empty() {
        let template = custom_template.as_deref().unwrap_or(DEFAULT_AI_PROMPT_NO_DIR);
        template.replace("{root}", root)
    } else {
        let template = custom_template
            .as_deref()
            .unwrap_or(DEFAULT_AI_PROMPT_WITH_DIR);
        template
            .replace("{root}", root)
            .replace("{library_dir}", library_dir)
    }
}

/// Exports `_template.json` and `locale.schema.json` into `<data_dir>/locales/`
/// on demand and returns a ready-to-paste AI translation prompt.
pub(crate) fn export_template_and_prompt(code: &str) -> String {
    let locales_dir = resolve_data_dir()
        .map(|dir| dir.join("locales"))
        .unwrap_or_else(|| PathBuf::from("reframework/data/rustic-trainer/locales"));
    let _ = std::fs::create_dir_all(&locales_dir);

    let schema_path = locales_dir.join("locale.schema.json");
    let _ = std::fs::write(&schema_path, LOCALE_SCHEMA_JSON);

    let template_path = locales_dir.join("_template.json");
    let (strings, search) = locale_store()
        .read()
        .ok()
        .map(|map| {
            let base = find_locale(&map, "zh-CN").or_else(|| map.values().next());
            match base {
                Some(entry) => (
                    entry
                        .bundle
                        .strings
                        .keys()
                        .map(|k| (k.clone(), k.clone()))
                        .collect(),
                    entry
                        .bundle
                        .search
                        .keys()
                        .map(|k| (k.clone(), Vec::new()))
                        .collect(),
                ),
                None => (BTreeMap::new(), BTreeMap::new()),
            }
        })
        .unwrap_or_default();

    let tpl = LocaleTemplate {
        schema: "./locale.schema.json",
        meta: LocaleMeta {
            code: "xx".to_owned(),
            name: "Native Language Name".to_owned(),
            short: "XX".to_owned(),
        },
        strings,
        search,
        prompts: LocalePrompts {
            ai_pack_with_dir: Some(DEFAULT_AI_PROMPT_WITH_DIR.to_owned()),
            ai_pack_no_dir: Some(DEFAULT_AI_PROMPT_NO_DIR.to_owned()),
            ai_translate: Some(DEFAULT_TRANSLATE_PROMPT.to_owned()),
        },
    };
    if let Ok(json) = serde_json::to_string_pretty(&tpl) {
        let _ = std::fs::write(&template_path, format!("{json}\n"));
    }

    let custom_template = locale_store().read().ok().and_then(|map| {
        find_locale(&map, code).and_then(|entry| entry.bundle.prompts.ai_translate.clone())
    });
    let template = custom_template
        .as_deref()
        .unwrap_or(DEFAULT_TRANSLATE_PROMPT);
    template
        .replace("{template}", &template_path.display().to_string())
        .replace("{schema}", &schema_path.display().to_string())
        .replace("{locales_dir}", &locales_dir.display().to_string())
}

pub(crate) fn language_options() -> Vec<LanguageOption> {
    let mut options = vec![LanguageOption {
        code: "en".to_owned(),
        name: "English".to_owned(),
    }];
    if let Ok(map) = locale_store().read() {
        options.extend(map.values().map(|entry| LanguageOption {
            code: entry.code.clone(),
            name: entry.name.clone(),
        }));
    }
    options
}

pub(crate) fn short_label_for(code: &str) -> String {
    if code.eq_ignore_ascii_case("en") {
        return "EN".to_owned();
    }
    locale_store()
        .read()
        .ok()
        .and_then(|map| find_locale(&map, code).map(|entry| entry.short.clone()))
        .unwrap_or_else(|| code.to_owned())
}

pub(crate) fn refresh_locales() {
    let discovered = scan_default_locales_dir();
    if let Ok(mut guard) = locale_store().write() {
        *guard = discovered;
    }
}

pub(crate) fn packs_count(code: &str, folder: &str, count: usize) -> String {
    tr(code, "{folder} · {count} packs")
        .replace("{folder}", folder)
        .replace("{count}", &count.to_string())
}

pub(crate) fn wearing_outfit(code: &str, name: &str) -> String {
    tr(code, "Wearing · {name}").replace("{name}", name)
}

pub(crate) fn part_replacements_active(code: &str, count: usize) -> String {
    tr(code, "{count} part replacement(s) active").replace("{count}", &count.to_string())
}

pub(crate) fn reusable_parts_title(code: &str, count: usize) -> String {
    tr(code, "Reusable parts ({count})").replace("{count}", &count.to_string())
}

pub(crate) fn resource_files_mounted(code: &str, count: usize) -> String {
    tr(code, "{count} resource files mounted").replace("{count}", &count.to_string())
}

struct DiskLocale {
    code: String,
    name: String,
    short: String,
    bundle: LocaleBundle,
}

fn find_locale<'a>(map: &'a BTreeMap<String, DiskLocale>, code: &str) -> Option<&'a DiskLocale> {
    map.get(code).or_else(|| {
        map.values()
            .find(|entry| entry.code.eq_ignore_ascii_case(code))
    })
}

fn locale_store() -> &'static RwLock<BTreeMap<String, DiskLocale>> {
    static MAP: OnceLock<RwLock<BTreeMap<String, DiskLocale>>> = OnceLock::new();
    let store = MAP.get_or_init(|| {
        let initial = scan_default_locales_dir();
        if let Ok(mut guard) = locale_watch_state().lock() {
            guard.last_check = Instant::now();
            guard.stamp = current_locales_stamp();
        }
        RwLock::new(initial)
    });
    maybe_refresh_locales(store);
    store
}

struct LocaleWatchState {
    last_check: Instant,
    stamp: u64,
}

fn locale_watch_state() -> &'static Mutex<LocaleWatchState> {
    static STATE: OnceLock<Mutex<LocaleWatchState>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(LocaleWatchState {
            last_check: Instant::now() - Duration::from_secs(10),
            stamp: 0,
        })
    })
}

fn current_locales_stamp() -> u64 {
    let Some(data_dir) = resolve_data_dir() else {
        return 0;
    };
    let locales_dir = data_dir.join("locales");
    let Ok(entries) = std::fs::read_dir(locales_dir) else {
        return 0;
    };
    let mut hash: u64 = 0xcbf29ce484222325;
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if !name.ends_with(".json") || name.starts_with('_') || name.ends_with(".schema.json") {
            continue;
        }
        let mtime = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos() as u64);
        for b in name.as_bytes() {
            hash ^= u64::from(*b);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash ^= mtime;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn maybe_refresh_locales(store: &RwLock<BTreeMap<String, DiskLocale>>) {
    let Ok(mut watch) = locale_watch_state().try_lock() else {
        return;
    };
    if watch.last_check.elapsed() < Duration::from_secs(1) {
        return;
    }
    watch.last_check = Instant::now();
    let stamp = current_locales_stamp();
    if stamp == watch.stamp {
        return;
    }
    watch.stamp = stamp;
    drop(watch);
    let discovered = scan_default_locales_dir();
    if let Ok(mut guard) = store.write() {
        *guard = discovered;
    }
}

fn scan_default_locales_dir() -> BTreeMap<String, DiskLocale> {
    let Some(data_dir) = resolve_data_dir() else {
        return BTreeMap::new();
    };
    scan_locales_dir(&data_dir.join("locales"))
}

fn scan_locales_dir(locales_dir: &Path) -> BTreeMap<String, DiskLocale> {
    let mut out = BTreeMap::new();
    let Ok(entries) = std::fs::read_dir(locales_dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if !name.ends_with(".json")
            || name.starts_with('_')
            || name.ends_with(".schema.json")
        {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(bundle) = serde_json::from_str::<LocaleBundle>(&text) else {
            continue;
        };
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let code = if bundle.meta.code.trim().is_empty() {
            stem.to_owned()
        } else {
            bundle.meta.code.trim().to_owned()
        };
        if code.is_empty() || code.eq_ignore_ascii_case("en") {
            continue;
        }
        let display_name = if bundle.meta.name.trim().is_empty() {
            code.clone()
        } else {
            bundle.meta.name.trim().to_owned()
        };
        let short = if bundle.meta.short.trim().is_empty() {
            code.to_uppercase()
        } else {
            bundle.meta.short.trim().to_owned()
        };
        out.insert(
            code.clone(),
            DiskLocale {
                code,
                name: display_name,
                short,
                bundle,
            },
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_shipped_locale_files_parse_and_have_metadata() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("locales");
        let map = scan_locales_dir(&dir);
        assert!(map.contains_key("zh-CN"));
        assert!(map.contains_key("ja"));
        assert_eq!(map.len(), 12);
        let reference = &map["zh-CN"];
        for (code, entry) in &map {
            assert_eq!(code, &entry.code);
            assert!(!entry.name.is_empty());
            assert!(!entry.short.is_empty());
            for key in reference.bundle.strings.keys() {
                assert!(
                    entry.bundle.strings.contains_key(key),
                    "{code} missing string key: {key:?}"
                );
            }
            for key in reference.bundle.search.keys() {
                assert!(
                    entry.bundle.search.contains_key(key),
                    "{code} missing search key: {key:?}"
                );
            }
            assert!(
                entry.bundle.prompts.ai_pack_with_dir.is_some()
                    && entry.bundle.prompts.ai_pack_no_dir.is_some()
                    && entry.bundle.prompts.ai_translate.is_some(),
                "{code} missing one or more prompts"
            );
        }
    }
}
