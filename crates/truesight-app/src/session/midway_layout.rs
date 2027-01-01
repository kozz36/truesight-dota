//! Arrangement of the event overlay: its sections in columns, joined in one panel or taken out as
//! loose pieces, with the frame of each one.

use super::AppSession;

/// A block of the event overlay the user can move or hide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MidwaySection {
    Team,
    NextHeroes,
    Shop,
    /// What to buy next.
    Purchases,
    Items,
    /// How to build the antiques of the hero.
    Recipes,
    Skills,
}

impl MidwaySection {
    pub const ALL: [Self; 7] = [
        Self::Team,
        Self::NextHeroes,
        Self::Shop,
        Self::Purchases,
        Self::Items,
        Self::Recipes,
        Self::Skills,
    ];

    const fn as_config_str(self) -> &'static str {
        match self {
            Self::Team => "team",
            Self::NextHeroes => "next",
            Self::Shop => "shop",
            Self::Purchases => "buy",
            Self::Items => "items",
            Self::Recipes => "recipes",
            Self::Skills => "skills",
        }
    }

    fn parse(name: &str) -> Option<Self> {
        let mut all = Self::ALL.into_iter();
        all.find(|section| section.as_config_str() == name)
    }

    /// Whether its icons can go down instead of across.
    pub const fn can_turn(self) -> bool {
        matches!(self, Self::Team | Self::Shop | Self::Skills)
    }
}

/// Border of a panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MidwayFrame {
    /// The frame of the theme.
    #[default]
    Full,
    /// A line.
    Thin,
    /// Neither border nor background.
    Bare,
}

impl MidwayFrame {
    pub const ALL: [Self; 3] = [Self::Full, Self::Thin, Self::Bare];

    pub const fn next(self) -> Self {
        match self {
            Self::Full => Self::Thin,
            Self::Thin => Self::Bare,
            Self::Bare => Self::Full,
        }
    }

    const fn as_config_str(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Thin => "thin",
            Self::Bare => "bare",
        }
    }

    fn parse(name: &str) -> Option<Self> {
        let mut all = Self::ALL.into_iter();
        all.find(|frame| frame.as_config_str() == name)
    }
}

/// How the recommended items are laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ItemsView {
    #[default]
    TwoRows,
    OneRow,
    FirstFour,
    Column,
}

impl ItemsView {
    const ALL: [Self; 4] = [Self::TwoRows, Self::OneRow, Self::FirstFour, Self::Column];

    pub const fn next(self) -> Self {
        match self {
            Self::TwoRows => Self::OneRow,
            Self::OneRow => Self::FirstFour,
            Self::FirstFour => Self::Column,
            Self::Column => Self::TwoRows,
        }
    }

    const fn as_config_str(self) -> &'static str {
        match self {
            Self::TwoRows => "two",
            Self::OneRow => "one",
            Self::FirstFour => "four",
            Self::Column => "column",
        }
    }
}

/// How many secret antique recipes to show in the Recipes section.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RecipesView {
    #[default]
    Top3,
    Top6,
    Relevant,
    All,
}

impl RecipesView {
    const ALL: [Self; 4] = [Self::Top3, Self::Top6, Self::Relevant, Self::All];

    pub const fn next(self) -> Self {
        match self {
            Self::Top3 => Self::Top6,
            Self::Top6 => Self::Relevant,
            Self::Relevant => Self::All,
            Self::All => Self::Top3,
        }
    }

    const fn as_config_str(self) -> &'static str {
        match self {
            Self::Top3 => "3",
            Self::Top6 => "6",
            Self::Relevant => "relevant",
            Self::All => "all",
        }
    }
}

/// How many purchases are shown with their parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PurchasesView {
    #[default]
    Three,
    One,
}

impl PurchasesView {
    pub const fn next(self) -> Self {
        match self {
            Self::Three => Self::One,
            Self::One => Self::Three,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Three => "3",
            Self::One => "1",
        }
    }
}

/// Smallest and largest size of a loose piece, relative to its natural size.
pub const ZOOM_RANGE: (f32, f32) = (0.7, 1.6);

/// Sections in columns that share one frame.
#[derive(Debug, Clone, PartialEq)]
pub struct MidwayPanel {
    /// Corner on the monitor of the overlay, in points. The main panel is placed by its window.
    pub pos: (f32, f32),
    pub zoom: f32,
    pub frame: MidwayFrame,
    pub columns: Vec<Vec<MidwaySection>>,
}

