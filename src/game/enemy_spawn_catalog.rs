use crate::abi::{Api, Method, Object};

use super::costume::CostumeCatalogMethods;
const CHAINSAW_GANADO: u32 = 200_003;
const BRUTE: u32 = 200_010;
const DEFAULT_COSTUME: u32 = 1_106_175_613;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SpawnWeapon {
    Chainsaw,
    BruteCrossbow,
}

impl SpawnWeapon {
    pub(super) const fn for_enemy(kind: u32, costume: u32) -> Option<Self> {
        match (kind, costume) {
            (CHAINSAW_GANADO, _) => Some(Self::Chainsaw),
            (BRUTE, DEFAULT_COSTUME) => Some(Self::BruteCrossbow),
            _ => None,
        }
    }

    pub(super) const fn id(self) -> i32 {
        match self {
            Self::Chainsaw => 5300,
            Self::BruteCrossbow => 5830,
        }
    }

    pub(super) const fn unavailable_reason(self) -> &'static str {
        match self {
            Self::Chainsaw => "The chainsaw prefab or equipment interface is unavailable",
            Self::BruteCrossbow => {
                "The wrist crossbow prefab or Brute equipment interface is unavailable"
            }
        }
    }
}

// CharacterKindID entries backed by enemy contexts in the game's type database.
const ENEMY_TYPES: &[(u32, &str, &str)] = &[
    (200_000, "ch1c0z0", "Ganado"),
    (200_001, "ch1c0z1", "Zealot"),
    (200_002, "ch1c0z2", "Soldier"),
    (CHAINSAW_GANADO, "ch1d1z1", "Chainsaw Ganado"),
    (200_004, "ch1d2z0", "Colmillos"),
    (200_005, "ch1d3z0", "Novistador"),
    (200_006, "ch1f0z0", "El Gigante"),
    (200_007, "ch1f1z0", "Del Lago"),
    (200_008, "ch1d0z0", "Garrador"),
    (200_009, "ch1e0z0", "Plaga Araña"),
    (BRUTE, "ch1c8z0", "Brute"),
    (200_011, "ch1b7z0", "Krauser – Human"),
    (200_012, "ch1d4z0", "Regenerador"),
    (200_013, "ch1f7z0", "Krauser – Mutated"),
    (200_014, "ch1d5z0", "Iron Maiden"),
    (200_015, "ch1f2z0", "Verdugo"),
    (200_016, "ch1d6z0", "Armadura"),
    (200_017, "ch1f6z0", "Ramón Salazar – Mutated"),
    (200_018, "ch1f8z0", "Saddler – Phase 1"),
    (200_019, "ch1b5z1", "Méndez – Human"),
    (200_020, "ch1f4z1", "Méndez – Phase 1"),
    (200_021, "ch1f5z1", "Méndez – Phase 2"),
    (200_022, "ch4d7z0", "Martinico"),
    (200_023, "ch4f9z0", "El Gigante – Separate Ways"),
    (200_024, "ch4faz0", "Pesanta – Phantom"),
    (200_025, "ch4faz1", "Pesanta"),
    (200_026, "ch1fcz0", "Saddler – Phase 2"),
    (200_027, "ch1fdz0", "Saddler – Appendage"),
    (200_028, "ch4fez0", "Saddler – Human"),
    (200_029, "ch4fbz0", "U-3"),
    (81_101, "ch8g1z0", "Crow"),
    (81_102, "ch8g5z0", "Chicken"),
    (81_103, "ch8g9z0", "Rat"),
    (81_104, "ch8gaz0", "Pig"),
    (81_105, "ch8g3z0", "Cow"),
    (81_106, "ch8g0z0", "Wolf"),
    (81_107, "ch8g2z0", "Viper"),
    (81_108, "ch8g4z0", "Black Bass"),
    (81_109, "ch7k0z0", "Mad Chainsaw Ganado"),
];

