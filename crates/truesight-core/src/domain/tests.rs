//! Draft state: picks, bans, roles and medals.

use crate::domain::{DraftPick, DraftState, HeroId, Role};

#[test]
fn duplicate_hero_or_invalid_slot_is_rejected_without_mutating_state() {
    let mut draft = DraftState::default();
    draft
        .set_ally(
            0,
            Some(DraftPick {
                hero_id: HeroId(1),
                role: Some(Role::Carry),
            }),
        )
        .unwrap();
    let snapshot = draft;

    assert!(
        draft
            .set_enemy(
                0,
                Some(DraftPick {
                    hero_id: HeroId(1),
                    role: Some(Role::Carry),
                })
            )
            .is_err()
    );
    assert_eq!(draft, snapshot);

    assert!(draft.set_ally(9, None).is_err());
    assert_eq!(draft, snapshot);
}

#[test]
fn domain_ban_toggle_capacity_clear_and_role_bracket_invariants() {
    use crate::domain::{Bracket, DomainError, Faction};

    assert_eq!(Role::ALL.len(), 5);
    for (idx, role) in Role::ALL.iter().enumerate() {
        assert_eq!(role.index(), idx);
        assert!(!role.label().is_empty());
    }
    assert_eq!(Bracket::ALL.len(), 8);
    for (idx, bracket) in Bracket::ALL.iter().enumerate() {
        assert_eq!(bracket.index(), idx);
        assert!(!bracket.label().is_empty());
        assert_eq!(
            Bracket::parse_label(&bracket.label().to_ascii_uppercase()),
            Some(*bracket)
        );
        let tier_base = ((idx + 1) * 10) as u8;
        assert_eq!(Bracket::from_rank_tier(tier_base), Some(*bracket));
        assert_eq!(Bracket::from_rank_tier(tier_base + 5), Some(*bracket));
    }
    assert_eq!(Bracket::from_rank_tier(0), None);
    assert_eq!(Bracket::from_rank_tier(9), None);
    assert_eq!(Bracket::from_rank_tier(90), None);
    assert_eq!(Bracket::parse_label("auto"), None);
    assert_eq!(Bracket::parse_label("unknown"), None);
    assert_eq!(Faction::Radiant.opposite(), Faction::Dire);
    assert_eq!(Faction::Dire.opposite(), Faction::Radiant);

    let mut draft = DraftState {
        bracket: Bracket::Divine,
        ally_faction: Faction::Dire,
        ..DraftState::default()
    };
    draft
        .set_ally(
            0,
            Some(DraftPick {
                hero_id: HeroId(1),
                role: Some(Role::Carry),
            }),
        )
        .unwrap();

    // Already-picked hero cannot be banned
    assert_eq!(
        draft.toggle_ban(HeroId(1)),
        Err(DomainError::DuplicateHero(HeroId(1)))
    );

    // Fill all 16 ban slots
    for i in 0..16_u16 {
        assert_eq!(draft.toggle_ban(HeroId(50 + i)), Ok(true));
    }
    // 17th distinct hero hits capacity error
    assert_eq!(draft.toggle_ban(HeroId(99)), Err(DomainError::BanListFull));

    // Toggling an existing banned hero removes it and frees the slot
    assert_eq!(draft.toggle_ban(HeroId(50)), Ok(false));
    assert_eq!(draft.toggle_ban(HeroId(99)), Ok(true));

    // clear() empties picks and bans while keeping bracket and faction preferences
    draft.clear();
    assert!(draft.allies.iter().all(Option::is_none));
    assert!(draft.enemies.iter().all(Option::is_none));
    assert!(draft.bans.iter().all(Option::is_none));
    assert_eq!(draft.bracket, Bracket::Divine);
    assert_eq!(draft.ally_faction, Faction::Dire);
}
