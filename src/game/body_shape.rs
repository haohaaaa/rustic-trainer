use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::{CStr, CString};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::abi::{Api, Method, Object, RetainedObject, Vec3};
use crate::config::{BodyShape, BodyShapeCharacter, BodyShapes, NEUTRAL_SCALE};

use super::{CHARACTER_CONTEXT, Game, GameState, VIA_GAME_OBJECT, VIA_JOINT, VIA_TRANSFORM};

pub(crate) mod sliders;
use sliders::{ROOT_SCALE, sliders};

pub(crate) type BoneCatalogs = [Arc<[String]>; 2];

const CHILDREN: &[(&str, &[&str])] = &[
    ("Hip", &["Spine_0", "L_Thigh", "R_Thigh"]),
    ("Spine_1", &["Spine_2"]),
    ("Spine_2", &["Neck_0", "L_Shoulder", "R_Shoulder"]),
    ("Neck_1", &["Head"]),
    ("L_Shoulder", &["L_UpperArm"]),
    ("R_Shoulder", &["R_UpperArm"]),
    ("L_UpperArm", &["L_Forearm"]),
    ("R_UpperArm", &["R_Forearm"]),
    ("L_Forearm", &["L_Hand"]),
    ("R_Forearm", &["R_Hand"]),
    ("L_Thigh", &["L_Shin"]),
    ("R_Thigh", &["R_Shin"]),
    ("L_Shin", &["L_Foot"]),
    ("R_Shin", &["R_Foot"]),
];

fn multiply(scale: &mut [f32; 3], factors: [f32; 3]) {
    for (value, factor) in scale.iter_mut().zip(factors) {
        *value *= factor;
    }
}

fn joint_factors(shape: &BodyShape) -> BTreeMap<&str, [f32; 3]> {
    let mut factors = BTreeMap::new();
    if shape.paused || shape.preview_original {
        return factors;
    }
    let mut direct = BTreeMap::new();
    let mut no_compensation = HashSet::new();
    for slider in sliders() {
        let scale = shape.scale(slider.id);
        if scale == 1.0 {
            continue;
        }
        for &name in slider.bones {
            let per_axis = slider.axes.map(|axis| if axis { scale } else { 1.0 });
            multiply(direct.entry(name).or_insert(NEUTRAL_SCALE), per_axis);
            if !slider.compensate {
                no_compensation.insert(name);
            }
        }
    }
    for (name, &scale) in &shape.bones {
        multiply(direct.entry(name.as_str()).or_insert(NEUTRAL_SCALE), scale);
        no_compensation.insert(name.as_str());
    }
    for (&name, &scale) in &direct {
        multiply(factors.entry(name).or_insert(NEUTRAL_SCALE), scale);
    }
    if shape.keep_children_size {
        for &(parent, children) in CHILDREN {
            if let Some(scale) = direct
                .get(parent)
                .filter(|_| !no_compensation.contains(parent))
            {
                for &child in children {
                    multiply(
                        factors.entry(child).or_insert(NEUTRAL_SCALE),
                        scale.map(f32::recip),
                    );
                }
            }
        }
    }

    factors.retain(|_, scale| *scale != NEUTRAL_SCALE);
    factors
}

#[derive(Clone, Copy)]
struct ScaleMethods {
    get: Method,
    set: Method,
}

impl ScaleMethods {
    fn resolve(api: Api, ty: &CStr) -> Option<Self> {
        Some(Self {
            get: api.method(ty, c"get_LocalScale", c"via.vec3", 0).ok()?,
            set: api
                .method(ty, c"set_LocalScale(via.vec3)", c"System.Void", 1)
                .ok()?,
        })
    }
}

pub(super) struct BodyShapeMethods {
    kind: Method,
    transform: Method,
    joint_by_name: Method,
    joint_scale: ScaleMethods,
    root_scale: Option<ScaleMethods>,
    catalog: Option<CatalogMethods>,
    child: Option<Method>,
    next: Option<Method>,
}

impl BodyShapeMethods {
    pub(super) fn resolve(api: Api) -> Option<Self> {
        let method = |ty, name, returns, params| api.method(ty, name, returns, params).ok();
        Some(Self {
            kind: method(
                CHARACTER_CONTEXT,
                c"get_KindID",
                c"chainsaw.CharacterKindID",
                0,
            )?,
            transform: method(VIA_GAME_OBJECT, c"get_Transform", VIA_TRANSFORM, 0)?,
            joint_by_name: method(VIA_TRANSFORM, c"getJointByName", VIA_JOINT, 1)?,
            joint_scale: ScaleMethods::resolve(api, VIA_JOINT)?,
            root_scale: ScaleMethods::resolve(api, VIA_TRANSFORM),
            catalog: CatalogMethods::resolve(api),
            child: method(VIA_TRANSFORM, c"get_Child", VIA_TRANSFORM, 0),
            next: method(VIA_TRANSFORM, c"get_Next", VIA_TRANSFORM, 0),
        })
    }

