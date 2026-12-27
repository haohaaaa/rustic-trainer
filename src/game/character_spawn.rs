use std::collections::HashSet;
use std::ffi::CStr;
use std::time::{Duration, Instant};

use crate::Snapshot;
use crate::abi::{Api, Method, Object, RetainedObject, Vec3};

use super::costume::COSTUME_MANAGER;
use super::enemy_spawn_catalog::{EnemyCatalogMethods, EnemySpawnCatalog, SpawnWeapon, enemy_name};
use super::{
    ARMS, ActionRequests, AimRaycast, CAMPAIGN_MANAGER, CHARACTER_MANAGER, EQUIPMENT, Game,
    SYSTEM_ARRAY, VIA_COMPONENT, VIA_GAME_OBJECT, VIA_RENDER_MESH,
};

const CONTEXT_ID: &CStr = c"chainsaw.ContextID";
const COORDINATOR: &CStr = c"chainsaw.CharacterInstanceCoordinator";
const LINK_COORDINATOR: &CStr = c"chainsaw.CharacterLinkCoordinator";
const CATALOG: &CStr =
    c"share.DictionaryCatalog`2<chainsaw.CharacterKindID,share.PrefabController>";
const KIND_ARRAY: &CStr = c"chainsaw.CharacterKindID[]";
const PREFAB_ARRAY: &CStr = c"share.PrefabController[]";
const CONTEXT: &CStr = c"chainsaw.CharacterContext";
const ENEMY_MANAGER: &CStr = c"chainsaw.EnemyManager";
const EQUIPMENT_MANAGER: &CStr = c"chainsaw.EquipmentManager";
const WEAPON_CATALOG: &CStr =
    c"share.DictionaryCatalog`2<chainsaw.WeaponID,share.PrefabController>";
const WEAPON_ID: &CStr = c"chainsaw.WeaponID";
const BRUTE_HEAD_UPDATER: &CStr = c"chainsaw.Ch1c8z0HeadUpdater";
const DYNAMIC_PURPOSE: u32 = 2;
const LOAD_TIMEOUT: Duration = Duration::from_secs(8);
const LINK_TIMEOUT: Duration = Duration::from_secs(5);
const MODEL_CHECK_INTERVAL: Duration = Duration::from_millis(100);
const MODEL_REVEAL_DELAY: Duration = Duration::from_millis(650);
const CATALOG_REFRESH: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SpawnCharacter {
    Ashley,
    Luis,
    Enemy(u32),
}

