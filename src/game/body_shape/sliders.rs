pub(crate) struct SliderDef {
    pub id: &'static str,
    pub label: &'static str,
    pub bones: &'static [&'static str],
    pub axes: [bool; 3],
    pub compensate: bool,
}

pub(crate) const ROOT_SCALE: &str = "overall_root_scale";

pub(crate) const SLIDER_GROUPS: &[(&str, &[SliderDef])] = &[
    (
        "Overall & Head",
        &[
            SliderDef {
                id: "overall_scale",
                label: "Overall Skeleton Scale (Safe)",
                bones: &["Hip"],
                axes: [true, true, true],
                compensate: false,
            },
            SliderDef {
                id: "overall_root_scale",
                label: "Overall Root Scale (Unsafe)",
                bones: &[],
                axes: [true, true, true],
                compensate: true,
            },
            SliderDef {
                id: "head_size",
                label: "Head Size",
                bones: &["Head"],
                axes: [true, true, true],
                compensate: false,
            },
            SliderDef {
                id: "neck_width",
                label: "Neck Muscle Thickness",
                bones: &[
                    "L_Platysma01",
                    "R_Platysma01",
                    "L_Platysma02",
                    "R_Platysma02",
                    "FacialDef_Neck",
                ],
                axes: [true, true, true],
                compensate: false,
            },
        ],
    ),
    (
        "Chest & Shoulders",
        &[
            SliderDef {
                id: "chest_depth",
                label: "Chest Depth (Bust)",
                bones: &[
                    "L_Tits_chain_00",
                    "R_Tits_chain_00",
                    "topL01_chain_00",
                    "topR01_chain_00",
                    "topL02_chain_00",
                    "topR02_chain_00",
                    "front01_chain_00",
                    "front02_chain_00",
                    "L_Breast_s",
                    "R_Breast_s",
                    "L_Bust_s",
                    "R_Bust_s",
                    "L_Chest_s",
                    "R_Chest_s",
                    "L_Chest_00",
                    "R_Chest_00",
                    "L_Axillary_s",
                    "R_Axillary_s",
                    "L_F_Strap_s",
                    "R_F_Strap_s",
                    "L_F_Strap_Adjust",
                    "R_F_Strap_Adjust",
                    "L_Chest_Chain_00",
                    "R_Chest_Chain_00",
                    "L_Scapula",
                    "R_Scapula",
                ],
                axes: [true, true, true],
                compensate: false,
            },
            SliderDef {
                id: "chest_width",
                label: "Upper Back & Ribcage Width",
                bones: &[
                    "topB01_chain_00",
                    "topB02_chain_00",
                    "topL03_chain_00",
                    "topR03_chain_00",
                    "L_Shoulder_s0",
                    "R_Shoulder_s0",
                    "L_Scapula",
                    "R_Scapula",
                    "L_Back_s",
                    "R_Back_s",
                    "L_Axillary_s",
                    "R_Axillary_s",
                    "L_Trap_s",
                    "R_Trap_s",
                    "L_Rib_s",
                    "R_Rib_s",
                ],
                axes: [true, true, true],
                compensate: false,
            },
            SliderDef {
                id: "shoulder_width",
                label: "Shoulder Width (All Outfits)",
                bones: &["L_Shoulder", "R_Shoulder"],
                axes: [true, true, true],
                compensate: true,
            },
            SliderDef {
                id: "chest_height",
                label: "Upper Chest Height",
                bones: &["Spine_2"],
                axes: [true, true, true],
                compensate: true,
            },
        ],
    ),
    (
        "Waist & Abdomen",
        &[
            SliderDef {
                id: "waist_size",
                label: "Waist Thickness (All Outfits)",
                bones: &["Spine_1"],
                axes: [true, true, true],
                compensate: true,
            },
            SliderDef {
                id: "torso_length",
                label: "Waist / Mid Torso Length",
                bones: &["Spine_1"],
                axes: [false, true, false],
                compensate: true,
            },
        ],
    ),
    (
        "Hips & Pelvis",
        &[
            SliderDef {
                id: "hip_width",
                label: "Hip Width",
                bones: &["Hip", "L_Hip_s", "R_Hip_s", "L_S_Knit_s", "R_S_Knit_s"],
                axes: [true, false, false],
                compensate: true,
            },
            SliderDef {
                id: "hip_depth",
                label: "Hip / Butt Depth",
                bones: &["L_Hip_s", "R_Hip_s", "B_Knit_s"],
                axes: [false, false, true],
                compensate: false,
            },
        ],
    ),
    (
        "Arms & Hands",
        &[
            SliderDef {
                id: "upper_arm_size",
                label: "Upper Arm Thickness",
                bones: &[
                    "L_UpperArm",
                    "R_UpperArm",
                    "L_UpperArm_Twist_s1",
                    "R_UpperArm_Twist_s1",
                    "L_UpperArm_Twist_s2",
                    "R_UpperArm_Twist_s2",
                    "L_Help_UpperArm_s",
                    "R_Help_UpperArm_s",
                ],
                axes: [false, true, true],
                compensate: true,
            },
            SliderDef {
                id: "forearm_size",
                label: "Forearm Thickness",
                bones: &[
                    "L_Forearm",
                    "R_Forearm",
                    "L_Forearm_Twist_s1",
                    "R_Forearm_Twist_s1",
                    "L_Forearm_Twist_s2",
                    "R_Forearm_Twist_s2",
                ],
                axes: [false, true, true],
                compensate: true,
            },
            SliderDef {
                id: "arm_length",
                label: "Arm Length",
                bones: &["L_UpperArm", "R_UpperArm", "L_Forearm", "R_Forearm"],
                axes: [true, false, false],
                compensate: true,
            },
            SliderDef {
                id: "hand_size",
                label: "Hand Size",
                bones: &["L_Hand", "R_Hand"],
                axes: [true, true, true],
                compensate: false,
            },
        ],
    ),
    (
        "Legs & Feet",
        &[
            SliderDef {
                id: "thigh_width",
                label: "Thigh Width",
                bones: &["L_Thigh", "R_Thigh", "L_Thigh_Twist_s1", "R_Thigh_Twist_s1"],
                axes: [true, false, false],
                compensate: true,
            },
            SliderDef {
                id: "thigh_depth",
                label: "Thigh Depth",
                bones: &[
                    "L_Thigh",
                    "R_Thigh",
                    "L_Thigh_Twist_s1",
                    "R_Thigh_Twist_s1",
                    "L_B_Knit_s",
                    "R_B_Knit_s",
                    "L_F_Knit_s",
                    "R_F_Knit_s",
                ],
                axes: [false, false, true],
                compensate: true,
            },
            SliderDef {
                id: "thigh_length",
                label: "Thigh Length",
                bones: &["L_Thigh", "R_Thigh"],
                axes: [false, true, false],
                compensate: true,
            },
            SliderDef {
                id: "calf_size",
                label: "Calf / Shin Thickness",
                bones: &["L_Shin", "R_Shin", "L_Help_Knee_s", "R_Help_Knee_s"],
                axes: [true, false, true],
                compensate: true,
            },
            SliderDef {
                id: "calf_length",
                label: "Calf / Shin Length",
                bones: &["L_Shin", "R_Shin"],
                axes: [false, true, false],
                compensate: true,
            },
            SliderDef {
                id: "foot_size",
                label: "Foot Size",
                bones: &["L_Foot", "R_Foot"],
                axes: [true, true, true],
                compensate: false,
            },
        ],
    ),
];

pub(crate) fn sliders() -> impl Iterator<Item = &'static SliderDef> {
    SLIDER_GROUPS.iter().flat_map(|(_, sliders)| *sliders)
}

pub(crate) fn mirror_name(name: &str) -> Option<(String, bool)> {
    for (left, right) in [("L_", "R_"), ("topL", "topR")] {
        if let Some(suffix) = name.strip_prefix(left) {
            return Some((format!("{right}{suffix}"), true));
        }
        if let Some(suffix) = name.strip_prefix(right) {
            return Some((format!("{left}{suffix}"), false));
        }
    }
    for (from, to, left) in [("_L_", "_R_", true), ("_R_", "_L_", false)] {
        if name.contains(from) {
            return Some((name.replacen(from, to, 1), left));
        }
    }
    None
}
