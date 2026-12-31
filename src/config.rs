use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const CONFIG_FILE: &str = "config.json";
const LEGACY_DISPLAY_FILE: &str = "display.txt";

pub const MIN_SCALE: f32 = 0.75;
pub const MAX_SCALE: f32 = 2.50;
pub const DEFAULT_SCALE: f32 = 1.0;

pub const MIN_FONT_SIZE: f32 = 11.0;
pub const MAX_FONT_SIZE: f32 = 26.0;
pub const DEFAULT_FONT_SIZE: f32 = 15.0;

pub const MIN_IDLE_OPACITY: f32 = 0.15;
pub const MAX_IDLE_OPACITY: f32 = 1.0;
pub const DEFAULT_IDLE_OPACITY: f32 = 0.35;

pub const MIN_CURSOR_SCALE: f32 = 0.75;
pub const MAX_CURSOR_SCALE: f32 = 3.0;
pub const DEFAULT_CURSOR_SCALE: f32 = 1.25;

/// Win32 VK_F2 (0x71) — default overlay toggle key.
pub const DEFAULT_TOGGLE_KEY: u16 = 0x71;

pub fn is_valid_toggle_key(vk: u16) -> bool {
    matches!(
        vk,
        0x21..=0x24 // PgUp, PgDn, End, Home
            | 0x2D  // Insert
            | 0x30..=0x39 // 0-9
            | 0x41..=0x5A // A-Z
            | 0x60..=0x69 // Numpad 0-9
            | 0x70..=0x7B // F1-F12
    )
}

pub const UNBOUND_HOTKEY: u16 = 0;

pub fn sanitize_toggle_key(vk: u16) -> u16 {
    if is_valid_toggle_key(vk) {
        vk
    } else {
        DEFAULT_TOGGLE_KEY
    }
}

pub fn sanitize_optional_hotkey(vk: u16) -> u16 {
    if is_valid_toggle_key(vk) {
        vk
    } else {
        UNBOUND_HOTKEY
    }
}

pub fn vk_label(vk: u16) -> String {
    match vk {
        UNBOUND_HOTKEY => "None".to_string(),
        0x21 => "PgUp".to_string(),
        0x22 => "PgDn".to_string(),
        0x23 => "End".to_string(),
        0x24 => "Home".to_string(),
        0x2D => "Insert".to_string(),
        0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x41..=0x5A => ((vk as u8) as char).to_string(),
        0x60..=0x69 => format!("Num{}", vk - 0x60),
        0x70..=0x7B => format!("F{}", vk - 0x70 + 1),
        _ => format!("0x{vk:02X}"),
    }
}

pub const MIN_SPEED: f32 = 0.25;
pub const MIN_PARTNER_SPEED: f32 = 0.0;
pub const MAX_SPEED: f32 = 5.0;
pub const DEFAULT_SPEED: f32 = 1.0;

pub const MIN_WEAPON_RATE: f32 = 1.0;
pub const MAX_WEAPON_RATE: f32 = 50.0;
pub const DEFAULT_WEAPON_RATE: f32 = 1.0;

pub const MIN_GAME_RANK: i32 = 0;
pub const MAX_GAME_RANK: i32 = 11;
pub const DEFAULT_GAME_RANK: i32 = 5;

pub const MIN_ESP_DISTANCE: f32 = 10.0;
pub const MAX_ESP_DISTANCE: f32 = 150.0;
pub const DEFAULT_ESP_DISTANCE: f32 = 60.0;

pub const MIN_FOV_MULTIPLIER: f32 = 0.5;
pub const MAX_FOV_MULTIPLIER: f32 = 2.0;
pub const DEFAULT_FOV_MULTIPLIER: f32 = 1.0;

pub const MIN_FOV_OFFSET: f32 = -30.0;
pub const MAX_FOV_OFFSET: f32 = 50.0;
pub const DEFAULT_FOV_OFFSET: f32 = 0.0;

pub const MIN_CAMERA_DISTANCE_OFFSET: f32 = -2.0;
pub const MAX_CAMERA_DISTANCE_OFFSET: f32 = 5.0;
pub const DEFAULT_CAMERA_DISTANCE_OFFSET: f32 = 0.0;

pub const MIN_CAMERA_AXIS_OFFSET: f32 = -2.5;
pub const MAX_CAMERA_AXIS_OFFSET: f32 = 2.5;

pub const MIN_FREECAM_SPEED: f32 = 0.5;
pub const MAX_FREECAM_SPEED: f32 = 40.0;
pub const DEFAULT_FREECAM_SPEED: f32 = 6.0;

pub const MIN_FREECAM_SENSITIVITY: f32 = 0.02;
pub const MAX_FREECAM_SENSITIVITY: f32 = 1.0;
pub const DEFAULT_FREECAM_SENSITIVITY: f32 = 0.15;

pub const MIN_EXPOSURE_EV: f32 = -6.0;
pub const MAX_EXPOSURE_EV: f32 = 6.0;
pub const DEFAULT_EXPOSURE_EV: f32 = 0.0;

pub const MIN_TONE_CONTRAST: f32 = 0.2;
pub const MAX_TONE_CONTRAST: f32 = 2.5;
pub const DEFAULT_TONE_CONTRAST: f32 = 1.0;

pub const MIN_VIGNETTE_BRIGHTNESS: f32 = -1.0;
pub const MAX_VIGNETTE_BRIGHTNESS: f32 = 1.0;
pub const DEFAULT_VIGNETTE_BRIGHTNESS: f32 = 0.0;

pub const MIN_FLASHLIGHT_INTENSITY: f32 = 0.2;
pub const MAX_FLASHLIGHT_INTENSITY: f32 = 10.0;
pub const DEFAULT_FLASHLIGHT_INTENSITY: f32 = 1.0;

pub const MIN_FLASHLIGHT_RANGE: f32 = 0.5;
pub const MAX_FLASHLIGHT_RANGE: f32 = 5.0;
pub const DEFAULT_FLASHLIGHT_RANGE: f32 = 1.0;

pub const MAX_FLASHLIGHT_CONE: f32 = 140.0;

pub const MIN_SUN_INTENSITY: f32 = 0.0;
pub const MAX_SUN_INTENSITY: f32 = 5.0;
pub const DEFAULT_SUN_INTENSITY: f32 = 1.0;

pub const MIN_BACKLIGHT_INTENSITY: f32 = 0.0;
pub const MAX_BACKLIGHT_INTENSITY: f32 = 5.0;
pub const DEFAULT_BACKLIGHT_INTENSITY: f32 = 1.0;

pub const MIN_RADAR_RANGE: f32 = 15.0;
pub const MAX_RADAR_RANGE: f32 = 100.0;
pub const DEFAULT_RADAR_RANGE: f32 = 40.0;

pub const MIN_CHAR_SCALE: f32 = 0.2;
pub const MAX_CHAR_SCALE: f32 = 3.0;
pub const DEFAULT_CHAR_SCALE: f32 = 1.0;

pub const MIN_PLAYER_TIME_SCALE: f32 = 0.0;
pub const MAX_PLAYER_TIME_SCALE: f32 = 3.0;
pub const DEFAULT_PLAYER_TIME_SCALE: f32 = 1.0;

pub const MIN_NOCLIP_SPEED: f32 = 1.0;
pub const MAX_NOCLIP_SPEED: f32 = 30.0;
pub const DEFAULT_NOCLIP_SPEED: f32 = 8.0;

pub const MIN_BLINK_DISTANCE: f32 = 2.0;
pub const MAX_BLINK_DISTANCE: f32 = 30.0;
pub const DEFAULT_BLINK_DISTANCE: f32 = 8.0;

pub const MIN_ENEMY_SPEED: f32 = 0.1;
pub const MAX_ENEMY_SPEED: f32 = 5.0;
pub const DEFAULT_ENEMY_SPEED: f32 = 1.0;

pub const MIN_ENEMY_HP_MULT: f32 = 0.1;
pub const MAX_ENEMY_HP_MULT: f32 = 5.0;
pub const DEFAULT_ENEMY_HP_MULT: f32 = 1.0;

pub const MIN_LIGHTING_DISTANCE: f32 = 0.2;
pub const MAX_LIGHTING_DISTANCE: f32 = 5.0;
pub const DEFAULT_LIGHTING_DISTANCE: f32 = 1.0;

