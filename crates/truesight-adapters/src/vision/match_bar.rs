//! Tells a match being played from hero selection by the shape of the top bar.

use super::TopBarLayout;

/// Pictures in a row that must agree before the phase changes.
const CONFIRM_FRAMES: u8 = 3;
/// Portraits that must match in place: half the bar, since dead heroes lose their colour.
const MIN_MATCH_SLOTS: usize = 5;

#[derive(Debug, Default)]
pub(super) struct MatchBarTracker {
    reported: Option<bool>,
    pending: Option<(bool, u8)>,
}

impl MatchBarTracker {
    /// Returns whether a match is being played when that becomes certain or changes.
    pub(super) fn accept(&mut self, layout: TopBarLayout, slots: usize) -> Option<bool> {
        let playing = match layout {
            TopBarLayout::InGame if slots >= MIN_MATCH_SLOTS => true,
            TopBarLayout::PickPhase => false,
            _ => {
                self.pending = None;
                return None;
            }
        };
        if self.reported == Some(playing) {
            self.pending = None;
            return None;
        }
        let seen = match self.pending {
            Some((same, count)) if same == playing => count + 1,
            _ => 1,
        };
        if seen < CONFIRM_FRAMES {
            self.pending = Some((playing, seen));
            return None;
        }
        *self = Self {
            reported: Some(playing),
            pending: None,
        };
        Some(playing)
    }
}
