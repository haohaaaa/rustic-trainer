use crate::config::{ActionVoicePreset, CheatSettings, MotionBankPreset, SkeletonPreset};
use crate::game::{PartnerMotionBankRequest, PartnerMotionBankView};

use super::runtime::PresentationItem;
use super::{OutfitTarget, RecommendedRig};

#[derive(Clone, Copy, Default)]
pub(super) struct Presentation {
    pub skeleton: Option<SkeletonPreset>,
    pub motion_bank: Option<MotionBankPreset>,
    pub action_voice: Option<ActionVoicePreset>,
}

impl Presentation {
    pub fn read(
        rig: Option<&RecommendedRig>,
        items: &[PresentationItem],
        target: OutfitTarget,
    ) -> Result<Self, String> {
        let mut result = Self::default();
        if items.is_empty() {
            return Ok(result);
        }
        let rig = rig.ok_or("This entry does not recommend presentation settings.")?;
        for item in items {
            use PresentationItem::*;
            if target == OutfitTarget::Partner && *item != MotionBank {
                return Err(format!("{} is unavailable for the partner.", item.label()));
            }
            match item {
                Skeleton => {
                    result.skeleton = Some(match rig.skeleton.as_deref() {
                        Some("original") => SkeletonPreset::Original,
                        Some("ada" | "ada_heels") => SkeletonPreset::Ada,
                        Some("ada_flat") => SkeletonPreset::AdaFlat,
                        Some("ashley" | "ashley_flat") => SkeletonPreset::Ashley,
                        Some("ashley_heels") => SkeletonPreset::AshleyHeels,
                        _ => return Err("Unknown or missing recommended skeleton.".to_owned()),
                    })
                }
                MotionBank => {
                    result.motion_bank = Some(match rig.motion_bank.as_deref() {
                        Some("original") => MotionBankPreset::Original,
                        Some("ada") => MotionBankPreset::Ada,
                        Some("ashley") => MotionBankPreset::Ashley,
                        _ => return Err("Unknown or missing recommended motion bank.".to_owned()),
                    })
                }
                ActionVoice => {
                    result.action_voice = Some(match rig.action_voice.as_deref() {
                        Some("original") => ActionVoicePreset::Original,
                        Some("ada") => ActionVoicePreset::Ada,
                        Some("ashley") => ActionVoicePreset::Ashley,
                        _ => return Err("Unknown or missing recommended action voice.".to_owned()),
                    })
                }
            }
        }
        Ok(result)
    }

    pub fn extend(&mut self, next: Self) {
        self.skeleton = next.skeleton.or(self.skeleton);
        self.motion_bank = next.motion_bank.or(self.motion_bank);
        self.action_voice = next.action_voice.or(self.action_voice);
    }
}

#[derive(Default)]
pub(super) struct PresentationState {
    skeleton: Option<(SkeletonPreset, SkeletonPreset)>,
    motion_bank: Option<(MotionBankPreset, MotionBankPreset)>,
    action_voice: Option<(ActionVoicePreset, ActionVoicePreset)>,
    partner_bank: Option<(MotionBankPreset, MotionBankPreset)>,
    suspended_partner_bank: Option<(usize, MotionBankPreset)>,
}

fn apply<T: Copy + Eq>(current: &mut T, applied: &mut Option<(T, T)>, desired: Option<T>) {
    if applied.map(|(_, value)| value) == desired {
        return;
    }
    if let Some((original, last)) = applied.take()
        && *current == last
    {
        *current = original;
    }
    if let Some(desired) = desired {
        *applied = Some((*current, desired));
        *current = desired;
    }
}

impl PresentationState {
    pub fn suspend_partner_bank(&mut self, actor: usize, preset: MotionBankPreset) {
        self.suspended_partner_bank = Some((actor, preset));
    }

    pub fn sync(
        &mut self,
        settings: &mut CheatSettings,
        player: Presentation,
        partner: Presentation,
        partner_view: Option<PartnerMotionBankView>,
    ) -> Option<PartnerMotionBankRequest> {
        apply(
            &mut settings.skeleton_preset,
            &mut self.skeleton,
            player.skeleton,
        );
        apply(
            &mut settings.motion_bank_preset,
            &mut self.motion_bank,
            player.motion_bank,
        );
        apply(
            &mut settings.action_voice_preset,
            &mut self.action_voice,
            player.action_voice,
        );
        let Some(view) = partner_view else {
            if partner.motion_bank.is_none() && self.suspended_partner_bank.is_none() {
                self.partner_bank = None;
            }
            return None;
        };
        let mut preset = view.preset;
        if let Some((actor, suspended)) = self.suspended_partner_bank.take() {
            if actor == view.actor {
                preset = suspended;
            } else {
                self.partner_bank = None;
            }
        }
        apply(&mut preset, &mut self.partner_bank, partner.motion_bank);
        (preset != view.preset).then(|| view.request(preset))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restores_previous_settings_and_keeps_an_explicit_edit() {
        let mut settings = CheatSettings {
            skeleton_preset: SkeletonPreset::Ashley,
            motion_bank_preset: MotionBankPreset::Ada,
            ..CheatSettings::default()
        };
        let mut state = PresentationState::default();
        let default = Presentation::default();
        let ada = Presentation {
            skeleton: Some(SkeletonPreset::AdaFlat),
            motion_bank: Some(MotionBankPreset::Ashley),
            ..default
        };
        state.sync(&mut settings, ada, default, None);
        assert_eq!(settings.skeleton_preset, SkeletonPreset::AdaFlat);
        assert_eq!(settings.motion_bank_preset, MotionBankPreset::Ashley);
        settings.motion_bank_preset = MotionBankPreset::Original;
        state.sync(&mut settings, default, default, None);
        assert_eq!(settings.skeleton_preset, SkeletonPreset::Ashley);
        assert_eq!(settings.motion_bank_preset, MotionBankPreset::Original);
    }
}
