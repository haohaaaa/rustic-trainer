use std::ffi::CStr;
use std::time::Instant;

use crate::Snapshot;
use crate::abi::{Api, Field, Method, Object, Vec3};
use crate::config::{
    CheatSettings, DEFAULT_BACKLIGHT_INTENSITY, DEFAULT_FLASHLIGHT_INTENSITY,
    DEFAULT_FLASHLIGHT_RANGE, DEFAULT_LIGHTING_DISTANCE, DEFAULT_SHADOW_COARSENESS,
    DEFAULT_SUN_INTENSITY, DEFAULT_TONE_CONTRAST, DEFAULT_VIGNETTE_BRIGHTNESS,
};

use super::camera::{CameraTargets, quat_from_yxz};
use super::world::{ConvenienceTargets, ProgressionTargets};
use super::{
    ActionRequests, CAMERA_SYSTEM, CHAINSAW_FLASHLIGHT, CHAINSAW_PLAYER_LIGHT_CONTROLLER, Game,
    GameState, PROJECTION_SPOT_LIGHT_LIST, SYSTEM_ARRAY, VIA_COMPONENT, VIA_COMPONENT_ARRAY,
    VIA_DIRECTIONAL_LIGHT, VIA_GAME_OBJECT, VIA_IES_LIGHT, VIA_LIGHT, VIA_POINT_LIGHT,
    VIA_PROJECTION_SPOT_LIGHT, VIA_SCENE, VIA_SCENE_MANAGER, VIA_SPOT_LIGHT, VIA_TONE_MAPPING,
};

pub const MAX_STUDIO_LIGHTS: usize = 12;
pub const MAX_DEBUG_LIGHTS: usize = 24;

