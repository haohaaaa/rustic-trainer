use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::sanitize_f32;

pub(crate) const BODY_SHAPE_MIN: f32 = 0.2;
pub(crate) const BODY_SHAPE_MAX: f32 = 3.0;
pub(crate) const BODY_SLIDER_MAX: f32 = 1.8;
pub(crate) const NEUTRAL_SCALE: [f32; 3] = [1.0; 3];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct BodyShape {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    sliders: BTreeMap<String, f32>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub bones: BTreeMap<String, [f32; 3]>,
    pub keep_children_size: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub paused: bool,
    #[serde(skip)]
    pub preview_original: bool,
}

impl Default for BodyShape {
    fn default() -> Self {
        Self {
            sliders: BTreeMap::new(),
            bones: BTreeMap::new(),
            keep_children_size: true,
            paused: false,
            preview_original: false,
        }
    }
}

impl BodyShape {
    pub(crate) fn scale(&self, id: &str) -> f32 {
        self.sliders.get(id).copied().unwrap_or(1.0)
    }

    pub(crate) fn set_scale(&mut self, id: &str, value: f32) {
        if value == 1.0 {
            self.sliders.remove(id);
        } else {
            self.sliders.insert(id.to_owned(), value);
        }
    }

    pub(crate) fn set_bone(&mut self, name: &str, scale: [f32; 3]) {
        if scale == NEUTRAL_SCALE {
            self.bones.remove(name);
        } else {
            self.bones.insert(name.to_owned(), scale);
        }
    }

    pub(crate) fn has_adjustments(&self) -> bool {
        !self.sliders.is_empty() || !self.bones.is_empty()
    }

    fn sanitized(&mut self) {
        let scale = |v| sanitize_f32(v, 1.0, BODY_SHAPE_MIN, BODY_SHAPE_MAX);
        self.sliders.retain(|_, value| {
            *value = scale(*value);
            *value != 1.0
        });
        self.bones.retain(|name, value| {
            *value = value.map(scale);
            !name.is_empty() && *value != NEUTRAL_SCALE
        });
    }

    fn needs_sanitizing(&self) -> bool {
        let scale = BODY_SHAPE_MIN..=BODY_SHAPE_MAX;
        self.sliders
            .values()
            .any(|value| *value == 1.0 || !scale.contains(value))
            || self.bones.iter().any(|(name, factors)| {
                name.is_empty()
                    || *factors == NEUTRAL_SCALE
                    || factors.iter().any(|value| !scale.contains(value))
            })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum BodyShapeCharacter {
    Leon,
    Ashley,
    Ada,
    Luis,
    Krauser,
    Hunk,
    Wesker,
}

impl BodyShapeCharacter {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Leon => "Leon",
            Self::Ashley => "Ashley",
            Self::Ada => "Ada",
            Self::Luis => "Luis",
            Self::Krauser => "Krauser",
            Self::Hunk => "HUNK",
            Self::Wesker => "Wesker",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct BodyShapes {
    leon: Arc<BodyShape>,
    ashley: Arc<BodyShape>,
    ada: Arc<BodyShape>,
    luis: Arc<BodyShape>,
    krauser: Arc<BodyShape>,
    hunk: Arc<BodyShape>,
    wesker: Arc<BodyShape>,
}

impl BodyShapes {
    pub(super) fn has_adjustments(&self) -> bool {
        [
            &self.leon,
            &self.ashley,
            &self.ada,
            &self.luis,
            &self.krauser,
            &self.hunk,
            &self.wesker,
        ]
        .into_iter()
        .any(|profile| profile.has_adjustments())
    }

    fn profiles_mut(&mut self) -> [&mut Arc<BodyShape>; 7] {
        [
            &mut self.leon,
            &mut self.ashley,
            &mut self.ada,
            &mut self.luis,
            &mut self.krauser,
            &mut self.hunk,
            &mut self.wesker,
        ]
    }

    pub(crate) fn profile_mut(&mut self, character: BodyShapeCharacter) -> &mut Arc<BodyShape> {
        let [leon, ashley, ada, luis, krauser, hunk, wesker] = self.profiles_mut();
        match character {
            BodyShapeCharacter::Leon => leon,
            BodyShapeCharacter::Ashley => ashley,
            BodyShapeCharacter::Ada => ada,
            BodyShapeCharacter::Luis => luis,
            BodyShapeCharacter::Krauser => krauser,
            BodyShapeCharacter::Hunk => hunk,
            BodyShapeCharacter::Wesker => wesker,
        }
    }

    pub(crate) fn get(&self, character: BodyShapeCharacter) -> &Arc<BodyShape> {
        match character {
            BodyShapeCharacter::Leon => &self.leon,
            BodyShapeCharacter::Ashley => &self.ashley,
            BodyShapeCharacter::Ada => &self.ada,
            BodyShapeCharacter::Luis => &self.luis,
            BodyShapeCharacter::Krauser => &self.krauser,
            BodyShapeCharacter::Hunk => &self.hunk,
            BodyShapeCharacter::Wesker => &self.wesker,
        }
    }

    pub(super) fn sanitized(mut self) -> Self {
        for profile in self.profiles_mut() {
            if profile.needs_sanitizing() {
                Arc::make_mut(profile).sanitized();
            }
        }
        self
    }
}
