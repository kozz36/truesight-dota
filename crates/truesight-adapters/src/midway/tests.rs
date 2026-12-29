use super::*;
use crate::item_repo::embedded_item_ids;
use crate::meta_repo::SeededMetaRepository;
use std::collections::BTreeSet;
use truesight_core::domain::Bracket;
use truesight_core::ports::{ItemMetaRepository, StatsRepository};

#[test]
fn every_event_hero_is_known_and_has_a_build() {
    let matrix = SeededMetaRepository::new()
        .load_matrix(Bracket::Legend)
        .unwrap();
    let heroes: Vec<HeroId> = model().heroes().collect();
    assert_eq!(heroes.len(), 31);
    for hero in heroes {
        assert!(matrix.hero(hero).is_some(), "{hero:?}");
        let build = build(hero).unwrap_or_else(|| panic!("{hero:?} has no build"));
        assert!(build.winners >= 30, "{hero:?}: {} winners", build.winners);
        assert!(
            build.items.len() >= 5 && build.skills.len() >= 2,
            "{hero:?}"
        );
        assert!(build.items.is_sorted_by(|a, b| a.1 >= b.1), "{hero:?}");
    }
    assert_eq!(build(HeroId(1)), None, "Anti-Mage is not in the event");
}

#[test]
fn every_pair_of_event_heroes_is_covered_once() {
    let pairs: BTreeSet<_> = data::PAIRS.iter().map(|&(a, b, _)| (a, b)).collect();
    assert_eq!(pairs.len(), data::PAIRS.len());
    assert_eq!(pairs.len(), 31 * 30 / 2);
    assert!(
        data::PAIRS
            .iter()
            .all(|&(a, b, bp)| a < b && bp.abs() < 1_500)
    );
}

#[test]
fn every_recommended_item_has_a_name_and_an_icon() {
    let shop: BTreeSet<u16> = embedded_item_ids().iter().map(|id| id.0).collect();
    let icons = parse_event_item_atlas().expect("the event atlas must load");
    assert_eq!((icons.item_width, icons.item_height), (44, 32));
    for (item, _) in data::BUILDS.iter().flat_map(|row| row.2) {
        let id = ItemId(*item);
        assert!(
            shop.contains(item) || (event_item_name(id).is_some() && icons.items.contains_key(&id)),
            "{item}"
        );
    }
    assert!(icons.items.keys().all(|id| !shop.contains(&id.0)));
}

#[test]
fn every_recommended_skill_has_a_name_and_an_icon() {
    let atlas = parse_skill_atlas().expect("the skill atlas must load");
    let mut used = BTreeSet::new();
    for (id, name) in data::BUILDS.iter().flat_map(|row| row.3) {
        assert!(!name.is_empty(), "{id}");
        assert!(atlas.icons.contains_key(id), "{name}");
        used.insert(*id);
    }
    assert_eq!(atlas.icons.len(), used.len(), "no unused icons");
    let bytes = atlas.size[0] * atlas.size[1] * 3;
    for (id, icon) in &atlas.icons {
        assert_eq!(icon.len(), bytes, "{id}");
        assert!(icon.iter().any(|v| *v != icon[0]), "{id} is a flat color");
    }
}

#[test]
fn a_healer_next_to_a_healer_is_worse_than_next_to_legion_commander() {
    let (dazzle, oracle, legion) = (HeroId(50), HeroId(111), HeroId(104));
    let model = model();
    assert!(model.estimate(&[dazzle, legion]) > model.estimate(&[dazzle, oracle]) + 0.1);
}

#[test]
fn the_shop_table_counts_what_an_item_was_built_into() {
    let (legion, power_treads, boots) = (HeroId(104), ItemId(63), ItemId(29));
    let share = |item| shop_share(legion, item).unwrap();
    assert!(share(boots) >= share(power_treads) && share(boots) > 90);
    assert_eq!(share(ItemId(u16::MAX)), 0, "nobody took it");
    assert_eq!(shop_share(HeroId(1), boots), None, "not in the event");
    for (hero, shares) in data::SHOP {
        assert!(shares.is_sorted_by(|a, b| a.0 < b.0), "{hero}");
        assert!(shares.iter().all(|(_, share)| *share <= 100), "{hero}");
        // Final items can only be a part of what was owned along the way.
        for (item, share) in build(HeroId(*hero)).unwrap().items {
            assert!(
                shop_share(HeroId(*hero), ItemId(*item)) >= Some(*share),
                "{hero} {item}"
            );
        }
    }
}

#[test]
fn event_items_are_found_by_the_name_the_game_reports() {
    let treads = event_item_by_slug("item_treads_of_ermacor").unwrap();
    assert_eq!(event_item_by_slug("treads_of_ermacor"), Some(treads));
    assert_eq!(event_item_name(treads), Some("Treads of Ermacor"));
    assert!(is_event_boots(treads));
    assert_eq!(event_item_by_slug("blink"), None, "regular shop");
}

#[test]
fn every_recommended_item_has_a_price_and_every_skill_its_name_in_the_game() {
    let shop = crate::item_repo::SeededItemMetaRepository::new();
    for row in data::BUILDS {
        for (item, _) in row.2 {
            let id = ItemId(*item);
            let cost = event_recipe(id).map_or_else(
                || shop.item_catalog(id).map_or(0, |entry| entry.cost),
                |recipe| recipe.cost,
            );
            assert!((100..10_000).contains(&cost), "{item}: {cost}");
        }
        for (skill, name) in row.3 {
            assert!(skill_slug(*skill).is_some(), "{name}");
        }
    }
    assert!(data::RECIPES.is_sorted_by(|a, b| a.0 < b.0));
    assert!(data::SKILLS.is_sorted_by(|a, b| a.0 < b.0));
    // Ballista: Enchanted Quiver, Dragon Lance and a recipe.
    let ballista = event_item_by_slug("dc_ballista").unwrap();
    let recipe = event_recipe(ballista).unwrap();
    assert_eq!((recipe.cost, recipe.parts.len()), (6_500, 2));
    assert!(is_antique(ballista) && !is_antique(ItemId(141)));
    assert!(data::ANTIQUES.is_sorted());
}
