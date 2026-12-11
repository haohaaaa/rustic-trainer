#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ItemCategory {
    #[default]
    All,
    Weapons,
    Ammo,
    Healing,
    Resources,
    Grenades,
}

impl ItemCategory {
    pub const ALL: [(Self, &'static str); 6] = [
        (Self::All, "All"),
        (Self::Weapons, "Weapons"),
        (Self::Ammo, "Ammo"),
        (Self::Healing, "Healing"),
        (Self::Resources, "Resources"),
        (Self::Grenades, "Grenades"),
    ];
}

#[derive(Clone, Copy, Debug)]
pub struct CatalogItem {
    pub id: i32,
    pub name: &'static str,
    pub category: ItemCategory,
    pub default_count: i32,
}

pub const ITEM_CATALOG: &[CatalogItem] = &[
    // Handguns
    CatalogItem {
        id: 274_835_456,
        name: "SG-09 R (Handgun)",
        category: ItemCategory::Weapons,
        default_count: 1,
    },
    CatalogItem {
        id: 274_837_056,
        name: "Punisher (Handgun)",
        category: ItemCategory::Weapons,
        default_count: 1,
    },
    CatalogItem {
        id: 274_838_656,
        name: "Red9 (Handgun)",
        category: ItemCategory::Weapons,
        default_count: 1,
    },
    CatalogItem {
        id: 274_840_256,
        name: "Blacktail (Handgun)",
        category: ItemCategory::Weapons,
        default_count: 1,
    },
    CatalogItem {
        id: 274_841_856,
        name: "Matilda (Handgun)",
        category: ItemCategory::Weapons,
        default_count: 1,
    },
    CatalogItem {
        id: 278_035_456,
        name: "Sentinel Nine (Handgun)",
        category: ItemCategory::Weapons,
        default_count: 1,
    },
    // Shotguns
    CatalogItem {
        id: 274_995_456,
        name: "W-870 (Shotgun)",
        category: ItemCategory::Weapons,
        default_count: 1,
    },
    CatalogItem {
        id: 274_997_056,
        name: "Riot Gun (Shotgun)",
        category: ItemCategory::Weapons,
        default_count: 1,
    },
    CatalogItem {
        id: 274_998_656,
        name: "Striker (Shotgun)",
        category: ItemCategory::Weapons,
        default_count: 1,
    },
    CatalogItem {
        id: 278_037_056,
        name: "Skull Shaker (Shotgun)",
        category: ItemCategory::Weapons,
        default_count: 1,
    },
    // Magnums
    CatalogItem {
        id: 275_155_456,
        name: "Broken Butterfly (Magnum)",
        category: ItemCategory::Weapons,
        default_count: 1,
    },
    CatalogItem {
        id: 275_157_056,
        name: "Killer7 (Magnum)",
        category: ItemCategory::Weapons,
        default_count: 1,
    },
    CatalogItem {
        id: 275_158_656,
        name: "Handcannon (Magnum)",
        category: ItemCategory::Weapons,
        default_count: 1,
    },
    // Rifles
    CatalogItem {
        id: 275_475_456,
        name: "SR M1903 (Rifle)",
        category: ItemCategory::Weapons,
        default_count: 1,
    },
    CatalogItem {
        id: 275_477_056,
        name: "Stingray (Rifle)",
        category: ItemCategory::Weapons,
        default_count: 1,
    },
    CatalogItem {
        id: 275_478_656,
        name: "CQBR Assault Rifle",
        category: ItemCategory::Weapons,
        default_count: 1,
    },
    // SMGs & Special
    CatalogItem {
        id: 275_635_456,
        name: "TMP (SMG)",
        category: ItemCategory::Weapons,
        default_count: 1,
    },
    CatalogItem {
        id: 275_637_056,
        name: "Chicago Sweeper (SMG)",
        category: ItemCategory::Weapons,
        default_count: 1,
    },
    CatalogItem {
        id: 275_638_656,
        name: "LE 5 (SMG)",
        category: ItemCategory::Weapons,
        default_count: 1,
    },
    CatalogItem {
        id: 275_795_456,
        name: "Bolt Thrower",
        category: ItemCategory::Weapons,
        default_count: 1,
    },
    CatalogItem {
        id: 276_275_456,
        name: "Rocket Launcher",
        category: ItemCategory::Weapons,
        default_count: 1,
    },
    CatalogItem {
        id: 276_277_056,
        name: "Infinite Rocket Launcher",
        category: ItemCategory::Weapons,
        default_count: 1,
    },
    // Knives
    CatalogItem {
        id: 276_435_456,
        name: "Combat Knife",
        category: ItemCategory::Weapons,
        default_count: 1,
    },
    CatalogItem {
        id: 276_437_056,
        name: "Fighting Knife",
        category: ItemCategory::Weapons,
        default_count: 1,
    },
    CatalogItem {
        id: 276_438_656,
        name: "Primal Knife",
        category: ItemCategory::Weapons,
        default_count: 1,
    },
    CatalogItem {
        id: 276_440_256,
        name: "Kitchen Knife",
        category: ItemCategory::Weapons,
        default_count: 1,
    },
    CatalogItem {
        id: 276_441_856,
        name: "Boot Knife",
        category: ItemCategory::Weapons,
        default_count: 1,
    },
    // Grenades
    CatalogItem {
        id: 277_075_456,
        name: "Hand Grenade",
        category: ItemCategory::Grenades,
        default_count: 5,
    },
    CatalogItem {
        id: 277_077_056,
        name: "Heavy Grenade",
        category: ItemCategory::Grenades,
        default_count: 5,
    },
    CatalogItem {
        id: 277_078_656,
        name: "Flash Grenade",
        category: ItemCategory::Grenades,
        default_count: 5,
    },
    // Ammo
    CatalogItem {
        id: 112_800_000,
        name: "Handgun Ammo",
        category: ItemCategory::Ammo,
        default_count: 50,
    },
    CatalogItem {
        id: 112_801_600,
        name: "Shotgun Shells",
        category: ItemCategory::Ammo,
        default_count: 20,
    },
    CatalogItem {
        id: 112_803_200,
        name: "Submachine Gun Ammo",
        category: ItemCategory::Ammo,
        default_count: 100,
    },
    CatalogItem {
        id: 112_804_800,
        name: "Rifle Ammo",
        category: ItemCategory::Ammo,
        default_count: 20,
    },
    CatalogItem {
        id: 112_806_400,
        name: "Magnum Ammo",
        category: ItemCategory::Ammo,
        default_count: 15,
    },
    CatalogItem {
        id: 112_480_000,
        name: "Bolts",
        category: ItemCategory::Ammo,
        default_count: 10,
    },
    CatalogItem {
        id: 112_480_160,
        name: "Attachable Mines",
        category: ItemCategory::Ammo,
        default_count: 5,
    },
    // Healing
    CatalogItem {
        id: 114_400_000,
        name: "First Aid Spray",
        category: ItemCategory::Healing,
        default_count: 3,
    },
    CatalogItem {
        id: 114_401_600,
        name: "Green Herb",
        category: ItemCategory::Healing,
        default_count: 3,
    },
    CatalogItem {
        id: 114_403_200,
        name: "Red Herb",
        category: ItemCategory::Healing,
        default_count: 3,
    },
    CatalogItem {
        id: 114_404_800,
        name: "Yellow Herb",
        category: ItemCategory::Healing,
        default_count: 3,
    },
    CatalogItem {
        id: 114_408_000,
        name: "Mixed Herb (G+G+G)",
        category: ItemCategory::Healing,
        default_count: 3,
    },
    CatalogItem {
        id: 114_409_600,
        name: "Mixed Herb (G+R)",
        category: ItemCategory::Healing,
        default_count: 3,
    },
    CatalogItem {
        id: 114_412_800,
        name: "Mixed Herb (G+R+Y)",
        category: ItemCategory::Healing,
        default_count: 3,
    },
    CatalogItem {
        id: 114_417_600,
        name: "Golden Chicken Egg",
        category: ItemCategory::Healing,
        default_count: 1,
    },
    // Resources
    CatalogItem {
        id: 116_000_000,
        name: "Gunpowder",
        category: ItemCategory::Resources,
        default_count: 20,
    },
    CatalogItem {
        id: 116_001_600,
        name: "Resources (S)",
        category: ItemCategory::Resources,
        default_count: 5,
    },
    CatalogItem {
        id: 116_003_200,
        name: "Resources (L)",
        category: ItemCategory::Resources,
        default_count: 5,
    },
    CatalogItem {
        id: 117_600_000,
        name: "Small Key",
        category: ItemCategory::Resources,
        default_count: 1,
    },
    CatalogItem {
        id: 120_867_200,
        name: "Exclusive Upgrade Ticket",
        category: ItemCategory::Resources,
        default_count: 1,
    },
];

pub fn matches_item_filter(item: &CatalogItem, category: ItemCategory, query: &str) -> bool {
    if category != ItemCategory::All && item.category != category {
        return false;
    }
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return true;
    }
    let lowered = trimmed.to_ascii_lowercase();
    item.name.to_ascii_lowercase().contains(&lowered) || item.id.to_string().contains(trimmed)
}

#[cfg(test)]
mod tests {
    use super::{ITEM_CATALOG, ItemCategory, matches_item_filter};

    #[test]
    fn item_catalog_has_unique_ids_and_filter_matches_name_or_id() {
        let mut ids = std::collections::HashSet::new();
        for item in ITEM_CATALOG {
            assert!(ids.insert(item.id), "duplicate item id {}", item.id);
            assert!(item.default_count > 0);
        }
        let rocket = ITEM_CATALOG
            .iter()
            .find(|item| item.name == "Infinite Rocket Launcher")
            .expect("rocket launcher");
        assert!(matches_item_filter(rocket, ItemCategory::All, "rocket"));
        assert!(matches_item_filter(
            rocket,
            ItemCategory::Weapons,
            "276277056"
        ));
        assert!(!matches_item_filter(rocket, ItemCategory::Ammo, "rocket"));
    }
}
