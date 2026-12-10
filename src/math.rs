//! Quaternion helpers using glam. Arrays use [x, y, z, w].

use glam::{EulerRot, Quat, Vec3};

pub(crate) fn quat_from_yxz(yaw: f32, pitch: f32, roll: f32) -> [f32; 4] {
    Quat::from_euler(EulerRot::YXZ, yaw, pitch, roll).to_array()
}

pub(crate) fn quat_rotate_vec3(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    // Game quaternions may not be normalized; Quat::mul_vec3 assumes unit length.
    let xyz = Vec3::new(q[0], q[1], q[2]);
    let v = Vec3::from_array(v);
    let twice_cross = 2.0 * xyz.cross(v);
    (v + q[3] * twice_cross + xyz.cross(twice_cross)).to_array()
}

pub(crate) fn quat_from_up_to_normal(n: [f32; 3]) -> [f32; 4] {
    let q = Quat::from_xyzw(n[2], 0.0, -n[0], 1.0 + n[1]);
    if q.length() <= 1e-6 {
        Quat::IDENTITY.to_array()
    } else {
        q.normalize().to_array()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close<const N: usize>(actual: [f32; N], expected: [f32; N]) {
        for (x, y) in actual.into_iter().zip(expected) {
            assert!((x - y).abs() <= 1e-5, "{x} != {y}");
        }
    }

    #[test]
    fn rotations_use_yxz_order_and_preserve_non_unit_inputs() {
        use std::f32::consts::FRAC_PI_2;
        let yaw = quat_from_yxz(FRAC_PI_2, 0.0, 0.0);
        close(quat_rotate_vec3(yaw, [0.0, 0.0, -1.0]), [-1.0, 0.0, 0.0]);
        let pitch = quat_from_yxz(0.0, FRAC_PI_2, 0.0);
        close(quat_rotate_vec3(pitch, [0.0, 1.0, 0.0]), [0.0, 0.0, 1.0]);
        close(
            quat_rotate_vec3([0.2, -0.4, 0.1, 0.7], [3.0, -2.0, 1.0]),
            [2.06, -2.22, 2.0],
        );
    }

    #[test]
    fn slope_rotations_align_up_and_handle_opposite_normal() {
        for normal in [[0.0, 1.0, 0.0], [0.6, 0.8, 0.0], [-0.48, 0.8, 0.36]] {
            close(
                quat_rotate_vec3(quat_from_up_to_normal(normal), [0.0, 1.0, 0.0]),
                normal,
            );
        }
        close(
            quat_from_up_to_normal([0.0, -1.0, 0.0]),
            [0.0, 0.0, 0.0, 1.0],
        );
    }
}