    fn character(&self, api: Api, actor: Object) -> Option<BodyShapeCharacter> {
        use BodyShapeCharacter::{Ada, Ashley, Hunk, Krauser, Leon, Luis, Wesker};
        match api.integer(self.kind, actor)? {
            100_000 | 600_000 => Some(Leon),
            110_000 | 200_030 => Some(Ashley),
            200_031 | 380_000 | 600_004 => Some(Ada),
            200_032 | 600_001 => Some(Luis),
            600_002 => Some(Krauser),
            600_003 => Some(Hunk),
            600_005 => Some(Wesker),
            _ => None,
        }
    }
}

struct CatalogMethods {
    joints: Method,
    array_length: Method,
    array_get: Method,
    joint_name: Method,
    string_length: Method,
    string_char: Method,
}

impl CatalogMethods {
    fn resolve(api: Api) -> Option<Self> {
        let method = |ty, name, returns, params| api.method(ty, name, returns, params).ok();
        Some(Self {
            joints: method(VIA_TRANSFORM, c"get_Joints", c"via.Joint[]", 0)?,
            array_length: method(c"System.Array", c"get_Length", c"System.Int32", 0)?,
            array_get: method(c"via.Joint[]", c"Get(System.Int32)", VIA_JOINT, 1).or_else(
                || {
                    method(
                        c"System.Array",
                        c"GetValue(System.Int32)",
                        c"System.Object",
                        1,
                    )
                },
            )?,
            joint_name: method(VIA_JOINT, c"get_Name", c"System.String", 0)?,
            string_length: method(c"System.String", c"get_Length", c"System.Int32", 0)?,
            string_char: method(
                c"System.String",
                c"get_Chars(System.Int32)",
                c"System.Char",
                1,
            )?,
        })
    }

    fn array(&self, api: Api, transform: Object) -> Option<(Object, i32)> {
        let array = api.object(self.joints, transform)?;
        Some((array, api.integer(self.array_length, array)?))
    }

    fn read_name(&self, api: Api, joint: Object) -> Option<String> {
        let name = api.object(self.joint_name, joint)?;
        api.string_value(self.string_length, self.string_char, name)
    }
}

struct LocalScale {
    object: RetainedObject,
    applied: Option<AppliedScale>,
}

impl LocalScale {
    fn new(api: Api, object: Object) -> Option<Self> {
        Some(Self {
            object: api.retain(object)?,
            applied: None,
        })
    }
}

struct AppliedScale {
    original: Vec3,
    written: Vec3,
}

impl LocalScale {
    fn update(&mut self, api: Api, methods: ScaleMethods, factors: [f32; 3]) -> bool {
        if factors == [1.0; 3] && self.applied.is_none() {
            return true;
        }
        let joint = self.object.get();
        let Some(current) = api.vec3(methods.get, joint) else {
            return false;
        };
        // Animation or another override can supply a new base between frames.
        let original = self
            .applied
            .as_ref()
            .filter(|scale| same_scale(current, scale.written))
            .map_or(current, |scale| scale.original);
        let next = Vec3::new(
            original.x * factors[0],
            original.y * factors[1],
            original.z * factors[2],
        );
        if ![next.x, next.y, next.z].into_iter().all(f32::is_finite)
            || (!same_scale(next, current) && api.set_vec3(methods.set, joint, next).is_none())
        {
            return false;
        }
        self.applied = (factors != [1.0; 3]).then_some(AppliedScale {
            original,
            written: next,
        });
        true
    }
}

fn same_scale(a: Vec3, b: Vec3) -> bool {
    (a.x - b.x).abs() < 0.00001 && (a.y - b.y).abs() < 0.00001 && (a.z - b.z).abs() < 0.00001
}

struct BoneScale {
    name: String,
    scale: LocalScale,
    factors: [f32; 3],
    attached: bool,
}

struct BodyShapeTarget {
    body: RetainedObject,
    root: LocalScale,
    root_factor: f32,
    shape: Arc<BodyShape>,
    joints: HashMap<usize, BoneScale>,
    catalog: Arc<[String]>,
    last_scan: Option<Instant>,
}

impl BodyShapeTarget {
    fn new(api: Api, methods: &BodyShapeMethods, body: Object) -> Option<Self> {
        let transform = api.object(methods.transform, body)?;
        Some(Self {
            body: api.retain(body)?,
            root: LocalScale::new(api, transform)?,
            root_factor: 1.0,
            shape: Arc::default(),
            joints: HashMap::new(),
            catalog: Arc::default(),
            last_scan: None,
        })
    }

