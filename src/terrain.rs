//! Walkable support generated directly through the native SDK.
//!
//! Samples nearby `_chainsaw/environment/` render meshes on a regular 1 m grid
//! around the player and fits slope-aligned `via.physics.BoxShape` slabs to
//! each quad so uphill and downhill slopes form a smooth ramp without stair
//! stepping or downhill fall-contact loops.
use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::abi::{Api, Method, Object, Vec3};
use crate::math::{quat_from_up_to_normal, quat_rotate_vec3 as rotate_vec};

const VOID: &std::ffi::CStr = c"System.Void";
const BOOL: &std::ffi::CStr = c"System.Boolean";
const INT: &std::ffi::CStr = c"System.Int32";
const GO: &std::ffi::CStr = c"via.GameObject";
const COMP: &std::ffi::CStr = c"via.Component";
const COLS: &std::ffi::CStr = c"via.physics.Colliders";
const COL: &std::ffi::CStr = c"via.physics.Collider";
const SHAPE: &std::ffi::CStr = c"via.physics.BoxShape";
const FILTER: &std::ffi::CStr = c"via.physics.FilterInfo";
const MESH: &std::ffi::CStr = c"via.render.Mesh";
const CALC: &std::ffi::CStr = c"via.render.MeshIntersectionCalculator";
const RESULT: &std::ffi::CStr = c"via.render.MeshIntersectionCalculator.Result";
const TRANSFORMS: &std::ffi::CStr = c"via.render.WorldTransformSet";
const QUERY: &std::ffi::CStr = c"via.physics.CastRayQuery";

const ENV_PREFIX: &[u8] = b"_chainsaw/environment/";
const GRID_RADIUS: i32 = 3;
const MAX_SCENE_MESHES: i32 = 100_000;
const MAX_TESTED_MESHES: usize = 64;

const RAY_UP: f32 = 5.0;
const RAY_DOWN: f32 = 20.0;
const RAY_LEN: f32 = RAY_UP + RAY_DOWN;
const MAX_QUAD_SPAN: f32 = 3.5;
const MAX_SLOPE_GRAD: f32 = 1.6;
const SLAB_HALF_THICKNESS: f32 = 0.25;
const SLAB_OVERLAP: f32 = 0.08;
const SLAB_MAX_HALF_EXTENT: f32 = 0.95;

const MOVE_INTERVAL: Duration = Duration::from_millis(150);
const IDLE_RETRY_INTERVAL: Duration = Duration::from_millis(800);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SlabPose {
    pub(crate) position: [f32; 3],
    pub(crate) rotation: [f32; 4],
    pub(crate) extent: [f32; 3],
}

impl SlabPose {
    pub(crate) fn top_corners(self) -> [[f32; 3]; 4] {
        let [hx, hy, hz] = self.extent;
        let local = [[-hx, hy, -hz], [hx, hy, -hz], [hx, hy, hz], [-hx, hy, hz]];
        local.map(|v| {
            let r = rotate_vec(self.rotation, v);
            [
                self.position[0] + r[0],
                self.position[1] + r[1],
                self.position[2] + r[2],
            ]
        })
    }

    pub(crate) fn normal(self) -> [f32; 3] {
        rotate_vec(self.rotation, [0.0, 1.0, 0.0])
    }

    fn approx_eq(self, other: Self) -> bool {
        let eps = 1e-3;
        self.position
            .iter()
            .zip(other.position)
            .all(|(a, b)| (a - b).abs() <= eps)
            && self
                .rotation
                .iter()
                .zip(other.rotation)
                .all(|(a, b)| (a - b).abs() <= eps)
            && self
                .extent
                .iter()
                .zip(other.extent)
                .all(|(a, b)| (a - b).abs() <= eps)
    }
}

fn in_vertex_grid(vertex: (i32, i32), center: (i32, i32)) -> bool {
    (vertex.0 - center.0).abs() <= GRID_RADIUS && (vertex.1 - center.1).abs() <= GRID_RADIUS
}

fn in_quad_grid(quad: (i32, i32), center: (i32, i32)) -> bool {
    quad.0 >= center.0 - GRID_RADIUS
        && quad.0 < center.0 + GRID_RADIUS
        && quad.1 >= center.1 - GRID_RADIUS
        && quad.1 < center.1 + GRID_RADIUS
}

