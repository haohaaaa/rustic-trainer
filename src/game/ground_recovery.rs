use std::time::{Duration, Instant};

use crate::Snapshot;
use crate::abi::{Api, Method, Object, Vec3};
use crate::config::CheatSettings;

use super::{
    AimRaycast, CHAINSAW_GROUND_ADSORBER, CHARACTER_BODY_UPDATER, CHARACTER_CONTEXT, Game,
    GameState, PLAYER_BASE_CONTEXT,
};

const RECOVERY_INFO: &std::ffi::CStr = c"chainsaw.GroundAdsorber.RecoveryInformation";
const LANDING_TIMEOUT: Duration = Duration::from_secs(3);
const GROUND_SAMPLE_INTERVAL: Duration = Duration::from_millis(400);
const NATIVE_RECOVERY_HEIGHT: f32 = 3.0;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum GroundRecoveryStatus {
    #[default]
    Idle,
    Landing,
    Recovered,
    NoGround,
    Blocked,
    Failed,
}

#[derive(Default)]
pub(super) struct GroundRecovery {
    pub(super) status: GroundRecoveryStatus,
    pending: Option<PendingLanding>,
    last_sample: Option<Instant>,
    last_ground: Option<RecordedGround>,
}

impl GroundRecovery {
    pub(super) fn in_progress(&self) -> bool {
        self.pending.is_some()
    }

    fn finish(&mut self, status: GroundRecoveryStatus) {
        self.pending = None;
        self.status = status;
    }
}

#[derive(Clone, Copy)]
struct RecordedGround {
    player_addr: usize,
    stage: i32,
    floor: [f32; 3],
}

struct PendingLanding {
    ground: RecordedGround,
    deadline: Instant,
}

pub(super) struct GroundRecoveryMove {
    adsorber: Object,
    target: Vec3,
    rotation: Vec3,
}

pub(super) struct GroundRecoveryMethods {
    body_updater: Method,
    adsorber: Method,
    warp: Method,
    reset_velocity: Method,
    rotation: Method,
    grounded: Method,
    stage: Method,
    recovery_info: Method,
    recovery_enabled: Method,
    recovery_position: Method,
}

impl GroundRecoveryMethods {
    pub(super) fn resolve(api: Api) -> Option<Self> {
        let method = |ty, name, returns, count| api.method(ty, name, returns, count).ok();
        Some(Self {
            body_updater: method(
                PLAYER_BASE_CONTEXT,
                c"get_BodyUpdater",
                CHARACTER_BODY_UPDATER,
                0,
            )?,
            adsorber: method(
                CHARACTER_BODY_UPDATER,
                c"get_GroundAdsorber",
                CHAINSAW_GROUND_ADSORBER,
                0,
            )?,
            warp: method(
                CHAINSAW_GROUND_ADSORBER,
                c"warp(via.vec3, via.Quaternion, System.Boolean)",
                c"System.Void",
                3,
            )?,
            reset_velocity: method(
                CHAINSAW_GROUND_ADSORBER,
                c"resetVelocity",
                c"System.Void",
                0,
            )?,
            rotation: method(CHARACTER_CONTEXT, c"get_Rotation", c"via.Quaternion", 0)?,
            grounded: method(PLAYER_BASE_CONTEXT, c"get_IsGround", c"System.Boolean", 0)?,
            stage: method(
                CHARACTER_CONTEXT,
                c"get_CurrentStageID",
                c"chainsaw.StageID",
                0,
            )?,
            recovery_info: method(
                CHAINSAW_GROUND_ADSORBER,
                c"get_RecoveryInfo",
                RECOVERY_INFO,
                0,
            )?,
            recovery_enabled: method(RECOVERY_INFO, c"get_Enabled", c"System.Boolean", 0)?,
            recovery_position: method(RECOVERY_INFO, c"get_Position", c"via.vec3", 0)?,
        })
    }

    fn previous_ground(&self, api: Api, adsorber: Object) -> Option<Vec3> {
        let info = api.object(self.recovery_info, adsorber)?;
        if !api.boolean(self.recovery_enabled, info)? {
            return None;
        }
        api.vec3(self.recovery_position, info)
    }
}

