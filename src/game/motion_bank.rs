//! Runtime swaps of body motion banks for the player and the active partner.
//!
//! Vanilla RE4R ships `_Mercenaries/Animation/ch/cha8/motbank/cha8.motbank`, whose 16
//! `cha8_*.motlist` files share the exact same `BankID`s as Leon's `cha0.motbank` (`1000`,
//! `1001`, `5000`, `104`, `105`, `106`, `6000`, `7000`, etc.) while baking Ada's female
//! skeleton proportions and animations into every clip.
//!
//! Replacing only `DynamicMotionBank[0]` and calling `via.motion.Motion::setupMotionBank()`
//! preserves `DynamicMotionBank[1..N]` (Leon's weapon motbanks), giving true Ada animations
//! and proportions with zero PAK mods and 100% shooting, aiming, inventory, and story
//! interactions.

use std::collections::HashMap;
use std::ffi::CStr;

use crate::abi::{Api, Method, Object, RetainedObject};
use crate::config::MotionBankPreset;

use super::{Game, VIA_COMPONENT, VIA_GAME_OBJECT, VIA_MOTION};

const DYNAMIC_MOTION_BANK: &CStr = c"via.motion.DynamicMotionBank";
const MOTION_BANK_RESOURCE: &CStr = c"via.motion.MotionBankResource";
const MOTION_BANK_HOLDER: &CStr = c"via.motion.MotionBankResourceHolder";

pub(super) struct MotionBankMethods {
    go_get_component: Method,
    get_dynamic_bank_count: Method,
    get_dynamic_bank: Method,
    setup_motion_bank: Method,
    get_motion_bank: Method,
    set_motion_bank: Method,
    set_dynamic_bank_count: Option<Method>,
    set_dynamic_bank: Option<Method>,
}

impl MotionBankMethods {
    pub(super) fn resolve(api: Api) -> Option<Self> {
        Some(Self {
            go_get_component: api
                .method(
                    VIA_GAME_OBJECT,
                    c"getComponent(System.Type)",
                    VIA_COMPONENT,
                    1,
                )
                .ok()?,
            get_dynamic_bank_count: api
                .method(VIA_MOTION, c"getDynamicMotionBankCount", c"System.Int32", 0)
                .ok()?,
            get_dynamic_bank: api
                .method(VIA_MOTION, c"getDynamicMotionBank", DYNAMIC_MOTION_BANK, 1)
                .ok()?,
            setup_motion_bank: api
                .method(VIA_MOTION, c"setupMotionBank", c"System.Void", 0)
                .ok()?,
            get_motion_bank: api
                .method(
                    DYNAMIC_MOTION_BANK,
                    c"get_MotionBank",
                    MOTION_BANK_HOLDER,
                    0,
                )
                .ok()?,
            set_motion_bank: api
                .method(DYNAMIC_MOTION_BANK, c"set_MotionBank", c"System.Void", 1)
                .ok()?,
            set_dynamic_bank_count: api
                .method(
                    VIA_MOTION,
                    c"setDynamicMotionBankCount(System.Int32)",
                    c"System.Void",
                    1,
                )
                .ok(),
            set_dynamic_bank: api
                .method(
                    VIA_MOTION,
                    c"setDynamicMotionBank(System.Int32, via.motion.DynamicMotionBank)",
                    c"System.Void",
                    2,
                )
                .ok(),
        })
    }
}

#[derive(Default)]
pub(crate) struct MotionBankState {
    applied: Option<(usize, MotionBankPreset)>,
    original_holder: Option<(usize, RetainedObject)>,
    cached_holders: HashMap<MotionBankPreset, RetainedObject>,
    failed: Option<(usize, MotionBankPreset)>,
}

impl MotionBankState {
    pub(crate) fn is_overridden(&self) -> bool {
        self.applied
            .is_some_and(|(_, preset)| preset != MotionBankPreset::Original)
    }