impl MidwayPanel {
    pub fn sections(&self) -> impl Iterator<Item = MidwaySection> + '_ {
        self.columns.iter().flatten().copied()
    }

    fn joined() -> Self {
        use MidwaySection::*;
        Self {
            pos: (0.0, 0.0),
            zoom: 1.0,
            frame: MidwayFrame::default(),
            columns: vec![
                vec![Team, NextHeroes, Recipes],
                vec![Shop, Purchases, Items, Skills],
            ],
        }
    }

    /// `thin 120 300 1.25 team,next/shop`.
    fn to_config(&self) -> String {
        let columns: Vec<String> = self
            .columns
            .iter()
            .map(|column| names(column.iter().copied()))
            .collect();
        let (x, y) = self.pos;
        let frame = self.frame.as_config_str();
        format!(
            "{frame} {x:.0} {y:.0} {:.2} {}",
            self.zoom,
            columns.join("/")
        )
    }

    fn parse(raw: &str) -> Option<Self> {
        let mut words = raw.split_whitespace();
        let frame = MidwayFrame::parse(words.next()?)?;
        let mut number = || {
            let value = words.next()?.parse::<f32>().ok()?;
            value.is_finite().then_some(value)
        };
        let pos = (number()?, number()?);
        let zoom = number()?.clamp(ZOOM_RANGE.0, ZOOM_RANGE.1);
        let columns = words.next().unwrap_or_default().split('/');
        Some(Self {
            pos,
            zoom,
            frame,
            columns: columns
                .map(|column| parse_names(column).collect())
                .collect(),
        })
    }
}

fn names(sections: impl Iterator<Item = MidwaySection>) -> String {
    let names: Vec<&str> = sections.map(MidwaySection::as_config_str).collect();
    names.join(",")
}

fn parse_names(raw: &str) -> impl Iterator<Item = MidwaySection> + '_ {
    raw.split(',')
        .filter_map(|name| MidwaySection::parse(name.trim()))
}

/// Where a section is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub panel: usize,
    pub column: usize,
    pub row: usize,
}

/// Where a loose piece joins another panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dock {
    /// As a new column before `column`.
    Beside { panel: usize, column: usize },
    /// In a column, before `row`.
    Within {
        panel: usize,
        column: usize,
        row: usize,
    },
}

impl Dock {
    pub const fn panel(self) -> usize {
        match self {
            Self::Beside { panel, .. } | Self::Within { panel, .. } => panel,
        }
    }
}

/// Every section exactly once. The first panel is the main one, which always exists.
#[derive(Debug, Clone, PartialEq)]
pub struct MidwayLayout {
    panels: Vec<MidwayPanel>,
    hidden: Vec<MidwaySection>,
    turned: Vec<MidwaySection>,
    pub items: ItemsView,
    pub recipes: RecipesView,
    pub purchases: PurchasesView,
}

impl Default for MidwayLayout {
    fn default() -> Self {
        Self {
            panels: vec![MidwayPanel::joined()],
            hidden: Vec::new(),
            turned: Vec::new(),
            items: ItemsView::default(),
            recipes: RecipesView::default(),
            purchases: PurchasesView::default(),
        }
    }
}

fn flip(list: &mut Vec<MidwaySection>, section: MidwaySection) {
    match list.iter().position(|other| *other == section) {
        Some(at) => {
            list.remove(at);
        }
        None => list.push(section),
    }
}

impl MidwayLayout {
    pub fn panels(&self) -> &[MidwayPanel] {
        &self.panels
    }

    /// Whether everything is in the main panel, which then has a plain rectangular frame.
    pub fn is_joined(&self) -> bool {
        self.panels.len() == 1
    }

    pub fn is_shown(&self, section: MidwaySection) -> bool {
        !self.hidden.contains(&section)
    }

    /// Shows a hidden section and hides a shown one.
    pub fn toggle(&mut self, section: MidwaySection) {
        flip(&mut self.hidden, section);
    }

    pub fn is_turned(&self, section: MidwaySection) -> bool {
        self.turned.contains(&section)
    }

