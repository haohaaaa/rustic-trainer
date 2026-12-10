use std::cell::Cell;
use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::abi::{
    Api, Field, HOOK_CALL_ORIGINAL, HOOK_SKIP_ORIGINAL, Method, Object, TypeDefinitionHandle,
};

use super::preview::valid_id;

const MANAGER: &std::ffi::CStr = c"chainsaw.SoundGame10Manager";
// chainsaw.SoundGame10Manager.VolumeType.BGM
const BGM_VOLUME: i32 = 2;

const STATE_PRESENT: u64 = 1 << 32;
static LOCKED_BGM: AtomicU64 = AtomicU64::new(0);
static GAME_BGM_STATE: AtomicU64 = AtomicU64::new(0);
thread_local! {
    static ALLOW_BGM_WRITE: Cell<bool> = const { Cell::new(false) };
}

fn pack_state(value: u32) -> u64 {
    STATE_PRESENT | u64::from(value)
}

fn unpack_state(packed: u64) -> Option<u32> {
    (packed & STATE_PRESENT != 0).then_some(packed as u32)
}

unsafe extern "C" fn pre_lock_bgm_state(
    argc: i32,
    argv: *mut *mut c_void,
    _types: *mut TypeDefinitionHandle,
    _return_address: u64,
) -> i32 {
    if ALLOW_BGM_WRITE.get() {
        return HOOK_CALL_ORIGINAL;
    }
    let Some(locked) = unpack_state(LOCKED_BGM.load(Ordering::Acquire)) else {
        return HOOK_CALL_ORIGINAL;
    };
    if argc >= 3 && !argv.is_null() {
        let requested = unsafe { (*argv.add(2)).addr() as u32 };
        if requested != locked {
            GAME_BGM_STATE.store(pack_state(requested), Ordering::Release);
            return HOOK_SKIP_ORIGINAL;
        }
    }
    HOOK_CALL_ORIGINAL
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BgmTrack {
    SaveRoom,
    AlternateSaveRoom,
    Merchant,
    RangeMenu,
    RangeGame,
    RangeResults,
}

impl BgmTrack {
    pub(crate) const ALL: [Self; 6] = [
        Self::SaveRoom,
        Self::AlternateSaveRoom,
        Self::Merchant,
        Self::RangeMenu,
        Self::RangeGame,
        Self::RangeResults,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::SaveRoom => "Save room",
            Self::AlternateSaveRoom => "Save room (alternate)",
            Self::Merchant => "Merchant",
            Self::RangeMenu => "Shooting range menu",
            Self::RangeGame => "Shooting range game",
            Self::RangeResults => "Shooting range results",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BgmAction {
    Select(BgmTrack),
    FollowGame,
    Mute(bool),
}

#[derive(Clone, Copy, Default)]
pub(crate) struct BgmView {
    pub tracks: [bool; BgmTrack::ALL.len()],
    pub selected: Option<BgmTrack>,
    pub volume: Option<i32>,
    pub muted_by_trainer: bool,
}

struct Methods {
    get_volume_array: Method,
    array_len: Method,
    array_get: Method,
    set_volume: Method,
    get_state: Method,
    set_state: Method,
    track_ids: [Option<Field>; BgmTrack::ALL.len()],
}

impl Methods {
    fn resolve(api: Api) -> Option<Self> {
        let method = |name, ty, count| api.method(MANAGER, name, ty, count).ok();
        Some(Self {
            get_volume_array: method(c"get_Volumes", c"System.Int32[]", 0)?,
            array_len: api
                .method(c"System.Array", c"get_Length", c"System.Int32", 0)
                .ok()?,
            array_get: api
                .method(c"System.Int32[]", c"Get(System.Int32)", c"System.Int32", 1)
                .ok()?,
            set_volume: method(c"setVolume", c"System.Void", 2)?,
            get_state: method(c"get_BgmState", c"System.UInt32", 0)?,
            set_state: {
                let set_state = method(c"set_BgmState", c"System.Void", 1)?;
                let _ = api.add_hook(set_state, Some(pre_lock_bgm_state), None, false);
                set_state
            },
            track_ids: [
                c"_StateBgmSave",
                c"_StateBgmSaveEx",
                c"_StateBgmShopSelect",
                c"_StateBgmShootingMenu",
                c"_StateBgmShootingGame",
                c"_StateBgmShootingResult",
            ]
            .map(|name| api.field(MANAGER, name, c"System.UInt32")),
        })
    }

    fn volume(&self, api: Api, manager: Object) -> Option<i32> {
        let array = api.object(self.get_volume_array, manager)?;
        if api.integer(self.array_len, array)? <= BGM_VOLUME {
            return None;
        }
        api.integer_at(self.array_get, array, BGM_VOLUME)
    }

    fn apply_state(&self, api: Api, manager: Object, target: u32) -> Option<()> {
        let previous = ALLOW_BGM_WRITE.replace(true);
        let result = api.call_void_u32(self.set_state, manager, target);
        ALLOW_BGM_WRITE.set(previous);
        result
    }
}

#[derive(Clone, Copy)]
struct Override {
    original: i32,
    applied: i32,
}

#[derive(Default)]
pub(super) struct Bgm {
    methods: OnceLock<Option<Methods>>,
    manager: Option<usize>,
    volume: Option<Override>,
    track: Option<Override>,
}

impl Bgm {
    pub fn update(
        &mut self,
        api: Api,
        action: Option<BgmAction>,
    ) -> (BgmView, Option<Result<&'static str, &'static str>>) {
        let Some(methods) = self.methods.get_or_init(|| Methods::resolve(api)).as_ref() else {
            return (
                BgmView::default(),
                action.map(|_| Err("Music controls are unavailable.")),
            );
        };
        let Some(manager) = api.singleton(MANAGER) else {
            return (
                BgmView::default(),
                action.map(|_| Err("Game music is unavailable.")),
            );
        };
        if self.manager.replace(manager.addr()) != Some(manager.addr()) {
            LOCKED_BGM.store(0, Ordering::Release);
            GAME_BGM_STATE.store(0, Ordering::Release);
            self.volume = None;
            self.track = None;
        }
        let ids = methods.track_ids.map(|field| {
            let id = api.i32_field(field?, manager)?;
            valid_id(id as u32).then_some(id)
        });
        let state = api.integer(methods.get_state, manager);
        let volume = methods.volume(api, manager);
        if let Some(mut entry) = self.track
            && let Some(current) = state
            && current != entry.applied
        {
            entry.original = current;
            self.track = Some(entry);
            let _ = methods.apply_state(api, manager, entry.applied as u32);
        }
        if volume.is_some()
            && self
                .volume
                .is_some_and(|entry| Some(entry.applied) != volume)
        {
            self.volume = None;
        }
        let result = action.map(|action| match action {
            BgmAction::Select(track) => {
                let target = ids[track as usize].ok_or("This music state is unavailable.")?;
                let state = state.ok_or("Current music state is unavailable.")?;
                if self.track.is_none() {
                    GAME_BGM_STATE.store(0, Ordering::Release);
                }
                methods
                    .apply_state(api, manager, target as u32)
                    .ok_or("Could not select music.")?;
                LOCKED_BGM.store(pack_state(target as u32), Ordering::Release);
                self.track = Some(Override {
                    original: self.track.map_or(state, |entry| entry.original),
                    applied: target,
                });
                Ok(track.label())
            }
            BgmAction::FollowGame => {
                LOCKED_BGM.store(0, Ordering::Release);
                let latest = unpack_state(GAME_BGM_STATE.swap(0, Ordering::AcqRel));
                if let Some(entry) = self.track {
                    state.ok_or("Current music state is unavailable.")?;
                    let restore_target = latest.unwrap_or(entry.original as u32);
                    methods
                        .apply_state(api, manager, restore_target)
                        .ok_or("Could not restore game music.")?;
                    self.track = None;
                }
                Ok("Following game music")
            }
            BgmAction::Mute(true) => {
                let volume = volume.ok_or("Current BGM volume is unavailable.")?;
                if volume != 0 {
                    api.call_i32_i32(methods.set_volume, manager, BGM_VOLUME, 0)
                        .ok_or("Could not mute BGM.")?;
                    self.volume = Some(Override {
                        original: volume,
                        applied: 0,
                    });
                }
                Ok("BGM muted")
            }
            BgmAction::Mute(false) => {
                if let Some(entry) = self.volume {
                    volume.ok_or("Current BGM volume is unavailable.")?;
                    api.call_i32_i32(methods.set_volume, manager, BGM_VOLUME, entry.original)
                        .ok_or("Could not restore BGM volume.")?;
                    self.volume = None;
                }
                Ok("BGM volume restored")
            }
        });
        let view = BgmView {
            tracks: ids.map(|id| id.is_some() && state.is_some()),
            selected: self.track.and_then(|entry| {
                BgmTrack::ALL
                    .into_iter()
                    .find(|track| ids[*track as usize] == Some(entry.applied))
            }),
            volume: if action.is_some() {
                methods.volume(api, manager)
            } else {
                volume
            },
            muted_by_trainer: self.volume.is_some(),
        };
        (view, result)
    }

    pub fn restore(&mut self, api: Api) {
        if self.track.is_some() {
            self.update(api, Some(BgmAction::FollowGame));
        }
        if self.volume.is_some() {
            self.update(api, Some(BgmAction::Mute(false)));
        }
    }

    pub fn is_restored(&self) -> bool {
        self.track.is_none() && self.volume.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::{pack_state, unpack_state};

    #[test]
    fn packed_bgm_state_preserves_zero_and_high_bit_ids() {
        assert_eq!(unpack_state(0), None);
        assert_eq!(unpack_state(pack_state(0)), Some(0));
        assert_eq!(unpack_state(pack_state(669_616_846)), Some(669_616_846));
        assert_eq!(unpack_state(pack_state(3_533_571_252)), Some(3_533_571_252));
    }
}