    pub(crate) fn clear(&mut self) {
        self.applied = None;
        self.original_holder = None;
        self.cached_holders.clear();
        self.failed = None;
    }
}

#[derive(Clone, Copy)]
pub(crate) struct PartnerMotionBankView {
    revision: u64,
    pub actor: usize,
    pub preset: MotionBankPreset,
    pub error: Option<&'static str>,
}

impl PartnerMotionBankView {
    pub fn request(self, preset: MotionBankPreset) -> PartnerMotionBankRequest {
        PartnerMotionBankRequest {
            revision: self.revision,
            preset,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PartnerMotionBankRequest {
    revision: u64,
    preset: MotionBankPreset,
}

#[derive(Default)]
pub(crate) struct PartnerMotionBankState {
    revision: u64,
    target: Option<(usize, usize)>,
    active: Option<PartnerMotionBankOverride>,
    error: Option<&'static str>,
}

struct PartnerMotionBankOverride {
    original: RetainedObject,
    replacement: RetainedObject,
    _holder: RetainedObject,
    count: i32,
    preset: MotionBankPreset,
}

impl PartnerMotionBankState {
    pub(crate) fn clear(&mut self) {
        self.set_target(None);
    }

    fn set_target(&mut self, target: Option<(usize, usize)>) {
        if self.target != target {
            self.revision = self.revision.wrapping_add(1);
            self.target = target;
            self.active = None;
            self.error = None;
        }
    }

    pub(crate) fn view(&self) -> Option<PartnerMotionBankView> {
        let (actor, _) = self.target?;
        Some(PartnerMotionBankView {
            revision: self.revision,
            actor,
            preset: self
                .active
                .as_ref()
                .map_or(MotionBankPreset::Original, |bank| bank.preset),
            error: self.error,
        })
    }

    pub(super) fn is_overridden(&self) -> bool {
        self.active.is_some()
    }

    pub(super) fn owns_override_for(&self, context: Object) -> bool {
        self.active.is_some() && self.target.is_some_and(|(addr, _)| addr == context.addr())
    }

    pub(super) fn restore_request(&self) -> Option<PartnerMotionBankRequest> {
        self.active.as_ref()?;
        Some(self.view()?.request(MotionBankPreset::Original))
    }
}

impl Game {
    pub(crate) fn suspend_partner_motion_bank(
        &self,
        api: Api,
        state: &mut super::GameState,
        actor: Object,
    ) -> Result<Option<MotionBankPreset>, &'static str> {
        let bank = &mut state.partner_motion_bank;
        let Some(view) = bank.view().filter(|_| bank.owns_override_for(actor)) else {
            return Ok(None);
        };
        let error = "Could not restore the partner motion bank before changing outfits.";
        let body = self
            .convenience
            .char_body_game_object
            .and_then(|get_body| api.object(get_body, actor))
            .ok_or(error)?;
        let request = bank.restore_request();
        self.sync_partner_motion_bank(api, bank, (actor, body), request);
        if bank.owns_override_for(actor) {
            return Err(error);
        }
        Ok(Some(view.preset))
    }

    pub(super) fn sync_motion_bank(
        &self,
        api: Api,
        state: &mut super::GameState,
        player: Object,
        preset: MotionBankPreset,
    ) {
        let Some(methods) = self.motion_bank.as_ref() else {
            return;
        };
        let Some(get_body) = self.convenience.char_body_game_object else {
            return;
        };
        let Some(body_go) = api.object(get_body, player) else {
            return;
        };
        let body_addr = body_go.addr();

        if preset == MotionBankPreset::Original {
            let Some((saved_addr, _)) = state.motion_bank.applied.take() else {
                state.motion_bank.failed = None;
                return;
            };
            state.motion_bank.failed = None;
            if let Some((orig_addr, orig_holder)) = state.motion_bank.original_holder.take()
                && saved_addr == body_addr
                && orig_addr == body_addr
                && let Some((motion, dmb0)) = self.body_dmb0(api, methods, body_go)
            {
                let _ = api.call_object(methods.set_motion_bank, dmb0, orig_holder.get());
                let _ = api.call_void(methods.setup_motion_bank, motion);
                api.log(c"MotionBank: restored original DynamicMotionBank[0].");
            }
            return;
        }

        if state.motion_bank.applied == Some((body_addr, preset))
            || state.motion_bank.failed == Some((body_addr, preset))
        {
            return;
        }

        let Some(path) = preset.resource_path() else {
            return;
        };
        let Some((motion, dmb0)) = self.body_dmb0(api, methods, body_go) else {
            return;
        };

        if !state
            .motion_bank
            .original_holder
            .as_ref()
            .is_some_and(|(addr, _)| *addr == body_addr)
        {
            let Some(orig_mb) = api.object(methods.get_motion_bank, dmb0) else {
                return;
            };
            let Some(retained_orig) = api.retain(orig_mb) else {
                return;
            };
            state.motion_bank.original_holder = Some((body_addr, retained_orig));
        }

        if !state.motion_bank.cached_holders.contains_key(&preset) {
            let Some(holder) =
                api.create_resource_holder(MOTION_BANK_RESOURCE, path, MOTION_BANK_HOLDER)
            else {
                state.motion_bank.failed = Some((body_addr, preset));
                api.log_str(&format!(
                    "MotionBank: failed to create {} MotionBankResourceHolder.",
                    preset.label()
                ));
                return;
            };
            state.motion_bank.cached_holders.insert(preset, holder);
        }

        let Some(target_holder) = state.motion_bank.cached_holders.get(&preset) else {
            return;
        };
        if api
            .call_object(methods.set_motion_bank, dmb0, target_holder.get())
            .is_none()
            || api.call_void(methods.setup_motion_bank, motion).is_none()
        {
            state.motion_bank.failed = Some((body_addr, preset));
            api.log(c"MotionBank: failed to apply DynamicMotionBank[0] swap.");
            return;
        }

        state.motion_bank.applied = Some((body_addr, preset));
        state.motion_bank.failed = None;
        api.log_str(&format!(
            "MotionBank: swapped DynamicMotionBank[0] to {}.",
            preset.label()
        ));
    }

    fn body_dmb0(
        &self,
        api: Api,
        methods: &MotionBankMethods,
        body_go: Object,
    ) -> Option<(Object, Object)> {
        let motion_ty = api.runtime_type(VIA_MOTION)?;
        let motion = api.object_with_object(methods.go_get_component, body_go, motion_ty)?;
        let count = api.integer(methods.get_dynamic_bank_count, motion)?;
        if count <= 0 {
            return None;
        }
        let dmb0 = api.object_with_u32(methods.get_dynamic_bank, motion, 0)?;
        Some((motion, dmb0))
    }

    pub(super) fn sync_partner_motion_bank(
        &self,
        api: Api,
        state: &mut PartnerMotionBankState,
        partner: (Object, Object),
        request: Option<PartnerMotionBankRequest>,
    ) {
        let (context, body) = partner;
        let Some(methods) = self.motion_bank.as_ref() else {
            state.clear();
            return;
        };
        let (Some(set_count), Some(set_bank)) =
            (methods.set_dynamic_bank_count, methods.set_dynamic_bank)
        else {
            state.clear();
            return;
        };
        let Some(motion_ty) = api.runtime_type(VIA_MOTION) else {
            return;
        };
        let Some(motion) = api.object_with_object(methods.go_get_component, body, motion_ty) else {
            if !state.owns_override_for(context) {
                state.clear();
            }
            return;
        };
        state.set_target(Some((context.addr(), motion.addr())));
        if state.active.is_none()
            && api
                .object_with_u32(methods.get_dynamic_bank, motion, 0)
                .is_none()
        {
            state.clear();
            return;
        }
        let Some(request) = request.filter(|req| req.revision == state.revision) else {
            return;
        };

        let restore = |active: &PartnerMotionBankOverride| {
            api.call_i32_object(set_bank, motion, 0, active.original.get())
                .and_then(|()| api.set_integer(set_count, motion, active.count))
                .and_then(|()| api.call_void(methods.setup_motion_bank, motion))
                .filter(|()| {
                    api.integer(methods.get_dynamic_bank_count, motion) == Some(active.count)
                        && api
                            .object_with_u32(methods.get_dynamic_bank, motion, 0)
                            .is_some_and(|slot| slot == active.original.get())
                })
        };
        if let Some(active) = &state.active {
            if active.preset == request.preset && state.error.is_none() {
                return;
            }
            api.log(c"Partner motion bank: restoring original dynamic banks.");
            if restore(active).is_none() {
                state.error = Some("Could not restore partner motion bank");
                return;
            }
            state.active = None;
        }
        state.error = None;
        let Some(path) = request.preset.resource_path() else {
            api.log(c"Partner motion bank: restored original dynamic banks.");
            return;
        };

        let prepared = (|| {
            // Re-read slot zero after restoring a previous preset.
            let original = api.object_with_u32(methods.get_dynamic_bank, motion, 0)?;
            let original = api.retain(original)?;
            let count = api.integer(methods.get_dynamic_bank_count, motion)?;
            let next_count = count.checked_add(1)?;
            let holder =
                api.create_resource_holder(MOTION_BANK_RESOURCE, path, MOTION_BANK_HOLDER)?;
            let bank = api.retain(api.create_instance(DYNAMIC_MOTION_BANK)?)?;
            api.call_object(methods.set_motion_bank, bank.get(), holder.get())?;
            Some((original, count, next_count, bank, holder))
        })();
        let Some((original, count, next_count, bank, holder)) = prepared else {
            state.error = Some("Could not load partner motion bank");
            return;
        };
        let active = PartnerMotionBankOverride {
            original,
            replacement: bank,
            _holder: holder,
            count,
            preset: request.preset,
        };
        api.log_str(&format!(
            "Partner motion bank: applying {}.",
            request.preset.label()
        ));
        // Keep the original slot as a fallback for partner-only animation IDs.
        let installed = api
            .set_integer(set_count, motion, next_count)
            .and_then(|()| api.call_i32_object(set_bank, motion, count, active.original.get()))
            .and_then(|()| api.call_i32_object(set_bank, motion, 0, active.replacement.get()))
            .filter(|()| {
                api.integer(methods.get_dynamic_bank_count, motion) == Some(next_count)
                    && api
                        .object_with_u32(methods.get_dynamic_bank, motion, 0)
                        .is_some_and(|slot| slot.addr() == active.replacement.get().addr())
            })
            .and_then(|()| api.call_void(methods.setup_motion_bank, motion))
            .is_some();
        if installed {
            state.active = Some(active);
            api.log(c"Partner motion bank: applied.");
        } else {
            if restore(&active).is_none() {
                state.active = Some(active);
            }
            state.error = Some("Could not apply partner motion bank");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{MotionBankPreset, PartnerMotionBankState};

    #[test]
    fn partner_motion_requests_expire_when_the_partner_or_body_changes() {
        let mut state = PartnerMotionBankState::default();
        state.set_target(Some((1, 2)));
        let original = state.view().unwrap().request(MotionBankPreset::Ada);

        state.set_target(Some((1, 2)));
        assert_eq!(
            original,
            state.view().unwrap().request(MotionBankPreset::Ada)
        );
        state.set_target(Some((1, 3)));
        assert_ne!(
            original,
            state.view().unwrap().request(MotionBankPreset::Ada)
        );
        state.clear();
        assert!(state.view().is_none());
    }
}