fn max_surface_y(player: [f32; 3], vertex: (i32, i32)) -> f32 {
    let dist = (vertex.0 as f32 - player[0]).hypot(vertex.1 as f32 - player[2]);
    player[1] + (1.2 + dist * 0.85).min(4.5)
}

fn height_valid(height: f32, player: [f32; 3], vertex: (i32, i32)) -> bool {
    height <= max_surface_y(player, vertex) && height >= player[1] - RAY_DOWN
}

fn points_xz_bounds(points: &[(i32, i32)]) -> Option<[f32; 4]> {
    let &(first_x, first_z) = points.first()?;
    let (mut min_x, mut max_x) = (first_x, first_x);
    let (mut min_z, mut max_z) = (first_z, first_z);
    for &(x, z) in &points[1..] {
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_z = min_z.min(z);
        max_z = max_z.max(z);
    }
    Some([min_x as f32, max_x as f32, min_z as f32, max_z as f32])
}

fn overlaps_query_volume(bounds: [f32; 8], xz: [f32; 4], player_y: f32) -> bool {
    bounds[4] >= xz[0]
        && bounds[0] <= xz[1]
        && bounds[6] >= xz[2]
        && bounds[2] <= xz[3]
        && bounds[5] >= player_y - RAY_DOWN
        && bounds[1] <= player_y + RAY_UP
}

fn contains_vertex_xz(bounds: [f32; 8], vertex: (i32, i32)) -> bool {
    let x = vertex.0 as f32;
    let z = vertex.1 as f32;
    x >= bounds[0] && x <= bounds[4] && z >= bounds[2] && z <= bounds[6]
}

fn build_slab_pose(
    quad: (i32, i32),
    corners: [Option<f32>; 4], // [h00, h10, h01, h11]
) -> Option<SlabPose> {
    let [h00, h10, h01, h11] = corners;
    let mut min_h = f32::INFINITY;
    let mut max_h = f32::NEG_INFINITY;
    let mut sum = 0.0f32;
    let mut count = 0usize;
    for h in corners.into_iter().flatten() {
        min_h = min_h.min(h);
        max_h = max_h.max(h);
        sum += h;
        count += 1;
    }
    if count == 0 || (max_h - min_h) > MAX_QUAD_SPAN {
        return None;
    }
    let avg_h = sum / count as f32;
    let (dx, dz) = match (h00, h10, h01, h11) {
        (Some(a), Some(b), Some(c), Some(d)) => {
            (0.5 * ((b - a) + (d - c)), 0.5 * ((c - a) + (d - b)))
        }
        (Some(a), Some(b), Some(c), None) => (b - a, c - a),
        (None, Some(b), Some(c), Some(d)) => (d - c, d - b),
        (Some(a), None, Some(c), Some(d)) => (d - c, c - a),
        (Some(a), Some(b), None, Some(d)) => (b - a, d - b),
        (Some(a), Some(b), None, None) | (None, None, Some(a), Some(b)) => (b - a, 0.0),
        (Some(a), None, Some(c), None) | (None, Some(a), None, Some(c)) => (0.0, c - a),
        _ => (0.0, 0.0),
    };
    let dx = dx.clamp(-MAX_SLOPE_GRAD, MAX_SLOPE_GRAD);
    let dz = dz.clamp(-MAX_SLOPE_GRAD, MAX_SLOPE_GRAD);

    let inv_len = 1.0 / (dx * dx + 1.0 + dz * dz).sqrt();
    let normal = [-dx * inv_len, inv_len, -dz * inv_len];
    let rotation = quat_from_up_to_normal(normal);

    let cx = quad.0 as f32 + 0.5;
    let cz = quad.1 as f32 + 0.5;
    let position = [
        cx - normal[0] * SLAB_HALF_THICKNESS,
        avg_h - normal[1] * SLAB_HALF_THICKNESS,
        cz - normal[2] * SLAB_HALF_THICKNESS,
    ];
    let hx = (0.5 * (1.0 + dx * dx).sqrt() + SLAB_OVERLAP).min(SLAB_MAX_HALF_EXTENT);
    let hz = (0.5 * (1.0 + dz * dz).sqrt() + SLAB_OVERLAP).min(SLAB_MAX_HALF_EXTENT);
    Some(SlabPose {
        position,
        rotation,
        extent: [hx, SLAB_HALF_THICKNESS, hz],
    })
}