pub(crate) fn enemy_name(kind: u32) -> Option<&'static str> {
    ENEMY_TYPES
        .iter()
        .find_map(|&(id, _, name)| (id == kind).then_some(name))
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct EnemySpawnCatalog {
    entries: [EnemySpawnAvailability; ENEMY_TYPES.len()],
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum EnemySpawnAvailability {
    Ready(u32),
    CatalogUnavailable,
    MissingPrefabs { head: bool, body: bool },
    MissingCostume,
    MissingWeapon(&'static str),
    RequiresEncounter(&'static str),
}

impl EnemySpawnAvailability {
    pub(crate) fn disabled_reason(self) -> Option<&'static str> {
        match self {
            Self::Ready(_) => None,
            Self::CatalogUnavailable => Some("Enemy resource catalog is unavailable"),
            Self::MissingPrefabs {
                head: true,
                body: true,
            } => Some("Head and body prefabs are missing from this area's catalog"),
            Self::MissingPrefabs { head: true, .. } => {
                Some("Head prefab is missing from this area's catalog")
            }
            Self::MissingPrefabs { .. } => Some("Body prefab is missing from this area's catalog"),
            Self::MissingCostume => Some("No costume preset is registered for this enemy"),
            Self::MissingWeapon(reason) => Some(reason),
            Self::RequiresEncounter(reason) => Some(reason),
        }
    }
}

impl Default for EnemySpawnCatalog {
    fn default() -> Self {
        Self {
            entries: std::array::from_fn(|index| match ENEMY_TYPES[index].0 {
                200_007 => EnemySpawnAvailability::RequiresEncounter(
                    "Requires the lake encounter and its boat controller",
                ),
                200_021 => EnemySpawnAvailability::RequiresEncounter(
                    "Requires encounter-specific platforms and combat setup",
                ),
                200_027 => EnemySpawnAvailability::RequiresEncounter(
                    "Saddler's final encounter positions and animates this appendage",
                ),
                _ => EnemySpawnAvailability::CatalogUnavailable,
            }),
        }
    }
}

impl EnemySpawnCatalog {
    pub(crate) fn choices(
        self,
    ) -> impl Iterator<Item = (u32, &'static str, &'static str, EnemySpawnAvailability)> {
        ENEMY_TYPES
            .iter()
            .zip(self.entries)
            .map(|(&(kind, code, name), availability)| (kind, code, name, availability))
    }

    pub(super) fn preset(self, kind: u32) -> Option<u32> {
        let index = ENEMY_TYPES.iter().position(|&(id, ..)| id == kind)?;
        match self.entries[index] {
            EnemySpawnAvailability::Ready(preset) => Some(preset),
            _ => None,
        }
    }

    pub(super) fn is_empty(self) -> bool {
        self.entries
            .iter()
            .all(|entry| entry.disabled_reason().is_some())
    }
}

pub(super) struct EnemyCatalogMethods(CostumeCatalogMethods);

impl EnemyCatalogMethods {
    pub(super) fn resolve(api: Api) -> Option<Self> {
        CostumeCatalogMethods::resolve(api).map(Self)
    }

    pub(super) fn scan(
        &self,
        api: Api,
        costume: Object,
        has_costume: Method,
        mut has_weapon: impl FnMut(SpawnWeapon) -> bool,
        mut has_models: impl FnMut(u32) -> (bool, bool),
    ) -> EnemySpawnCatalog {
        let mut result = EnemySpawnCatalog::default();
        let Some(catalog) = self.0.catalog(api, costume) else {
            return result;
        };
        for (&(kind, ..), entry) in ENEMY_TYPES.iter().zip(result.entries.iter_mut()) {
            if matches!(entry, EnemySpawnAvailability::RequiresEncounter(_)) {
                continue;
            }
            let (head, body) = has_models(kind);
            *entry = if head && body {
                self.choose_preset(api, costume, catalog, has_costume, kind)
                    .map_or(EnemySpawnAvailability::MissingCostume, |preset| {
                        match SpawnWeapon::for_enemy(kind, preset) {
                            Some(weapon) if !has_weapon(weapon) => {
                                EnemySpawnAvailability::MissingWeapon(weapon.unavailable_reason())
                            }
                            _ => EnemySpawnAvailability::Ready(preset),
                        }
                    })
            } else {
                EnemySpawnAvailability::MissingPrefabs {
                    head: !head,
                    body: !body,
                }
            };
        }
        result
    }

    fn choose_preset(
        &self,
        api: Api,
        costume: Object,
        catalog: Object,
        has_costume: Method,
        kind: u32,
    ) -> Option<u32> {
        let valid =
            |preset| api.boolean_with_two_u32(has_costume, costume, kind, preset) == Some(true);
        let preferred = match kind {
            200_001 => 1_002_902_302,
            200_016 => 2_950_129_067,
            81_107 => 1_948_795_948,
            _ => DEFAULT_COSTUME,
        };
        if valid(preferred) {
            return Some(preferred);
        }
        let data = self.0.data(api, catalog, kind)?;
        self.0
            .keys(api, data, 1024)?
            .map(|(_, preset)| preset)
            .find(|&preset| valid(preset))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BRUTE, CHAINSAW_GANADO, DEFAULT_COSTUME, ENEMY_TYPES, EnemySpawnAvailability,
        EnemySpawnCatalog, SpawnWeapon, enemy_name,
    };
    use std::collections::HashSet;

    #[test]
    fn brute_crossbow_requires_the_default_costume() {
        assert_eq!(
            SpawnWeapon::for_enemy(BRUTE, DEFAULT_COSTUME),
            Some(SpawnWeapon::BruteCrossbow)
        );
        assert_eq!(SpawnWeapon::BruteCrossbow.id(), 5830);
        assert_eq!(SpawnWeapon::for_enemy(BRUTE, 4_017_450_965), None);
        assert_eq!(SpawnWeapon::for_enemy(BRUTE, 1_225_800_474), None);
        assert_eq!(
            SpawnWeapon::for_enemy(CHAINSAW_GANADO, DEFAULT_COSTUME),
            Some(SpawnWeapon::Chainsaw)
        );
    }

    #[test]
    fn enemy_choices_keep_unavailable_types_and_match_presets_by_kind() {
        let mut catalog = EnemySpawnCatalog::default();
        let index = ENEMY_TYPES
            .iter()
            .position(|&(kind, ..)| kind == 200_016)
            .unwrap();
        catalog.entries[index] = EnemySpawnAvailability::Ready(2_950_129_067);

        let choices: Vec<_> = catalog.choices().collect();
        assert_eq!(
            choices
                .iter()
                .map(|&(kind, ..)| kind)
                .collect::<HashSet<_>>()
                .len(),
            ENEMY_TYPES.len()
        );
        assert_eq!(
            choices
                .iter()
                .filter(|(.., availability)| availability.disabled_reason().is_none())
                .count(),
            1
        );
        assert_eq!(catalog.preset(200_007), None);
        assert_eq!(catalog.preset(200_021), None);
        assert_eq!(catalog.preset(200_027), None);
        assert!(catalog.choices().any(|(kind, .., availability)| {
            kind == 200_027 && matches!(availability, EnemySpawnAvailability::RequiresEncounter(_))
        }));
        assert_eq!(enemy_name(CHAINSAW_GANADO), Some("Chainsaw Ganado"));
        assert_eq!(enemy_name(200_004), Some("Colmillos"));
        assert_eq!(enemy_name(200_005), Some("Novistador"));
        assert_eq!(enemy_name(200_014), Some("Iron Maiden"));
        assert_eq!(enemy_name(81_102), Some("Chicken"));
        assert_eq!(enemy_name(200_030), None);
        assert_eq!(catalog.preset(200_016), Some(2_950_129_067));
        assert_eq!(catalog.preset(200_001), None);
        assert_eq!(catalog.preset(200_030), None);
    }
}