    /// Changes how the icons of a section are laid out.
    pub fn turn(&mut self, section: MidwaySection) {
        if section == MidwaySection::Items {
            self.items = self.items.next();
        } else if section == MidwaySection::Recipes {
            self.recipes = self.recipes.next();
        } else if section == MidwaySection::Purchases {
            self.purchases = self.purchases.next();
        } else if section.can_turn() {
            flip(&mut self.turned, section);
        }
    }

    pub fn place(&self, section: MidwaySection) -> Place {
        for (panel, one) in self.panels.iter().enumerate() {
            for (column, sections) in one.columns.iter().enumerate() {
                if let Some(row) = sections.iter().position(|other| *other == section) {
                    return Place { panel, column, row };
                }
            }
        }
        unreachable!("every section is in the layout")
    }

    /// Frame of every panel when they all have the same one.
    pub fn common_frame(&self) -> Option<MidwayFrame> {
        let frame = self.panels[0].frame;
        let same = self.panels.iter().all(|panel| panel.frame == frame);
        same.then_some(frame)
    }

    pub fn set_frame(&mut self, panel: usize, frame: MidwayFrame) {
        if let Some(panel) = self.panels.get_mut(panel) {
            panel.frame = frame;
        }
    }

    pub fn set_all_frames(&mut self, frame: MidwayFrame) {
        self.panels.iter_mut().for_each(|panel| panel.frame = frame);
    }

    pub fn move_panel(&mut self, panel: usize, pos: (f32, f32)) {
        if let Some(panel) = self.panels.get_mut(panel) {
            panel.pos = pos;
        }
    }

    pub fn set_zoom(&mut self, panel: usize, zoom: f32) {
        if let Some(panel) = self.panels.get_mut(panel) {
            panel.zoom = zoom.clamp(ZOOM_RANGE.0, ZOOM_RANGE.1);
        }
    }

    /// Takes `section` out as a loose piece at `pos`, with the frame of its panel. Returns the
    /// position of the new panel, which is the last one.
    pub fn take_out(&mut self, section: MidwaySection, pos: (f32, f32)) -> usize {
        let from = self.place(section);
        let source = &mut self.panels[from.panel];
        let (frame, zoom) = (source.frame, source.zoom);
        source.columns[from.column].remove(from.row);
        source.columns.retain(|column| !column.is_empty());
        if from.panel > 0 && source.columns.is_empty() {
            self.panels.remove(from.panel);
        }
        self.panels.push(MidwayPanel {
            pos,
            zoom,
            frame,
            columns: vec![vec![section]],
        });
        self.panels.len() - 1
    }

    /// Joins the loose panel `from` to another one, whose frame it takes.
    pub fn join(&mut self, from: usize, dock: Dock) {
        let to = dock.panel();
        if from == 0 || from == to || from >= self.panels.len() || to >= self.panels.len() {
            return;
        }
        let moved = std::mem::take(&mut self.panels[from].columns);
        let columns = &mut self.panels[to].columns;
        match dock {
            Dock::Within { column, row, .. } if column < columns.len() => {
                let row = row.min(columns[column].len());
                columns[column].splice(row..row, moved.into_iter().flatten());
            }
            Dock::Beside { column, .. } | Dock::Within { column, .. } => {
                let column = column.min(columns.len());
                columns.splice(column..column, moved);
            }
        }
        self.panels.remove(from);
    }

    /// Joins every piece to the main panel, in the default columns.
    pub fn join_all(&mut self) {
        self.panels.truncate(1);
        self.panels[0].columns = MidwayPanel::joined().columns;
    }

    /// Takes every section out, each at the corner `pos` gives for it.
    pub fn split_all(&mut self, pos: impl Fn(MidwaySection) -> (f32, f32)) {
        let loose = MidwaySection::ALL.map(|section| {
            let source = &self.panels[self.place(section).panel];
            MidwayPanel {
                pos: pos(section),
                zoom: source.zoom,
                frame: source.frame,
                columns: vec![vec![section]],
            }
        });
        self.panels.truncate(1);
        self.panels[0].columns.clear();
        self.panels.extend(loose);
    }