    fn add_bone(
        api: Api,
        joints: &mut HashMap<usize, BoneScale>,
        previous: &mut HashMap<usize, BoneScale>,
        object: Object,
        name: impl FnOnce() -> Option<String>,
    ) {
        let address = object.addr();
        if joints.contains_key(&address) {
            return;
        }
        if let Some(mut bone) = previous.remove(&address) {
            bone.attached = true;
            joints.insert(address, bone);
        } else if let Some(name) = name()
            && let Some(scale) = LocalScale::new(api, object)
        {
            joints.insert(
                address,
                BoneScale {
                    name,
                    scale,
                    factors: NEUTRAL_SCALE,
                    attached: true,
                },
            );
        }
    }

    fn scan(&mut self, api: Api, methods: &BodyShapeMethods, shape: &BodyShape) {
        let mut joints = HashMap::new();
        let mut visited = HashSet::new();
        let mut transforms = vec![self.root.object.get()];
        let fallback_names: HashSet<_> = sliders()
            .flat_map(|slider| slider.bones.iter().copied())
            .chain(CHILDREN.iter().flat_map(|&(parent, children)| {
                std::iter::once(parent).chain(children.iter().copied())
            }))
            .collect();
        while let Some(transform) = transforms.pop() {
            if !visited.insert(transform.addr()) {
                continue;
            }
            if let Some(child) = methods.child.and_then(|m| api.object(m, transform)) {
                transforms.push(child);
            }
            if transform != self.root.object.get()
                && let Some(next) = methods.next.and_then(|m| api.object(m, transform))
            {
                transforms.push(next);
            }
            let mut enumerated = false;
            if let Some(catalog) = &methods.catalog
                && let Some((array, count)) = catalog.array(api, transform)
            {
                for index in 0..count {
                    if let Some(joint) = api.object_with_i32(catalog.array_get, array, index) {
                        Self::add_bone(api, &mut joints, &mut self.joints, joint, || {
                            catalog.read_name(api, joint)
                        });
                        enumerated |= joints.contains_key(&joint.addr());
                    }
                }
            }
            if !enumerated && transform == self.root.object.get() {
                for name in fallback_names
                    .iter()
                    .copied()
                    .chain(shape.bones.keys().map(String::as_str))
                {
                    if let Some(name_arg) = CString::new(name)
                        .ok()
                        .and_then(|name| api.create_managed_string(&name))
                        && let Some(joint) =
                            api.object_with_object(methods.joint_by_name, transform, name_arg)
                    {
                        Self::add_bone(api, &mut joints, &mut self.joints, joint, || {
                            Some(name.to_owned())
                        });
                    }
                }
            }
        }

        let mut names: Vec<_> = joints.values().map(|bone| bone.name.clone()).collect();
        names.sort_unstable();
        names.dedup();
        if *self.catalog != names {
            self.catalog = names.into();
        }
        // A detached outfit can be reused by the engine. Restore scales before releasing it.
        for (address, mut bone) in self.joints.drain() {
            if !bone.scale.update(api, methods.joint_scale, NEUTRAL_SCALE) {
                bone.factors = NEUTRAL_SCALE;
                bone.attached = false;
                joints.insert(address, bone);
            }
        }
        self.joints = joints;
    }

    fn update(&mut self, api: Api, methods: &BodyShapeMethods, shape: &Arc<BodyShape>) {
        let now = Instant::now();
        let changed = self.shape.as_ref() != shape.as_ref();
        let scanned = self
            .last_scan
            .is_none_or(|last| now - last >= Duration::from_secs(1));
        if scanned {
            self.scan(api, methods, shape);
            self.last_scan = Some(now);
        }
        if changed || scanned {
            let factors = joint_factors(shape);
            self.root_factor = if shape.paused || shape.preview_original {
                1.0
            } else {
                shape.scale(ROOT_SCALE)
            };
            for bone in self.joints.values_mut() {
                if bone.attached {
                    bone.factors = factors
                        .get(bone.name.as_str())
                        .copied()
                        .unwrap_or(NEUTRAL_SCALE);
                }
            }
            self.shape = Arc::clone(shape);
        }
    }

    fn restore(&mut self, api: Api, methods: &BodyShapeMethods) -> bool {
        self.root_factor = 1.0;
        let mut restored = methods
            .root_scale
            .is_none_or(|scale| self.root.update(api, scale, NEUTRAL_SCALE));
        for bone in self.joints.values_mut() {
            bone.factors = NEUTRAL_SCALE;
            restored &= bone.scale.update(api, methods.joint_scale, NEUTRAL_SCALE);
        }
        restored
    }