struct Methods {
    scene: Method,
    find: Method,
    length: Method,
    element: Method,
    component_go: Method,
    string_len: Method,
    string_char: Method,
    mesh_enabled: Method,
    mesh_ready: Method,
    mesh_holder: Method,
    resource_path: Method,
    bounds: Method,
    go_transform: Method,
    world_calculate: Method,
    begin: Method,
    end: Method,
    query_ray: Method,
    get_ray: Method,
    cast: Method,
    world_matrix: Method,
    create_go: Method,
    destroy_go: Method,
    create_component: Method,
    set_position: Method,
    set_rotation: Method,
    component_enabled: Method,
    count: Method,
    set_collider: Method,
    set_static: Method,
    update_pose: Method,
    update_broadphase: Method,
    shape_extent: Method,
    col_shape: Method,
    col_go: Method,
    col_enabled: Method,
    col_filter: Method,
    filter_layer: Method,
    filter_group: Method,
    filter_mask: Method,
}

impl Methods {
    fn resolve(api: Api) -> Result<Self, &'static std::ffi::CStr> {
        macro_rules! m {
            ($ty:expr,$name:expr,$ret:expr,$n:expr) => {
                api.method($ty, $name, $ret, $n)?
            };
        }
        macro_rules! s {
            ($ty:expr,$name:expr,$ret:expr,$n:expr) => {
                api.static_method($ty, $name, $ret, $n)?
            };
        }
        Ok(Self {
            scene: s!(c"via.SceneManager", c"get_CurrentScene", c"via.Scene", 0),
            find: m!(
                c"via.Scene",
                c"findComponents(System.Type)",
                c"via.Component[]",
                1
            ),
            length: m!(c"System.Array", c"get_Length", INT, 0),
            element: m!(c"via.Component[]", c"Get(System.Int32)", COMP, 1),
            component_go: m!(COMP, c"get_GameObject", GO, 0),
            string_len: m!(c"System.String", c"get_Length", INT, 0),
            string_char: m!(
                c"System.String",
                c"get_Chars(System.Int32)",
                c"System.Char",
                1
            ),
            mesh_enabled: m!(MESH, c"get_Enabled", BOOL, 0),
            mesh_ready: m!(MESH, c"get_MeshReady", BOOL, 0),
            mesh_holder: m!(MESH, c"getMesh", c"via.render.MeshResourceHolder", 0),
            resource_path: m!(
                c"via.ResourceHolder",
                c"get_ResourcePath",
                c"System.String",
                0
            ),
            bounds: m!(MESH, c"get_WorldAABB", c"via.AABB", 0),
            go_transform: m!(GO, c"get_Transform", c"via.Transform", 0),
            world_calculate: m!(TRANSFORMS, c"calculate(via.Transform)", VOID, 1),
            begin: m!(
                CALC,
                c"beginCastRay(via.render.Mesh, via.render.WorldTransformSet)",
                BOOL,
                2
            ),
            end: m!(CALC, c"endCastRay", VOID, 0),
            query_ray: m!(QUERY, c"setRay(via.vec3, via.vec3)", VOID, 2),
            get_ray: m!(QUERY, c"get_Ray", c"via.Ray", 0),
            cast: m!(
                CALC,
                c"castRay(via.render.MeshIntersectionCalculator.Result, via.Ray, System.Single)",
                BOOL,
                3
            ),
            world_matrix: m!(
                RESULT,
                c"calculateWorldMatrix(via.render.Mesh, via.render.WorldTransformSet)",
                c"via.mat4",
                2
            ),
            create_go: s!(GO, c"create(System.String)", GO, 1),
            destroy_go: s!(GO, c"destroy(via.GameObject)", VOID, 1),
            create_component: m!(GO, c"createComponent(System.Type)", COMP, 1),
            set_position: m!(c"via.Transform", c"set_Position(via.vec3)", VOID, 1),
            set_rotation: m!(c"via.Transform", c"set_Rotation(via.Quaternion)", VOID, 1),
            component_enabled: m!(
                c"via.physics.CollidableBase",
                c"set_Enabled(System.Boolean)",
                VOID,
                1
            ),
            count: m!(COLS, c"setCollidersCount(System.UInt32)", VOID, 1),
            set_collider: m!(
                COLS,
                c"setColliders(System.UInt32, via.physics.Collider)",
                VOID,
                2
            ),
            set_static: m!(COLS, c"set_Static(System.Boolean)", VOID, 1),
            update_pose: m!(COLS, c"updatePose()", VOID, 0),
            update_broadphase: m!(COLS, c"updateBroadphase()", VOID, 0),
            shape_extent: m!(SHAPE, c"set_Extent(via.vec3)", VOID, 1),
            col_shape: m!(
                c"via.physics.Collidable",
                c"set_Shape(via.physics.Shape)",
                VOID,
                1
            ),
            col_go: m!(
                c"via.physics.Collidable",
                c"set_GameObject(via.GameObject)",
                VOID,
                1
            ),
            col_enabled: m!(
                c"via.physics.Collidable",
                c"set_Enabled(System.Boolean)",
                VOID,
                1
            ),
            col_filter: m!(c"via.physics.Collidable", c"get_FilterInfo", FILTER, 0),
            filter_layer: m!(FILTER, c"set_Layer(System.UInt32)", VOID, 1),
            filter_group: m!(FILTER, c"set_Group(System.UInt32)", VOID, 1),
            filter_mask: m!(FILTER, c"set_MaskBits(System.UInt32)", VOID, 1),
        })
    }
}

