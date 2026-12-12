use crate::Snapshot;
use crate::abi::{Api, Object, Vec3};
use crate::config::{
    CheatSettings, DEFAULT_CHAR_SCALE, DEFAULT_ENEMY_HP_MULT, DEFAULT_ENEMY_SPEED,
};

use super::hooks::is_analytics_active;
use super::{CHARACTER_MANAGER, Game, GameState, enemy_name};

pub const MAX_ESP_ENEMIES: usize = 32;
pub const MAX_ENEMY_KINDS: usize = 16;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EnemyEspEntry {
    pub pos: [f32; 3],
    pub name: Option<&'static str>,
    pub current_hp: i32,
    pub max_hp: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EnemyKindEntry {
    pub kind_id: i32,
    pub count: u16,
}

impl Game {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn process_enemies(
        &self,
        api: Api,
        state: &mut GameState,
        settings: &CheatSettings,
        weaken_once: bool,
        move_to_player: bool,
        stagger_nearby: bool,
        knockdown_nearby: bool,
        snapshot: &mut Snapshot,
    ) {
        let (Some(manager), Some(list_field), Some(get_count), Some(get_item)) = (
            api.singleton(CHARACTER_MANAGER),
            self.convenience.enemy_list_field,
            self.convenience.enemy_list_count,
            self.convenience.enemy_list_item,
        ) else {
            return;
        };
        let Some(list) = api.object_field(list_field, manager) else {
            return;
        };
        let Some(count) = api.integer(get_count, list) else {
            return;
        };

        let unfreezing = state.enemies_frozen && !settings.freeze_enemies;
        let analytics_on = is_analytics_active();
        let collect_enemies = settings.enemy_esp || analytics_on;
        let max_dist = if settings.enemy_esp {
            settings.esp_max_distance.max(100.0)
        } else {
            100.0
        };
        let max_dist_sq = max_dist * max_dist;
        let mut active_addrs = Vec::new();
        let mut live_hp_addrs = Vec::new();
        let mut live_body_addrs = Vec::new();
        let mut kind_counts: Vec<(i32, u16)> = Vec::new();
        let mut moved_index = 0usize;

        let speed_active = settings.freeze_all_characters
            || (settings.enemy_speed - DEFAULT_ENEMY_SPEED).abs() > 0.01;
        let effective_enemy_speed = if settings.freeze_all_characters {
            0.0
        } else {
            settings.enemy_speed
        };
        let scale_active = (settings.enemy_scale - DEFAULT_CHAR_SCALE).abs() > 0.01;
        let hp_mult_active = (settings.enemy_hp_multiplier - DEFAULT_ENEMY_HP_MULT).abs() > 0.01;
        let restoring_invis = !settings.enemy_invisible && !state.hidden_enemy_objects.is_empty();

        for index in 0..count.max(0) {
            let Some(enemy) = api.object_with_i32(get_item, list, index) else {
                continue;
            };
            if !api.boolean(self.context_ready, enemy).unwrap_or(false)
                || api.boolean(self.context_eliminated, enemy).unwrap_or(true)
            {
                continue;
            }
            let Some(hit_point) = api.object(self.hit_point, enemy) else {
                continue;
            };
            let (Some(mut cur_hp), Some(mut max_hp)) = (
                api.integer(self.health, hit_point),
                api.integer(self.max_health, hit_point),
            ) else {
                continue;
            };

            let enemy_addr = enemy.addr();
            if cur_hp <= 0 || max_hp <= 0 {
                if let Some(prev_hp) = state.enemy_last_hp.remove(&enemy_addr)
                    && prev_hp > 0
                    && !settings.one_hit_kill
                    && !weaken_once
                {
                    state.total_damage_dealt =
                        state.total_damage_dealt.saturating_add(prev_hp as u64);
                    state.max_hit_damage = state.max_hit_damage.max(prev_hp);
                }
                if state.frozen_enemy_positions.remove(&enemy_addr).is_some() {
                    let _ = self.set_character_controller_enabled(api, enemy, true);
                }
                state.enemy_speed_baselines.remove(&enemy_addr);
                state.enemy_scale_baselines.remove(&enemy_addr);
                state.enemy_hp_baselines.remove(&enemy_addr);
                continue;
            }

            let kind_id = self
                .convenience
                .char_get_kind_id
                .and_then(|m| api.integer(m, enemy));
            if let Some(kid) = kind_id {
                if let Some(slot) = kind_counts.iter_mut().find(|(k, _)| *k == kid) {
                    slot.1 = slot.1.saturating_add(1);
                } else if kind_counts.len() < MAX_ENEMY_KINDS {
                    kind_counts.push((kid, 1));
                }
            }

            let matches_filter = settings
                .enemy_kind_filter
                .is_none_or(|target| kind_id == Some(target));

            live_hp_addrs.push(enemy_addr);
            if let Some(go) = self
                .convenience
                .char_body_game_object
                .and_then(|m| api.object(m, enemy))
            {
                live_body_addrs.push(go.addr());
            }
            if (stagger_nearby || knockdown_nearby)
                && matches_filter
                && let (Some(p_pos), Some(e_pos)) = (
                    snapshot.player_pos,
                    self.convenience
                        .char_get_position
                        .and_then(|m| api.vec3(m, enemy)),
                )
            {
                let dx = e_pos.x - p_pos[0];
                let dy = e_pos.y - p_pos[1];
                let dz = e_pos.z - p_pos[2];
                if dx * dx + dy * dy + dz * dz <= 64.0
                    && let Some(eh) = api.object(self.head_updater, enemy)
                    && let Some(get_ad) = self.convenience.enemy_get_action_driver
                    && let Some(ad) = api.object(get_ad, eh)
                    && let Some(force_act) = self.convenience.enemy_ad_force_apply_action
                {
                    let hash = if knockdown_nearby {
                        self.convenience
                            .enemy_get_stopping_hash
                            .and_then(|m| api.u32_with_bool(m, eh, true))
                            .filter(|&h| h != 0)
                            .or_else(|| {
                                self.convenience
                                    .enemy_get_stopping_hash
                                    .and_then(|m| api.u32_with_bool(m, eh, false))
                            })
                    } else {
                        self.convenience
                            .enemy_get_wince_hash
                            .and_then(|m| api.integer(m, eh))
                            .map(|h| h as u32)
                    };
                    if let Some(h) = hash.filter(|&h| h != 0) {
                        let _ = api.call_void_u32_bool(force_act, ad, h, true);
                    }
                }
            }
            if let Some(prev_hp) = state.enemy_last_hp.insert(enemy_addr, cur_hp)
                && cur_hp < prev_hp
                && !settings.one_hit_kill
                && !weaken_once
                && !hp_mult_active
            {
                let delta = prev_hp - cur_hp;
                state.total_damage_dealt = state.total_damage_dealt.saturating_add(delta as u64);
                state.max_hit_damage = state.max_hit_damage.max(delta);
            }

            snapshot.active_enemy_count += 1;

            // Enemy Health Modifier (%)
            if matches_filter && hp_mult_active && !settings.one_hit_kill {
                let (orig_max, last_mult) = *state
                    .enemy_hp_baselines
                    .entry(enemy_addr)
                    .or_insert((max_hp, DEFAULT_ENEMY_HP_MULT));
                if (last_mult - settings.enemy_hp_multiplier).abs() > 0.01 {
                    let ratio = (cur_hp as f32 / max_hp.max(1) as f32).clamp(0.0, 1.0);
                    let next_max = ((orig_max as f32) * settings.enemy_hp_multiplier)
                        .round()
                        .max(1.0) as i32;
                    let next_cur = ((next_max as f32) * ratio)
                        .round()
                        .clamp(1.0, next_max as f32) as i32;
                    if let Some(set_def) = self.convenience.hitpoint_set_default_hp {
                        let _ = api.set_integer(set_def, hit_point, next_max);
                    }
                    let _ = api.set_integer(self.set_health, hit_point, next_cur);
                    state
                        .enemy_hp_baselines
                        .insert(enemy_addr, (orig_max, settings.enemy_hp_multiplier));
                    cur_hp = next_cur;
                    max_hp = next_max;
                    state.enemy_last_hp.insert(enemy_addr, cur_hp);
                }
            } else if let Some((orig_max, _)) = state.enemy_hp_baselines.remove(&enemy_addr) {
                let ratio = (cur_hp as f32 / max_hp.max(1) as f32).clamp(0.0, 1.0);
                let restored_cur = ((orig_max as f32) * ratio)
                    .round()
                    .clamp(1.0, orig_max as f32) as i32;
                if let Some(set_def) = self.convenience.hitpoint_set_default_hp {
                    let _ = api.set_integer(set_def, hit_point, orig_max);
                }
                let _ = api.set_integer(self.set_health, hit_point, restored_cur);
                cur_hp = restored_cur;
                max_hp = orig_max;
                state.enemy_last_hp.insert(enemy_addr, cur_hp);
            }

            if matches_filter && (settings.one_hit_kill || weaken_once) && cur_hp > 1 {
                let _ = api.set_integer(self.set_health, hit_point, 1);
                if let Some(updated) = api.integer(self.health, hit_point) {
                    cur_hp = updated;
                    state.enemy_last_hp.insert(enemy_addr, cur_hp);
                }
            }

            let body_go = self
                .convenience
                .char_body_game_object
                .and_then(|m| api.object(m, enemy));

            // Enemy Speed (via.GameObject::set_TimeScale)
            if let Some(go) = body_go {
                if (settings.freeze_all_characters || matches_filter) && speed_active {
                    let orig_ts = *state
                        .enemy_speed_baselines
                        .entry(enemy_addr)
                        .or_insert_with(|| {
                            self.convenience
                                .go_get_time_scale
                                .and_then(|m| api.float(m, go))
                                .filter(|v| v.is_finite() && *v > 0.0)
                                .unwrap_or(1.0)
                        });
                    if let Some(set_ts) = self.convenience.go_set_time_scale {
                        let _ = api.set_float(set_ts, go, orig_ts * effective_enemy_speed);
                    }
                } else if let Some(orig_ts) = state.enemy_speed_baselines.remove(&enemy_addr)
                    && let Some(set_ts) = self.convenience.go_set_time_scale
                {
                    let _ = api.set_float(set_ts, go, orig_ts);
                }

                // Enemy Scale (BodyScale + Transform::LocalScale)
                if matches_filter && scale_active {
                    let (orig_bs, orig_ls) = *state
                        .enemy_scale_baselines
                        .entry(enemy_addr)
                        .or_insert_with(|| {
                            let bs = self
                                .convenience
                                .enemy_get_body_scale
                                .and_then(|m| api.float(m, enemy))
                                .filter(|v| v.is_finite() && *v > 0.0)
                                .unwrap_or(1.0);
                            let ls = self
                                .read_object_local_scale(api, go)
                                .unwrap_or([1.0, 1.0, 1.0]);
                            (bs, ls)
                        });
                    if let Some(set_bs) = self.convenience.enemy_set_body_scale {
                        let _ = api.set_float(set_bs, enemy, orig_bs * settings.enemy_scale);
                    }
                    self.write_object_local_scale(
                        api,
                        go,
                        [
                            orig_ls[0] * settings.enemy_scale,
                            orig_ls[1] * settings.enemy_scale,
                            orig_ls[2] * settings.enemy_scale,
                        ],
                    );
                } else if let Some((orig_bs, orig_ls)) =
                    state.enemy_scale_baselines.remove(&enemy_addr)
                {
                    if let Some(set_bs) = self.convenience.enemy_set_body_scale {
                        let _ = api.set_float(set_bs, enemy, orig_bs);
                    }
                    self.write_object_local_scale(api, go, orig_ls);
                }

                // Enemy Invisible
                if matches_filter && settings.enemy_invisible {
                    self.sync_game_object_tree_visibility(
                        api,
                        go,
                        true,
                        &mut state.hidden_enemy_objects,
                    );
                } else if restoring_invis
                    || (!matches_filter && !state.hidden_enemy_objects.is_empty())
                {
                    self.sync_game_object_tree_visibility(
                        api,
                        go,
                        false,
                        &mut state.hidden_enemy_objects,
                    );
                }
            }

            // Instant Stagger / Melee on Demand (zero out Wince & Stopping ResistMax)
            if (settings.instant_stagger || !state.enemy_wince_baselines.is_empty())
                && let (Some(wince_f), Some(stop_f), Some(max_f), Some(cur_f)) = (
                    self.convenience.enemy_wince_unit_field,
                    self.convenience.enemy_stopping_unit_field,
                    self.convenience.resist_max_field,
                    self.convenience.resist_cur_field,
                )
                && let Some(enemy_head) = api.object(self.head_updater, enemy)
            {
                let wince_unit = api.object_field(wince_f, enemy_head);
                let stop_unit = api.object_field(stop_f, enemy_head);
                if settings.instant_stagger && matches_filter {
                    let _ = state
                        .enemy_wince_baselines
                        .entry(enemy_addr)
                        .or_insert_with(|| {
                            let w_max = wince_unit
                                .and_then(|u| api.f32_field(max_f, u))
                                .filter(|v| v.is_finite() && *v > 0.0)
                                .unwrap_or(100.0);
                            let s_max = stop_unit
                                .and_then(|u| api.f32_field(max_f, u))
                                .filter(|v| v.is_finite() && *v > 0.0)
                                .unwrap_or(100.0);
                            (w_max, s_max)
                        });
                    if let Some(u) = wince_unit {
                        let _ = api.set_f32_field(max_f, u, 1.0);
                        let _ = api.set_f32_field(cur_f, u, 0.0);
                    }
                    if let Some(u) = stop_unit {
                        let _ = api.set_f32_field(max_f, u, 1.0);
                        let _ = api.set_f32_field(cur_f, u, 0.0);
                    }
                } else if let Some((w_max, s_max)) = state.enemy_wince_baselines.remove(&enemy_addr)
                {
                    if let Some(u) = wince_unit {
                        let _ = api.set_f32_field(max_f, u, w_max);
                    }
                    if let Some(u) = stop_unit {
                        let _ = api.set_f32_field(max_f, u, s_max);
                    }
                }
            }

            // Move enemies to player
            if matches_filter
                && move_to_player
                && let Some([px, py, pz]) = snapshot.player_pos
            {
                let yaw = snapshot.camera_yaw.unwrap_or(0.0);
                let fwd_x = -yaw.sin();
                let fwd_z = -yaw.cos();
                let right_x = yaw.cos();
                let right_z = -yaw.sin();
                let spread = (moved_index as f32 - 1.5) * 0.9;
                let row = (moved_index / 4) as f32;
                let dist = 3.2 + row * 1.4;
                let target = Vec3::new(
                    px + fwd_x * dist + right_x * spread,
                    py + 0.1,
                    pz + fwd_z * dist + right_z * spread,
                );
                self.warp_character(api, enemy, target);
                moved_index += 1;
            }

            let pos = self
                .convenience
                .char_get_position
                .and_then(|getter| api.vec3(getter, enemy));

            if matches_filter && settings.freeze_enemies {
                active_addrs.push(enemy_addr);
                let _ = self.set_character_controller_enabled(api, enemy, false);
                state.enemies_frozen = true;
                let frozen_pos = *state
                    .frozen_enemy_positions
                    .entry(enemy_addr)
                    .or_insert_with(|| pos.map_or([0.0, 0.0, 0.0], |p| [p.x, p.y, p.z]));
                self.set_character_position(
                    api,
                    enemy,
                    Vec3::new(frozen_pos[0], frozen_pos[1], frozen_pos[2]),
                    false,
                );
            } else if unfreezing {
                let _ = self.set_character_controller_enabled(api, enemy, true);
                if let Some([fx, fy, fz]) = state.frozen_enemy_positions.remove(&enemy_addr) {
                    self.set_character_position(api, enemy, Vec3::new(fx, fy, fz), true);
                }
            }

            if collect_enemies
                && snapshot.esp_enemy_count < MAX_ESP_ENEMIES
                && let Some(p) = pos
            {
                let within_range = snapshot.player_pos.is_none_or(|[px, py, pz]| {
                    let dx = p.x - px;
                    let dy = p.y - py;
                    let dz = p.z - pz;
                    (dx * dx + dy * dy + dz * dz) <= max_dist_sq
                });
                if within_range {
                    snapshot.esp_enemies[snapshot.esp_enemy_count] = EnemyEspEntry {
                        pos: [p.x, p.y, p.z],
                        name: kind_id.and_then(|kind| enemy_name(kind as u32)),
                        current_hp: cur_hp,
                        max_hp,
                    };
                    snapshot.esp_enemy_count += 1;
                }
            }
        }

        kind_counts.sort_by_key(|(kid, _)| *kid);
        let kc_len = kind_counts.len().min(MAX_ENEMY_KINDS);
        for (i, &(kind_id, count)) in kind_counts.iter().take(kc_len).enumerate() {
            snapshot.enemy_kinds[i] = EnemyKindEntry { kind_id, count };
        }
        snapshot.enemy_kind_count = kc_len;

        state
            .enemy_last_hp
            .retain(|addr, _| live_hp_addrs.contains(addr));
        state
            .enemy_speed_baselines
            .retain(|addr, _| live_hp_addrs.contains(addr));
        state
            .enemy_scale_baselines
            .retain(|addr, _| live_hp_addrs.contains(addr));
        state
            .enemy_hp_baselines
            .retain(|addr, _| live_hp_addrs.contains(addr));
        super::hooks::set_alive_enemy_addrs(&live_hp_addrs, &live_body_addrs);
        snapshot.total_damage_dealt = state.total_damage_dealt;
        snapshot.max_hit_damage = state.max_hit_damage;

        if restoring_invis {
            state.hidden_enemy_objects.clear();
        }
        if !settings.instant_stagger {
            state.enemy_wince_baselines.clear();
        }
        if settings.freeze_enemies {
            state
                .frozen_enemy_positions
                .retain(|addr, _| active_addrs.contains(addr));
        } else if unfreezing {
            state.frozen_enemy_positions.clear();
            state.enemies_frozen = false;
        }
    }

    pub(super) fn read_object_local_scale(&self, api: Api, go: Object) -> Option<[f32; 3]> {
        let tf = api.object(self.camera.go_get_transform?, go)?;
        let scale = api.vec3(self.convenience.transform_get_local_scale?, tf)?;
        Some([scale.x, scale.y, scale.z])
    }

    pub(super) fn write_object_local_scale(&self, api: Api, go: Object, scale: [f32; 3]) {
        if let (Some(get_tf), Some(set_scale)) = (
            self.camera.go_get_transform,
            self.convenience.transform_set_local_scale,
        ) && let Some(tf) = api.object(get_tf, go)
        {
            let _ = api.set_vec3(set_scale, tf, Vec3::new(scale[0], scale[1], scale[2]));
        }
    }
}