    fn has_applied(&self) -> bool {
        self.root.applied.is_some()
            || self
                .joints
                .values()
                .any(|bone| bone.scale.applied.is_some())
    }

    fn apply(&mut self, api: Api, methods: &BodyShapeMethods) {
        if let Some(root_scale) = methods.root_scale {
            self.root.update(api, root_scale, [self.root_factor; 3]);
        }
        for bone in self.joints.values_mut() {
            bone.scale.update(api, methods.joint_scale, bone.factors);
        }
    }
}

#[derive(Default)]
pub(crate) struct BodyShapeState {
    targets: [Option<BodyShapeTarget>; 2],
}

impl BodyShapeState {
    fn sync(
        &mut self,
        api: Api,
        methods: &BodyShapeMethods,
        slot: usize,
        body: Option<Object>,
        shape: Option<&Arc<BodyShape>>,
    ) {
        let current = &mut self.targets[slot];
        if let Some(target) = current.as_mut() {
            if let Some(shape) = shape
                && body == Some(target.body.get())
                && api.object(methods.transform, target.body.get())
                    == Some(target.root.object.get())
            {
                target.update(api, methods, shape);
                return;
            }
            if !target.restore(api, methods) {
                return;
            }
            *current = None;
        }
        if let Some((body, shape)) = body.zip(shape)
            && let Some(mut target) = BodyShapeTarget::new(api, methods, body)
        {
            target.update(api, methods, shape);
            *current = Some(target);
        }
    }

    pub(super) fn has_targets(&self) -> bool {
        self.targets
            .iter()
            .flatten()
            .any(BodyShapeTarget::has_applied)
    }

    pub(crate) fn catalog(&self) -> BoneCatalogs {
        self.targets.each_ref().map(|target| {
            target
                .as_ref()
                .map_or_else(Arc::default, |target| Arc::clone(&target.catalog))
        })
    }
}

impl Game {
    pub(super) fn sync_body_shapes(
        &self,
        api: Api,
        state: &mut BodyShapeState,
        actors: [Option<Object>; 2],
        profiles: &BodyShapes,
    ) -> [Option<BodyShapeCharacter>; 2] {
        let Some(methods) = &self.body_shape else {
            return [None; 2];
        };
        let mut characters = [None; 2];
        let mut player_body = None;
        for (slot, actor) in actors.into_iter().enumerate() {
            let character = actor.and_then(|actor| methods.character(api, actor));
            let body = actor
                .and_then(|actor| api.object(self.convenience.char_body_game_object?, actor))
                .filter(|body| Some(*body) != player_body);
            if slot == 0 {
                player_body = body;
            }
            state.sync(
                api,
                methods,
                slot,
                body,
                character.map(|character| profiles.get(character)),
            );
            characters[slot] = character.filter(|_| {
                body.is_some()
                    && state.targets[slot]
                        .as_ref()
                        .is_some_and(|target| body == Some(target.body.get()))
            });
        }
        characters
    }

    pub(crate) fn reapply_body_shapes_late(&self, api: Api, state: &mut GameState) {
        if api.game_thread_ready()
            && let Some(methods) = &self.body_shape
        {
            for target in state.body_shapes.targets.iter_mut().flatten() {
                if target.shape.has_adjustments() || target.has_applied() {
                    target.apply(api, methods);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn child_compensation_uses_combined_axes_and_respects_custom_bones() {
        assert_eq!(sliders().count(), 22);
        let mut shape = BodyShape::default();
        shape.set_scale("arm_length", 1.25);
        shape.set_scale("upper_arm_size", 1.5);
        let factors = joint_factors(&shape);
        assert_eq!(factors["L_UpperArm"], [1.25, 1.5, 1.5]);
        assert_eq!(
            factors["L_Forearm"],
            [1.0, 1.5_f32.recip(), 1.5_f32.recip()]
        );
        assert_eq!(factors["L_Hand"], [1.25_f32.recip(), 1.0, 1.0]);

        shape.set_bone("L_UpperArm", [2.0, 1.0, 1.0]);
        let factors = joint_factors(&shape);
        assert_eq!(factors["L_UpperArm"], [2.5, 1.5, 1.5]);
        assert_eq!(factors["L_Forearm"], [1.25, 1.0, 1.0]);
        assert_eq!(
            factors["R_Forearm"],
            [1.0, 1.5_f32.recip(), 1.5_f32.recip()]
        );

        shape.preview_original = true;
        assert!(joint_factors(&shape).is_empty());
        shape.preview_original = false;
        assert_eq!(joint_factors(&shape)["L_UpperArm"][0], 2.5);
    }
}