struct RayContext {
    query: Object,
    calc: Object,
    result: Object,
    transforms: Object,
}

struct Tile {
    object: Object,
    transform: Object,
    component: Object,
    shape: Object,
    pose: SlabPose,
}

#[derive(Default)]
pub struct TerrainSupport {
    methods: Option<Methods>,
    attempted: bool,
    tiles: HashMap<(i32, i32), Tile>,
    heights: HashMap<(i32, i32), f32>,
    scene: usize,
    last_center: Option<(i32, i32)>,
    last_update: Option<Instant>,
}

// Objects are accessed only in the game update callback, as with studio lights.
unsafe impl Send for TerrainSupport {}

impl TerrainSupport {
    pub fn has_tiles(&self) -> bool {
        !self.tiles.is_empty() || !self.heights.is_empty()
    }

    pub(crate) fn active_slabs(&self) -> Vec<SlabPose> {
        self.tiles.values().map(|tile| tile.pose).collect()
    }

    fn reset_local_state(&mut self) {
        self.tiles.clear();
        self.heights.clear();
        self.last_center = None;
        self.last_update = None;
    }

    fn destroy_tile(api: Api, m: &Methods, tile: Tile) {
        let _ = api.set_bool(m.component_enabled, tile.component, false);
        let _ = api.call_static_object(m.destroy_go, tile.object);
    }

    fn clear(&mut self, api: Api) {
        if let Some(m) = &self.methods {
            for (_, tile) in self.tiles.drain() {
                Self::destroy_tile(api, m, tile);
            }
        } else {
            self.tiles.clear();
        }
        self.heights.clear();
        self.last_center = None;
        self.last_update = None;
    }

