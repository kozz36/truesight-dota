//! Order and visibility of the sections of the event overlay.

use super::AppSession;

/// A block of the event overlay the user can move or hide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MidwaySection {
    Team,
    NextHeroes,
    Shop,
    /// What to buy next.
    Purchases,
    Items,
    Skills,
}

impl MidwaySection {
    /// Default order.
    pub const ALL: [Self; 6] = [
        Self::Team,
        Self::NextHeroes,
        Self::Shop,
        Self::Purchases,
        Self::Items,
        Self::Skills,
    ];

    const fn as_config_str(self) -> &'static str {
        match self {
            Self::Team => "team",
            Self::NextHeroes => "next",
            Self::Shop => "shop",
            Self::Purchases => "buy",
            Self::Items => "items",
            Self::Skills => "skills",
        }
    }
}

/// Every section exactly once, in display order, with whether it is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MidwayLayout([(MidwaySection, bool); MidwaySection::ALL.len()]);

impl Default for MidwayLayout {
    fn default() -> Self {
        Self(MidwaySection::ALL.map(|section| (section, true)))
    }
}

impl MidwayLayout {
    /// `(section, shown)` in display order.
    pub fn sections(&self) -> &[(MidwaySection, bool)] {
        &self.0
    }

    pub fn is_shown(&self, section: MidwaySection) -> bool {
        self.0.contains(&(section, true))
    }

    /// Place of `section` from the start.
    pub fn position(&self, section: MidwaySection) -> usize {
        self.0
            .iter()
            .position(|(other, _)| *other == section)
            .unwrap_or(0)
    }

    /// Shows a hidden section and hides a shown one.
    pub fn toggle(&mut self, section: MidwaySection) {
        let at = self.position(section);
        self.0[at].1 = !self.0[at].1;
    }

    /// Swaps `section` with the one before (`up`) or after it, if there is one.
    pub fn shift(&mut self, section: MidwaySection, up: bool) {
        let at = self.position(section);
        let to = if up { at.checked_sub(1) } else { Some(at + 1) };
        if let Some(to) = to.filter(|to| *to < self.0.len()) {
            self.0.swap(at, to);
        }
    }

    /// `team,next,-shop,...`: display order, hidden sections with a dash.
    pub(super) fn to_config(self) -> String {
        self.0
            .map(|(section, shown)| {
                let dash = if shown { "" } else { "-" };
                format!("{dash}{}", section.as_config_str())
            })
            .join(",")
    }

    /// Reads [`Self::to_config`]. Unknown names are ignored and missing sections go last, shown.
    /// The purchases, newer than some saved arrangements, go before the items.
    pub(super) fn parse(raw: &str) -> Self {
        let mut found: Vec<(MidwaySection, bool)> = Vec::with_capacity(MidwaySection::ALL.len());
        let names = raw.trim().trim_matches('"').split(',').map(str::trim);
        let listed = names.filter_map(|name| {
            let shown = !name.starts_with('-');
            let name = name.trim_start_matches('-');
            let section = MidwaySection::ALL
                .into_iter()
                .find(|section| section.as_config_str() == name)?;
            Some((section, shown))
        });
        for entry in listed.chain(Self::default().0) {
            if found.iter().all(|(section, _)| *section != entry.0) {
                let items = found
                    .iter()
                    .position(|(section, _)| *section == MidwaySection::Items);
                match items.filter(|_| entry.0 == MidwaySection::Purchases) {
                    Some(at) => found.insert(at, entry),
                    None => found.push(entry),
                }
            }
        }
        found.try_into().map_or_else(|_| Self::default(), Self)
    }
}

impl AppSession {
    /// Updates and persists the arrangement of the event overlay.
    pub fn set_midway_layout(&mut self, layout: MidwayLayout) {
        if self.midway_layout != layout {
            self.midway_layout = layout;
            let _ = self.persist_ui_config();
        }
    }
}
