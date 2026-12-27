//! Sample matrix and item repository shared by the unit tests.

use crate::domain::{AttackType, HeroId, HeroProfile, PairStats, Role};
use crate::math::MatchupMatrix;

pub(crate) fn sample_matrix() -> MatchupMatrix {
    let mut m = MatchupMatrix::new();
    // Hero 1: Anti-Mage (strong vs Storm Spirit, weak vs Axe)
    m.upsert_hero(HeroProfile {
        id: HeroId(1),
        slug: "npc_dota_hero_antimage".into(),
        display_name: "Anti-Mage".into(),
        primary_roles: vec![Role::Carry],
        role_winrates: [0.515, 0.460, 0.440, 0.410, 0.410],
        personal_matches: 40,
        personal_wins: 26,
        attack_type: AttackType::Melee,
        has_disable: false,
        has_initiation: false,
        trend_delta: 0.0,
        comfort_decay: 1.0,
    })
    .unwrap();

    // Hero 2: Axe (strong vs Anti-Mage)
    m.upsert_hero(HeroProfile {
        id: HeroId(2),
        slug: "npc_dota_hero_axe".into(),
        display_name: "Axe".into(),
        primary_roles: vec![Role::Offlane],
        role_winrates: [0.470, 0.490, 0.535, 0.480, 0.460],
        personal_matches: 15,
        personal_wins: 9,
        attack_type: AttackType::Melee,
        has_disable: true,
        has_initiation: true,
        trend_delta: 0.0,
        comfort_decay: 1.0,
    })
    .unwrap();

    // Hero 17: Storm Spirit (countered by Anti-Mage)
    m.upsert_hero(HeroProfile {
        id: HeroId(17),
        slug: "npc_dota_hero_storm_spirit".into(),
        display_name: "Storm Spirit".into(),
        primary_roles: vec![Role::Mid],
        role_winrates: [0.480, 0.510, 0.460, 0.440, 0.430],
        personal_matches: 0,
        personal_wins: 0,
        attack_type: AttackType::Ranged,
        has_disable: true,
        has_initiation: true,
        trend_delta: 0.0,
        comfort_decay: 1.0,
    })
    .unwrap();

    // Hero 97: Magnus (strong synergy with Anti-Mage)
    m.upsert_hero(HeroProfile {
        id: HeroId(97),
        slug: "npc_dota_hero_magnataur".into(),
        display_name: "Magnus".into(),
        primary_roles: vec![Role::Offlane, Role::Mid],
        role_winrates: [0.480, 0.515, 0.525, 0.495, 0.480],
        personal_matches: 20,
        personal_wins: 12,
        attack_type: AttackType::Melee,
        has_disable: true,
        has_initiation: true,
        trend_delta: 0.0,
        comfort_decay: 1.0,
    })
    .unwrap();

    // Anti-Mage vs Storm Spirit: AM wins 620 / 1000
    m.set_pair_stats(
        HeroId(1),
        HeroId(17),
        PairStats {
            with_matches: 400,
            with_wins: 195,
            vs_matches: 1000,
            vs_wins: 620,
        },
        50.0,
    )
    .unwrap();

    // Anti-Mage vs Axe: AM winsonly 410 / 1000
    m.set_pair_stats(
        HeroId(1),
        HeroId(2),
        PairStats {
            with_matches: 500,
            with_wins: 265,
            vs_matches: 1000,
            vs_wins: 410,
        },
        50.0,
    )
    .unwrap();

    // Anti-Mage + Magnus synergy: 580 / 1000 together
    m.set_pair_stats(
        HeroId(1),
        HeroId(97),
        PairStats {
            with_matches: 1000,
            with_wins: 580,
            vs_matches: 600,
            vs_wins: 300,
        },
        50.0,
    )
    .unwrap();
    m.set_pair_stats(
        HeroId(97),
        HeroId(1),
        PairStats {
            with_matches: 1000,
            with_wins: 580,
            vs_matches: 600,
            vs_wins: 300,
        },
        50.0,
    )
    .unwrap();

    m
}

// ---------------------------------------------------------------------------

pub(crate) struct MockItemRepo {
    pub(crate) catalog: Vec<crate::domain::ItemCatalogEntry>,
    pub(crate) stats: Vec<crate::domain::HeroItemStat>,
}

impl crate::ports::ItemMetaRepository for MockItemRepo {
    fn item_catalog(
        &self,
        item_id: crate::domain::ItemId,
    ) -> Option<&crate::domain::ItemCatalogEntry> {
        self.catalog.iter().find(|e| e.id == item_id)
    }

    fn hero_item_stats(
        &self,
        _hero_id: HeroId,
        _role: Role,
        _bracket: crate::domain::Bracket,
    ) -> Result<Vec<crate::domain::HeroItemStat>, crate::ports::PortError> {
        Ok(self.stats.clone())
    }
}

pub(crate) fn catalog_entry(
    id: u16,
    name: &str,
    cost: u32,
    components: &[u16],
    is_recipe: bool,
    is_consumable_drop: bool,
) -> crate::domain::ItemCatalogEntry {
    crate::domain::ItemCatalogEntry {
        id: crate::domain::ItemId(id),
        slug: name.to_lowercase().replace(' ', "_"),
        display_name: name.to_string(),
        cost,
        components: components
            .iter()
            .copied()
            .map(crate::domain::ItemId)
            .collect(),
        is_recipe,
        is_consumable_drop,
    }
}

pub(crate) fn item_stat(
    id: u16,
    phase: crate::domain::ItemPhase,
    avg_time_mins: f32,
    match_count: u32,
    win_count: u32,
) -> crate::domain::HeroItemStat {
    crate::domain::HeroItemStat {
        item_id: crate::domain::ItemId(id),
        phase,
        avg_time_mins,
        match_count,
        win_count,
    }
}