    pub fn update(&mut self, api: Api, enabled: bool, player: Option<[f32; 3]>) {
        if !enabled && !self.has_tiles() {
            return;
        }
        if !self.attempted {
            self.attempted = true;
            match Methods::resolve(api) {
                Ok(methods) => self.methods = Some(methods),
                Err(method) => {
                    api.log(c"Native terrain support unavailable: SDK method resolution failed:");
                    api.log(method);
                }
            }
        }
        let Some(m) = &self.methods else { return };
        let Some(scene) = api.static_object(m.scene) else {
            self.reset_local_state();
            self.scene = 0;
            return;
        };
        if self.scene != scene.addr() {
            self.reset_local_state();
            self.scene = scene.addr();
        }
        let Some(player) = player.filter(|_| enabled) else {
            self.clear(api);
            return;
        };

        let center = (player[0].round() as i32, player[2].round() as i32);
        let moved = self.last_center != Some(center);
        let has_invalid_height = self
            .heights
            .iter()
            .any(|(&v, &h)| !in_vertex_grid(v, center) || !height_valid(h, player, v));
        let now = Instant::now();
        let interval = if moved || has_invalid_height {
            MOVE_INTERVAL
        } else {
            IDLE_RETRY_INTERVAL
        };
        if self
            .last_update
            .is_some_and(|last| now.duration_since(last) < interval)
        {
            return;
        }

        let prev_len = self.heights.len();
        self.heights
            .retain(|&v, &mut h| in_vertex_grid(v, center) && height_valid(h, player, v));
        let pruned = self.heights.len() != prev_len;

        let missing: Vec<_> = (center.0 - GRID_RADIUS..=center.0 + GRID_RADIUS)
            .flat_map(|x| (center.1 - GRID_RADIUS..=center.1 + GRID_RADIUS).map(move |z| (x, z)))
            .filter(|v| !self.heights.contains_key(v))
            .collect();
        if missing.is_empty() && !pruned && !moved {
            self.last_update = Some(now);
            return;
        }

        self.last_update = Some(now);
        self.last_center = Some(center);

        if !missing.is_empty() {
            let Some(m) = &self.methods else { return };
            let sampled = Self::sample_vertices(api, m, scene, &missing, player);
            self.heights.extend(sampled);
        }

        let mut desired: HashMap<(i32, i32), SlabPose> = HashMap::new();
        for x in center.0 - GRID_RADIUS..center.0 + GRID_RADIUS {
            for z in center.1 - GRID_RADIUS..center.1 + GRID_RADIUS {
                let corners = [
                    self.heights.get(&(x, z)).copied(),
                    self.heights.get(&(x + 1, z)).copied(),
                    self.heights.get(&(x, z + 1)).copied(),
                    self.heights.get(&(x + 1, z + 1)).copied(),
                ];
                if let Some(pose) = build_slab_pose((x, z), corners) {
                    desired.insert((x, z), pose);
                }
            }
        }

        // Pull out tiles that are no longer in the active quad window so they
        // can be recycled into newly entered quads without GameObject churn.
        let mut recyclable = Vec::new();
        let stale_keys: Vec<_> = self
            .tiles
            .keys()
            .copied()
            .filter(|&k| !in_quad_grid(k, center) || !desired.contains_key(&k))
            .collect();
        for key in stale_keys {
            if let Some(tile) = self.tiles.remove(&key) {
                recyclable.push(tile);
            }
        }

        let Some(m) = &self.methods else { return };
        for (key, pose) in desired {
            if let Some(existing) = self.tiles.get_mut(&key) {
                if !existing.pose.approx_eq(pose) {
                    Self::update_tile(api, m, existing, pose);
                }
                continue;
            }
            if let Some(mut tile) = recyclable.pop() {
                if Self::update_tile(api, m, &mut tile, pose) {
                    self.tiles.insert(key, tile);
                    continue;
                }
                Self::destroy_tile(api, m, tile);
            }
            if let Some(tile) = Self::create_tile(api, m, pose) {
                self.tiles.insert(key, tile);
            }
        }
        for tile in recyclable {
            Self::destroy_tile(api, m, tile);
        }
    }

    fn sample_one(
        api: Api,
        m: &Methods,
        ctx: &RayContext,
        mesh: Object,
        point: [f32; 3],
    ) -> Option<f32> {
        api.call_vec3_quat(
            m.query_ray,
            ctx.query,
            Vec3::new(point[0], point[1] + RAY_UP, point[2]),
            Vec3::new(point[0], point[1] - RAY_DOWN, point[2]),
        )?;
        let ray = api.ray_value(m.get_ray, ctx.query)?;
        if !api.mesh_cast_ray(m.cast, ctx.calc, ctx.result, ray, RAY_LEN)? {
            return None;
        }
        let matrix =
            api.matrix_with_object_pair(m.world_matrix, ctx.result, mesh, ctx.transforms)?;
        Some(matrix[13])
    }