pub const MIN_SHADOW_COARSENESS: f32 = 0.1;
pub const MAX_SHADOW_COARSENESS: f32 = 5.0;
pub const DEFAULT_SHADOW_COARSENESS: f32 = 1.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u32)]
pub enum MeleeOnDemandType {
    #[default]
    RoundKick = 512,
    Kick = 256,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LookAtMode {
    #[default]
    Auto,
    Disable,
    Camera,
    Partner,
}

impl LookAtMode {
    pub const ALL: [(Self, &'static str); 4] = [
        (Self::Auto, "Auto"),
        (Self::Disable, "Disable"),
        (Self::Camera, "Camera"),
        (Self::Partner, "Partner"),
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LanternStyle {
    #[default]
    Auto,
    FullMoon,
    CrescentMoon,
    Star,
    None,
}

impl LanternStyle {
    pub const ALL: [(Self, &'static str); 5] = [
        (Self::Auto, "Auto"),
        (Self::FullMoon, "Full Moon"),
        (Self::CrescentMoon, "Crescent"),
        (Self::Star, "Star"),
        (Self::None, "None"),
    ];

    pub fn game_enum_value(self) -> Option<i32> {
        match self {
            Self::Auto => None,
            Self::FullMoon => Some(0),
            Self::CrescentMoon => Some(1),
            Self::Star => Some(2),
            Self::None => Some(10),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum UiTheme {
    Light,
    #[default]
    Dark,
}

/// UI display language (left-to-right scripts; extensible with additional variants).
pub fn default_language_code() -> String {
    detect_system_language_code().to_owned()
}

pub fn normalize_language_code(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return default_language_code();
    }
    if trimmed.eq_ignore_ascii_case("en") {
        return "en".to_owned();
    }
    if trimmed.eq_ignore_ascii_case("zh_cn") || trimmed.eq_ignore_ascii_case("zh-cn") {
        return "zh-CN".to_owned();
    }
    if trimmed.eq_ignore_ascii_case("zh_tw") || trimmed.eq_ignore_ascii_case("zh-tw") {
        return "zh-TW".to_owned();
    }
    trimmed.chars().take(32).collect()
}

pub fn detect_language_code_from_langid(lang_id: u16) -> &'static str {
    match lang_id & 0x03FF {
        0x04 => match lang_id {
            0x0404 | 0x0C04 | 0x1404 => "zh-TW",
            _ => "zh-CN",
        },
        0x11 => "ja",
        0x12 => "ko",
        0x0A => "es",
        0x0C => "fr",
        0x07 => "de",
        0x10 => "it",
        0x16 => "pt",
        0x15 => "pl",
        0x19 => "ru",
        0x2A => "vi",
        _ => "en",
    }
}

fn detect_system_language_code() -> &'static str {
    static DETECTED: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
    DETECTED.get_or_init(|| {
        let lang_id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
        detect_language_code_from_langid(lang_id)
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FontPreset {
    /// Windows Segoe UI + Microsoft YaHei fallback + Cascadia Mono / Consolas
    #[default]
    SystemSegoe,
    /// Microsoft YaHei primary + Cascadia Mono / Consolas
    YaHei,
    /// Consolas / Cascadia Mono everywhere
    Consolas,
    /// egui built-in default fonts
    EguiDefault,
    /// User-specified .ttf / .otf / .ttc font file
    Custom,
}

impl FontPreset {
    pub const ALL: [(Self, &'static str); 5] = [
        (Self::SystemSegoe, "Segoe + YaHei"),
        (Self::YaHei, "YaHei"),
        (Self::Consolas, "Consolas"),
        (Self::EguiDefault, "Default"),
        (Self::Custom, "Custom"),
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RadarOrientation {
    /// Player view always points straight up (12 o'clock); world rotates around player.
    #[default]
    Rotate,
    /// Fixed world north-up; view cone rotates with camera.
    NorthUp,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PerfChartMode {
    #[default]
    Fps,
    FrameTimeMs,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HudCorner {
    TopLeft,
    #[default]
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlashlightMode {
    #[default]
    Auto,
    ForceOn,
    ForceOff,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplaySettings {
    pub theme: UiTheme,
    pub center_marker: CenterMarker,
    #[serde(default = "default_language_code")]
    pub language: String,
    pub scale: f32,
    pub font_size: f32,
    pub font_preset: FontPreset,
    pub custom_font_path: String,
    pub idle_opacity: f32,
    pub cursor_scale: f32,
    pub toggle_key: u16,
    pub free_cam_toggle_key: u16,
    pub free_cam_lock_key: u16,
    pub hide_player_key: u16,
    pub stealth_key: u16,
    pub freeze_partner_key: u16,
    pub freeze_player_anim_key: u16,
    pub freeze_all_chars_key: u16,
    pub noclip_key: u16,
    pub blink_key: u16,
    pub restore_health_key: u16,
    pub freeze_enemies_key: u16,
    pub quick_save_key: u16,
    pub hotkey_notifications: bool,
    pub hotkey_sound: bool,
    pub hotkey_sound_on: crate::sound::HotkeyCue,
    pub hotkey_sound_off: crate::sound::HotkeyCue,
    pub hud_fps: bool,
    pub hud_da: bool,
    pub hud_dps: bool,
    pub hud_radar: bool,
    pub hud_corner: HudCorner,
    pub radar_range: f32,
    pub radar_orientation: RadarOrientation,
    pub perf_chart_mode: PerfChartMode,
    pub debug_log_level: u8,
    pub debug_rpc_enabled: bool,
    #[serde(default)]
    pub pack_library_dir: String,
    #[serde(default)]
    pub pack_library_favorites: Vec<String>,
}

impl Default for DisplaySettings {
    fn default() -> Self {
        Self {
            theme: UiTheme::default(),
            center_marker: CenterMarker::Off,
            language: default_language_code(),
            scale: DEFAULT_SCALE,
            font_size: DEFAULT_FONT_SIZE,
            font_preset: FontPreset::SystemSegoe,
            custom_font_path: String::new(),
            idle_opacity: DEFAULT_IDLE_OPACITY,
            cursor_scale: DEFAULT_CURSOR_SCALE,
            toggle_key: DEFAULT_TOGGLE_KEY,
            free_cam_toggle_key: UNBOUND_HOTKEY,
            free_cam_lock_key: UNBOUND_HOTKEY,
            hide_player_key: UNBOUND_HOTKEY,
            stealth_key: UNBOUND_HOTKEY,
            freeze_partner_key: UNBOUND_HOTKEY,
            freeze_player_anim_key: UNBOUND_HOTKEY,
            freeze_all_chars_key: UNBOUND_HOTKEY,
            noclip_key: UNBOUND_HOTKEY,
            blink_key: UNBOUND_HOTKEY,
            restore_health_key: UNBOUND_HOTKEY,
            freeze_enemies_key: UNBOUND_HOTKEY,
            quick_save_key: UNBOUND_HOTKEY,
            hotkey_notifications: true,
            hotkey_sound: false,
            hotkey_sound_on: crate::sound::HotkeyCue::Game(crate::sound::MenuSound::Confirm),
            hotkey_sound_off: crate::sound::HotkeyCue::Game(crate::sound::MenuSound::Close),
            hud_fps: false,
            hud_da: false,
            hud_dps: false,
            hud_radar: false,
            hud_corner: HudCorner::TopRight,
            radar_range: DEFAULT_RADAR_RANGE,
            radar_orientation: RadarOrientation::Rotate,
            perf_chart_mode: PerfChartMode::Fps,
            debug_log_level: 3, // Info
            debug_rpc_enabled: false,
            pack_library_dir: String::new(),
            pack_library_favorites: Vec::new(),
        }
    }
}

impl DisplaySettings {
    pub fn sanitized(self) -> Self {
        let toggle_key = sanitize_toggle_key(self.toggle_key);
        let mut used = [
            toggle_key,
            UNBOUND_HOTKEY,
            UNBOUND_HOTKEY,
            UNBOUND_HOTKEY,
            UNBOUND_HOTKEY,
            UNBOUND_HOTKEY,
            UNBOUND_HOTKEY,
            UNBOUND_HOTKEY,
            UNBOUND_HOTKEY,
            UNBOUND_HOTKEY,
            UNBOUND_HOTKEY,
            UNBOUND_HOTKEY,
            UNBOUND_HOTKEY,
        ];
        let mut dedup = |raw: u16, slot_idx: usize| -> u16 {
            let key = sanitize_optional_hotkey(raw);
            if key == UNBOUND_HOTKEY || used[..slot_idx].contains(&key) {
                UNBOUND_HOTKEY
            } else {
                used[slot_idx] = key;
                key
            }
        };
        let free_cam_toggle_key = dedup(self.free_cam_toggle_key, 1);
        let free_cam_lock_key = dedup(self.free_cam_lock_key, 2);
        let hide_player_key = dedup(self.hide_player_key, 3);
        let stealth_key = dedup(self.stealth_key, 4);
        let freeze_partner_key = dedup(self.freeze_partner_key, 5);
        let freeze_player_anim_key = dedup(self.freeze_player_anim_key, 6);
        let freeze_all_chars_key = dedup(self.freeze_all_chars_key, 7);
        let noclip_key = dedup(self.noclip_key, 8);
        let blink_key = dedup(self.blink_key, 9);
        let restore_health_key = dedup(self.restore_health_key, 10);
        let freeze_enemies_key = dedup(self.freeze_enemies_key, 11);
        let quick_save_key = dedup(self.quick_save_key, 12);
        let mut custom_font_path = self.custom_font_path.trim().to_string();
        if custom_font_path.len() > 512 {
            custom_font_path.truncate(512);
        }
        let mut pack_library_dir = self.pack_library_dir.trim().to_string();
        if pack_library_dir.len() > 512 {
            pack_library_dir.truncate(512);
        }
        let mut pack_library_favorites: Vec<String> = Vec::new();
        for raw in self.pack_library_favorites {
            let mut entry = raw.trim().to_string();
            if entry.is_empty() {
                continue;
            }
            if entry.len() > 512 {
                entry.truncate(512);
            }
            if !pack_library_favorites
                .iter()
                .any(|existing| existing.eq_ignore_ascii_case(&entry))
            {
                pack_library_favorites.push(entry);
                if pack_library_favorites.len() >= 12 {
                    break;
                }
            }
        }
        let language = normalize_language_code(&self.language);
        Self {
            theme: self.theme,
            center_marker: self.center_marker,
            language,
            scale: sanitize_f32(self.scale, DEFAULT_SCALE, MIN_SCALE, MAX_SCALE),
            font_size: sanitize_f32(
                self.font_size,
                DEFAULT_FONT_SIZE,
                MIN_FONT_SIZE,
                MAX_FONT_SIZE,
            ),
            font_preset: self.font_preset,
            custom_font_path,
            idle_opacity: sanitize_f32(
                self.idle_opacity,
                DEFAULT_IDLE_OPACITY,
                MIN_IDLE_OPACITY,
                MAX_IDLE_OPACITY,
            ),
            cursor_scale: sanitize_f32(
                self.cursor_scale,
                DEFAULT_CURSOR_SCALE,
                MIN_CURSOR_SCALE,
                MAX_CURSOR_SCALE,
            ),
            toggle_key,
            free_cam_toggle_key,
            free_cam_lock_key,
            hide_player_key,
            stealth_key,
            freeze_partner_key,
            freeze_player_anim_key,
            freeze_all_chars_key,
            noclip_key,
            blink_key,
            restore_health_key,
            freeze_enemies_key,
            quick_save_key,
            hotkey_notifications: self.hotkey_notifications,
            hotkey_sound: self.hotkey_sound,
            hotkey_sound_on: self.hotkey_sound_on,
            hotkey_sound_off: self.hotkey_sound_off,
            hud_fps: self.hud_fps,
            hud_da: self.hud_da,
            hud_dps: self.hud_dps,
            hud_radar: self.hud_radar,
            hud_corner: self.hud_corner,
            radar_range: sanitize_f32(
                self.radar_range,
                DEFAULT_RADAR_RANGE,
                MIN_RADAR_RANGE,
                MAX_RADAR_RANGE,
            ),
            radar_orientation: self.radar_orientation,
            perf_chart_mode: self.perf_chart_mode,
            debug_log_level: self.debug_log_level.min(5),
            debug_rpc_enabled: self.debug_rpc_enabled,
            pack_library_dir,
            pack_library_favorites,
        }
    }

    pub fn any_mini_hud_enabled(&self) -> bool {
        self.hud_fps || self.hud_da || self.hud_dps || self.hud_radar
    }

    fn parse_legacy_txt(input: &str) -> Option<Self> {
        let mut parts = input.split_ascii_whitespace();
        if parts.next()? != "1" {
            return None;
        }
        let scale = parts.next()?.parse::<f32>().ok()?;
        let font_size = parts.next()?.parse::<f32>().ok()?;
        if parts.next().is_some() || !scale.is_finite() || !font_size.is_finite() {
            return None;
        }
        Some(
            Self {
                scale,
                font_size,
                ..Self::default()
            }
            .sanitized(),
        )
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkeletonPreset {
    #[default]
    Original,
    #[serde(alias = "ada_upper", alias = "ada_full", alias = "ada_heels")]
    Ada,
    AdaFlat,
    AshleyHeels,
    #[serde(alias = "ashley_upper", alias = "ashley_full", alias = "ashley_flat")]
    Ashley,
}

impl SkeletonPreset {
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Original => 0,
            Self::Ada => 1,
            Self::Ashley => 2,
            Self::AdaFlat => 3,
            Self::AshleyHeels => 4,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Original => "Original",
            Self::Ada => "Ada (Heels)",
            Self::AdaFlat => "Ada (Flat)",
            Self::AshleyHeels => "Ashley (Heels)",
            Self::Ashley => "Ashley (Flat)",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionBankPreset {
    #[default]
    Original,
    Ada,
    Ashley,
}

impl MotionBankPreset {
    pub const ALL: [Self; 3] = [Self::Original, Self::Ada, Self::Ashley];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Original => "Original",
            Self::Ada => "Ada (cha8)",
            Self::Ashley => "Ashley (cha1)",
        }
    }

    pub const fn resource_path(self) -> Option<&'static std::ffi::CStr> {
        match self {
            Self::Original => None,
            Self::Ada => Some(c"_Mercenaries/Animation/ch/cha8/motbank/cha8.motbank"),
            Self::Ashley => Some(c"_Chainsaw/Animation/ch/cha1/motbank/cha1.motbank"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionVoicePreset {
    #[default]
    Original,
    Ada,
    Ashley,
}

impl ActionVoicePreset {
    pub const ALL: [Self; 3] = [Self::Original, Self::Ada, Self::Ashley];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Original => "Original",
            Self::Ada => "Ada",
            Self::Ashley => "Ashley",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionVoiceLanguage {
    #[default]
    Game,
    En,
    Ja,
    ZhCn,
    Fr,
    It,
    De,
    Es,
    Ru,
    PtBr,
}

impl ActionVoiceLanguage {
    pub const ALL: [Self; 10] = [
        Self::Game,
        Self::En,
        Self::Ja,
        Self::ZhCn,
        Self::Fr,
        Self::It,
        Self::De,
        Self::Es,
        Self::Ru,
        Self::PtBr,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Game => "Follow game",
            Self::En => "English",
            Self::Ja => "日本語",
            Self::ZhCn => "简体中文",
            Self::Fr => "Français",
            Self::It => "Italiano",
            Self::De => "Deutsch",
            Self::Es => "Español",
            Self::Ru => "Русский",
            Self::PtBr => "Português (BR)",
        }
    }

    pub const fn suffix(self) -> Option<&'static str> {
        match self {
            Self::Game => None,
            Self::En => Some("en"),
            Self::Ja => Some("ja"),
            Self::ZhCn => Some("zhcn"),
            Self::Fr => Some("fr"),
            Self::It => Some("it"),
            Self::De => Some("de"),
            Self::Es => Some("es"),
            Self::Ru => Some("ru"),
            Self::PtBr => Some("ptbr"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CharacterVoiceLanguages {
    pub leon: ActionVoiceLanguage,
    pub ashley: ActionVoiceLanguage,
    pub ada: ActionVoiceLanguage,
    pub luis: ActionVoiceLanguage,
}

#[cfg(test)]
#[test]
fn character_voice_languages_migrate_leon_and_round_trip_independently() {
    let legacy = r#"{"cheats":{"action_voice_language":"zh_cn"}}"#;
    let mut config = TrainerConfig::from_json_str(legacy).unwrap();
    assert_eq!(
        config.cheats.character_voice_languages,
        CharacterVoiceLanguages {
            leon: ActionVoiceLanguage::ZhCn,
            ..Default::default()
        }
    );
    config.cheats.character_voice_languages.ashley = ActionVoiceLanguage::Ja;
    config.cheats.character_voice_languages.luis = ActionVoiceLanguage::Fr;
    let saved = config.to_json_pretty().unwrap();
    assert!(!saved.contains("action_voice_language"));
    assert_eq!(
        TrainerConfig::from_json_str(&saved)
            .unwrap()
            .cheats
            .character_voice_languages,
        config.cheats.character_voice_languages
    );
}

impl CharacterVoiceLanguages {
    pub fn contains(self, language: ActionVoiceLanguage) -> bool {
        [self.leon, self.ashley, self.ada, self.luis].contains(&language)
    }

    pub const fn action_language(self, preset: ActionVoicePreset) -> ActionVoiceLanguage {
        match preset {
            ActionVoicePreset::Original => self.leon,
            ActionVoicePreset::Ada => self.ada,
            ActionVoicePreset::Ashley => self.ashley,
        }
    }
}

fn deserialize_voice_languages<'de, D>(deserializer: D) -> Result<CharacterVoiceLanguages, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum SavedLanguages {
        Characters(CharacterVoiceLanguages),
        Legacy(ActionVoiceLanguage),
    }

    Ok(match SavedLanguages::deserialize(deserializer)? {
        SavedLanguages::Characters(languages) => languages,
        SavedLanguages::Legacy(leon) => CharacterVoiceLanguages {
            leon,
            ..Default::default()
        },
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlagasMode {
    #[default]
    Default,
    Never,
    Always,
}

impl PlagasMode {
    pub const ALL: [Self; 3] = [Self::Default, Self::Never, Self::Always];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::Never => "Never",
            Self::Always => "Always",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CenterMarker {
    #[default]
    Off,
    Cross,
    Dot,
    Ring,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaserMode {
    #[default]
    Muzzle,
    Scope,
    PureScope,
}

mod body_shape;
pub(crate) use body_shape::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CheatSettings {
    pub keep_health_full: bool,
    pub god_mode: bool,
    pub move_speed: f32,
    pub infinite_ammo: bool,
    pub no_recoil: bool,
    pub fit_crosshair: bool,
    pub full_auto: bool,
    pub fire_rate: f32,
    pub reload_speed: f32,
    pub infinite_durability: bool,
    pub infinite_items: bool,
    pub infinite_vest: bool,
    pub game_speed: f32,
    pub freeze_game_clock: bool,
    pub lock_save_count_zero: bool,
    pub lock_game_rank: bool,
    pub target_game_rank: i32,
    pub plagas_mode: PlagasMode,
    pub unlimited_plagas: bool,
    pub enemy_attack_cooldown_scale: f32,
    pub auto_save_on_pro: bool,
    pub auto_skip_cutscenes: bool,
    pub auto_skip_comms: bool,
    pub flashlight: FlashlightMode,
    pub hide_ui: bool,
    pub blackout_pause_menu: bool,
    pub hide_player_model: bool,
    pub hide_partner_model: bool,
    pub stealth_mode: bool,
    pub partner_god_mode: bool,
    pub one_hit_kill: bool,
    pub enemy_esp: bool,
    pub esp_max_distance: f32,
    pub fov_multiplier: f32,
    pub fov_offset: f32,
    pub camera_distance_offset: f32,
    pub camera_offset: [f32; 3],
    pub free_cam_speed: f32,
    pub free_cam_sensitivity: f32,
    pub free_cam_freeze_player: bool,
    pub manual_exposure: bool,
    pub exposure_ev: f32,
    pub tone_contrast: f32,
    pub disable_vignette: bool,
    pub vignette_brightness: f32,
    pub flashlight_intensity: f32,
    pub flashlight_range: f32,
    pub flashlight_cone: f32,
    pub flashlight_tint_enabled: bool,
    pub flashlight_color: [f32; 3],
    pub player_backlight_disable: bool,
    pub player_backlight_intensity: f32,
    pub player_backlight_tint_enabled: bool,
    pub player_backlight_color: [f32; 3],
    pub sun_intensity: f32,
    pub sun_tint_enabled: bool,
    pub sun_color: [f32; 3],
    pub shadow_coarseness: f32,
    pub lighting_distance: f32,
    pub lantern_style: LanternStyle,
    pub item_esp: bool,
    pub item_esp_max_distance: f32,
    pub aim_fov_offset: f32,
    pub aim_camera_distance_offset: f32,
    pub aim_camera_offset: [f32; 3],
    pub camera_always_same: bool,
    pub third_person_rifle_aim: bool,
    pub laser_beam: bool,
    pub laser_mode: LaserMode,
    pub laser_color: [u8; 3],
    pub laser_rainbow: bool,
    pub player_scale: f32,
    pub partner_scale: f32,
    pub partner_speed: f32,
    pub partner_ignore_enemies: bool,
    pub partner_never_dirty: bool,
    pub partner_wet_override: bool,
    pub partner_wet_value: f32,
    pub player_run_speed: f32,
    pub player_walk_speed: f32,
    pub player_time_scale: f32,
    pub noclip_speed: f32,
    pub blink_distance: f32,
    pub freeze_player_physics: bool,
    pub look_at_mode: LookAtMode,
    pub injured_pose: bool,
    pub no_stagger_anti_grab: bool,
    pub instant_stagger: bool,
    pub easy_perfect_parry: bool,
    pub hide_holstered_weapons: bool,
    pub hide_equipped_weapon: bool,
    pub player_never_dirty: bool,
    pub player_wet_override: bool,
    pub player_wet_value: f32,
    pub player_mayhem: bool,
    pub enemy_speed: f32,
    pub enemy_scale: f32,
    pub enemy_hp_multiplier: f32,
    pub enemy_invisible: bool,
    /// `None` applies enemy modifiers to all enemies; `Some(kind_id)` targets a specific `CharacterKindID`.
    pub enemy_kind_filter: Option<i32>,
    #[serde(skip)]
    pub darkroom_mode: bool,
    #[serde(skip)]
    pub light_debug_overlay: bool,
    #[serde(skip)]
    pub freeze_position: bool,
    #[serde(skip)]
    pub freeze_pos_x: bool,
    #[serde(skip)]
    pub freeze_pos_y: bool,
    #[serde(skip)]
    pub freeze_pos_z: bool,
    #[serde(skip)]
    pub freeze_enemies: bool,
    #[serde(skip)]
    pub freeze_partner_position: bool,
    #[serde(skip)]
    pub freeze_partner_x: bool,
    #[serde(skip)]
    pub freeze_partner_y: bool,
    #[serde(skip)]
    pub freeze_partner_z: bool,
    #[serde(skip)]
    pub freeze_partner_animation: bool,
    #[serde(skip)]
    pub freeze_player_animation: bool,
    #[serde(skip)]
    pub freeze_all_characters: bool,
    #[serde(skip)]
    pub noclip: bool,
    #[serde(skip)]
    pub terrain_support: bool,
    #[serde(skip)]
    pub terrain_support_visualize: bool,
    #[serde(skip)]
    pub wallhack: bool,
    #[serde(skip)]
    pub free_cam: bool,
    #[serde(skip)]
    pub free_cam_lock: bool,
    pub merc_freeze_timer: bool,
    pub merc_freeze_combo_timer: bool,
    pub merc_freeze_mayhem_timer: bool,
    pub merc_max_mayhem_gauge: bool,
    pub auto_parry_dodge: bool,
    pub melee_on_demand: bool,
    pub melee_on_demand_type: MeleeOnDemandType,
    pub melee_on_demand_include_dead: bool,
    pub skeleton_preset: SkeletonPreset,
    pub(crate) body_shapes: BodyShapes,
    pub motion_bank_preset: MotionBankPreset,
    pub action_voice_preset: ActionVoicePreset,
    #[serde(
        default,
        alias = "action_voice_language",
        deserialize_with = "deserialize_voice_languages"
    )]
    pub character_voice_languages: CharacterVoiceLanguages,
    pub weapon_damage_multiplier: f32,
    pub magazine_multiplier: f32,
    pub infinite_penetration: bool,
    pub always_critical: bool,
    pub no_spread: bool,
    pub free_shop: bool,
    pub free_crafting: bool,
    pub vehicle_god_mode: bool,
    pub shooting_range_freeze_timer: bool,
    pub cutscene_free_cam: bool,
}

impl Default for CheatSettings {
    fn default() -> Self {
        Self {
            keep_health_full: false,
            god_mode: false,
            move_speed: DEFAULT_SPEED,
            infinite_ammo: false,
            no_recoil: false,
            fit_crosshair: false,
            full_auto: false,
            fire_rate: DEFAULT_WEAPON_RATE,
            reload_speed: DEFAULT_WEAPON_RATE,
            infinite_durability: false,
            infinite_items: false,
            infinite_vest: false,
            game_speed: DEFAULT_SPEED,
            freeze_game_clock: false,
            lock_save_count_zero: false,
            lock_game_rank: false,
            target_game_rank: DEFAULT_GAME_RANK,
            plagas_mode: PlagasMode::Default,
            unlimited_plagas: false,
            enemy_attack_cooldown_scale: 1.0,
            auto_save_on_pro: false,
            auto_skip_cutscenes: false,
            auto_skip_comms: false,
            flashlight: FlashlightMode::Auto,
            hide_ui: false,
            blackout_pause_menu: false,
            hide_player_model: false,
            hide_partner_model: false,
            stealth_mode: false,
            partner_god_mode: false,
            one_hit_kill: false,
            enemy_esp: false,
            esp_max_distance: DEFAULT_ESP_DISTANCE,
            fov_multiplier: DEFAULT_FOV_MULTIPLIER,
            fov_offset: DEFAULT_FOV_OFFSET,
            camera_distance_offset: DEFAULT_CAMERA_DISTANCE_OFFSET,
            camera_offset: [0.0, 0.0, 0.0],
            free_cam_speed: DEFAULT_FREECAM_SPEED,
            free_cam_sensitivity: DEFAULT_FREECAM_SENSITIVITY,
            free_cam_freeze_player: true,
            manual_exposure: false,
            exposure_ev: DEFAULT_EXPOSURE_EV,
            tone_contrast: DEFAULT_TONE_CONTRAST,
            disable_vignette: false,
            vignette_brightness: DEFAULT_VIGNETTE_BRIGHTNESS,
            flashlight_intensity: DEFAULT_FLASHLIGHT_INTENSITY,
            flashlight_range: DEFAULT_FLASHLIGHT_RANGE,
            flashlight_cone: 0.0,
            flashlight_tint_enabled: false,
            flashlight_color: [1.0, 1.0, 1.0],
            player_backlight_disable: false,
            player_backlight_intensity: DEFAULT_BACKLIGHT_INTENSITY,
            player_backlight_tint_enabled: false,
            player_backlight_color: [1.0, 1.0, 1.0],
            sun_intensity: DEFAULT_SUN_INTENSITY,
            sun_tint_enabled: false,
            sun_color: [1.0, 1.0, 1.0],
            shadow_coarseness: DEFAULT_SHADOW_COARSENESS,
            lighting_distance: DEFAULT_LIGHTING_DISTANCE,
            lantern_style: LanternStyle::Auto,
            item_esp: false,
            item_esp_max_distance: DEFAULT_ESP_DISTANCE,
            aim_fov_offset: DEFAULT_FOV_OFFSET,
            aim_camera_distance_offset: DEFAULT_CAMERA_DISTANCE_OFFSET,
            aim_camera_offset: [0.0, 0.0, 0.0],
            camera_always_same: false,
            third_person_rifle_aim: false,
            laser_beam: false,
            laser_mode: LaserMode::default(),
            laser_color: [255, 24, 16],
            laser_rainbow: false,
            player_scale: DEFAULT_CHAR_SCALE,
            partner_scale: DEFAULT_CHAR_SCALE,
            partner_speed: DEFAULT_SPEED,
            partner_ignore_enemies: false,
            partner_never_dirty: false,
            partner_wet_override: false,
            partner_wet_value: 0.0,
            player_run_speed: DEFAULT_SPEED,
            player_walk_speed: DEFAULT_SPEED,
            player_time_scale: DEFAULT_PLAYER_TIME_SCALE,
            noclip_speed: DEFAULT_NOCLIP_SPEED,
            blink_distance: DEFAULT_BLINK_DISTANCE,
            freeze_player_physics: false,
            look_at_mode: LookAtMode::Auto,
            injured_pose: false,
            no_stagger_anti_grab: false,
            instant_stagger: false,
            easy_perfect_parry: false,
            hide_holstered_weapons: false,
            hide_equipped_weapon: false,
            player_never_dirty: false,
            player_wet_override: false,
            player_wet_value: 0.0,
            player_mayhem: false,
            enemy_speed: DEFAULT_ENEMY_SPEED,
            enemy_scale: DEFAULT_CHAR_SCALE,
            enemy_hp_multiplier: DEFAULT_ENEMY_HP_MULT,
            enemy_invisible: false,
            enemy_kind_filter: None,
            darkroom_mode: false,
            light_debug_overlay: false,
            freeze_position: false,
            freeze_pos_x: false,
            freeze_pos_y: false,
            freeze_pos_z: false,
            freeze_enemies: false,
            freeze_partner_position: false,
            freeze_partner_x: false,
            freeze_partner_y: false,
            freeze_partner_z: false,
            freeze_partner_animation: false,
            freeze_player_animation: false,
            freeze_all_characters: false,
            noclip: false,
            terrain_support: false,
            terrain_support_visualize: false,
            wallhack: false,
            free_cam: false,
            free_cam_lock: false,
            merc_freeze_timer: false,
            merc_freeze_combo_timer: false,
            merc_freeze_mayhem_timer: false,
            merc_max_mayhem_gauge: false,
            auto_parry_dodge: false,
            melee_on_demand: false,
            melee_on_demand_type: MeleeOnDemandType::RoundKick,
            melee_on_demand_include_dead: false,
            skeleton_preset: SkeletonPreset::Original,
            body_shapes: BodyShapes::default(),
            motion_bank_preset: MotionBankPreset::Original,
            action_voice_preset: ActionVoicePreset::Original,
            character_voice_languages: CharacterVoiceLanguages::default(),
            weapon_damage_multiplier: DEFAULT_WEAPON_RATE,
            magazine_multiplier: DEFAULT_WEAPON_RATE,
            infinite_penetration: false,
            always_critical: false,
            no_spread: false,
            free_shop: false,
            free_crafting: false,
            vehicle_god_mode: false,
            shooting_range_freeze_timer: false,
            cutscene_free_cam: false,
        }
    }
}

impl CheatSettings {
    pub fn sanitized(&self) -> Self {
        Self {
            body_shapes: self.body_shapes.clone().sanitized(),
            move_speed: sanitize_f32(self.move_speed, DEFAULT_SPEED, MIN_SPEED, MAX_SPEED),
            fire_rate: sanitize_f32(
                self.fire_rate,
                DEFAULT_WEAPON_RATE,
                MIN_WEAPON_RATE,
                MAX_WEAPON_RATE,
            ),
            reload_speed: sanitize_f32(
                self.reload_speed,
                DEFAULT_WEAPON_RATE,
                MIN_WEAPON_RATE,
                MAX_WEAPON_RATE,
            ),
            weapon_damage_multiplier: sanitize_f32(
                self.weapon_damage_multiplier,
                DEFAULT_WEAPON_RATE,
                MIN_WEAPON_RATE,
                MAX_WEAPON_RATE,
            ),
            magazine_multiplier: sanitize_f32(
                self.magazine_multiplier,
                DEFAULT_WEAPON_RATE,
                MIN_WEAPON_RATE,
                MAX_WEAPON_RATE,
            ),
            game_speed: sanitize_f32(self.game_speed, DEFAULT_SPEED, MIN_SPEED, MAX_SPEED),
            target_game_rank: self.target_game_rank.clamp(MIN_GAME_RANK, MAX_GAME_RANK),
            esp_max_distance: sanitize_f32(
                self.esp_max_distance,
                DEFAULT_ESP_DISTANCE,
                MIN_ESP_DISTANCE,
                MAX_ESP_DISTANCE,
            ),
            fov_multiplier: sanitize_f32(
                self.fov_multiplier,
                DEFAULT_FOV_MULTIPLIER,
                MIN_FOV_MULTIPLIER,
                MAX_FOV_MULTIPLIER,
            ),
            fov_offset: sanitize_f32(
                self.fov_offset,
                DEFAULT_FOV_OFFSET,
                MIN_FOV_OFFSET,
                MAX_FOV_OFFSET,
            ),
            camera_distance_offset: sanitize_f32(
                self.camera_distance_offset,
                DEFAULT_CAMERA_DISTANCE_OFFSET,
                MIN_CAMERA_DISTANCE_OFFSET,
                MAX_CAMERA_DISTANCE_OFFSET,
            ),
            camera_offset: [
                sanitize_f32(
                    self.camera_offset[0],
                    0.0,
                    MIN_CAMERA_AXIS_OFFSET,
                    MAX_CAMERA_AXIS_OFFSET,
                ),
                sanitize_f32(
                    self.camera_offset[1],
                    0.0,
                    MIN_CAMERA_AXIS_OFFSET,
                    MAX_CAMERA_AXIS_OFFSET,
                ),
                sanitize_f32(
                    self.camera_offset[2],
                    0.0,
                    MIN_CAMERA_AXIS_OFFSET,
                    MAX_CAMERA_AXIS_OFFSET,
                ),
            ],
            free_cam_speed: sanitize_f32(
                self.free_cam_speed,
                DEFAULT_FREECAM_SPEED,
                MIN_FREECAM_SPEED,
                MAX_FREECAM_SPEED,
            ),
            free_cam_sensitivity: sanitize_f32(
                self.free_cam_sensitivity,
                DEFAULT_FREECAM_SENSITIVITY,
                MIN_FREECAM_SENSITIVITY,
                MAX_FREECAM_SENSITIVITY,
            ),
            exposure_ev: sanitize_f32(
                self.exposure_ev,
                DEFAULT_EXPOSURE_EV,
                MIN_EXPOSURE_EV,
                MAX_EXPOSURE_EV,
            ),
            tone_contrast: sanitize_f32(
                self.tone_contrast,
                DEFAULT_TONE_CONTRAST,
                MIN_TONE_CONTRAST,
                MAX_TONE_CONTRAST,
            ),
            vignette_brightness: sanitize_f32(
                self.vignette_brightness,
                DEFAULT_VIGNETTE_BRIGHTNESS,
                MIN_VIGNETTE_BRIGHTNESS,
                MAX_VIGNETTE_BRIGHTNESS,
            ),
            flashlight_intensity: sanitize_f32(
                self.flashlight_intensity,
                DEFAULT_FLASHLIGHT_INTENSITY,
                MIN_FLASHLIGHT_INTENSITY,
                MAX_FLASHLIGHT_INTENSITY,
            ),
            flashlight_range: sanitize_f32(
                self.flashlight_range,
                DEFAULT_FLASHLIGHT_RANGE,
                MIN_FLASHLIGHT_RANGE,
                MAX_FLASHLIGHT_RANGE,
            ),
            flashlight_cone: sanitize_f32(self.flashlight_cone, 0.0, 0.0, MAX_FLASHLIGHT_CONE),
            flashlight_color: [
                sanitize_f32(self.flashlight_color[0], 1.0, 0.0, 1.0),
                sanitize_f32(self.flashlight_color[1], 1.0, 0.0, 1.0),
                sanitize_f32(self.flashlight_color[2], 1.0, 0.0, 1.0),
            ],
            player_backlight_intensity: sanitize_f32(
                self.player_backlight_intensity,
                DEFAULT_BACKLIGHT_INTENSITY,
                MIN_BACKLIGHT_INTENSITY,
                MAX_BACKLIGHT_INTENSITY,
            ),
            player_backlight_color: [
                sanitize_f32(self.player_backlight_color[0], 1.0, 0.0, 1.0),
                sanitize_f32(self.player_backlight_color[1], 1.0, 0.0, 1.0),
                sanitize_f32(self.player_backlight_color[2], 1.0, 0.0, 1.0),
            ],
            sun_intensity: sanitize_f32(
                self.sun_intensity,
                DEFAULT_SUN_INTENSITY,
                MIN_SUN_INTENSITY,
                MAX_SUN_INTENSITY,
            ),
            sun_color: [
                sanitize_f32(self.sun_color[0], 1.0, 0.0, 1.0),
                sanitize_f32(self.sun_color[1], 1.0, 0.0, 1.0),
                sanitize_f32(self.sun_color[2], 1.0, 0.0, 1.0),
            ],
            shadow_coarseness: sanitize_f32(
                self.shadow_coarseness,
                DEFAULT_SHADOW_COARSENESS,
                MIN_SHADOW_COARSENESS,
                MAX_SHADOW_COARSENESS,
            ),
            lighting_distance: sanitize_f32(
                self.lighting_distance,
                DEFAULT_LIGHTING_DISTANCE,
                MIN_LIGHTING_DISTANCE,
                MAX_LIGHTING_DISTANCE,
            ),
            item_esp_max_distance: sanitize_f32(
                self.item_esp_max_distance,
                DEFAULT_ESP_DISTANCE,
                MIN_ESP_DISTANCE,
                MAX_ESP_DISTANCE,
            ),
            aim_fov_offset: sanitize_f32(
                self.aim_fov_offset,
                DEFAULT_FOV_OFFSET,
                MIN_FOV_OFFSET,
                MAX_FOV_OFFSET,
            ),
            aim_camera_distance_offset: sanitize_f32(
                self.aim_camera_distance_offset,
                DEFAULT_CAMERA_DISTANCE_OFFSET,
                MIN_CAMERA_DISTANCE_OFFSET,
                MAX_CAMERA_DISTANCE_OFFSET,
            ),
            aim_camera_offset: [
                sanitize_f32(
                    self.aim_camera_offset[0],
                    0.0,
                    MIN_CAMERA_AXIS_OFFSET,
                    MAX_CAMERA_AXIS_OFFSET,
                ),
                sanitize_f32(
                    self.aim_camera_offset[1],
                    0.0,
                    MIN_CAMERA_AXIS_OFFSET,
                    MAX_CAMERA_AXIS_OFFSET,
                ),
                sanitize_f32(
                    self.aim_camera_offset[2],
                    0.0,
                    MIN_CAMERA_AXIS_OFFSET,
                    MAX_CAMERA_AXIS_OFFSET,
                ),
            ],
            player_scale: sanitize_f32(
                self.player_scale,
                DEFAULT_CHAR_SCALE,
                MIN_CHAR_SCALE,
                MAX_CHAR_SCALE,
            ),
            partner_scale: sanitize_f32(
                self.partner_scale,
                DEFAULT_CHAR_SCALE,
                MIN_CHAR_SCALE,
                MAX_CHAR_SCALE,
            ),
            partner_speed: sanitize_f32(
                self.partner_speed,
                DEFAULT_SPEED,
                MIN_PARTNER_SPEED,
                MAX_SPEED,
            ),
            partner_wet_value: sanitize_f32(self.partner_wet_value, 0.0, 0.0, 1.0),
            player_run_speed: sanitize_f32(
                self.player_run_speed,
                DEFAULT_SPEED,
                MIN_SPEED,
                MAX_SPEED,
            ),
            player_walk_speed: sanitize_f32(
                self.player_walk_speed,
                DEFAULT_SPEED,
                MIN_SPEED,
                MAX_SPEED,
            ),
            player_time_scale: sanitize_f32(
                self.player_time_scale,
                DEFAULT_PLAYER_TIME_SCALE,
                MIN_PLAYER_TIME_SCALE,
                MAX_PLAYER_TIME_SCALE,
            ),
            noclip_speed: sanitize_f32(
                self.noclip_speed,
                DEFAULT_NOCLIP_SPEED,
                MIN_NOCLIP_SPEED,
                MAX_NOCLIP_SPEED,
            ),
            blink_distance: sanitize_f32(
                self.blink_distance,
                DEFAULT_BLINK_DISTANCE,
                MIN_BLINK_DISTANCE,
                MAX_BLINK_DISTANCE,
            ),
            player_wet_value: sanitize_f32(self.player_wet_value, 0.0, 0.0, 1.0),
            enemy_speed: sanitize_f32(
                self.enemy_speed,
                DEFAULT_ENEMY_SPEED,
                MIN_ENEMY_SPEED,
                MAX_ENEMY_SPEED,
            ),
            enemy_scale: sanitize_f32(
                self.enemy_scale,
                DEFAULT_CHAR_SCALE,
                MIN_CHAR_SCALE,
                MAX_CHAR_SCALE,
            ),
            enemy_hp_multiplier: sanitize_f32(
                self.enemy_hp_multiplier,
                DEFAULT_ENEMY_HP_MULT,
                MIN_ENEMY_HP_MULT,
                MAX_ENEMY_HP_MULT,
            ),
            ..self.clone()
        }
    }

    pub fn camera_overrides_active(&self) -> bool {
        (self.fov_multiplier - DEFAULT_FOV_MULTIPLIER).abs() > 0.001
            || (self.fov_offset - DEFAULT_FOV_OFFSET).abs() > 0.01
            || (self.camera_distance_offset - DEFAULT_CAMERA_DISTANCE_OFFSET).abs() > 0.001
            || self.camera_offset.iter().any(|v| v.abs() > 0.001)
            || (self.aim_fov_offset - DEFAULT_FOV_OFFSET).abs() > 0.01
            || (self.aim_camera_distance_offset - DEFAULT_CAMERA_DISTANCE_OFFSET).abs() > 0.001
            || self.aim_camera_offset.iter().any(|v| v.abs() > 0.001)
            || self.camera_always_same
            || self.third_person_rifle_aim
            || self.laser_beam
    }

    pub fn enemy_modifiers_active(&self) -> bool {
        (self.enemy_speed - DEFAULT_ENEMY_SPEED).abs() > 0.01
            || (self.enemy_scale - DEFAULT_CHAR_SCALE).abs() > 0.01
            || (self.enemy_hp_multiplier - DEFAULT_ENEMY_HP_MULT).abs() > 0.01
            || self.enemy_invisible
    }

    pub fn any_axis_frozen(&self) -> bool {
        self.freeze_position || self.freeze_pos_x || self.freeze_pos_y || self.freeze_pos_z
    }

    pub fn ground_recovery_blocked(&self) -> bool {
        self.noclip
            || self.any_axis_frozen()
            || self.freeze_player_animation
            || self.freeze_all_characters
    }

    pub fn any_partner_axis_frozen(&self) -> bool {
        self.freeze_partner_position
            || self.freeze_partner_x
            || self.freeze_partner_y
            || self.freeze_partner_z
    }

    pub fn flashlight_overrides_active(&self) -> bool {
        (self.flashlight_intensity - DEFAULT_FLASHLIGHT_INTENSITY).abs() > 0.01
            || (self.flashlight_range - DEFAULT_FLASHLIGHT_RANGE).abs() > 0.01
            || self.flashlight_cone > 1.0
            || self.flashlight_tint_enabled
    }

    pub fn player_backlight_overrides_active(&self) -> bool {
        self.player_backlight_disable
            || (self.player_backlight_intensity - DEFAULT_BACKLIGHT_INTENSITY).abs() > 0.01
            || self.player_backlight_tint_enabled
    }

    pub fn sun_overrides_active(&self) -> bool {
        (self.sun_intensity - DEFAULT_SUN_INTENSITY).abs() > 0.01 || self.sun_tint_enabled
    }

    pub fn lighting_overrides_active(&self) -> bool {
        self.manual_exposure
            || (self.tone_contrast - DEFAULT_TONE_CONTRAST).abs() > 0.01
            || self.disable_vignette
            || (self.vignette_brightness - DEFAULT_VIGNETTE_BRIGHTNESS).abs() > 0.01
            || self.flashlight_overrides_active()
            || self.player_backlight_overrides_active()
            || self.sun_overrides_active()
            || (self.shadow_coarseness - DEFAULT_SHADOW_COARSENESS).abs() > 0.01
            || (self.lighting_distance - DEFAULT_LIGHTING_DISTANCE).abs() > 0.01
            || self.darkroom_mode
            || self.light_debug_overlay
    }

    pub fn any_enabled(&self) -> bool {
        self.keep_health_full
            || self.body_shapes.has_adjustments()
            || self.action_voice_preset != ActionVoicePreset::Original
            || self.character_voice_languages != CharacterVoiceLanguages::default()
            || self.plagas_mode != PlagasMode::Default
            || self.unlimited_plagas
            || (self.enemy_attack_cooldown_scale - 1.0).abs() >= 0.001
            || self.god_mode
            || self.infinite_ammo
            || self.no_recoil
            || self.fit_crosshair
            || self.full_auto
            || (self.fire_rate - DEFAULT_WEAPON_RATE).abs() > 0.01
            || (self.reload_speed - DEFAULT_WEAPON_RATE).abs() > 0.01
            || self.infinite_durability
            || self.infinite_items
            || self.infinite_vest
            || (self.move_speed - DEFAULT_SPEED).abs() > 0.01
            || (self.player_run_speed - DEFAULT_SPEED).abs() > 0.01
            || (self.player_walk_speed - DEFAULT_SPEED).abs() > 0.01
            || (self.player_time_scale - DEFAULT_PLAYER_TIME_SCALE).abs() > 0.01
            || (self.player_scale - DEFAULT_CHAR_SCALE).abs() > 0.01
            || (self.partner_scale - DEFAULT_CHAR_SCALE).abs() > 0.01
            || (self.partner_speed - DEFAULT_SPEED).abs() > 0.01
            || self.partner_ignore_enemies
            || self.partner_never_dirty
            || self.partner_wet_override
            || self.any_partner_axis_frozen()
            || self.freeze_partner_animation
            || self.freeze_player_animation
            || self.freeze_all_characters
            || self.freeze_player_physics
            || self.look_at_mode != LookAtMode::Auto
            || self.injured_pose
            || self.no_stagger_anti_grab
            || self.instant_stagger
            || self.easy_perfect_parry
            || self.noclip
            || self.terrain_support
            || self.wallhack
            || self.hide_holstered_weapons
            || self.hide_equipped_weapon
            || self.player_never_dirty
            || self.player_wet_override
            || self.player_mayhem
            || (self.game_speed - DEFAULT_SPEED).abs() > 0.01
            || self.freeze_game_clock
            || self.lock_save_count_zero
            || self.lock_game_rank
            || self.auto_save_on_pro
            || self.auto_skip_cutscenes
            || self.auto_skip_comms
            || self.flashlight != FlashlightMode::Auto
            || self.lantern_style != LanternStyle::Auto
            || self.hide_ui
            || self.blackout_pause_menu
            || self.hide_player_model
            || self.hide_partner_model
            || self.stealth_mode
            || self.partner_god_mode
            || self.one_hit_kill
            || self.enemy_esp
            || self.item_esp
            || self.enemy_modifiers_active()
            || self.camera_overrides_active()
            || self.lighting_overrides_active()
            || self.free_cam
            || self.any_axis_frozen()
            || self.freeze_enemies
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MotionFavorite {
    pub is_face: bool,
    pub bank_id: u32,
    pub motion_id: u32,
    #[serde(default)]
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrainerConfig {
    pub display: DisplaySettings,
    pub cheats: CheatSettings,
    pub motion_favorites: Vec<MotionFavorite>,
}

impl TrainerConfig {
    pub fn sanitized(mut self) -> Self {
        self.motion_favorites.truncate(256);
        Self {
            display: self.display.sanitized(),
            cheats: self.cheats.sanitized(),
            motion_favorites: self.motion_favorites,
        }
    }

    pub fn to_json_pretty(&self) -> Option<String> {
        let mut text = serde_json::to_string_pretty(&self.clone().sanitized()).ok()?;
        text.push('\n');
        Some(text)
    }

    pub fn from_json_str(input: &str) -> Option<Self> {
        serde_json::from_str::<Self>(input)
            .ok()
            .map(Self::sanitized)
    }
}

pub fn resolve_data_dir() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?;
    let appdata = env::var_os("APPDATA").and_then(|root| {
        Some(
            PathBuf::from(root)
                .join("REFramework")
                .join(exe.file_stem()?),
        )
    });
    [Some(exe.parent()?.to_path_buf()), appdata]
        .into_iter()
        .flatten()
        .find_map(|root| {
            let dir = root.join("reframework").join("data").join("rustic-trainer");
            fs::create_dir_all(&dir).ok()?;
            Some(dir)
        })
}

pub fn load_config(data_dir: Option<&Path>) -> TrainerConfig {
    let Some(dir) = data_dir else {
        return TrainerConfig::default();
    };
    let json_path = dir.join(CONFIG_FILE);
    if let Ok(text) = fs::read_to_string(&json_path)
        && let Some(parsed) = TrainerConfig::from_json_str(&text)
    {
        return parsed;
    }
    let legacy_path = dir.join(LEGACY_DISPLAY_FILE);
    if let Ok(text) = fs::read_to_string(&legacy_path)
        && let Some(display) = DisplaySettings::parse_legacy_txt(&text)
    {
        return TrainerConfig {
            display,
            cheats: CheatSettings::default(),
            motion_favorites: Vec::new(),
        };
    }
    TrainerConfig::default()
}

pub fn save_config(data_dir: Option<&Path>, config: TrainerConfig) -> Result<(), &'static str> {
    let dir = data_dir.ok_or("Config directory unavailable")?;
    let json = config
        .to_json_pretty()
        .ok_or("Failed to serialize JSON config")?;
    crate::fs_util::replace_file(&dir.join(CONFIG_FILE), json.as_bytes())
        .map_err(|_| "Failed to write config.json")
}

const WAYPOINTS_FILE: &str = "waypoints.json";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WaypointEntry {
    pub id: u32,
    pub name: String,
    pub pos: [f32; 3],
    pub yaw: Option<f32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneEntry {
    pub id: u32,
    pub name: String,
    pub player_wp_id: Option<u32>,
    pub partner_wp_id: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WaypointStore {
    pub waypoints: Vec<WaypointEntry>,
    pub scenes: Vec<SceneEntry>,
    pub next_waypoint_id: u32,
    pub next_scene_id: u32,
}

impl WaypointStore {
    pub fn normalized(mut self) -> Self {
        let max_wp = self.waypoints.iter().map(|w| w.id).max().unwrap_or(0);
        let max_sc = self.scenes.iter().map(|s| s.id).max().unwrap_or(0);
        self.next_waypoint_id = self.next_waypoint_id.max(max_wp.saturating_add(1)).max(1);
        self.next_scene_id = self.next_scene_id.max(max_sc.saturating_add(1)).max(1);
        self
    }
}

pub fn load_waypoints(data_dir: Option<&Path>) -> WaypointStore {
    let Some(dir) = data_dir else {
        return WaypointStore::default().normalized();
    };
    let path = dir.join(WAYPOINTS_FILE);
    if let Ok(text) = fs::read_to_string(path)
        && let Ok(parsed) = serde_json::from_str::<WaypointStore>(&text)
    {
        return parsed.normalized();
    }
    WaypointStore::default().normalized()
}

pub fn save_waypoints(data_dir: Option<&Path>, store: &WaypointStore) -> Result<(), &'static str> {
    let dir = data_dir.ok_or("Config directory unavailable")?;
    let json =
        serde_json::to_string_pretty(store).map_err(|_| "Failed to serialize waypoints.json")?;
    crate::fs_util::replace_file(&dir.join(WAYPOINTS_FILE), json.as_bytes())
        .map_err(|_| "Failed to write waypoints.json")
}

fn sanitize_f32(value: f32, default: f32, min: f32, max: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        default
    }
}

#[cfg(test)]
mod tests {
    use super::{
        CheatSettings, DEFAULT_TOGGLE_KEY, DisplaySettings, FlashlightMode, MAX_CAMERA_AXIS_OFFSET,
        MAX_CAMERA_DISTANCE_OFFSET, MAX_FONT_SIZE, MAX_FOV_MULTIPLIER, MAX_FREECAM_SPEED,
        MAX_GAME_RANK, MAX_SCALE, MAX_SPEED, MAX_WEAPON_RATE, MIN_CAMERA_AXIS_OFFSET,
        MIN_FONT_SIZE, MIN_FOV_OFFSET, MIN_FREECAM_SENSITIVITY, MIN_SCALE, MIN_SPEED,
        MIN_WEAPON_RATE, TrainerConfig, load_config, save_config,
    };
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn body_shape_profiles_round_trip_by_character_and_clamp_multipliers() {
        use super::{BodyShape, BodyShapeCharacter};

        let config = TrainerConfig::from_json_str(
            r#"{
                "cheats": {"body_shapes": {
                    "leon": {"sliders":{"head_size":1.1}},
                    "ada": {"sliders":{"hip_width":4.0}, "bones":{"L_Hand":[0.1,1.1,1.0]}},
                    "wesker": {"keep_children_size":false}
                }}
            }"#,
        )
        .unwrap();
        let shapes = &config.cheats.body_shapes;
        assert_eq!(shapes.get(BodyShapeCharacter::Leon).scale("head_size"), 1.1);
        assert_eq!(shapes.get(BodyShapeCharacter::Ada).scale("head_size"), 1.0);
        assert_eq!(
            shapes.get(BodyShapeCharacter::Ashley).as_ref(),
            &BodyShape::default()
        );
        assert_eq!(
            shapes.get(BodyShapeCharacter::Ada).scale("hip_width"),
            super::BODY_SHAPE_MAX
        );
        assert_eq!(
            shapes.get(BodyShapeCharacter::Ada).bones["L_Hand"],
            [0.2, 1.1, 1.0]
        );
        assert!(!shapes.get(BodyShapeCharacter::Wesker).keep_children_size);
        assert_eq!(
            TrainerConfig::from_json_str(&config.to_json_pretty().unwrap()),
            Some(config)
        );
    }

    #[test]
    fn retired_experiment_fields_do_not_reset_saved_settings() {
        let config = TrainerConfig::from_json_str(
            r#"{"display":{"debug_log_facade":false,"glam_math":false,"use_egui_plot":false,"debug_log_level":5},"cheats":{"god_mode":true}}"#,
        )
        .unwrap();
        assert_eq!(config.display.debug_log_level, 5);
        assert!(config.cheats.god_mode);
        let saved = config.to_json_pretty().unwrap();
        assert!(!saved.contains("debug_log_facade"));
        assert!(!saved.contains("glam_math"));
        assert!(!saved.contains("use_egui_plot"));
    }

    #[test]
    fn terrain_support_is_session_only_and_keeps_updates_active() {
        let cheats = CheatSettings {
            terrain_support: true,
            terrain_support_visualize: true,
            ..CheatSettings::default()
        };
        assert!(cheats.any_enabled());
        let saved = serde_json::to_string(&cheats).unwrap();
        assert!(!saved.contains("terrain_support"));
        let restored: CheatSettings = serde_json::from_str(&saved).unwrap();
        assert!(!restored.terrain_support);
        assert!(!restored.terrain_support_visualize);
    }

    #[test]
    fn retired_windows_cue_loads_silently_without_resetting_other_settings() {
        use crate::sound::{HotkeyCue, MenuSound};

        let config = TrainerConfig::from_json_str(
            r#"{"display":{"hotkey_sound":true,"hotkey_sound_on":"Windows","hotkey_sound_off":{"Game":"Close"}},"cheats":{"god_mode":true}}"#,
        )
        .unwrap();
        assert!(config.display.hotkey_sound);
        assert_eq!(config.display.hotkey_sound_on, HotkeyCue::Silent);
        assert_eq!(
            config.display.hotkey_sound_off,
            HotkeyCue::Game(MenuSound::Close)
        );
        assert!(config.cheats.god_mode);
        assert!(
            !serde_json::to_string(&config)
                .unwrap()
                .contains("\"Windows\"")
        );
    }

    #[test]
    fn old_rifle_settings_do_not_enable_the_center_marker() {
        let config: TrainerConfig = serde_json::from_str(
            r#"{"display":{},"cheats":{"third_person_rifle_aim":true,"rifle_reticle":"ring"}}"#,
        )
        .unwrap();
        assert!(config.cheats.third_person_rifle_aim);
        assert_eq!(config.cheats.laser_mode, super::LaserMode::Muzzle);
        assert_eq!(config.cheats.laser_color, [255, 24, 16]);
        assert!(!config.cheats.laser_rainbow);
        assert_eq!(config.display.center_marker, super::CenterMarker::Off);
        let saved = serde_json::to_string(&config).unwrap();
        assert!(!saved.contains("rifle_reticle"));
    }

    #[test]
    fn json_config_round_trip_and_clamping() {
        let cfg = TrainerConfig {
            display: DisplaySettings {
                theme: super::UiTheme::Dark,
                center_marker: super::CenterMarker::Ring,
                language: "en".to_owned(),
                scale: 1.5,
                font_size: 18.0,
                idle_opacity: 0.5,
                cursor_scale: 1.75,
                toggle_key: 0x78,
                free_cam_toggle_key: 0x74,
                free_cam_lock_key: 0x75,
                hide_player_key: 0x76,
                stealth_key: 0x77,
                freeze_partner_key: 0x79,
                freeze_player_anim_key: 0x7A,
                freeze_all_chars_key: 0x7B,
                noclip_key: 0x2D,
                blink_key: 0x24,
                restore_health_key: super::UNBOUND_HOTKEY,
                freeze_enemies_key: super::UNBOUND_HOTKEY,
                quick_save_key: super::UNBOUND_HOTKEY,
                hotkey_notifications: false,
                hotkey_sound: true,
                hotkey_sound_on: crate::sound::HotkeyCue::Game(crate::sound::MenuSound::Cursor),
                hotkey_sound_off: crate::sound::HotkeyCue::Silent,
                hud_fps: true,
                hud_da: true,
                hud_dps: false,
                hud_radar: true,
                hud_corner: super::HudCorner::BottomLeft,
                radar_range: 55.0,
                radar_orientation: super::RadarOrientation::NorthUp,
                font_preset: super::FontPreset::YaHei,
                custom_font_path: "custom.ttf".to_string(),
                perf_chart_mode: super::PerfChartMode::FrameTimeMs,
                debug_log_level: 5,
                debug_rpc_enabled: true,
                pack_library_dir: "D:/RE4R_Packs_v2".to_string(),
                pack_library_favorites: vec!["D:/RE4R_Packs_v2".to_string()],
            },
            cheats: CheatSettings {
                keep_health_full: true,
                god_mode: true,
                move_speed: 2.25,
                infinite_ammo: true,
                no_recoil: true,
                fit_crosshair: true,
                full_auto: true,
                fire_rate: 2.5,
                reload_speed: 3.0,
                infinite_durability: true,
                infinite_items: true,
                infinite_vest: false,
                game_speed: 1.5,
                freeze_game_clock: true,
                lock_save_count_zero: true,
                lock_game_rank: true,
                target_game_rank: 7,
                auto_save_on_pro: true,
                auto_skip_cutscenes: true,
                flashlight: FlashlightMode::ForceOn,
                hide_ui: true,
                blackout_pause_menu: true,
                hide_player_model: true,
                hide_partner_model: true,
                stealth_mode: true,
                partner_god_mode: true,
                one_hit_kill: true,
                enemy_esp: true,
                esp_max_distance: 80.0,
                fov_multiplier: 1.25,
                fov_offset: 8.0,
                camera_distance_offset: 0.75,
                camera_offset: [0.25, -0.1, 0.4],
                free_cam_speed: 12.0,
                free_cam_sensitivity: 0.45,
                free_cam_freeze_player: true,
                manual_exposure: true,
                exposure_ev: 1.5,
                tone_contrast: 1.2,
                disable_vignette: true,
                vignette_brightness: 0.35,
                flashlight_intensity: 3.0,
                flashlight_range: 2.5,
                flashlight_cone: 65.0,
                flashlight_tint_enabled: true,
                flashlight_color: [1.0, 0.9, 0.75],
                player_backlight_disable: true,
                player_backlight_intensity: 0.5,
                player_backlight_tint_enabled: true,
                player_backlight_color: [0.8, 0.9, 1.0],
                sun_intensity: 1.8,
                sun_tint_enabled: true,
                sun_color: [0.95, 0.85, 0.7],
                shadow_coarseness: 1.5,
                lighting_distance: 2.0,
                lantern_style: super::LanternStyle::FullMoon,
                item_esp: true,
                item_esp_max_distance: 45.0,
                aim_fov_offset: -5.0,
                aim_camera_distance_offset: 0.3,
                aim_camera_offset: [0.1, 0.05, -0.2],
                camera_always_same: false,
                third_person_rifle_aim: true,
                laser_beam: true,
                laser_mode: super::LaserMode::PureScope,
                laser_color: [32, 192, 255],
                laser_rainbow: true,
                player_scale: 1.2,
                partner_scale: 0.9,
                partner_speed: 1.5,
                partner_ignore_enemies: true,
                partner_never_dirty: true,
                partner_wet_override: true,
                partner_wet_value: 0.35,
                freeze_partner_position: false,
                freeze_partner_animation: false,
                player_run_speed: 1.4,
                player_walk_speed: 1.1,
                hide_holstered_weapons: true,
                player_never_dirty: true,
                player_wet_override: true,
                player_wet_value: 0.5,
                player_mayhem: false,
                enemy_speed: 0.7,
                enemy_scale: 1.25,
                enemy_hp_multiplier: 0.5,
                enemy_invisible: false,
                enemy_kind_filter: Some(200_000),
                ..CheatSettings::default()
            },
            motion_favorites: vec![super::MotionFavorite {
                is_face: false,
                bank_id: 1001,
                motion_id: 500,
                name: "kick".to_string(),
            }],
        };
        let json = cfg.to_json_pretty().expect("serialize");
        assert_eq!(TrainerConfig::from_json_str(&json), Some(cfg));

        let partial = r#"{"display":{"scale":9.0,"font_size":4.0,"toggle_key":113,"free_cam_toggle_key":113,"free_cam_lock_key":116},"cheats":{"god_mode":true,"move_speed":99.0,"fire_rate":999.0,"reload_speed":0.1,"game_speed":0.01,"target_game_rank":99,"fov_multiplier":9.0,"fov_offset":-99.0,"camera_distance_offset":99.0,"camera_offset":[9.0,-9.0,0.5],"free_cam_speed":999.0,"free_cam_sensitivity":0.01}}"#;
        let loaded = TrainerConfig::from_json_str(partial).expect("parse partial");
        assert_eq!(loaded.display.scale, MAX_SCALE);
        assert_eq!(loaded.display.font_size, MIN_FONT_SIZE);
        assert_eq!(loaded.display.toggle_key, 113);
        assert_eq!(loaded.display.free_cam_toggle_key, super::UNBOUND_HOTKEY);
        assert_eq!(loaded.display.free_cam_lock_key, 116);
        assert!(loaded.display.hotkey_notifications);
        assert!(!loaded.display.hotkey_sound);
        assert!(loaded.cheats.god_mode);
        assert!(!loaded.cheats.keep_health_full);
        assert_eq!(loaded.cheats.move_speed, MAX_SPEED);
        assert_eq!(loaded.cheats.fire_rate, MAX_WEAPON_RATE);
        assert_eq!(loaded.cheats.reload_speed, MIN_WEAPON_RATE);
        assert_eq!(loaded.cheats.game_speed, MIN_SPEED);
        assert_eq!(loaded.cheats.target_game_rank, MAX_GAME_RANK);
        assert_eq!(loaded.cheats.fov_multiplier, MAX_FOV_MULTIPLIER);
        assert_eq!(loaded.cheats.fov_offset, MIN_FOV_OFFSET);
        assert_eq!(
            loaded.cheats.camera_distance_offset,
            MAX_CAMERA_DISTANCE_OFFSET
        );
        assert_eq!(
            loaded.cheats.camera_offset,
            [MAX_CAMERA_AXIS_OFFSET, MIN_CAMERA_AXIS_OFFSET, 0.5]
        );
        assert_eq!(loaded.cheats.free_cam_speed, MAX_FREECAM_SPEED);
        assert_eq!(loaded.cheats.free_cam_sensitivity, MIN_FREECAM_SENSITIVITY);
    }

    #[test]
    fn default_config_disables_all_cheats_and_saves_to_disk() {
        let defaults = TrainerConfig::default();
        assert!(!defaults.cheats.any_enabled());

        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let temp_dir = std::env::temp_dir().join(format!("rustic-trainer-test-{stamp}"));
        fs::create_dir_all(&temp_dir).expect("mkdir");
        fs::write(temp_dir.join("display.txt"), "1 0.1 40.0\n").expect("legacy txt");

        let migrated = load_config(Some(&temp_dir));
        assert_eq!(migrated.display.scale, MIN_SCALE);
        assert_eq!(migrated.display.font_size, MAX_FONT_SIZE);
        assert!(!migrated.cheats.any_enabled());

        let active = TrainerConfig {
            display: DisplaySettings {
                scale: 1.25,
                font_size: 16.0,
                idle_opacity: 0.4,
                toggle_key: DEFAULT_TOGGLE_KEY,
                ..DisplaySettings::default()
            },
            cheats: CheatSettings {
                god_mode: true,
                ..CheatSettings::default()
            },
            motion_favorites: Vec::new(),
        };
        save_config(Some(&temp_dir), active.clone()).expect("save active");
        assert_eq!(load_config(Some(&temp_dir)), active);

        save_config(Some(&temp_dir), TrainerConfig::default()).expect("save reset");
        assert_eq!(load_config(Some(&temp_dir)), TrainerConfig::default());

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn waypoint_store_persists_and_normalizes_next_ids() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let temp_dir = std::env::temp_dir().join(format!("rustic-trainer-wp-test-{stamp}"));
        fs::create_dir_all(&temp_dir).expect("create temp dir");

        let store = super::WaypointStore {
            waypoints: vec![
                super::WaypointEntry {
                    id: 3,
                    name: "Village Square".into(),
                    pos: [1.0, 2.5, -4.0],
                    yaw: Some(1.57),
                },
                super::WaypointEntry {
                    id: 7,
                    name: "Church".into(),
                    pos: [10.0, 0.0, 20.0],
                    yaw: None,
                },
            ],
            scenes: vec![super::SceneEntry {
                id: 5,
                name: "Duo Shot".into(),
                player_wp_id: Some(3),
                partner_wp_id: Some(7),
            }],
            next_waypoint_id: 1,
            next_scene_id: 1,
        };
        super::save_waypoints(Some(&temp_dir), &store).expect("save waypoints");
        let loaded = super::load_waypoints(Some(&temp_dir));
        assert_eq!(loaded.waypoints, store.waypoints);
        assert_eq!(loaded.scenes, store.scenes);
        assert_eq!(loaded.next_waypoint_id, 8);
        assert_eq!(loaded.next_scene_id, 6);

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
