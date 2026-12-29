use super::{Recipe, purchase_step};
use crate::domain::ItemId;

const RING: ItemId = ItemId(1);
const BAND: ItemId = ItemId(2);
const STAFF: ItemId = ItemId(3);
const LOOP: ItemId = ItemId(9);

/// A band is two rings and a 50 recipe; a staff is a band, a ring and a 100 recipe.
fn recipes(item: ItemId) -> Option<Recipe> {
    let (cost, parts) = match item {
        RING => (100, vec![]),
        BAND => (250, vec![RING, RING]),
        STAFF => (450, vec![BAND, RING]),
        LOOP => (10, vec![LOOP]),
        _ => return None,
    };
    Some(Recipe { cost, parts })
}

fn step(inventory: &[ItemId]) -> (Vec<bool>, u32) {
    let step = purchase_step(&recipes, STAFF, inventory).unwrap();
    let owned = step.parts.iter().map(|(_, owned)| *owned).collect();
    (owned, step.left)
}

#[test]
fn each_carried_item_pays_for_one_part_only() {
    assert_eq!(step(&[]), (vec![false, false], 450));
    assert_eq!(step(&[RING]), (vec![false, true], 350));
    assert_eq!(step(&[RING, RING]), (vec![false, true], 250));
    assert_eq!(step(&[BAND]), (vec![true, false], 200));
    assert_eq!(step(&[BAND, RING, RING]), (vec![true, true], 100));
}

#[test]
fn an_unknown_item_has_no_step_and_a_cyclic_recipe_ends() {
    assert_eq!(purchase_step(&recipes, ItemId(50), &[]), None);
    assert_eq!(purchase_step(&recipes, LOOP, &[]).unwrap().left, 10);
}