impl SpawnCharacter {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Ashley => "Ashley",
            Self::Luis => "Luis",
            Self::Enemy(kind) => enemy_name(kind).unwrap_or("Enemy"),
        }
    }

    const fn kind_id(self) -> u32 {
        match self {
            Self::Ashley => 200_030,
            Self::Luis => 200_032,
            Self::Enemy(kind) => kind,
        }
    }

    fn costume(self, catalog: EnemySpawnCatalog) -> Option<u32> {
        match self {
            Self::Ashley => Some(3_840_938_514),
            Self::Luis => Some(1_106_175_613),
            Self::Enemy(kind) => catalog.preset(kind),
        }
    }

    const fn group(self) -> SpawnGroup {
        match self {
            Self::Ashley | Self::Luis => SpawnGroup::Partner,
            Self::Enemy(_) => SpawnGroup::Enemy,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CharacterSpawnAction {
    Spawn(SpawnCharacter),
    Remove,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum CharacterSpawnStatus {
    #[default]
    Unavailable,
    Ready,
    Blocked(&'static str),
    Loading(SpawnCharacter),
    Active(SpawnCharacter),
    Removing,
    Failed(&'static str),
}

pub(super) struct CharacterSpawnMethods {
    chapter: Method,
    stage_identifier: Method,
    stage: Method,
    instance: Method,
    link: Method,
    costume: Method,
    head_catalog: Method,
    body_catalog: Method,
    keys: Method,
    prefabs: Method,
    length: Method,
    kind_at: Method,
    prefab_at: Method,
    prefab_ready: Method,
    has_costume: Method,
    load_head: Method,
    load_body: Method,
    load_costume: Method,
    release_head: Method,
    release_body: Method,
    release_costume: Method,
    allocate_id: Method,
    id_in_use: Method,
    find: Method,
    create_head: Method,
    create_body: Method,
    spawn: Method,
    suspend: Method,
    destroy_head: Method,
    destroy_body: Method,
    enemy_limit: Option<(Method, Method)>,
    enemy_catalog: Option<EnemyCatalogMethods>,
    enemy_model: Option<EnemyModelMethods>,
    enemy_equipment: Option<EnemyEquipmentMethods>,
}

impl CharacterSpawnMethods {
    pub(super) fn resolve(api: Api) -> Result<Self, &'static CStr> {
        let m = |ty, name, ret, count| api.method(ty, name, ret, count);
        let manager = |name, ret, count| m(CHARACTER_MANAGER, name, ret, count);
        let void = c"System.Void";
        let int = c"System.Int32";
        let boolean = c"System.Boolean";
        let stage = c"chainsaw.StageIdentifier";
        let prefab = c"share.PrefabController";
        Ok(Self {
            chapter: m(CAMPAIGN_MANAGER, c"get_CurrentChapter", c"chainsaw.ChapterID", 0)?,
            stage_identifier: m(CAMPAIGN_MANAGER, c"get_CurrentStageIdentifier", stage, 0)?,
            stage: m(stage, c"get_Stage", c"chainsaw.StageID", 0)?,
            instance: manager(c"get_InstanceCoordinator", COORDINATOR, 0)?,
            link: manager(c"get_LinkCoordinator", LINK_COORDINATOR, 0)?,
            costume: manager(c"get_CostumeManager", COSTUME_MANAGER, 0)?,
            head_catalog: m(COORDINATOR, c"get_HeadCatalog", CATALOG, 0)?,
            body_catalog: m(COORDINATOR, c"get_BodyCatalog", CATALOG, 0)?,
            keys: m(CATALOG, c"getKeys", KIND_ARRAY, 0)?,
            prefabs: m(CATALOG, c"getValues", PREFAB_ARRAY, 0)?,
            length: m(SYSTEM_ARRAY, c"get_Length", int, 0)?,
            kind_at: m(KIND_ARRAY, c"Get(System.Int32)", c"chainsaw.CharacterKindID", 1)?,
            prefab_at: m(PREFAB_ARRAY, c"Get(System.Int32)", prefab, 1)?,
            prefab_ready: m(prefab, c"get_Ready", boolean, 0)?,
            has_costume: m(COSTUME_MANAGER, c"isExistAsset", boolean, 2)?,
            load_head: manager(c"addRefHead", void, 1)?,
            load_body: manager(c"addRefBody", void, 1)?,
            load_costume: m(COSTUME_MANAGER, c"addRef", void, 2)?,
            release_head: manager(c"releaseHead", void, 1)?,
            release_body: manager(c"releaseBody", void, 1)?,
            release_costume: m(COSTUME_MANAGER, c"release", void, 2)?,
            allocate_id: manager(c"generateDynamicContextID", CONTEXT_ID, 0)?,
            id_in_use: m(LINK_COORDINATOR, c"isUsingContextID", boolean, 1)?,
            find: manager(c"getContextRef(chainsaw.ContextID)", CONTEXT, 1)?,
            create_head: manager(c"requestCreateHead", int, 3)?,
            create_body: manager(c"requestCreateBody", int, 4)?,
            spawn: manager(
                c"requestSpawn(chainsaw.ContextID, chainsaw.ContextID, chainsaw.CharacterKindID, chainsaw.CharacterUsePurposeFlag, System.UInt32)",
                void,
                5,
            )?,
            suspend: manager(c"requestSuspend", void, 1)?,
            destroy_head: manager(c"requestDestroyHead", void, 1)?,
            destroy_body: manager(c"requestDestroyBody", void, 1)?,
            enemy_limit: manager(c"get_EnemyManager", ENEMY_MANAGER, 0)
                .ok()
                .zip(m(ENEMY_MANAGER, c"isEnemySpawnLimit", boolean, 0).ok()),
            enemy_catalog: EnemyCatalogMethods::resolve(api),
            enemy_model: EnemyModelMethods::resolve(api),
            enemy_equipment: EnemyEquipmentMethods::resolve(api),
        })
    }

    fn current_area(&self, api: Api) -> Option<(i32, i32)> {
        let campaign = api.singleton(CAMPAIGN_MANAGER)?;
        let chapter = api.integer(self.chapter, campaign)?;
        let stage = api.object(self.stage_identifier, campaign)?;
        let stage = api.integer(self.stage, stage)?;
        (chapter > 0 && stage > 0).then_some((chapter, stage))
    }

    fn read_enemy_catalog(
        &self,
        api: Api,
        instance: Object,
        costume: Object,
    ) -> Option<EnemySpawnCatalog> {
        let methods = self.enemy_catalog.as_ref()?;
        let read_keys = |catalog| {
            let catalog = api.object(catalog, instance)?;
            let keys = api.object(self.keys, catalog)?;
            let count = api.integer(self.length, keys)?.clamp(0, 1024);
            Some(
                (0..count)
                    .filter_map(|i| {
                        api.integer_at(self.kind_at, keys, i)
                            .map(|kind| kind as u32)
                    })
                    .collect::<HashSet<_>>(),
            )
        };
        let head = read_keys(self.head_catalog)?;
        let body = read_keys(self.body_catalog)?;
        Some(methods.scan(
            api,
            costume,
            self.has_costume,
            |weapon| {
                self.enemy_equipment
                    .as_ref()
                    .is_some_and(|equipment| equipment.available(api, self.length, weapon))
            },
            |kind| (head.contains(&kind), body.contains(&kind)),
        ))
    }

    fn prefab(
        &self,
        api: Api,
        coordinator: Object,
        catalog: Method,
        kind: SpawnCharacter,
    ) -> Option<Object> {
        let catalog = api.object(catalog, coordinator)?;
        let keys = api.object(self.keys, catalog)?;
        let count = api.integer(self.length, keys)?;
        let index = (0..count.clamp(0, 1024))
            .find(|&i| api.integer_at(self.kind_at, keys, i) == Some(kind.kind_id() as i32))?;
        let prefabs = api.object(self.prefabs, catalog)?;
        if api.integer(self.length, prefabs) != Some(count) {
            return None;
        }
        api.object_with_i32(self.prefab_at, prefabs, index)
    }
}

struct EnemyModelMethods {
    draw: Method,
    enabled: Method,
    ready_to_draw: Method,
    material_count: Method,
    mesh: Method,
}

struct EnemyEquipmentMethods {
    catalog: Method,
    keys: Method,
    key: Method,
    head: Method,
    linked_body: Method,
    weapon: Method,
    add: Method,
    equip: Method,
    equipped: Method,
    weapon_id: Method,
    weapon_object: Method,
    draw: Method,
    brute_setup: Option<Method>,
}

impl EnemyEquipmentMethods {
    fn resolve(api: Api) -> Option<Self> {
        let method = |ty, name, ret, args| api.method(ty, name, ret, args).ok();
        let weapon_array = c"chainsaw.WeaponID[]";
        let void = c"System.Void";
        Some(Self {
            catalog: method(EQUIPMENT_MANAGER, c"get_WeaponCatalog", WEAPON_CATALOG, 0)?,
            keys: method(WEAPON_CATALOG, c"getKeys", weapon_array, 0)?,
            key: method(weapon_array, c"Get(System.Int32)", WEAPON_ID, 1)?,
            head: method(CONTEXT, c"get_HeadGameObject", VIA_GAME_OBJECT, 0)?,
            linked_body: method(
                EQUIPMENT,
                c"get_BodyUpdater",
                c"chainsaw.CharacterBodyUpdater",
                0,
            )?,
            weapon: method(EQUIPMENT, c"getWeapon(chainsaw.WeaponID)", ARMS, 1)?,
            add: method(EQUIPMENT, c"addWeapon(chainsaw.WeaponID)", void, 1)?,
            equip: method(EQUIPMENT, c"equipWeaponForce(chainsaw.WeaponID)", void, 1)?,
            equipped: method(EQUIPMENT, c"getEquipWeapon", ARMS, 0)?,
            weapon_id: method(ARMS, c"get_WeaponID", WEAPON_ID, 0)?,
            weapon_object: method(VIA_COMPONENT, c"get_GameObject", VIA_GAME_OBJECT, 0)?,
            draw: method(VIA_GAME_OBJECT, c"get_Draw", c"System.Boolean", 0)?,
            brute_setup: method(
                BRUTE_HEAD_UPDATER,
                c"setupEquipWeapon(System.UInt32)",
                void,
                1,
            ),
        })
    }

    fn available(&self, api: Api, length: Method, weapon: SpawnWeapon) -> bool {
        if weapon == SpawnWeapon::BruteCrossbow && self.brute_setup.is_none() {
            return false;
        }
        let keys = api
            .singleton(EQUIPMENT_MANAGER)
            .and_then(|manager| api.object(self.catalog, manager))
            .and_then(|catalog| api.object(self.keys, catalog));
        keys.is_some_and(|keys| {
            let len = api.integer(length, keys).unwrap_or(0).clamp(0, 1024);
            (0..len).any(|index| api.integer_at(self.key, keys, index) == Some(weapon.id()))
        })
    }

    fn equipment(&self, api: Api, game: &Game, actor: Object) -> Option<Object> {
        let head = api.object(self.head, actor)?;
        let get = game.convenience.go_get_component?;
        let equipment = api.object_with_object(get, head, api.runtime_type(EQUIPMENT)?)?;
        api.object(self.linked_body, equipment)?;
        Some(equipment)
    }

    fn equipped_weapon(&self, api: Api, equipment: Object, weapon: SpawnWeapon) -> Option<Object> {
        let arms = api.object(self.equipped, equipment)?;
        (api.integer(self.weapon_id, arms) == Some(weapon.id())).then_some(arms)
    }

    fn request_weapon(
        &self,
        api: Api,
        game: &Game,
        actor: Object,
        length: Method,
        weapon: SpawnWeapon,
        costume: u32,
    ) -> Result<(), &'static str> {
        if !self.available(api, length, weapon) {
            return Err(weapon.unavailable_reason());
        }
        let equipment = self
            .equipment(api, game, actor)
            .ok_or("Enemy equipment is unavailable")?;
        match weapon {
            SpawnWeapon::Chainsaw => {
                if api
                    .object_with_i32(self.weapon, equipment, weapon.id())
                    .is_none()
                {
                    api.set_integer(self.add, equipment, weapon.id())
                        .ok_or("Could not request the chainsaw prefab")?;
                }
            }
            SpawnWeapon::BruteCrossbow => {
                let head = api
                    .object(game.head_updater, actor)
                    .ok_or("Brute head updater is unavailable")?;
                let setup = self.brute_setup.ok_or(weapon.unavailable_reason())?;
                api.set_integer(setup, head, costume as i32)
                    .ok_or("Could not initialize the Brute wrist crossbow")?;
            }
        }
        Ok(())
    }

    fn weapon_drawn(&self, api: Api, game: &Game, actor: Object, weapon: SpawnWeapon) -> bool {
        self.equipment(api, game, actor)
            .and_then(|equipment| self.equipped_weapon(api, equipment, weapon))
            .and_then(|arms| api.object(self.weapon_object, arms))
            .and_then(|object| api.boolean(self.draw, object))
            == Some(true)
    }
}

impl EnemyModelMethods {
    fn resolve(api: Api) -> Option<Self> {
        let boolean = c"System.Boolean";
        let mesh_method = |name, result| api.method(VIA_RENDER_MESH, name, result, 0).ok();
        Some(Self {
            draw: api.method(VIA_GAME_OBJECT, c"get_Draw", boolean, 0).ok()?,
            enabled: mesh_method(c"get_Enabled", boolean)?,
            ready_to_draw: mesh_method(c"get_ReadyToDraw", boolean)?,
            material_count: mesh_method(c"get_MaterialNum", c"System.UInt32")?,
            mesh: mesh_method(c"getMesh", c"via.render.MeshResourceHolder")?,
        })
    }

    fn has_mesh(&self, api: Api, game: &Game, actor: Object, require_draw: bool) -> Option<bool> {
        let get_body = game.convenience.char_body_game_object?;
        let component = game.convenience.go_get_component?;
        let mesh_type = api.runtime_type(VIA_RENDER_MESH)?;
        let weapon_type = api.runtime_type(ARMS);
        let get_transform = game.camera.go_get_transform?;
        let get_child = game.visibility_stealth.transform_get_child?;
        let get_next = game.visibility_stealth.transform_get_next?;
        let get_object = game.visibility_stealth.transform_get_game_object?;
        let body = api.object(get_body, actor)?;
        let root = api.object(get_transform, body)?;
        let mut pending = vec![root];
        for _ in 0..128 {
            let Some(node) = pending.pop() else { break };
            if let Some(owner) = api.object(get_object, node) {
                if weapon_type
                    .is_some_and(|ty| api.object_with_object(component, owner, ty).is_some())
                {
                    continue;
                }
                if (!require_draw || api.boolean(self.draw, owner) == Some(true))
                    && let Some(mesh) = api.object_with_object(component, owner, mesh_type)
                    && api.boolean(self.enabled, mesh) == Some(true)
                    && api.boolean(self.ready_to_draw, mesh) == Some(true)
                    && api
                        .integer(self.material_count, mesh)
                        .is_some_and(|count| count > 0)
                    && api.object(self.mesh, mesh).is_some()
                {
                    return Some(true);
                }
            }
            let mut child = api.object(get_child, node);
            while let Some(node) = child {
                if pending.len() >= 128 {
                    break;
                }
                pending.push(node);
                child = api.object(get_next, node);
            }
        }
        Some(false)
    }
}

#[derive(Default)]
pub(super) struct CharacterSpawns {
    partner: SpawnState,
    enemy: SpawnState,
    enemies: Vec<SpawnState>,
    enemy_catalog: EnemySpawnCatalog,
    catalog_read: Option<((i32, i32), usize, Instant)>,
}

impl CharacterSpawns {
    pub(super) fn needs_sync(&self) -> bool {
        self.partner.owned.is_some() || self.enemy.owned.is_some() || !self.enemies.is_empty()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SpawnGroup {
    Partner,
    Enemy,
}

struct SpawnSlot {
    group: SpawnGroup,
    action: Option<CharacterSpawnAction>,
    area: Option<(i32, i32)>,
}

#[derive(Default)]
struct SpawnState {
    owned: Option<OwnedSpawn>,
    failure: Option<(usize, &'static str)>,
}

enum Status {
    Loading(Instant),
    Linking(Instant),
    EquippingWeapon {
        deadline: Instant,
        force_equip_requested: bool,
    },
    WaitingForDraw {
        deadline: Instant,
        reveal_at: Option<Instant>,
    },
    Active,
    Removing,
}

struct OwnedSpawn {
    kind: SpawnCharacter,
    costume: u32,
    player: usize,
    area: (i32, i32),
    instance: usize,
    link: usize,
    status: Status,
    next_model_check: Instant,
    id: Option<RetainedObject>,
    head: Option<i32>,
    body: Option<i32>,
    head_ref: bool,
    body_ref: bool,
    costume_ref: bool,
    destination: Option<Vec3>,
}

impl OwnedSpawn {
    fn context_id(&self) -> Option<Object> {
        self.id.as_ref().map(RetainedObject::get)
    }

    fn place(&mut self, api: Api, game: &Game, actor: Object, destination: Vec3, now: Instant) {
        game.warp_character(api, actor, destination);
        self.status = if self.kind.group() == SpawnGroup::Enemy {
            Status::WaitingForDraw {
                deadline: now + LINK_TIMEOUT,
                // These two dynamic actors leave their body roots hidden.
                reveal_at: matches!(self.kind, SpawnCharacter::Enemy(200_011 | 200_026))
                    .then_some(now + MODEL_REVEAL_DELAY),
            }
        } else {
            Status::Active
        };
    }

    fn check_enemy_model(
        &mut self,
        api: Api,
        game: &Game,
        methods: &CharacterSpawnMethods,
        actor: Object,
        now: Instant,
        require_draw: bool,
    ) -> bool {
        if now < self.next_model_check {
            return false;
        }
        self.next_model_check = now + MODEL_CHECK_INTERVAL;
        methods
            .enemy_model
            .as_ref()
            .and_then(|model| model.has_mesh(api, game, actor, require_draw))
            == Some(true)
    }

    fn begin_remove(
        &mut self,
        api: Api,
        methods: &CharacterSpawnMethods,
        manager: Object,
        costume: Object,
    ) {
        if let Some(id) = self.context_id() {
            let _ = api.call_object(methods.suspend, manager, id);
        }
        if let Some(head) = self.head.take() {
            let _ = api.set_integer(methods.destroy_head, manager, head);
        }
        if let Some(body) = self.body.take() {
            let _ = api.set_integer(methods.destroy_body, manager, body);
        }
        let kind = self.kind.kind_id() as i32;
        if std::mem::take(&mut self.head_ref) {
            let _ = api.set_integer(methods.release_head, manager, kind);
        }
        if std::mem::take(&mut self.body_ref) {
            let _ = api.set_integer(methods.release_body, manager, kind);
        }
        if std::mem::take(&mut self.costume_ref) {
            let _ = api.call_i32_i32(methods.release_costume, costume, kind, self.costume as i32);
        }
        self.status = Status::Removing;
    }

    fn submit(
        &mut self,
        api: Api,
        methods: &CharacterSpawnMethods,
        manager: Object,
        link: Object,
    ) -> Option<()> {
        let id = api.object(methods.allocate_id, manager)?;
        if api.boolean_with_object(methods.id_in_use, link, id)?
            || api.object_with_object(methods.find, manager, id).is_some()
        {
            return None;
        }
        self.id = Some(api.retain(id)?);
        let kind = self.kind.kind_id();
        self.head = Some(api.request_character_part(
            methods.create_head,
            manager,
            id,
            kind,
            DYNAMIC_PURPOSE,
            false,
        )?);
        self.body = Some(api.request_character_part(
            methods.create_body,
            manager,
            id,
            kind,
            DYNAMIC_PURPOSE,
            true,
        )?);
        api.request_character_spawn(
            methods.spawn,
            manager,
            id,
            kind,
            DYNAMIC_PURPOSE,
            self.costume,
        )?;
        self.status = Status::Linking(Instant::now() + LINK_TIMEOUT);
        Some(())
    }
}

impl Game {
    pub(super) fn update_character_spawns(
        &self,
        api: Api,
        state: &mut CharacterSpawns,
        player: Option<Object>,
        actions: &ActionRequests,
        snapshot: &mut Snapshot,
    ) {
        let Some(methods) = self.character_spawn.as_ref() else {
            return;
        };
        let area = player.and_then(|_| methods.current_area(api));
        if let Some((area, player)) = area.zip(player) {
            let now = Instant::now();
            if state
                .catalog_read
                .is_none_or(|(old_area, old_player, last)| {
                    old_area != area || old_player != player.addr() || now - last >= CATALOG_REFRESH
                })
            {
                state.enemy_catalog = (|| {
                    let manager = api.singleton(CHARACTER_MANAGER)?;
                    let instance = api.object(methods.instance, manager)?;
                    let costume = api.object(methods.costume, manager)?;
                    methods.read_enemy_catalog(api, instance, costume)
                })()
                .unwrap_or_default();
                state.catalog_read = Some((area, player.addr(), now));
            }
        } else {
            state.enemy_catalog = EnemySpawnCatalog::default();
            state.catalog_read = None;
        }
        snapshot.enemy_spawn_catalog = state.enemy_catalog;
        snapshot.partner_spawn = self.update_character_spawn(
            api,
            &mut state.partner,
            player,
            SpawnSlot {
                group: SpawnGroup::Partner,
                action: actions.partner_spawn,
                area,
            },
            snapshot,
        );
        let removing_all = actions.enemy_spawn == Some(CharacterSpawnAction::Remove);
        for enemy in &mut state.enemies {
            self.update_character_spawn(
                api,
                enemy,
                player,
                SpawnSlot {
                    group: SpawnGroup::Enemy,
                    action: removing_all.then_some(CharacterSpawnAction::Remove),
                    area,
                },
                snapshot,
            );
        }
        state.enemies.retain(|enemy| enemy.owned.is_some());
        snapshot.spawned_enemy_count = state
            .enemies
            .iter()
            .filter(|enemy| {
                enemy
                    .owned
                    .as_ref()
                    .is_some_and(|own| matches!(own.status, Status::Active))
            })
            .count();
        let removing_existing = state.enemies.iter().any(|enemy| {
            enemy
                .owned
                .as_ref()
                .is_some_and(|own| matches!(own.status, Status::Removing))
        });
        let action = if (removing_existing || state.enemies.len() >= 16)
            && matches!(actions.enemy_spawn, Some(CharacterSpawnAction::Spawn(_)))
        {
            None
        } else {
            actions.enemy_spawn
        };
        snapshot.enemy_spawn = self.update_character_spawn(
            api,
            &mut state.enemy,
            player,
            SpawnSlot {
                group: SpawnGroup::Enemy,
                action,
                area,
            },
            snapshot,
        );
        if matches!(snapshot.enemy_spawn, CharacterSpawnStatus::Active(_)) {
            state.enemies.push(std::mem::take(&mut state.enemy));
            snapshot.spawned_enemy_count += 1;
            snapshot.enemy_spawn = CharacterSpawnStatus::Ready;
        } else if removing_existing && matches!(snapshot.enemy_spawn, CharacterSpawnStatus::Ready) {
            snapshot.enemy_spawn = CharacterSpawnStatus::Removing;
        } else if state.enemies.len() >= 16
            && matches!(snapshot.enemy_spawn, CharacterSpawnStatus::Ready)
        {
            snapshot.enemy_spawn =
                CharacterSpawnStatus::Blocked("Trainer enemy limit reached (16)");
        }
    }

    fn update_character_spawn(
        &self,
        api: Api,
        state: &mut SpawnState,
        player: Option<Object>,
        slot: SpawnSlot,
        snapshot: &Snapshot,
    ) -> CharacterSpawnStatus {
        use CharacterSpawnStatus as View;
        let Some(methods) = self.character_spawn.as_ref() else {
            return View::Unavailable;
        };
        let enemy = slot.group == SpawnGroup::Enemy;
        let player_address = player.map(Object::addr);
        let supported = if enemy {
            slot.area.is_some()
                && snapshot.capabilities.enemies
                && snapshot.capabilities.teleport
                && methods.enemy_model.is_some()
        } else {
            slot.area.is_some()
                && snapshot.capabilities.partner_health
                && snapshot.capabilities.teleport_partner
        };
        if state.owned.is_none() && !supported {
            state.failure = None;
            return View::Unavailable;
        }
        let Some((manager, instance, link, costume)) = (|| {
            let manager = api.singleton(CHARACTER_MANAGER)?;
            Some((
                manager,
                api.object(methods.instance, manager)?,
                api.object(methods.link, manager)?,
                api.object(methods.costume, manager)?,
            ))
        })() else {
            return View::Unavailable;
        };
        let roster = (|| {
            let targets = &self.convenience;
            let (field, count, item) = match slot.group {
                SpawnGroup::Partner => (
                    targets.partner_list_field?,
                    targets.partner_list_count?,
                    targets.partner_list_item?,
                ),
                SpawnGroup::Enemy => (
                    targets.enemy_list_field?,
                    targets.enemy_list_count?,
                    targets.enemy_list_item?,
                ),
            };
            let list = api.object_field(field, manager)?;
            Some((list, item, api.integer(count, list)?))
        })();
        let roster_count = roster.map(|(_, _, count)| count);
        let enemy_limit = || {
            let (manager_getter, limit) = methods.enemy_limit?;
            let enemy_manager = api.object(manager_getter, manager)?;
            api.boolean(limit, enemy_manager)
        };

        if let Some(mut own) = state.owned.take()
            && own.instance == instance.addr()
            && own.link == link.addr()
        {
            if matches!(own.status, Status::Removing) {
                let cleared = own.id.is_none()
                    || own.context_id().is_some_and(|id| {
                        api.boolean_with_object(methods.id_in_use, link, id) == Some(false)
                            && api.object_with_object(methods.find, manager, id).is_none()
                    });
                if !cleared {
                    state.owned = Some(own);
                    return View::Removing;
                }
            } else {
                let now = Instant::now();
                let actor = if matches!(own.status, Status::Loading(_)) {
                    None
                } else {
                    own.context_id()
                        .and_then(|id| api.object_with_object(methods.find, manager, id))
                };
                let registered = roster
                    .zip(actor)
                    .is_some_and(|((list, item, count), actor)| {
                        (0..count).any(|i| api.object_with_i32(item, list, i) == Some(actor))
                    });
                let story_partner_present =
                    !enemy && roster_count.is_some_and(|count| count > i32::from(registered));
                let enemy_finished = enemy
                    && matches!(own.status, Status::Active)
                    && actor.is_none_or(|actor| {
                        api.boolean(self.context_eliminated, actor) == Some(true)
                    });
                let area_changed = if enemy {
                    slot.area != Some(own.area)
                } else {
                    slot.area.map(|(chapter, _)| chapter) != Some(own.area.0)
                };
                let remove = !supported
                    || player_address != Some(own.player)
                    || area_changed
                    || slot.action == Some(CharacterSpawnAction::Remove)
                    || story_partner_present
                    || enemy_finished;
                let weapon = SpawnWeapon::for_enemy(own.kind.kind_id(), own.costume);
                let failure = if remove {
                    None
                } else {
                    match own.status {
                        Status::Loading(deadline) => {
                            let ready = [methods.head_catalog, methods.body_catalog]
                                .into_iter()
                                .all(|catalog| {
                                    methods.prefab(api, instance, catalog, own.kind).and_then(
                                        |prefab| api.boolean(methods.prefab_ready, prefab),
                                    ) == Some(true)
                                });
                            if ready && !snapshot.game_cursor_active {
                                if enemy && enemy_limit() != Some(false) {
                                    Some("Enemy spawning is limited by the game")
                                } else if own.submit(api, methods, manager, link).is_none() {
                                    Some("Could not submit the spawn request")
                                } else {
                                    None
                                }
                            } else if now >= deadline {
                                Some("Character resources did not become ready")
                            } else {
                                None
                            }
                        }
                        Status::Linking(deadline) => {
                            let ready = actor.filter(|&p| {
                                registered
                                    && api.boolean(self.context_ready, p) == Some(true)
                                    && api.boolean(self.context_eliminated, p) == Some(false)
                            });
                            let destination =
                                own.destination.or_else(|| partner_destination(snapshot));
                            if let (Some(actor), Some(destination)) = (ready, destination)
                                && (!enemy
                                    || own.check_enemy_model(api, self, methods, actor, now, false))
                            {
                                if let Some(weapon) = weapon {
                                    let request = methods
                                        .enemy_equipment
                                        .as_ref()
                                        .ok_or(weapon.unavailable_reason())
                                        .and_then(|equipment| {
                                            equipment.request_weapon(
                                                api,
                                                self,
                                                actor,
                                                methods.length,
                                                weapon,
                                                own.costume,
                                            )
                                        });
                                    match request {
                                        Ok(()) => {
                                            own.status = Status::EquippingWeapon {
                                                deadline: now + LOAD_TIMEOUT,
                                                force_equip_requested: false,
                                            };
                                            None
                                        }
                                        Err(message) => Some(message),
                                    }
                                } else {
                                    own.place(api, self, actor, destination, now);
                                    None
                                }
                            } else if now >= deadline {
                                if enemy && ready.is_some() {
                                    Some("Enemy body model did not finish loading")
                                } else {
                                    Some("Character did not finish initializing")
                                }
                            } else {
                                None
                            }
                        }
                        Status::EquippingWeapon {
                            deadline,
                            force_equip_requested,
                        } => {
                            let loaded = actor
                                .zip(methods.enemy_equipment.as_ref())
                                .zip(weapon)
                                .and_then(|((actor, methods), weapon)| {
                                    let equipment = methods.equipment(api, self, actor)?;
                                    api.object_with_i32(methods.weapon, equipment, weapon.id())?;
                                    Some((actor, methods, equipment, weapon))
                                });
                            if let Some((actor, methods, equipment, weapon)) = loaded {
                                if let Some(destination) = own.destination
                                    && methods.equipped_weapon(api, equipment, weapon).is_some()
                                {
                                    own.place(api, self, actor, destination, now);
                                    None
                                } else if now >= deadline {
                                    Some("The game did not equip the enemy's weapon")
                                } else if weapon == SpawnWeapon::Chainsaw && !force_equip_requested
                                {
                                    if api
                                        .set_integer(methods.equip, equipment, weapon.id())
                                        .is_none()
                                    {
                                        Some("Could not equip the chainsaw")
                                    } else {
                                        own.status = Status::EquippingWeapon {
                                            deadline,
                                            force_equip_requested: true,
                                        };
                                        None
                                    }
                                } else {
                                    None
                                }
                            } else if now >= deadline {
                                Some("The enemy's weapon prefab did not finish loading")
                            } else {
                                None
                            }
                        }
                        Status::WaitingForDraw {
                            deadline,
                            reveal_at,
                        } => {
                            let body_drawn = actor.is_some_and(|actor| {
                                own.check_enemy_model(api, self, methods, actor, now, true)
                            });
                            if body_drawn
                                && weapon.is_none_or(|weapon| {
                                    actor.zip(methods.enemy_equipment.as_ref()).is_some_and(
                                        |(actor, methods)| {
                                            methods.weapon_drawn(api, self, actor, weapon)
                                        },
                                    )
                                })
                            {
                                own.status = Status::Active;
                                None
                            } else if now >= deadline {
                                Some(if body_drawn && weapon.is_some() {
                                    "The game kept the enemy's weapon hidden after placement"
                                } else {
                                    "The game kept the enemy model hidden after placement"
                                })
                            } else {
                                if let Some(actor) = actor
                                    && reveal_at.is_some_and(|at| now >= at)
                                {
                                    self.reveal_spawned_enemy_body(api, actor);
                                    own.status = Status::WaitingForDraw {
                                        deadline,
                                        reveal_at: None,
                                    };
                                }
                                None
                            }
                        }
                        Status::Active if actor.is_none() => {
                            Some("Partner was removed by the game")
                        }
                        Status::Active | Status::Removing => None,
                    }
                };
                if remove || failure.is_some() {
                    state.failure = failure.map(|message| (own.player, message));
                    own.begin_remove(api, methods, manager, costume);
                }
                let status = match own.status {
                    Status::Loading(_)
                    | Status::Linking(_)
                    | Status::EquippingWeapon { .. }
                    | Status::WaitingForDraw { .. } => View::Loading(own.kind),
                    Status::Active => View::Active(own.kind),
                    Status::Removing => View::Removing,
                };
                state.owned = Some(own);
                return status;
            }
        }

        if !supported || roster_count.is_none() {
            return View::Unavailable;
        }
        if enemy {
            match enemy_limit() {
                None => return View::Unavailable,
                Some(true) => return View::Blocked("Game enemy limit reached"),
                Some(false) => {}
            }
            if snapshot.enemy_spawn_catalog.is_empty() {
                return View::Blocked("No enemy resources registered in this area");
            }
        } else if roster_count != Some(0) {
            return View::Blocked("Partner already present");
        }
        if let (Some(CharacterSpawnAction::Spawn(kind)), Some(player), Some(area)) =
            (slot.action, player_address, slot.area)
            && kind.group() == slot.group
            && !snapshot.game_cursor_active
        {
            state.failure = None;
            let Some(preset) = kind.costume(snapshot.enemy_spawn_catalog) else {
                return View::Failed("Selected enemy resources are unavailable");
            };
            let destination = if enemy {
                let Some(target) = self.enemy_spawn_destination(api, snapshot) else {
                    let message = "No clear ground near the player";
                    state.failure = Some((player, message));
                    return View::Failed(message);
                };
                Some(target)
            } else {
                None
            };
            let resources_exist =
                api.boolean_with_two_u32(methods.has_costume, costume, kind.kind_id(), preset)
                    == Some(true)
                    && [methods.head_catalog, methods.body_catalog]
                        .into_iter()
                        .all(|catalog| methods.prefab(api, instance, catalog, kind).is_some());
            if !resources_exist {
                let message = "Character resources are unavailable";
                state.failure = Some((player, message));
                return View::Failed(message);
            }
            let mut own = OwnedSpawn {
                kind,
                costume: preset,
                player,
                area,
                instance: instance.addr(),
                link: link.addr(),
                status: Status::Loading(Instant::now() + LOAD_TIMEOUT),
                next_model_check: Instant::now(),
                id: None,
                head: None,
                body: None,
                destination,
                head_ref: api
                    .set_integer(methods.load_head, manager, kind.kind_id() as i32)
                    .is_some(),
                body_ref: api
                    .set_integer(methods.load_body, manager, kind.kind_id() as i32)
                    .is_some(),
                costume_ref: api
                    .call_i32_i32(
                        methods.load_costume,
                        costume,
                        kind.kind_id() as i32,
                        preset as i32,
                    )
                    .is_some(),
            };
            if !(own.head_ref && own.body_ref && own.costume_ref) {
                state.failure = Some((player, "Could not load character resources"));
                own.begin_remove(api, methods, manager, costume);
                state.owned = Some(own);
                return View::Removing;
            }
            state.owned = Some(own);
            return View::Loading(kind);
        }
        if let Some((owner, message)) = state.failure
            && player_address == Some(owner)
        {
            return View::Failed(message);
        }
        View::Ready
    }

    fn reveal_spawned_enemy_body(&self, api: Api, actor: Object) {
        if let (Some(get_body), Some(get_draw), Some(set_draw)) = (
            self.convenience.char_body_game_object,
            self.visibility_stealth.go_get_draw_self,
            self.visibility_stealth.go_set_draw_self,
        ) && let Some(body) = api.object(get_body, actor)
            && api.boolean(get_draw, body) == Some(false)
        {
            let _ = api.set_bool(set_draw, body, true);
        }
    }

    fn enemy_spawn_destination(&self, api: Api, snapshot: &Snapshot) -> Option<Vec3> {
        let [x, y, z] = snapshot.player_pos?;
        let (sin, cos) = snapshot.player_yaw.unwrap_or(0.0).sin_cos();
        const DISTANCE: f32 = 5.0;
        let directions = [(sin, cos), (cos, -sin), (-cos, sin), (-sin, -cos)];
        for offset in 0..directions.len() {
            let (dx, dz) = directions[(snapshot.spawned_enemy_count + offset) % directions.len()];
            let ground = self.cast_ray_world(
                api,
                [x + dx * DISTANCE, y + 1.5, z + dz * DISTANCE],
                [0.0, -1.0, 0.0],
                3.5,
            );
            if let AimRaycast::Hit([gx, gy, gz]) = ground
                && (gy - y).abs() < 0.5
                && self.cast_ray_world(api, [x, y + 0.9, z], [dx, 0.0, dz], DISTANCE)
                    == AimRaycast::Miss
            {
                return Some(Vec3::new(gx, gy + 0.06, gz));
            }
        }
        None
    }
}

fn partner_destination(snapshot: &Snapshot) -> Option<Vec3> {
    let [x, y, z] = snapshot.player_pos?;
    let (sin, cos) = snapshot.player_yaw.unwrap_or(0.0).sin_cos();
    Some(Vec3::new(x + 1.1 * cos, y + 0.06, z - 1.1 * sin))
}