impl Game {
    pub(super) fn prepare_ground_recovery(
        &self,
        api: Api,
        state: &mut GameState,
        player: Object,
        settings: &CheatSettings,
        requested: bool,
        snapshot: &Snapshot,
    ) -> Option<GroundRecoveryMove> {
        let recovery = &mut state.ground_recovery;
        let Some(methods) = &self.ground_recovery else {
            if requested {
                recovery.finish(GroundRecoveryStatus::Failed);
            }
            return None;
        };
        let now = Instant::now();
        let blocked =
            settings.ground_recovery_blocked() || state.player_control.has_partner_control();
        let read_stage = || api.integer(methods.stage, player).filter(|id| *id > 0);
        if let Some(pending) = &recovery.pending {
            let ground = pending.ground;
            let status = if !ground.matches(player.addr(), read_stage()) {
                Some(GroundRecoveryStatus::Idle)
            } else if blocked {
                Some(GroundRecoveryStatus::Blocked)
            } else if snapshot
                .player_pos
                .is_some_and(|pos| at_landing(pos, ground.floor))
                && self.recovery_player_grounded(api, methods, player)
            {
                recovery.last_ground = Some(ground);
                Some(GroundRecoveryStatus::Recovered)
            } else {
                (now >= pending.deadline).then_some(GroundRecoveryStatus::Failed)
            };
            if let Some(status) = status {
                recovery.finish(status);
            }
            return None;
        }
        if !requested {
            if !blocked
                && !snapshot.game_cursor_active
                && recovery
                    .last_sample
                    .is_none_or(|last| now - last >= GROUND_SAMPLE_INTERVAL)
            {
                recovery.last_sample = Some(now);
                let stage = read_stage();
                recovery.last_ground = recovery
                    .last_ground
                    .filter(|ground| ground.matches(player.addr(), stage));
                if let (Some(stage), Some(position)) = (stage, snapshot.player_pos)
                    && self.recovery_player_grounded(api, methods, player)
                    && let Some(floor) = self.recovery_floor(api, position, 0.35, 0.7)
                {
                    recovery.last_ground = Some(RecordedGround {
                        player_addr: player.addr(),
                        stage,
                        floor,
                    });
                }
            }
            return None;
        }
        if blocked
            || snapshot.game_cursor_active
            || self.is_pause_menu_open(api)
            || self.is_timeline_event_active(api)
        {
            recovery.finish(GroundRecoveryStatus::Blocked);
            return None;
        }
        let placement = (|| {
            Some((
                read_stage()?,
                snapshot.player_pos?,
                api.object(methods.adsorber, api.object(methods.body_updater, player)?)?,
                api.vec3(methods.rotation, player)?,
            ))
        })();
        let Some((stage, position, adsorber, rotation)) = placement else {
            recovery.finish(GroundRecoveryStatus::Failed);
            return None;
        };
        let floor = self
            .recovery_floor(api, position, 0.4, 40.0)
            .or_else(|| {
                let saved = recovery
                    .last_ground
                    .filter(|ground| ground.matches(player.addr(), Some(stage)))?;
                self.recovery_floor(api, saved.floor, 0.4, 0.8)
            })
            .or_else(|| {
                let origin = methods.previous_ground(api, adsorber)?;
                let height = NATIVE_RECOVERY_HEIGHT;
                self.recovery_floor(api, [origin.x, origin.y, origin.z], height, height * 2.0)
            });
        let Some(floor) = floor else {
            recovery.finish(GroundRecoveryStatus::NoGround);
            return None;
        };
        recovery.status = GroundRecoveryStatus::Landing;
        recovery.pending = Some(PendingLanding {
            ground: RecordedGround {
                player_addr: player.addr(),
                stage,
                floor,
            },
            deadline: now + LANDING_TIMEOUT,
        });
        Some(GroundRecoveryMove {
            adsorber,
            target: Vec3::new(floor[0], floor[1] + 0.2, floor[2]),
            rotation,
        })
    }

    fn recovery_player_grounded(
        &self,
        api: Api,
        methods: &GroundRecoveryMethods,
        player: Object,
    ) -> bool {
        api.boolean(methods.grounded, player) == Some(true)
            && self
                .convenience
                .player_get_state
                .and_then(|get| api.u64(get, player))
                .is_some_and(super::player::player_recovery_has_landed)
    }

    pub(super) fn apply_ground_recovery(
        &self,
        api: Api,
        recovery: &mut GroundRecovery,
        placement: GroundRecoveryMove,
    ) {
        let warped = self.ground_recovery.as_ref().and_then(|methods| {
            api.call_vec3_quat_bool(
                methods.warp,
                placement.adsorber,
                placement.target,
                placement.rotation,
                true,
            )?;
            api.call_void(methods.reset_velocity, placement.adsorber)
        });
        if warped.is_none() {
            recovery.finish(GroundRecoveryStatus::Failed);
        }
    }

    fn recovery_floor(
        &self,
        api: Api,
        [x, y, z]: [f32; 3],
        probe_above: f32,
        distance: f32,
    ) -> Option<[f32; 3]> {
        let floor = self.cast_walkable_ground(api, [x, y + probe_above, z], distance)?;
        let [x, y, z] = floor;
        let supported = [(0.2, 0.0), (-0.2, 0.0), (0.0, 0.2), (0.0, -0.2)]
            .into_iter()
            .all(|(dx, dz)| {
                self.cast_walkable_ground(api, [x + dx, y + 0.4, z + dz], 0.8)
                    .is_some_and(|point| (point[1] - y).abs() <= 0.3)
            });
        let clear_above = supported
            && self.cast_ray_world(api, [x, y + 0.2, z], [0.0, 1.0, 0.0], 1.6) == AimRaycast::Miss;
        clear_above.then_some(floor)
    }
}

impl RecordedGround {
    fn matches(self, player_addr: usize, stage: Option<i32>) -> bool {
        self.player_addr == player_addr && Some(self.stage) == stage
    }
}

fn at_landing(position: [f32; 3], floor: [f32; 3]) -> bool {
    (position[1] - floor[1]).abs() <= 0.75
        && (position[0] - floor[0]).hypot(position[2] - floor[2]) <= 2.0
}