    fn sample_vertices(
        api: Api,
        m: &Methods,
        scene: Object,
        missing: &[(i32, i32)],
        player: [f32; 3],
    ) -> HashMap<(i32, i32), f32> {
        let mut best: HashMap<(i32, i32), f32> = HashMap::new();
        let Some(xz_bounds) = points_xz_bounds(missing) else {
            return best;
        };
        let Some(ty) = api.runtime_type(MESH) else {
            return best;
        };
        let Some(array) = api.object_with_object(m.find, scene, ty) else {
            return best;
        };
        let Some(len) = api
            .integer(m.length, array)
            .map(|n| n.clamp(0, MAX_SCENE_MESHES))
        else {
            return best;
        };
        let Some(transforms) = api.create_instance(TRANSFORMS) else {
            return best;
        };
        let Some(calc) = api.create_instance(CALC) else {
            return best;
        };
        let Some(result) = api.create_instance(RESULT) else {
            return best;
        };
        let Some(query) = api.create_instance(QUERY) else {
            return best;
        };
        let ctx = RayContext {
            query,
            calc,
            result,
            transforms,
        };

        let mut tested = 0usize;
        for i in 0..len {
            let Some(mesh) = api.object_with_i32(m.element, array, i) else {
                continue;
            };
            if api.boolean(m.mesh_enabled, mesh) != Some(true)
                || api.boolean(m.mesh_ready, mesh) != Some(true)
            {
                continue;
            }
            let Some(bounds) = api.bounds(m.bounds, mesh) else {
                continue;
            };
            if !overlaps_query_volume(bounds, xz_bounds, player[1]) {
                continue;
            }
            if !missing.iter().any(|&v| contains_vertex_xz(bounds, v)) {
                continue;
            }
            let Some(holder) = api.object(m.mesh_holder, mesh) else {
                continue;
            };
            let Some(path) = api.object(m.resource_path, holder) else {
                continue;
            };
            if !api.string_starts_with_ascii_ci(m.string_len, m.string_char, path, ENV_PREFIX) {
                continue;
            }
            let Some(go) = api.object(m.component_go, mesh) else {
                continue;
            };
            let Some(transform) = api.object(m.go_transform, go) else {
                continue;
            };
            if api
                .call_object(m.world_calculate, ctx.transforms, transform)
                .is_none()
                || api.boolean_with_object_pair(m.begin, ctx.calc, mesh, ctx.transforms)
                    != Some(true)
            {
                continue;
            }
            for &vertex in missing {
                if !contains_vertex_xz(bounds, vertex) {
                    continue;
                }
                if let Some(y) = Self::sample_one(
                    api,
                    m,
                    &ctx,
                    mesh,
                    [vertex.0 as f32, player[1], vertex.1 as f32],
                ) && height_valid(y, player, vertex)
                {
                    best.entry(vertex)
                        .and_modify(|prev| {
                            if y > *prev {
                                *prev = y;
                            }
                        })
                        .or_insert(y);
                }
            }
            let _ = api.call_void(m.end, ctx.calc);
            tested += 1;
            if tested >= MAX_TESTED_MESHES {
                break;
            }
        }
        best
    }

    fn apply_pose(
        api: Api,
        m: &Methods,
        transform: Object,
        shape: Object,
        pose: SlabPose,
    ) -> Option<()> {
        api.set_vec3(
            m.set_position,
            transform,
            Vec3::new(pose.position[0], pose.position[1], pose.position[2]),
        )?;
        api.set_vec3(
            m.set_rotation,
            transform,
            Vec3 {
                x: pose.rotation[0],
                y: pose.rotation[1],
                z: pose.rotation[2],
                w: pose.rotation[3],
            },
        )?;
        api.set_vec3(
            m.shape_extent,
            shape,
            Vec3::new(pose.extent[0], pose.extent[1], pose.extent[2]),
        )?;
        Some(())
    }

    fn update_tile(api: Api, m: &Methods, tile: &mut Tile, pose: SlabPose) -> bool {
        let ok = (|| {
            api.set_bool(m.component_enabled, tile.component, false)?;
            Self::apply_pose(api, m, tile.transform, tile.shape, pose)?;
            api.set_bool(m.component_enabled, tile.component, true)?;
            api.call_void(m.update_pose, tile.component)?;
            api.call_void(m.update_broadphase, tile.component)?;
            Some(())
        })()
        .is_some();
        if ok {
            tile.pose = pose;
        }
        ok
    }