pub const DEBUG_LIGHT_TAG_SCENE: u8 = 0;
pub const DEBUG_LIGHT_TAG_FLASHLIGHT: u8 = 1;
pub const DEBUG_LIGHT_TAG_BACKLIGHT: u8 = 2;
pub const DEBUG_LIGHT_TAG_STUDIO: u8 = 3;
pub const DEBUG_LIGHT_TAG_PLAYER_TREE: u8 = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DebugLightStats {
    pub total_scene_lights: u16,
    pub flashlight_ctrls: u16,
    pub plc_ctrls: u16,
    pub matched_flashlight: u16,
    pub matched_backlight: u16,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DebugLightEntry {
    pub pos: [f32; 3],
    pub enabled: bool,
    pub intensity: f32,
    pub radius: f32,
    pub cone: f32,
    pub tag: u8,
    pub type_len: u8,
    pub type_buf: [u8; 28],
}

impl Default for DebugLightEntry {
    fn default() -> Self {
        Self {
            pos: [0.0; 3],
            enabled: false,
            intensity: 0.0,
            radius: 0.0,
            cone: 0.0,
            tag: 0,
            type_len: 0,
            type_buf: [0; 28],
        }
    }
}

impl DebugLightEntry {
    pub fn from_type_str(
        type_str: &str,
        pos: [f32; 3],
        enabled: bool,
        intensity: f32,
        radius: f32,
        cone: f32,
        tag: u8,
    ) -> Self {
        let mut buf = [0u8; 28];
        let bytes = type_str.as_bytes();
        let len = bytes.len().min(buf.len());
        buf[..len].copy_from_slice(&bytes[..len]);
        Self {
            pos,
            enabled,
            intensity,
            radius,
            cone,
            tag,
            type_len: len as u8,
            type_buf: buf,
        }
    }

    pub fn type_label(&self) -> &str {
        std::str::from_utf8(&self.type_buf[..usize::from(self.type_len)]).unwrap_or("Light")
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StudioLightKind {
    #[default]
    Point,
    Spot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StudioLightOrigin {
    Camera,
    Player,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StudioLightConfig {
    pub id: u32,
    pub kind: StudioLightKind,
    pub enabled: bool,
    pub pos: [f32; 3],
    pub rot: [f32; 4],
    pub color: [f32; 3],
    pub intensity: f32,
    pub radius: f32,
    pub cone: f32,
    pub shadow: bool,
}

impl Default for StudioLightConfig {
    fn default() -> Self {
        Self {
            id: 0,
            kind: StudioLightKind::Point,
            enabled: true,
            pos: [0.0, 0.0, 0.0],
            rot: [0.0, 0.0, 0.0, 1.0],
            color: [1.0, 0.96, 0.9],
            intensity: 30.0,
            radius: 12.0,
            cone: 65.0,
            shadow: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StudioLightAction {
    Spawn {
        kind: StudioLightKind,
        origin: StudioLightOrigin,
    },
    Update(StudioLightConfig),
    MoveTo {
        id: u32,
        origin: StudioLightOrigin,
    },
    Remove(u32),
    ClearAll,
}

pub(super) struct LiveStudioLight {
    pub(super) config: StudioLightConfig,
    pub(super) game_object: Object,
    pub(super) light_component: Object,
}

// SAFETY: `LiveStudioLight` handles are created, mutated, and destroyed exclusively on the
// RE Engine game thread inside `Game::tick`, and cleared whenever the active `via.Scene` changes.
unsafe impl Send for LiveStudioLight {}

pub(super) struct LightingTargets {
    pub(super) tm_get_ev: Option<Method>,
    pub(super) tm_set_ev: Option<Method>,
    pub(super) tm_get_auto_exposure: Option<Method>,
    pub(super) tm_set_auto_exposure: Option<Method>,
    pub(super) tm_get_contrast: Option<Method>,
    pub(super) tm_set_contrast: Option<Method>,
    pub(super) tm_get_vignetting: Option<Method>,
    pub(super) tm_set_vignetting: Option<Method>,
    pub(super) tm_get_vignetting_brightness: Option<Method>,
    pub(super) tm_set_vignetting_brightness: Option<Method>,
    pub(super) light_get_enabled: Option<Method>,
    pub(super) light_set_enabled: Option<Method>,
    pub(super) light_get_intensity: Option<Method>,
    pub(super) light_set_intensity: Option<Method>,
    pub(super) light_get_color: Option<Method>,
    pub(super) light_set_color: Option<Method>,
    pub(super) point_set_radius: Option<Method>,
    pub(super) point_get_ref_range: Option<Method>,
    pub(super) point_set_ref_range: Option<Method>,
    pub(super) point_set_shadow: Option<Method>,
    pub(super) dir_get_shadow_bias: Option<Method>,
    pub(super) dir_set_shadow_bias: Option<Method>,
    pub(super) dir_get_shadow_depth_bias: Option<Method>,
    pub(super) dir_set_shadow_depth_bias: Option<Method>,
    pub(super) dir_get_shadow_distance: Option<Method>,
    pub(super) dir_set_shadow_distance: Option<Method>,
    pub(super) spot_get_radius: Option<Method>,
    pub(super) spot_set_radius: Option<Method>,
    pub(super) spot_get_ref_range: Option<Method>,
    pub(super) spot_set_ref_range: Option<Method>,
    pub(super) spot_get_cone: Option<Method>,
    pub(super) spot_set_cone: Option<Method>,
    pub(super) spot_set_shadow: Option<Method>,
    pub(super) ies_get_radius: Option<Method>,
    pub(super) ies_set_radius: Option<Method>,
    pub(super) ies_get_ref_range: Option<Method>,
    pub(super) ies_set_ref_range: Option<Method>,
    pub(super) ies_get_cone: Option<Method>,
    pub(super) ies_set_cone: Option<Method>,
    pub(super) get_current_scene: Option<Method>,
    pub(super) scene_find_components: Option<Method>,
    pub(super) comp_array_get: Option<Method>,
    pub(super) go_create: Option<Method>,
    pub(super) go_create_component: Option<Method>,
    pub(super) go_destroy: Option<Method>,
    pub(super) plc_ref_light_field: Option<Field>,
    pub(super) plc_additional_light_field: Option<Field>,
    pub(super) proj_spot_list_count: Option<Method>,
    pub(super) proj_spot_list_item: Option<Method>,
    pub(super) comp_get_game_object: Option<Method>,
}

impl LightingTargets {
    pub(super) fn resolve(api: Api) -> Self {
        let opt = |ty: &'static CStr,
                   primary: &'static CStr,
                   fallback: &'static CStr,
                   ret: &'static CStr,
                   argc: u32| {
            api.method(ty, primary, ret, argc)
                .or_else(|_| api.method(ty, fallback, ret, argc))
                .ok()
        };
        Self {
            tm_get_ev: api
                .method(VIA_TONE_MAPPING, c"get_EV", c"System.Single", 0)
                .ok(),
            tm_set_ev: opt(
                VIA_TONE_MAPPING,
                c"set_EV(System.Single)",
                c"set_EV",
                c"System.Void",
                1,
            ),
            tm_get_auto_exposure: api
                .method(
                    VIA_TONE_MAPPING,
                    c"get_AutoExposure",
                    c"via.render.ToneMapping.AutoExposure",
                    0,
                )
                .ok(),
            tm_set_auto_exposure: opt(
                VIA_TONE_MAPPING,
                c"set_AutoExposure(via.render.ToneMapping.AutoExposure)",
                c"set_AutoExposure",
                c"System.Void",
                1,
            ),
            tm_get_contrast: api
                .method(VIA_TONE_MAPPING, c"get_Contrast", c"System.Single", 0)
                .ok(),
            tm_set_contrast: opt(
                VIA_TONE_MAPPING,
                c"set_Contrast(System.Single)",
                c"set_Contrast",
                c"System.Void",
                1,
            ),
            tm_get_vignetting: api
                .method(
                    VIA_TONE_MAPPING,
                    c"getVignetting",
                    c"via.render.ToneMapping.Vignetting",
                    0,
                )
                .or_else(|_| {
                    api.method(
                        VIA_TONE_MAPPING,
                        c"get_Vignetting",
                        c"via.render.ToneMapping.Vignetting",
                        0,
                    )
                })
                .ok(),
            tm_set_vignetting: api
                .method(
                    VIA_TONE_MAPPING,
                    c"setVignetting(via.render.ToneMapping.Vignetting)",
                    c"System.Void",
                    1,
                )
                .or_else(|_| api.method(VIA_TONE_MAPPING, c"setVignetting", c"System.Void", 1))
                .or_else(|_| {
                    api.method(
                        VIA_TONE_MAPPING,
                        c"set_Vignetting(via.render.ToneMapping.Vignetting)",
                        c"System.Void",
                        1,
                    )
                })
                .or_else(|_| api.method(VIA_TONE_MAPPING, c"set_Vignetting", c"System.Void", 1))
                .ok(),
            tm_get_vignetting_brightness: api
                .method(
                    VIA_TONE_MAPPING,
                    c"get_VignettingBrightness",
                    c"System.Single",
                    0,
                )
                .or_else(|_| {
                    api.method(
                        VIA_TONE_MAPPING,
                        c"getVignettingBrightness",
                        c"System.Single",
                        0,
                    )
                })
                .ok(),
            tm_set_vignetting_brightness: api
                .method(
                    VIA_TONE_MAPPING,
                    c"set_VignettingBrightness(System.Single)",
                    c"System.Void",
                    1,
                )
                .or_else(|_| {
                    api.method(
                        VIA_TONE_MAPPING,
                        c"set_VignettingBrightness",
                        c"System.Void",
                        1,
                    )
                })
                .or_else(|_| {
                    api.method(
                        VIA_TONE_MAPPING,
                        c"setVignettingBrightness",
                        c"System.Void",
                        1,
                    )
                })
                .ok(),
            light_get_enabled: api
                .method(VIA_LIGHT, c"get_Enabled", c"System.Boolean", 0)
                .ok(),
            light_set_enabled: opt(
                VIA_LIGHT,
                c"set_Enabled(System.Boolean)",
                c"set_Enabled",
                c"System.Void",
                1,
            ),
            light_get_intensity: api
                .method(VIA_LIGHT, c"get_Intensity", c"System.Single", 0)
                .ok(),
            light_set_intensity: opt(
                VIA_LIGHT,
                c"set_Intensity(System.Single)",
                c"set_Intensity",
                c"System.Void",
                1,
            ),
            light_get_color: api.method(VIA_LIGHT, c"get_Color", c"via.vec3", 0).ok(),
            light_set_color: opt(
                VIA_LIGHT,
                c"set_Color(via.vec3)",
                c"set_Color",
                c"System.Void",
                1,
            ),
            point_set_radius: opt(
                VIA_POINT_LIGHT,
                c"set_Radius(System.Single)",
                c"set_Radius",
                c"System.Void",
                1,
            ),
            point_get_ref_range: api
                .method(
                    VIA_POINT_LIGHT,
                    c"get_ReferenceEffectiveRange",
                    c"System.Single",
                    0,
                )
                .ok(),
            point_set_ref_range: opt(
                VIA_POINT_LIGHT,
                c"set_ReferenceEffectiveRange(System.Single)",
                c"set_ReferenceEffectiveRange",
                c"System.Void",
                1,
            ),
            point_set_shadow: opt(
                VIA_POINT_LIGHT,
                c"set_ShadowEnable(System.Boolean)",
                c"set_ShadowEnable",
                c"System.Void",
                1,
            ),
            dir_get_shadow_bias: api
                .method(
                    VIA_DIRECTIONAL_LIGHT,
                    c"get_ShadowBias",
                    c"System.Single",
                    0,
                )
                .ok(),
            dir_set_shadow_bias: opt(
                VIA_DIRECTIONAL_LIGHT,
                c"set_ShadowBias(System.Single)",
                c"set_ShadowBias",
                c"System.Void",
                1,
            ),
            dir_get_shadow_depth_bias: api
                .method(
                    VIA_DIRECTIONAL_LIGHT,
                    c"get_ShadowDepthBias",
                    c"System.Single",
                    0,
                )
                .ok(),
            dir_set_shadow_depth_bias: opt(
                VIA_DIRECTIONAL_LIGHT,
                c"set_ShadowDepthBias(System.Single)",
                c"set_ShadowDepthBias",
                c"System.Void",
                1,
            ),
            dir_get_shadow_distance: api
                .method(
                    VIA_DIRECTIONAL_LIGHT,
                    c"get_ShadowDistance",
                    c"System.Single",
                    0,
                )
                .ok(),
            dir_set_shadow_distance: opt(
                VIA_DIRECTIONAL_LIGHT,
                c"set_ShadowDistance(System.Single)",
                c"set_ShadowDistance",
                c"System.Void",
                1,
            ),
            spot_get_radius: api
                .method(VIA_SPOT_LIGHT, c"get_Radius", c"System.Single", 0)
                .ok(),
            spot_set_radius: opt(
                VIA_SPOT_LIGHT,
                c"set_Radius(System.Single)",
                c"set_Radius",
                c"System.Void",
                1,
            ),
            spot_get_ref_range: api
                .method(
                    VIA_SPOT_LIGHT,
                    c"get_ReferenceEffectiveRange",
                    c"System.Single",
                    0,
                )
                .ok(),
            spot_set_ref_range: opt(
                VIA_SPOT_LIGHT,
                c"set_ReferenceEffectiveRange(System.Single)",
                c"set_ReferenceEffectiveRange",
                c"System.Void",
                1,
            ),
            spot_get_cone: api
                .method(VIA_SPOT_LIGHT, c"get_Cone", c"System.Single", 0)
                .ok(),
            spot_set_cone: opt(
                VIA_SPOT_LIGHT,
                c"set_Cone(System.Single)",
                c"set_Cone",
                c"System.Void",
                1,
            ),
            spot_set_shadow: opt(
                VIA_SPOT_LIGHT,
                c"set_ShadowEnable(System.Boolean)",
                c"set_ShadowEnable",
                c"System.Void",
                1,
            ),
            ies_get_radius: api
                .method(VIA_IES_LIGHT, c"get_Radius", c"System.Single", 0)
                .ok(),
            ies_set_radius: opt(
                VIA_IES_LIGHT,
                c"set_Radius(System.Single)",
                c"set_Radius",
                c"System.Void",
                1,
            ),
            ies_get_ref_range: api
                .method(
                    VIA_IES_LIGHT,
                    c"get_ReferenceEffectiveRange",
                    c"System.Single",
                    0,
                )
                .ok(),
            ies_set_ref_range: opt(
                VIA_IES_LIGHT,
                c"set_ReferenceEffectiveRange(System.Single)",
                c"set_ReferenceEffectiveRange",
                c"System.Void",
                1,
            ),
            ies_get_cone: api
                .method(VIA_IES_LIGHT, c"get_Cone", c"System.Single", 0)
                .ok(),
            ies_set_cone: opt(
                VIA_IES_LIGHT,
                c"set_Cone(System.Single)",
                c"set_Cone",
                c"System.Void",
                1,
            ),
            get_current_scene: api
                .static_method(VIA_SCENE_MANAGER, c"get_CurrentScene", VIA_SCENE, 0)
                .ok(),
            scene_find_components: opt(
                VIA_SCENE,
                c"findComponents(System.Type)",
                c"findComponents",
                VIA_COMPONENT_ARRAY,
                1,
            ),
            comp_array_get: api
                .method(VIA_COMPONENT_ARRAY, c"Get(System.Int32)", VIA_COMPONENT, 1)
                .or_else(|_| {
                    api.method(SYSTEM_ARRAY, c"GetValue(System.Int32)", c"System.Object", 1)
                })
                .ok(),
            go_create: api
                .static_method(
                    VIA_GAME_OBJECT,
                    c"create(System.String)",
                    VIA_GAME_OBJECT,
                    1,
                )
                .ok(),
            go_create_component: api
                .method(
                    VIA_GAME_OBJECT,
                    c"createComponent(System.Type)",
                    VIA_COMPONENT,
                    1,
                )
                .ok(),
            go_destroy: api
                .static_method(
                    VIA_GAME_OBJECT,
                    c"destroy(via.GameObject)",
                    c"System.Void",
                    1,
                )
                .ok(),
            plc_ref_light_field: api.field(
                CHAINSAW_PLAYER_LIGHT_CONTROLLER,
                c"_RefLight",
                VIA_LIGHT,
            ),
            plc_additional_light_field: api.field(
                CHAINSAW_PLAYER_LIGHT_CONTROLLER,
                c"_AdditionalLight",
                PROJECTION_SPOT_LIGHT_LIST,
            ),
            proj_spot_list_count: api
                .method(PROJECTION_SPOT_LIGHT_LIST, c"get_Count", c"System.Int32", 0)
                .ok(),
            proj_spot_list_item: api
                .method(
                    PROJECTION_SPOT_LIGHT_LIST,
                    c"get_Item",
                    VIA_PROJECTION_SPOT_LIGHT,
                    1,
                )
                .ok(),
            comp_get_game_object: api
                .method(VIA_COMPONENT, c"get_GameObject", VIA_GAME_OBJECT, 0)
                .ok(),
        }
    }

    pub(super) fn tonemap_available(&self, convenience: &ConvenienceTargets) -> bool {
        convenience.get_main_camera.is_some()
            && convenience.go_get_component.is_some()
            && (self.tm_set_ev.is_some()
                || self.tm_set_contrast.is_some()
                || self.tm_set_vignetting.is_some()
                || self.tm_set_vignetting_brightness.is_some())
    }

    pub(super) fn flashlight_available(&self, convenience: &ConvenienceTargets) -> bool {
        convenience.char_body_game_object.is_some()
            && convenience.go_get_component.is_some()
            && self.light_set_intensity.is_some()
    }

    pub(super) fn scene_available(&self, progression: &ProgressionTargets) -> bool {
        self.get_current_scene.is_some()
            && self.scene_find_components.is_some()
            && progression.array_get_length.is_some()
            && self.comp_array_get.is_some()
            && self.light_set_enabled.is_some()
            && self.light_set_intensity.is_some()
    }

    pub(super) fn studio_available(
        &self,
        convenience: &ConvenienceTargets,
        camera: &CameraTargets,
    ) -> bool {
        self.go_create.is_some()
            && self.go_create_component.is_some()
            && self.go_destroy.is_some()
            && camera.go_get_transform.is_some()
            && convenience.transform_set_position.is_some()
            && self.light_set_intensity.is_some()
            && self.light_set_color.is_some()
    }
}

impl Game {
    pub(super) fn process_lighting(
        &self,
        api: Api,
        state: &mut GameState,
        player: Option<Object>,
        settings: &CheatSettings,
        actions: &ActionRequests,
        snapshot: &mut Snapshot,
    ) {
        let current_scene = self
            .lighting
            .get_current_scene
            .and_then(|m| api.static_object(m));
        let scene_addr = current_scene.map_or(0, Object::addr);
        if scene_addr != state.last_scene_addr {
            state.last_scene_addr = scene_addr;
            state.tonemap_baselines.clear();
            state.flashlight_baselines.clear();
            state.backlight_baselines.clear();
            state.sun_baselines.clear();
            state.darkroom_baselines.clear();
            state.shadow_baselines.clear();
            state.light_dist_baselines.clear();
            state.sun_shadow_dist_baselines.clear();
            state.studio_lights.clear();
            state.last_scene_light_scan = None;
        }

        self.apply_tonemap_lighting(api, state, settings);
        let flashlight_addrs =
            self.apply_player_lights(api, state, current_scene, player, settings);
        self.process_studio_lights(api, state, player, actions.studio_light, snapshot);
        if let Some(scene) = current_scene {
            self.apply_scene_lighting(api, state, scene, settings, &flashlight_addrs);
        }
        if settings.light_debug_overlay || actions.dump_lights_to_log {
            self.populate_light_debug(
                api,
                state,
                current_scene,
                player,
                &flashlight_addrs,
                actions.dump_lights_to_log,
                snapshot,
            );
        }
    }

    pub fn reapply_player_lights_late(
        &self,
        api: Api,
        state: &mut GameState,
        settings: &CheatSettings,
    ) {
        if !api.game_thread_ready() {
            return;
        }
        let tonemap_active = settings.manual_exposure
            || (settings.tone_contrast - DEFAULT_TONE_CONTRAST).abs() > 0.01
            || settings.disable_vignette
            || (settings.vignette_brightness - DEFAULT_VIGNETTE_BRIGHTNESS).abs() > 0.01
            || !state.tonemap_baselines.is_empty();
        if tonemap_active {
            self.apply_tonemap_lighting(api, state, settings);
        }

        let needs_work = settings.flashlight_overrides_active()
            || settings.player_backlight_overrides_active()
            || !state.flashlight_baselines.is_empty()
            || !state.backlight_baselines.is_empty();
        if !needs_work {
            return;
        }
        let current_scene = self
            .lighting
            .get_current_scene
            .and_then(|m| api.static_object(m));
        let player = self.player(api);
        let _ = self.apply_player_lights(api, state, current_scene, player, settings);
    }

    pub(super) fn apply_tonemap_lighting(
        &self,
        api: Api,
        state: &mut GameState,
        settings: &CheatSettings,
    ) {
        let want_exposure = settings.manual_exposure;
        let want_contrast = (settings.tone_contrast - DEFAULT_TONE_CONTRAST).abs() > 0.01;
        let want_disable_vig = settings.disable_vignette;
        let want_vig_bright = !settings.disable_vignette
            && (settings.vignette_brightness - DEFAULT_VIGNETTE_BRIGHTNESS).abs() > 0.01;
        let any_active = want_exposure || want_contrast || want_disable_vig || want_vig_bright;
        if !any_active && state.tonemap_baselines.is_empty() {
            return;
        }
        let (Some(get_cam), Some(get_comp), Some(cam_sys), Some(tm_ty)) = (
            self.convenience.get_main_camera,
            self.convenience.go_get_component,
            api.singleton(CAMERA_SYSTEM),
            api.runtime_type(VIA_TONE_MAPPING),
        ) else {
            return;
        };
        let Some(cam_go) = api.object(get_cam, cam_sys) else {
            return;
        };
        let Some(tm) = api.object_with_object(get_comp, cam_go, tm_ty) else {
            return;
        };
        let addr = tm.addr();

        let entry = state.tonemap_baselines.entry(addr).or_default();

        // 1. Exposure (only touch AutoExposure & EV while Manual EV is enabled; restore once when turned off)
        if want_exposure {
            entry.exposure.get_or_insert_with(|| {
                let ev = self
                    .lighting
                    .tm_get_ev
                    .and_then(|m| api.float(m, tm))
                    .unwrap_or(0.0);
                let ae = self
                    .lighting
                    .tm_get_auto_exposure
                    .and_then(|m| api.integer(m, tm))
                    .unwrap_or(0);
                (ev, ae)
            });
            if let Some(set_ae) = self.lighting.tm_set_auto_exposure {
                // via.render.ToneMapping.AutoExposure::Disable = 2
                let _ = api.set_integer(set_ae, tm, 2);
            }
            if let Some(set_ev) = self.lighting.tm_set_ev {
                let _ = api.set_float(set_ev, tm, settings.exposure_ev);
            }
        } else if let Some((orig_ev, orig_auto_exp)) = entry.exposure.take() {
            if let Some(set_ae) = self.lighting.tm_set_auto_exposure {
                let _ = api.set_integer(set_ae, tm, orig_auto_exp);
            }
            if let Some(set_ev) = self.lighting.tm_set_ev {
                let _ = api.set_float(set_ev, tm, orig_ev);
            }
        }

        // 2. Contrast (independent of exposure and vignette)
        if want_contrast {
            entry.contrast.get_or_insert_with(|| {
                self.lighting
                    .tm_get_contrast
                    .and_then(|m| api.float(m, tm))
                    .unwrap_or(1.0)
            });
            if let Some(set_ct) = self.lighting.tm_set_contrast {
                let _ = api.set_float(set_ct, tm, settings.tone_contrast);
            }
        } else if let Some(orig_contrast) = entry.contrast.take()
            && let Some(set_ct) = self.lighting.tm_set_contrast
        {
            let _ = api.set_float(set_ct, tm, orig_contrast);
        }

        // 3. Disable Vignette (matches REFramework: only calls setVignetting(Disable) when enabled,
        //    and restores once when unchecked, never fighting other ToneMapping fields)
        if want_disable_vig {
            entry.vignetting.get_or_insert_with(|| {
                self.lighting
                    .tm_get_vignetting
                    .and_then(|m| api.integer(m, tm))
                    .unwrap_or(0)
            });
            if let Some(set_vg) = self.lighting.tm_set_vignetting {
                // via.render.ToneMapping.Vignetting::Disable = 2
                let _ = api.set_integer(set_vg, tm, 2);
            }
        } else if let Some(orig_vig) = entry.vignetting.take()
            && let Some(set_vg) = self.lighting.tm_set_vignetting
        {
            let _ = api.set_integer(set_vg, tm, orig_vig);
        }

        // 4. Vignette Brightness (matches REFramework: only calls set_VignettingBrightness when active,
        //    and restores once when returned to 0.0)
        if want_vig_bright {
            entry.vignetting_brightness.get_or_insert_with(|| {
                self.lighting
                    .tm_get_vignetting_brightness
                    .and_then(|m| api.float(m, tm))
                    .unwrap_or(0.0)
            });
            if let Some(set_vgb) = self.lighting.tm_set_vignetting_brightness {
                let _ = api.set_float(set_vgb, tm, settings.vignette_brightness);
            }
        } else if let Some(orig_vig_bright) = entry.vignetting_brightness.take()
            && let Some(set_vgb) = self.lighting.tm_set_vignetting_brightness
        {
            let _ = api.set_float(set_vgb, tm, orig_vig_bright);
        }

        if entry.is_empty() {
            state.tonemap_baselines.remove(&addr);
        }
    }

    pub(super) fn collect_plc_lights(&self, api: Api, controller: Object, out: &mut Vec<Object>) {
        if let Some(ref_field) = self.lighting.plc_ref_light_field
            && let Some(light) = api.object_field(ref_field, controller)
        {
            out.push(light);
        }
        if let (Some(add_field), Some(get_count), Some(get_item)) = (
            self.lighting.plc_additional_light_field,
            self.lighting.proj_spot_list_count,
            self.lighting.proj_spot_list_item,
        ) && let Some(list) = api.object_field(add_field, controller)
            && let Some(count) = api.integer(get_count, list)
        {
            for i in 0..count.clamp(0, 16) {
                if let Some(light) = api.object_with_i32(get_item, list, i) {
                    out.push(light);
                }
            }
        }
    }

    pub(super) fn apply_player_lights(
        &self,
        api: Api,
        state: &mut GameState,
        current_scene: Option<Object>,
        player: Option<Object>,
        settings: &CheatSettings,
    ) -> Vec<usize> {
        let mut flashlight_lights: Vec<Object> = Vec::new();
        let mut backlight_lights: Vec<Object> = Vec::new();

        let fl_active = settings.flashlight_overrides_active();
        let fl_restore = !fl_active && !state.flashlight_baselines.is_empty();
        let bl_active = settings.player_backlight_overrides_active();
        let bl_restore = !bl_active && !state.backlight_baselines.is_empty();

        if !fl_active && !fl_restore && !bl_active && !bl_restore && !settings.darkroom_mode {
            return Vec::new();
        }

        // 1. Collect via chainsaw.Flashlight & chainsaw.PlayerLightController in the scene.
        let mut flashlight_ctrl_addrs = Vec::new();
        if let Some(scene) = current_scene {
            let fl_ctrls = self.find_scene_components(api, scene, CHAINSAW_FLASHLIGHT);
            let ies_ty = api.runtime_type(VIA_IES_LIGHT);
            let spot_ty = api.runtime_type(VIA_SPOT_LIGHT);
            for ctrl in fl_ctrls {
                flashlight_ctrl_addrs.push(ctrl.addr());
                self.collect_plc_lights(api, ctrl, &mut flashlight_lights);
                // Also collect sibling/child IESLight / SpotLight on the Flashlight GameObject subtree.
                if let (Some(get_go), Some(get_comp)) = (
                    self.lighting.comp_get_game_object,
                    self.convenience.go_get_component,
                ) && let Some(ctrl_go) = api.object(get_go, ctrl)
                {
                    let mut stack = vec![ctrl_go];
                    let mut visited = 0usize;
                    while let Some(go) = stack.pop() {
                        if visited >= 64 {
                            break;
                        }
                        visited += 1;
                        if let Some(ty) = ies_ty
                            && let Some(ies) = api.object_with_object(get_comp, go, ty)
                            && !flashlight_lights.iter().any(|l| l.addr() == ies.addr())
                        {
                            flashlight_lights.push(ies);
                        }
                        if let Some(ty) = spot_ty
                            && let Some(spot) = api.object_with_object(get_comp, go, ty)
                            && !flashlight_lights.iter().any(|l| l.addr() == spot.addr())
                        {
                            flashlight_lights.push(spot);
                        }
                        if let (Some(get_tf), Some(get_child), Some(get_next), Some(get_tgo)) = (
                            self.camera.go_get_transform,
                            self.visibility_stealth.transform_get_child,
                            self.visibility_stealth.transform_get_next,
                            self.visibility_stealth.transform_get_game_object,
                        ) && let Some(tf) = api.object(get_tf, go)
                        {
                            let mut child_tf = api.object(get_child, tf);
                            let mut siblings = 0usize;
                            while let Some(ctf) = child_tf {
                                if siblings >= 32 {
                                    break;
                                }
                                siblings += 1;
                                if let Some(child_go) = api.object(get_tgo, ctf) {
                                    stack.push(child_go);
                                }
                                child_tf = api.object(get_next, ctf);
                            }
                        }
                    }
                }
            }
            if bl_active || bl_restore {
                let all_plcs =
                    self.find_scene_components(api, scene, CHAINSAW_PLAYER_LIGHT_CONTROLLER);
                for ctrl in all_plcs {
                    if !flashlight_ctrl_addrs.contains(&ctrl.addr()) {
                        self.collect_plc_lights(api, ctrl, &mut backlight_lights);
                    }
                }
            }
        }

        // 2. Also scan player BodyGameObject hierarchy: IESLight -> Flashlight, SpotLight/PointLight -> Backlight.
        if let (Some(player_obj), Some(get_body), Some(get_comp)) = (
            player,
            self.convenience.char_body_game_object,
            self.convenience.go_get_component,
        ) && let Some(body_go) = api.object(get_body, player_obj)
        {
            let ies_ty = api.runtime_type(VIA_IES_LIGHT);
            let spot_ty = api.runtime_type(VIA_SPOT_LIGHT);
            let point_ty = api.runtime_type(VIA_POINT_LIGHT);
            let mut stack = Vec::with_capacity(32);
            stack.push(body_go);
            let mut visited = 0usize;
            while let Some(go) = stack.pop() {
                if visited >= 256 {
                    break;
                }
                visited += 1;

                if let Some(ty) = ies_ty
                    && let Some(ies) = api.object_with_object(get_comp, go, ty)
                    && !flashlight_lights.iter().any(|l| l.addr() == ies.addr())
                {
                    flashlight_lights.push(ies);
                }
                if (bl_active || bl_restore)
                    && let Some(ty) = spot_ty
                    && let Some(spot) = api.object_with_object(get_comp, go, ty)
                    && !flashlight_lights.iter().any(|l| l.addr() == spot.addr())
                    && !backlight_lights.iter().any(|l| l.addr() == spot.addr())
                {
                    backlight_lights.push(spot);
                }
                if (bl_active || bl_restore)
                    && let Some(ty) = point_ty
                    && let Some(point) = api.object_with_object(get_comp, go, ty)
                    && !backlight_lights.iter().any(|l| l.addr() == point.addr())
                {
                    backlight_lights.push(point);
                }

                if let (Some(get_tf), Some(get_child), Some(get_next), Some(get_go)) = (
                    self.camera.go_get_transform,
                    self.visibility_stealth.transform_get_child,
                    self.visibility_stealth.transform_get_next,
                    self.visibility_stealth.transform_get_game_object,
                ) && let Some(tf) = api.object(get_tf, go)
                {
                    let mut child_tf = api.object(get_child, tf);
                    let mut siblings = 0usize;
                    while let Some(ctf) = child_tf {
                        if siblings >= 64 {
                            break;
                        }
                        siblings += 1;
                        if let Some(child_go) = api.object(get_go, ctf) {
                            stack.push(child_go);
                        }
                        child_tf = api.object(get_next, ctf);
                    }
                }
            }
        }

        // 3. Apply / restore Flashlight (main beam IESLight / SpotLight / ProjectionSpotLight).
        let flashlight_addrs: Vec<usize> = flashlight_lights.iter().map(|l| l.addr()).collect();
        if fl_active || fl_restore {
            for spot in flashlight_lights {
                let addr = spot.addr();
                if fl_active {
                    let (orig_int, orig_rad, orig_ref, orig_cone, orig_col) =
                        *state.flashlight_baselines.entry(addr).or_insert_with(|| {
                            let i = self
                                .lighting
                                .light_get_intensity
                                .and_then(|m| api.float(m, spot))
                                .unwrap_or(10.0);
                            let r = self
                                .lighting
                                .ies_get_radius
                                .and_then(|m| api.float(m, spot))
                                .or_else(|| {
                                    self.lighting
                                        .spot_get_radius
                                        .and_then(|m| api.float(m, spot))
                                })
                                .unwrap_or(10.0);
                            let rr = self
                                .lighting
                                .ies_get_ref_range
                                .and_then(|m| api.float(m, spot))
                                .or_else(|| {
                                    self.lighting
                                        .spot_get_ref_range
                                        .and_then(|m| api.float(m, spot))
                                })
                                .unwrap_or(10.0);
                            let c = self
                                .lighting
                                .ies_get_cone
                                .and_then(|m| api.float(m, spot))
                                .or_else(|| {
                                    self.lighting.spot_get_cone.and_then(|m| api.float(m, spot))
                                })
                                .unwrap_or(45.0);
                            let col = self
                                .lighting
                                .light_get_color
                                .and_then(|m| api.vec3(m, spot))
                                .map_or([1.0, 1.0, 1.0], |v| [v.x, v.y, v.z]);
                            (i, r, rr, c, col)
                        });

                    if let Some(set_i) = self.lighting.light_set_intensity {
                        let mult = if (settings.flashlight_intensity - DEFAULT_FLASHLIGHT_INTENSITY)
                            .abs()
                            > 0.01
                        {
                            settings.flashlight_intensity
                        } else {
                            1.0
                        };
                        let _ = api.set_float(set_i, spot, (orig_int * mult).clamp(0.0, 50_000.0));
                    }
                    let range_mult =
                        if (settings.flashlight_range - DEFAULT_FLASHLIGHT_RANGE).abs() > 0.01 {
                            settings.flashlight_range
                        } else {
                            1.0
                        };
                    let target_r = (orig_rad * range_mult).clamp(0.1, 200.0);
                    let target_rr = (orig_ref * range_mult).clamp(0.1, 200.0);
                    if self
                        .lighting
                        .ies_set_radius
                        .and_then(|m| api.set_float(m, spot, target_r))
                        .is_none()
                        && let Some(set_r) = self.lighting.spot_set_radius
                    {
                        let _ = api.set_float(set_r, spot, target_r);
                    }
                    if self
                        .lighting
                        .ies_set_ref_range
                        .and_then(|m| api.set_float(m, spot, target_rr))
                        .is_none()
                        && let Some(set_rr) = self.lighting.spot_set_ref_range
                    {
                        let _ = api.set_float(set_rr, spot, target_rr);
                    }
                    let cone = if settings.flashlight_cone > 1.0 {
                        settings.flashlight_cone
                    } else {
                        orig_cone
                    };
                    if self
                        .lighting
                        .ies_set_cone
                        .and_then(|m| api.set_float(m, spot, cone))
                        .is_none()
                        && let Some(set_c) = self.lighting.spot_set_cone
                    {
                        let _ = api.set_float(set_c, spot, cone);
                    }
                    if let Some(set_col) = self.lighting.light_set_color {
                        let col = if settings.flashlight_tint_enabled {
                            settings.flashlight_color
                        } else {
                            orig_col
                        };
                        let _ = api.set_vec3(set_col, spot, Vec3::new(col[0], col[1], col[2]));
                    }
                } else if let Some((orig_int, orig_rad, orig_ref, orig_cone, orig_col)) =
                    state.flashlight_baselines.remove(&addr)
                {
                    if let Some(set_i) = self.lighting.light_set_intensity {
                        let _ = api.set_float(set_i, spot, orig_int);
                    }
                    if self
                        .lighting
                        .ies_set_radius
                        .and_then(|m| api.set_float(m, spot, orig_rad))
                        .is_none()
                        && let Some(set_r) = self.lighting.spot_set_radius
                    {
                        let _ = api.set_float(set_r, spot, orig_rad);
                    }
                    if self
                        .lighting
                        .ies_set_ref_range
                        .and_then(|m| api.set_float(m, spot, orig_ref))
                        .is_none()
                        && let Some(set_rr) = self.lighting.spot_set_ref_range
                    {
                        let _ = api.set_float(set_rr, spot, orig_ref);
                    }
                    if self
                        .lighting
                        .ies_set_cone
                        .and_then(|m| api.set_float(m, spot, orig_cone))
                        .is_none()
                        && let Some(set_c) = self.lighting.spot_set_cone
                    {
                        let _ = api.set_float(set_c, spot, orig_cone);
                    }
                    if let Some(set_col) = self.lighting.light_set_color {
                        let _ = api.set_vec3(
                            set_col,
                            spot,
                            Vec3::new(orig_col[0], orig_col[1], orig_col[2]),
                        );
                    }
                }
            }
            if !fl_active {
                state.flashlight_baselines.clear();
            }
        }

        // 4. Apply / restore Player Backlight / Character Fill Light.
        if bl_active || bl_restore {
            for light in backlight_lights {
                let addr = light.addr();
                if flashlight_addrs.contains(&addr) {
                    continue;
                }
                if bl_active {
                    let (orig_en, orig_int, orig_col) =
                        *state.backlight_baselines.entry(addr).or_insert_with(|| {
                            let en = self
                                .lighting
                                .light_get_enabled
                                .and_then(|m| api.boolean(m, light))
                                .unwrap_or(true);
                            let i = self
                                .lighting
                                .light_get_intensity
                                .and_then(|m| api.float(m, light))
                                .unwrap_or(1.0);
                            let c = self
                                .lighting
                                .light_get_color
                                .and_then(|m| api.vec3(m, light))
                                .map_or([1.0, 1.0, 1.0], |v| [v.x, v.y, v.z]);
                            (en, i, c)
                        });

                    if settings.player_backlight_disable {
                        if let Some(set_en) = self.lighting.light_set_enabled {
                            let _ = api.set_bool(set_en, light, false);
                        }
                        if let Some(set_i) = self.lighting.light_set_intensity {
                            let _ = api.set_float(set_i, light, 0.0);
                        }
                    } else {
                        if let Some(set_en) = self.lighting.light_set_enabled {
                            let _ = api.set_bool(set_en, light, orig_en);
                        }
                        if let Some(set_i) = self.lighting.light_set_intensity {
                            let mult = if (settings.player_backlight_intensity
                                - DEFAULT_BACKLIGHT_INTENSITY)
                                .abs()
                                > 0.01
                            {
                                settings.player_backlight_intensity
                            } else {
                                1.0
                            };
                            let _ =
                                api.set_float(set_i, light, (orig_int * mult).clamp(0.0, 500.0));
                        }
                        if let Some(set_col) = self.lighting.light_set_color {
                            let col = if settings.player_backlight_tint_enabled {
                                settings.player_backlight_color
                            } else {
                                orig_col
                            };
                            let _ = api.set_vec3(set_col, light, Vec3::new(col[0], col[1], col[2]));
                        }
                    }
                } else if let Some((orig_en, orig_int, orig_col)) =
                    state.backlight_baselines.remove(&addr)
                {
                    if let Some(set_en) = self.lighting.light_set_enabled {
                        let _ = api.set_bool(set_en, light, orig_en);
                    }
                    if let Some(set_i) = self.lighting.light_set_intensity {
                        let _ = api.set_float(set_i, light, orig_int);
                    }
                    if let Some(set_col) = self.lighting.light_set_color {
                        let _ = api.set_vec3(
                            set_col,
                            light,
                            Vec3::new(orig_col[0], orig_col[1], orig_col[2]),
                        );
                    }
                }
            }
            if !bl_active {
                state.backlight_baselines.clear();
            }
        }

        flashlight_addrs
    }

    pub(super) fn find_scene_components(
        &self,
        api: Api,
        scene: Object,
        type_name: &CStr,
    ) -> Vec<Object> {
        let mut result = Vec::new();
        let (Some(find_fn), Some(get_len), Some(get_elem), Some(ty)) = (
            self.lighting.scene_find_components,
            self.progression.array_get_length,
            self.lighting.comp_array_get,
            api.runtime_type(type_name),
        ) else {
            return result;
        };
        let Some(array) = api.object_with_object(find_fn, scene, ty) else {
            return result;
        };
        let Some(len) = api.integer(get_len, array) else {
            return result;
        };
        for i in 0..len.clamp(0, 512) {
            if let Some(comp) = api.object_with_i32(get_elem, array, i) {
                result.push(comp);
            }
        }
        result
    }

    pub(super) fn apply_scene_lighting(
        &self,
        api: Api,
        state: &mut GameState,
        scene: Object,
        settings: &CheatSettings,
        flashlight_addrs: &[usize],
    ) {
        let sun_active = settings.sun_overrides_active();
        let darkroom_active = settings.darkroom_mode;
        let shadow_active = (settings.shadow_coarseness - DEFAULT_SHADOW_COARSENESS).abs() > 0.01;
        let light_dist_active =
            (settings.lighting_distance - DEFAULT_LIGHTING_DISTANCE).abs() > 0.01;
        let needs_sun_restore = !sun_active && !state.sun_baselines.is_empty();
        let needs_darkroom_restore = !darkroom_active && !state.darkroom_baselines.is_empty();
        let needs_shadow_restore = !shadow_active && !state.shadow_baselines.is_empty();
        let needs_dist_restore = !light_dist_active
            && (!state.light_dist_baselines.is_empty()
                || !state.sun_shadow_dist_baselines.is_empty());

        if !sun_active
            && !darkroom_active
            && !shadow_active
            && !light_dist_active
            && !needs_sun_restore
            && !needs_darkroom_restore
            && !needs_shadow_restore
            && !needs_dist_restore
        {
            return;
        }

        let now = Instant::now();
        let force_now = needs_sun_restore
            || needs_darkroom_restore
            || needs_shadow_restore
            || needs_dist_restore;
        if !force_now
            && state
                .last_scene_light_scan
                .is_some_and(|last| now.duration_since(last).as_millis() < 200)
        {
            return;
        }
        state.last_scene_light_scan = Some(now);

        if darkroom_active || needs_darkroom_restore {
            let studio_addrs: Vec<usize> = state
                .studio_lights
                .iter()
                .map(|l| l.light_component.addr())
                .collect();
            let all_lights = self.find_scene_components(api, scene, VIA_LIGHT);
            for light in all_lights {
                let addr = light.addr();
                if studio_addrs.contains(&addr) || flashlight_addrs.contains(&addr) {
                    continue;
                }
                if darkroom_active {
                    if let Some(get_en) = self.lighting.light_get_enabled
                        && let Some(set_en) = self.lighting.light_set_enabled
                        && let Some(en) = api.boolean(get_en, light)
                    {
                        state.darkroom_baselines.entry(addr).or_insert(en);
                        if en {
                            let _ = api.set_bool(set_en, light, false);
                        }
                    }
                } else if let Some(orig_en) = state.darkroom_baselines.remove(&addr)
                    && let Some(set_en) = self.lighting.light_set_enabled
                {
                    let _ = api.set_bool(set_en, light, orig_en);
                }
            }
            if !darkroom_active {
                state.darkroom_baselines.clear();
            }
        }

        if (sun_active || needs_sun_restore) && !darkroom_active {
            let dir_lights = self.find_scene_components(api, scene, VIA_DIRECTIONAL_LIGHT);
            for light in dir_lights {
                let addr = light.addr();
                if sun_active {
                    let (orig_int, orig_col) =
                        *state.sun_baselines.entry(addr).or_insert_with(|| {
                            let i = self
                                .lighting
                                .light_get_intensity
                                .and_then(|m| api.float(m, light))
                                .unwrap_or(1.0);
                            let c = self
                                .lighting
                                .light_get_color
                                .and_then(|m| api.vec3(m, light))
                                .map_or([1.0, 1.0, 1.0], |v| [v.x, v.y, v.z]);
                            (i, c)
                        });
                    if let Some(set_i) = self.lighting.light_set_intensity {
                        let mult = if (settings.sun_intensity - DEFAULT_SUN_INTENSITY).abs() > 0.01
                        {
                            settings.sun_intensity
                        } else {
                            1.0
                        };
                        let _ = api.set_float(set_i, light, (orig_int * mult).clamp(0.0, 100.0));
                    }
                    if let Some(set_col) = self.lighting.light_set_color {
                        let col = if settings.sun_tint_enabled {
                            settings.sun_color
                        } else {
                            orig_col
                        };
                        let _ = api.set_vec3(set_col, light, Vec3::new(col[0], col[1], col[2]));
                    }
                } else if let Some((orig_int, orig_col)) = state.sun_baselines.remove(&addr) {
                    if let Some(set_i) = self.lighting.light_set_intensity {
                        let _ = api.set_float(set_i, light, orig_int);
                    }
                    if let Some(set_col) = self.lighting.light_set_color {
                        let _ = api.set_vec3(
                            set_col,
                            light,
                            Vec3::new(orig_col[0], orig_col[1], orig_col[2]),
                        );
                    }
                }
            }
            if !sun_active {
                state.sun_baselines.clear();
            }
        }

        if shadow_active || needs_shadow_restore || light_dist_active || needs_dist_restore {
            let dirs = self.find_scene_components(api, scene, VIA_DIRECTIONAL_LIGHT);
            for light in dirs {
                let addr = light.addr();
                if shadow_active {
                    let (orig_bias, orig_depth) =
                        *state.shadow_baselines.entry(addr).or_insert_with(|| {
                            let b = self
                                .lighting
                                .dir_get_shadow_bias
                                .and_then(|m| api.float(m, light))
                                .unwrap_or(0.01);
                            let d = self
                                .lighting
                                .dir_get_shadow_depth_bias
                                .and_then(|m| api.float(m, light))
                                .unwrap_or(0.01);
                            (b, d)
                        });
                    if let Some(set_b) = self.lighting.dir_set_shadow_bias {
                        let _ = api.set_float(
                            set_b,
                            light,
                            (orig_bias * settings.shadow_coarseness).clamp(0.0, 2.0),
                        );
                    }
                    if let Some(set_d) = self.lighting.dir_set_shadow_depth_bias {
                        let _ = api.set_float(
                            set_d,
                            light,
                            (orig_depth * settings.shadow_coarseness).clamp(0.0, 2.0),
                        );
                    }
                } else if let Some((orig_bias, orig_depth)) = state.shadow_baselines.remove(&addr) {
                    if let Some(set_b) = self.lighting.dir_set_shadow_bias {
                        let _ = api.set_float(set_b, light, orig_bias);
                    }
                    if let Some(set_d) = self.lighting.dir_set_shadow_depth_bias {
                        let _ = api.set_float(set_d, light, orig_depth);
                    }
                }

                if light_dist_active {
                    let orig_sd =
                        *state
                            .sun_shadow_dist_baselines
                            .entry(addr)
                            .or_insert_with(|| {
                                self.lighting
                                    .dir_get_shadow_distance
                                    .and_then(|m| api.float(m, light))
                                    .filter(|v| v.is_finite() && *v > 0.0)
                                    .unwrap_or(100.0)
                            });
                    if let Some(set_sd) = self.lighting.dir_set_shadow_distance {
                        let _ = api.set_float(
                            set_sd,
                            light,
                            (orig_sd * settings.lighting_distance).clamp(5.0, 2000.0),
                        );
                    }
                } else if let Some(orig_sd) = state.sun_shadow_dist_baselines.remove(&addr)
                    && let Some(set_sd) = self.lighting.dir_set_shadow_distance
                {
                    let _ = api.set_float(set_sd, light, orig_sd);
                }
            }
            if !shadow_active {
                state.shadow_baselines.clear();
            }
            if !light_dist_active {
                state.sun_shadow_dist_baselines.clear();
            }
        }

        if light_dist_active || needs_dist_restore {
            let studio_addrs: Vec<usize> = state
                .studio_lights
                .iter()
                .map(|l| l.light_component.addr())
                .collect();
            for (ty_name, get_ref, set_ref) in [
                (
                    VIA_SPOT_LIGHT,
                    self.lighting.spot_get_ref_range,
                    self.lighting.spot_set_ref_range,
                ),
                (
                    VIA_POINT_LIGHT,
                    self.lighting.point_get_ref_range,
                    self.lighting.point_set_ref_range,
                ),
            ] {
                let Some(set_r) = set_ref else {
                    continue;
                };
                for light in self.find_scene_components(api, scene, ty_name) {
                    let addr = light.addr();
                    if studio_addrs.contains(&addr) || flashlight_addrs.contains(&addr) {
                        continue;
                    }
                    if light_dist_active {
                        let orig_r = *state.light_dist_baselines.entry(addr).or_insert_with(|| {
                            get_ref
                                .and_then(|m| api.float(m, light))
                                .filter(|v| v.is_finite() && *v > 0.0)
                                .unwrap_or(10.0)
                        });
                        let _ = api.set_float(
                            set_r,
                            light,
                            (orig_r * settings.lighting_distance).clamp(0.5, 500.0),
                        );
                    } else if let Some(orig_r) = state.light_dist_baselines.remove(&addr) {
                        let _ = api.set_float(set_r, light, orig_r);
                    }
                }
            }
            if !light_dist_active {
                state.light_dist_baselines.clear();
            }
        }
    }

    pub(super) fn resolve_studio_spawn_pose(
        &self,
        api: Api,
        state: &GameState,
        player: Option<Object>,
        origin: StudioLightOrigin,
    ) -> ([f32; 3], [f32; 4]) {
        match origin {
            StudioLightOrigin::Camera => {
                if state.free_cam_active {
                    let q = quat_from_yxz(
                        state.free_cam_yaw,
                        state.free_cam_pitch,
                        state.free_cam_roll,
                    );
                    return (state.free_cam_pos, q);
                }
                if let (Some(cam_sys), Some(get_cam), Some(get_tf), Some(get_pos), Some(get_rot)) = (
                    api.singleton(CAMERA_SYSTEM),
                    self.convenience.get_main_camera,
                    self.camera.go_get_transform,
                    self.camera.transform_get_position,
                    self.camera.transform_get_rotation,
                ) && let Some(cam_go) = api.object(get_cam, cam_sys)
                    && let Some(tf) = api.object(get_tf, cam_go)
                    && let Some(pos) = api.vec3(get_pos, tf)
                {
                    let rot = api.vec3(get_rot, tf).unwrap_or(Vec3 {
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                        w: 1.0,
                    });
                    return ([pos.x, pos.y, pos.z], [rot.x, rot.y, rot.z, rot.w]);
                }
                ([0.0, 1.5, 0.0], [0.0, 0.0, 0.0, 1.0])
            }
            StudioLightOrigin::Player => {
                if let (Some(player_obj), Some(get_pos)) =
                    (player, self.convenience.char_get_position)
                    && let Some(pos) = api.vec3(get_pos, player_obj)
                {
                    return ([pos.x, pos.y + 1.6, pos.z], [0.0, 0.0, 0.0, 1.0]);
                }
                ([0.0, 1.6, 0.0], [0.0, 0.0, 0.0, 1.0])
            }
        }
    }

    pub(super) fn apply_studio_light_config(&self, api: Api, live: &LiveStudioLight) {
        let cfg = live.config;
        if let (Some(get_tf), Some(set_pos)) = (
            self.camera.go_get_transform,
            self.convenience.transform_set_position,
        ) && let Some(tf) = api.object(get_tf, live.game_object)
        {
            let _ = api.set_vec3(set_pos, tf, Vec3::new(cfg.pos[0], cfg.pos[1], cfg.pos[2]));
            if let Some(set_rot) = self.camera.transform_set_rotation {
                let _ = api.set_vec3(
                    set_rot,
                    tf,
                    Vec3 {
                        x: cfg.rot[0],
                        y: cfg.rot[1],
                        z: cfg.rot[2],
                        w: cfg.rot[3],
                    },
                );
            }
        }

        if let Some(set_en) = self.lighting.light_set_enabled {
            let _ = api.set_bool(set_en, live.light_component, cfg.enabled);
        }
        if let Some(set_i) = self.lighting.light_set_intensity {
            let _ = api.set_float(set_i, live.light_component, cfg.intensity);
        }
        if let Some(set_col) = self.lighting.light_set_color {
            let _ = api.set_vec3(
                set_col,
                live.light_component,
                Vec3::new(cfg.color[0], cfg.color[1], cfg.color[2]),
            );
        }

        match cfg.kind {
            StudioLightKind::Point => {
                if let Some(set_r) = self.lighting.point_set_radius {
                    let _ = api.set_float(set_r, live.light_component, cfg.radius);
                }
                if let Some(set_rr) = self.lighting.point_set_ref_range {
                    let _ = api.set_float(set_rr, live.light_component, cfg.radius);
                }
                if let Some(set_sh) = self.lighting.point_set_shadow {
                    let _ = api.set_bool(set_sh, live.light_component, cfg.shadow);
                }
            }
            StudioLightKind::Spot => {
                if let Some(set_r) = self.lighting.spot_set_radius {
                    let _ = api.set_float(set_r, live.light_component, cfg.radius);
                }
                if let Some(set_rr) = self.lighting.spot_set_ref_range {
                    let _ = api.set_float(set_rr, live.light_component, cfg.radius);
                }
                if let Some(set_c) = self.lighting.spot_set_cone {
                    let _ = api.set_float(set_c, live.light_component, cfg.cone);
                }
                if let Some(set_sh) = self.lighting.spot_set_shadow {
                    let _ = api.set_bool(set_sh, live.light_component, cfg.shadow);
                }
            }
        }
    }

    pub(super) fn process_studio_lights(
        &self,
        api: Api,
        state: &mut GameState,
        player: Option<Object>,
        action: Option<StudioLightAction>,
        snapshot: &mut Snapshot,
    ) {
        if let Some(action) = action {
            match action {
                StudioLightAction::Spawn { kind, origin } => {
                    if state.studio_lights.len() < MAX_STUDIO_LIGHTS
                        && let (Some(create_go), Some(create_comp)) =
                            (self.lighting.go_create, self.lighting.go_create_component)
                        && let Some(name_str) = api.create_managed_string(c"RE4R_StudioLight")
                        && let Some(go) = api.static_object_with_object(create_go, name_str)
                    {
                        let ty_name = match kind {
                            StudioLightKind::Point => VIA_POINT_LIGHT,
                            StudioLightKind::Spot => VIA_SPOT_LIGHT,
                        };
                        if let Some(comp_ty) = api.runtime_type(ty_name)
                            && let Some(comp) = api.object_with_object(create_comp, go, comp_ty)
                        {
                            state.next_studio_light_id =
                                state.next_studio_light_id.saturating_add(1).max(1);
                            let (pos, rot) =
                                self.resolve_studio_spawn_pose(api, state, player, origin);
                            let config = StudioLightConfig {
                                id: state.next_studio_light_id,
                                kind,
                                pos,
                                rot,
                                ..StudioLightConfig::default()
                            };
                            let live = LiveStudioLight {
                                config,
                                game_object: go,
                                light_component: comp,
                            };
                            self.apply_studio_light_config(api, &live);
                            state.studio_lights.push(live);
                        } else if let Some(destroy_go) = self.lighting.go_destroy {
                            let _ = api.call_static_object(destroy_go, go);
                        }
                    }
                }
                StudioLightAction::Update(updated) => {
                    if let Some(live) = state
                        .studio_lights
                        .iter_mut()
                        .find(|l| l.config.id == updated.id)
                    {
                        live.config = updated;
                        self.apply_studio_light_config(api, live);
                    }
                }
                StudioLightAction::MoveTo { id, origin } => {
                    let (pos, rot) = self.resolve_studio_spawn_pose(api, state, player, origin);
                    if let Some(live) = state.studio_lights.iter_mut().find(|l| l.config.id == id) {
                        live.config.pos = pos;
                        if origin == StudioLightOrigin::Camera {
                            live.config.rot = rot;
                        }
                        self.apply_studio_light_config(api, live);
                    }
                }
                StudioLightAction::Remove(id) => {
                    if let Some(idx) = state.studio_lights.iter().position(|l| l.config.id == id) {
                        let removed = state.studio_lights.remove(idx);
                        if let Some(destroy_go) = self.lighting.go_destroy {
                            let _ = api.call_static_object(destroy_go, removed.game_object);
                        }
                    }
                }
                StudioLightAction::ClearAll => {
                    if let Some(destroy_go) = self.lighting.go_destroy {
                        for live in state.studio_lights.drain(..) {
                            let _ = api.call_static_object(destroy_go, live.game_object);
                        }
                    } else {
                        state.studio_lights.clear();
                    }
                }
            }
        }

        snapshot.studio_light_count = state.studio_lights.len().min(MAX_STUDIO_LIGHTS);
        for (slot, live) in snapshot
            .studio_lights
            .iter_mut()
            .zip(state.studio_lights.iter())
        {
            *slot = live.config;
        }
    }

    pub(super) fn read_component_world_pos(&self, api: Api, comp: Object) -> Option<[f32; 3]> {
        let get_go = self.lighting.comp_get_game_object?;
        let get_tf = self.camera.go_get_transform?;
        let get_pos = self.camera.transform_get_position?;
        let go = api.object(get_go, comp)?;
        let tf = api.object(get_tf, go)?;
        let p = api.vec3(get_pos, tf)?;
        Some([p.x, p.y, p.z])
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn populate_light_debug(
        &self,
        api: Api,
        state: &GameState,
        current_scene: Option<Object>,
        player: Option<Object>,
        flashlight_addrs: &[usize],
        dump_to_log: bool,
        snapshot: &mut Snapshot,
    ) {
        let player_pos = snapshot.player_pos.unwrap_or([0.0, 0.0, 0.0]);
        let mut stats = DebugLightStats::default();
        let mut seen_addrs: Vec<usize> = Vec::new();
        let mut entries: Vec<(f32, usize, DebugLightEntry)> = Vec::new();

        let studio_addrs: Vec<usize> = state
            .studio_lights
            .iter()
            .map(|l| l.light_component.addr())
            .collect();

        let mut fl_ctrl_addrs: Vec<usize> = Vec::new();
        let mut bl_light_addrs: Vec<usize> = Vec::new();
        let mut fl_light_addrs: Vec<usize> = flashlight_addrs.to_vec();

        if let Some(scene) = current_scene {
            let fl_ctrls = self.find_scene_components(api, scene, CHAINSAW_FLASHLIGHT);
            stats.flashlight_ctrls = fl_ctrls.len().min(u16::MAX as usize) as u16;
            let mut tmp = Vec::new();
            for ctrl in &fl_ctrls {
                fl_ctrl_addrs.push(ctrl.addr());
                self.collect_plc_lights(api, *ctrl, &mut tmp);
            }
            for l in &tmp {
                if !fl_light_addrs.contains(&l.addr()) {
                    fl_light_addrs.push(l.addr());
                }
            }

            let all_plcs = self.find_scene_components(api, scene, CHAINSAW_PLAYER_LIGHT_CONTROLLER);
            stats.plc_ctrls = all_plcs.len().min(u16::MAX as usize) as u16;
            tmp.clear();
            for ctrl in &all_plcs {
                if !fl_ctrl_addrs.contains(&ctrl.addr()) {
                    self.collect_plc_lights(api, *ctrl, &mut tmp);
                }
            }
            for l in &tmp {
                if !bl_light_addrs.contains(&l.addr()) {
                    bl_light_addrs.push(l.addr());
                }
            }

            let all_lights = self.find_scene_components(api, scene, VIA_LIGHT);
            stats.total_scene_lights = all_lights.len().min(u16::MAX as usize) as u16;

            for light in all_lights {
                let addr = light.addr();
                if seen_addrs.contains(&addr) {
                    continue;
                }
                seen_addrs.push(addr);

                let enabled = self
                    .lighting
                    .light_get_enabled
                    .and_then(|m| api.boolean(m, light))
                    .unwrap_or(false);
                let intensity = self
                    .lighting
                    .light_get_intensity
                    .and_then(|m| api.float(m, light))
                    .unwrap_or(0.0);
                let radius = self
                    .lighting
                    .ies_get_radius
                    .and_then(|m| api.float(m, light))
                    .or_else(|| {
                        self.lighting
                            .spot_get_radius
                            .and_then(|m| api.float(m, light))
                    })
                    .unwrap_or(0.0);
                let cone = self
                    .lighting
                    .ies_get_cone
                    .and_then(|m| api.float(m, light))
                    .or_else(|| {
                        self.lighting
                            .spot_get_cone
                            .and_then(|m| api.float(m, light))
                    })
                    .unwrap_or(0.0);
                let pos = self
                    .read_component_world_pos(api, light)
                    .unwrap_or(player_pos);
                let dx = pos[0] - player_pos[0];
                let dy = pos[1] - player_pos[1];
                let dz = pos[2] - player_pos[2];
                let dist = (dx * dx + dy * dy + dz * dz).sqrt();

                let tag = if studio_addrs.contains(&addr) {
                    DEBUG_LIGHT_TAG_STUDIO
                } else if fl_light_addrs.contains(&addr) {
                    DEBUG_LIGHT_TAG_FLASHLIGHT
                } else if bl_light_addrs.contains(&addr) {
                    DEBUG_LIGHT_TAG_BACKLIGHT
                } else {
                    DEBUG_LIGHT_TAG_SCENE
                };

                if tag == DEBUG_LIGHT_TAG_SCENE && (!enabled || dist > 20.0) {
                    continue;
                }
                let ty = api.type_name(light).unwrap_or_else(|| "Light".to_string());
                entries.push((
                    dist,
                    addr,
                    DebugLightEntry::from_type_str(&ty, pos, enabled, intensity, radius, cone, tag),
                ));
            }
        }

        // Also scan player BodyGameObject tree for ANY via.render.Light not yet listed.
        if let (Some(player_obj), Some(get_body), Some(get_comp), Some(light_ty)) = (
            player,
            self.convenience.char_body_game_object,
            self.convenience.go_get_component,
            api.runtime_type(VIA_LIGHT),
        ) && let Some(body_go) = api.object(get_body, player_obj)
        {
            let mut stack = vec![body_go];
            let mut visited = 0usize;
            while let Some(go) = stack.pop() {
                if visited >= 256 {
                    break;
                }
                visited += 1;
                if let Some(light) = api.object_with_object(get_comp, go, light_ty) {
                    let addr = light.addr();
                    if !seen_addrs.contains(&addr) {
                        seen_addrs.push(addr);
                        let enabled = self
                            .lighting
                            .light_get_enabled
                            .and_then(|m| api.boolean(m, light))
                            .unwrap_or(false);
                        let intensity = self
                            .lighting
                            .light_get_intensity
                            .and_then(|m| api.float(m, light))
                            .unwrap_or(0.0);
                        let radius = self
                            .lighting
                            .spot_get_radius
                            .and_then(|m| api.float(m, light))
                            .unwrap_or(0.0);
                        let cone = self
                            .lighting
                            .spot_get_cone
                            .and_then(|m| api.float(m, light))
                            .unwrap_or(0.0);
                        let pos = self
                            .read_component_world_pos(api, light)
                            .unwrap_or(player_pos);
                        let ty = api.type_name(light).unwrap_or_else(|| "Light".to_string());
                        entries.push((
                            0.0,
                            addr,
                            DebugLightEntry::from_type_str(
                                &ty,
                                pos,
                                enabled,
                                intensity,
                                radius,
                                cone,
                                DEBUG_LIGHT_TAG_PLAYER_TREE,
                            ),
                        ));
                    }
                }
                if let (Some(get_tf), Some(get_child), Some(get_next), Some(get_go)) = (
                    self.camera.go_get_transform,
                    self.visibility_stealth.transform_get_child,
                    self.visibility_stealth.transform_get_next,
                    self.visibility_stealth.transform_get_game_object,
                ) && let Some(tf) = api.object(get_tf, go)
                {
                    let mut child_tf = api.object(get_child, tf);
                    let mut siblings = 0usize;
                    while let Some(ctf) = child_tf {
                        if siblings >= 64 {
                            break;
                        }
                        siblings += 1;
                        if let Some(child_go) = api.object(get_go, ctf) {
                            stack.push(child_go);
                        }
                        child_tf = api.object(get_next, ctf);
                    }
                }
            }
        }

        stats.matched_flashlight = fl_light_addrs.len().min(u16::MAX as usize) as u16;
        stats.matched_backlight = bl_light_addrs.len().min(u16::MAX as usize) as u16;
        entries.sort_by(|a, b| a.0.total_cmp(&b.0));

        if dump_to_log {
            api.log_str(&format!(
                "LightDump: scene=0x{:x} total={} fl_ctrls={} plc_ctrls={} matched_fl={} matched_bl={} nearby_listed={}",
                state.last_scene_addr,
                stats.total_scene_lights,
                stats.flashlight_ctrls,
                stats.plc_ctrls,
                stats.matched_flashlight,
                stats.matched_backlight,
                entries.len(),
            ));
            for (idx, (dist, addr, e)) in entries.iter().take(40).enumerate() {
                let tag_str = match e.tag {
                    DEBUG_LIGHT_TAG_FLASHLIGHT => "FL",
                    DEBUG_LIGHT_TAG_BACKLIGHT => "BL",
                    DEBUG_LIGHT_TAG_STUDIO => "ST",
                    DEBUG_LIGHT_TAG_PLAYER_TREE => "PL",
                    _ => "SC",
                };
                api.log_str(&format!(
                    "  [{idx:02}] [{tag_str}] {} ptr=0x{addr:x} en={} int={:.2} rad={:.1} cone={:.1} dist={:.2}m pos=({:.2},{:.2},{:.2})",
                    e.type_label(),
                    e.enabled,
                    e.intensity,
                    e.radius,
                    e.cone,
                    dist,
                    e.pos[0],
                    e.pos[1],
                    e.pos[2],
                ));
            }
        }

        snapshot.light_debug_stats = stats;
        snapshot.debug_light_count = entries.len().min(MAX_DEBUG_LIGHTS);
        for (slot, (_, _, entry)) in snapshot.debug_lights.iter_mut().zip(entries) {
            *slot = entry;
        }
    }
}