    /// Puts back what a list of panels lost or repeated: every section once, no empty column.
    fn repaired(mut self) -> Self {
        for listed in [&mut self.hidden, &mut self.turned] {
            let all = MidwaySection::ALL.into_iter();
            *listed = all.filter(|section| listed.contains(section)).collect();
        }
        let mut seen: Vec<MidwaySection> = Vec::new();
        for column in self.panels.iter_mut().flat_map(|panel| &mut panel.columns) {
            column.retain(|section| {
                let new = !seen.contains(section);
                seen.push(*section);
                new
            });
        }
        for panel in &mut self.panels {
            panel.columns.retain(|column| !column.is_empty());
        }
        let mut main = true;
        self.panels
            .retain(|panel| std::mem::take(&mut main) || !panel.columns.is_empty());
        let missing = MidwaySection::ALL
            .into_iter()
            .filter(|section| !seen.contains(section));
        for section in missing {
            let columns = &mut self.panels[0].columns;
            // The purchases go next to the items they are about.
            let items = columns.iter_mut().find_map(|column| {
                let at = column.iter().position(|one| *one == MidwaySection::Items)?;
                Some((column, at))
            });
            match (section, items) {
                (MidwaySection::Purchases, Some((column, at))) => column.insert(at, section),
                _ => match columns.last_mut() {
                    Some(column) => column.push(section),
                    None => columns.push(vec![section]),
                },
            }
        }
        self
    }

    /// `2;items two;recipes 3;purchases 3;hidden shop;turned team;full 0 0 1.00 team/shop;thin 120 300 1.25 items`.
    pub(super) fn to_config(&self) -> String {
        let mut parts = vec![
            "2".to_owned(),
            format!("items {}", self.items.as_config_str()),
            format!("recipes {}", self.recipes.as_config_str()),
            format!("purchases {}", self.purchases.as_str()),
            format!("hidden {}", names(self.hidden.iter().copied())),
            format!("turned {}", names(self.turned.iter().copied())),
        ];
        parts.extend(self.panels.iter().map(MidwayPanel::to_config));
        parts.join(";")
    }

    /// Reads [`Self::to_config`], or the ordered list of earlier versions: `team,-shop,...`, hidden
    /// sections with a dash. Anything it cannot read falls back to its default.
    pub(super) fn parse(raw: &str) -> Self {
        let raw = raw.trim().trim_matches('"');
        let Some(rest) = raw.strip_prefix("2;") else {
            return Self::parse_list(raw);
        };
        let mut layout = Self {
            panels: Vec::new(),
            ..Self::default()
        };
        for part in rest.split(';') {
            let (word, value) = part.split_once(' ').unwrap_or((part, ""));
            match word {
                "items" => {
                    let mut views = ItemsView::ALL.into_iter();
                    let view = views.find(|view| view.as_config_str() == value.trim());
                    layout.items = view.unwrap_or_default();
                }
                "recipes" => {
                    let mut views = RecipesView::ALL.into_iter();
                    let view = views.find(|view| view.as_config_str() == value.trim());
                    layout.recipes = view.unwrap_or_default();
                }
                "purchases" if value.trim() == PurchasesView::One.as_str() => {
                    layout.purchases = PurchasesView::One;
                }
                "hidden" => layout.hidden = parse_names(value).collect(),
                "turned" => {
                    layout.turned = parse_names(value).filter(|one| one.can_turn()).collect();
                }
                _ => layout.panels.extend(MidwayPanel::parse(part)),
            }
        }
        if layout.panels.is_empty() {
            layout.panels.push(MidwayPanel::joined());
        }
        layout.repaired()
    }

    fn parse_list(raw: &str) -> Self {
        let mut layout = Self::default();
        let mut order = Vec::new();
        for name in raw.split(',').map(str::trim) {
            if let Some(section) = MidwaySection::parse(name.trim_start_matches('-')) {
                if name.starts_with('-') && !order.contains(&section) {
                    layout.hidden.push(section);
                }
                order.push(section);
            }
        }
        let mut untouched = MidwaySection::ALL.to_vec();
        untouched.retain(|section| order.contains(section));
        if order != untouched {
            layout.panels[0].columns = vec![order];
        }
        layout.repaired()
    }
}

impl AppSession {
    /// Persists the arrangement and place of the event overlay after the user moved something.
    #[cfg(feature = "gui")]
    pub(crate) fn save_midway_layout(&mut self) {
        let _ = self.persist_ui_config();
    }

    /// Updates and persists the arrangement of the event overlay.
    pub fn set_midway_layout(&mut self, layout: MidwayLayout) {
        if self.midway_layout != layout {
            self.midway_layout = layout;
            let _ = self.persist_ui_config();
        }
    }
}