    fn create_tile(api: Api, m: &Methods, pose: SlabPose) -> Option<Tile> {
        let name = api.create_managed_string(c"RE4RNativeTerrainSupport")?;
        let object = api.static_object_with_object(m.create_go, name)?;
        let result = (|| {
            let transform = api.object(m.go_transform, object)?;
            let ty = api.runtime_type(COLS)?;
            let component = api.object_with_object(m.create_component, object, ty)?;
            api.set_bool(m.component_enabled, component, false)?;
            api.set_integer(m.count, component, 1)?;
            let col = api.create_instance(COL)?;
            let shape = api.create_instance(SHAPE)?;
            Self::apply_pose(api, m, transform, shape, pose)?;
            api.call_object(m.col_shape, col, shape)?;
            api.call_object(m.col_go, col, object)?;
            let filter = api.object(m.col_filter, col)?;
            api.set_integer(m.filter_layer, filter, 1)?;
            api.set_integer(m.filter_group, filter, 0)?;
            api.set_integer(m.filter_mask, filter, 0)?;
            api.set_bool(m.col_enabled, col, true)?;
            api.call_i32_object(m.set_collider, component, 0, col)?;
            api.set_bool(m.set_static, component, true)?;
            api.set_bool(m.component_enabled, component, true)?;
            api.call_void(m.update_pose, component)?;
            api.call_void(m.update_broadphase, component)?;
            Some(Tile {
                object,
                transform,
                component,
                shape,
                pose,
            })
        })();
        if result.is_none() {
            let _ = api.call_static_object(m.destroy_go, object);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::{
        SLAB_HALF_THICKNESS, build_slab_pose, contains_vertex_xz, height_valid, in_quad_grid,
        in_vertex_grid, overlaps_query_volume, points_xz_bounds, rotate_vec,
    };

    #[test]
    fn grid_sizes_match_49_vertices_and_36_quads() {
        assert_eq!(
            (-5..=5)
                .flat_map(|x| (-5..=5).map(move |z| (x, z)))
                .filter(|&p| in_vertex_grid(p, (0, 0)))
                .count(),
            49
        );
        assert_eq!(
            (-5..=5)
                .flat_map(|x| (-5..=5).map(move |z| (x, z)))
                .filter(|&p| in_quad_grid(p, (0, 0)))
                .count(),
            36
        );
    }

    #[test]
    fn slope_height_window_allows_uphill_ahead_but_rejects_overhead_ceiling() {
        let player = [0.0, 10.0, 0.0];
        assert!(height_valid(11.1, player, (0, 0)));
        assert!(!height_valid(11.5, player, (0, 0)));
        assert!(height_valid(13.5, player, (3, 0)));
        assert!(!height_valid(15.0, player, (3, 0)));
        assert!(!height_valid(-11.0, player, (0, 0)));
    }

    #[test]
    fn query_volume_uses_tight_missing_bounds() {
        let missing = [(3, -1), (3, 0), (3, 1)];
        let xz = points_xz_bounds(&missing).expect("non-empty missing");
        assert_eq!(xz, [3.0, 3.0, -1.0, 1.0]);
        let hit_mesh = [2.0, -5.0, -2.0, 0.0, 10.0, 5.0, 2.0, 0.0];
        let far_mesh = [-10.0, -5.0, -2.0, 0.0, 2.5, 5.0, 2.0, 0.0];
        assert!(overlaps_query_volume(hit_mesh, xz, 0.0));
        assert!(!overlaps_query_volume(far_mesh, xz, 0.0));
        assert!(contains_vertex_xz(hit_mesh, (3, 0)));
        assert!(!contains_vertex_xz(far_mesh, (3, 0)));
    }

    #[test]
    fn sloped_slab_aligns_top_surface_with_ramp() {
        // 45-degree uphill ramp along +X: y = x
        let pose = build_slab_pose((0, 0), [Some(0.0), Some(1.0), Some(0.0), Some(1.0)])
            .expect("valid ramp");
        // Local +Y rotated by pose.rotation should equal (-sqrt(0.5), sqrt(0.5), 0)
        let up = rotate_vec(pose.rotation, [0.0, 1.0, 0.0]);
        let s = std::f32::consts::FRAC_1_SQRT_2;
        assert!((up[0] + s).abs() < 1e-4);
        assert!((up[1] - s).abs() < 1e-4);
        assert!(up[2].abs() < 1e-4);

        // Top center of box must land at (0.5, 0.5, 0.5)
        let top_center = [
            pose.position[0] + up[0] * SLAB_HALF_THICKNESS,
            pose.position[1] + up[1] * SLAB_HALF_THICKNESS,
            pose.position[2] + up[2] * SLAB_HALF_THICKNESS,
        ];
        assert!((top_center[0] - 0.5).abs() < 1e-4);
        assert!((top_center[1] - 0.5).abs() < 1e-4);
        assert!((top_center[2] - 0.5).abs() < 1e-4);

        // Local +X tilts uphill (+X, +Y)
        let tangent_x = rotate_vec(pose.rotation, [1.0, 0.0, 0.0]);
        assert!(tangent_x[0] > 0.7 && tangent_x[1] > 0.7);
    }

    #[test]
    fn cliff_jump_quad_is_skipped() {
        assert!(build_slab_pose((0, 0), [Some(0.0), Some(0.0), Some(0.0), Some(10.0)]).is_none());
    }
}
