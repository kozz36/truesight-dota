//! Panels of the event overlay: sections in columns, with a frame that follows their shape. The
//! window shows the main one; loose pieces and the editor draw any of them.

use super::TrueSightGuiApp;
use super::i18n as t;
use super::midway_panel::{MidwayAction, PURCHASES_WIDTH, View};
use super::midway_shape::{ColumnArea, clear_of, panel_shape};
use super::skin::{self, LOOSE_FIT, overlay_outline, overlay_pad};
use super::surfaces::overlay_scrim_label;
use super::theme::GuiTextureCache;
use crate::session::{
    ItemsView, MidwayFrame, MidwayLayout, MidwaySection, MidwayState, PurchasesView, RecipesView,
};
use eframe::egui::{
    self, Align, Layout, Margin, Pos2, Rect, ScrollArea, Shape, Ui, UiBuilder, Vec2, pos2, vec2,
};

/// Height of the controls above a section while editing.
pub(super) const TAB_HEIGHT: f32 = 20.0;

/// A drawn panel.
pub(super) struct PanelArea {
    pub(super) panel: usize,
    /// Outer edge of its frame.
    pub(super) rect: Rect,
    /// Title above the columns: the header of the main panel, or the handle of joined pieces.
    pub(super) head: Option<Rect>,
    pub(super) columns: Vec<ColumnArea>,
}

pub(super) const fn section_title(section: MidwaySection) -> t::Phrase {
    match section {
        MidwaySection::Team => t::SECTION_TEAM,
        MidwaySection::NextHeroes => t::SECTION_NEXT,
        MidwaySection::Shop => t::SECTION_SHOP,
        MidwaySection::Purchases => t::SECTION_PURCHASES,
        MidwaySection::Items => t::SECTION_ITEMS,
        MidwaySection::Recipes => t::SECTION_RECIPES,
        MidwaySection::Skills => t::SECTION_SKILLS,
    }
}

/// Width a section asks for at its natural size.
fn natural_width(section: MidwaySection, layout: &MidwayLayout) -> f32 {
    match (section, layout.is_turned(section)) {
        (MidwaySection::Team, false) => 180.0,
        (MidwaySection::Team, true) => 46.0,
        (MidwaySection::NextHeroes, _) => 160.0,
        (MidwaySection::Shop, false) => 160.0,
        (MidwaySection::Shop, true) => 64.0,
        (MidwaySection::Purchases, _) => match layout.purchases {
            PurchasesView::Three => PURCHASES_WIDTH,
            PurchasesView::One => 214.0,
        },
        (MidwaySection::Recipes, _) => match layout.recipes {
            RecipesView::Top3 | RecipesView::Top6 => 178.0,
            RecipesView::Relevant | RecipesView::All => 356.0,
        },
        (MidwaySection::Skills, false) => 140.0,
        (MidwaySection::Skills, true) => 25.0,
        (MidwaySection::Items, _) => match layout.items {
            ItemsView::OneRow => 300.0,
            ItemsView::Column => 40.0,
            ItemsView::TwoRows | ItemsView::FirstFour => 172.0,
        },
    }
}

impl TrueSightGuiApp {
    /// Fills the overlay window below its header. Returns what was clicked and where the columns are.
    pub(super) fn midway_window(
        &self,
        ui: &mut Ui,
        midway: &MidwayState,
        textures: &GuiTextureCache,
    ) -> (Option<MidwayAction>, Vec<ColumnArea>) {
        let mut action = None;
        let view = View {
            midway,
            textures,
            k: 1.0,
        };
        let width = Some(ui.available_width());
        let columns = self.midway_columns(ui, 0, width, view, false, &mut action);
        (action, columns)
    }

    /// Frame of the overlay window when it is not the plain one of the theme: it follows the shape of
    /// the main panel once a piece was taken out, or the user chose another kind.
    pub(super) fn midway_window_frame(
        &self,
        ctx: &egui::Context,
        window: Rect,
        margin: Margin,
        columns: &[ColumnArea],
    ) -> Option<Shape> {
        self.session.midway.as_ref()?;
        let layout = &self.session.midway_layout;
        let frame = layout.panels()[0].frame;
        if layout.is_joined() && frame == MidwayFrame::Full {
            return None;
        }
        let inner = window - margin;
        let boxes = if layout.is_joined() {
            vec![inner]
        } else {
            let head = Rect::from_min_size(inner.min, vec2(inner.width(), 18.0));
            panel_shape(Some(head), columns, inner)
        };
        let opacity = crate::AppSession::sanitize_overlay_opacity(self.session.overlay_opacity);
        let fit = skin::overlay_frame_fit(window.size(), false);
        let pad = margin.leftf();
        Some(overlay_outline(ctx, &boxes, pad, frame, opacity, fit))
    }

    /// Compact header-only pill frame used when Dota 2 is running outside an active match.
    pub(super) fn idle_window_frame(
        &self,
        ctx: &egui::Context,
        window: Rect,
        margin: Margin,
        header_height: f32,
    ) -> Shape {
        let inner = window - margin;
        let head = Rect::from_min_size(inner.min, vec2(inner.width(), header_height.max(18.0)));
        let opacity = crate::AppSession::sanitize_overlay_opacity(self.session.overlay_opacity);
        let fit = skin::overlay_frame_fit(window.size(), false);
        let pad = margin.leftf();
        overlay_outline(ctx, &[head], pad, MidwayFrame::Full, opacity, fit)
    }

    /// Draws the columns of `panel` at the cursor. With a `width` they share it in proportion and
    /// scroll in the height left; otherwise each one takes its natural width. While `editing`, every
    /// section shows, with room for its controls above it.
    fn midway_columns(
        &self,
        ui: &mut Ui,
        panel: usize,
        width: Option<f32>,
        view: View<'_>,
        editing: bool,
        action: &mut Option<MidwayAction>,
    ) -> Vec<ColumnArea> {
        let layout = &self.session.midway_layout;
        let gap = 8.0 * view.k;
        let seen = |section: &MidwaySection| {
            editing || (layout.is_shown(*section) && self.midway_has(*section, view.midway))
        };
        let mut columns = Vec::new();
        for (column, sections) in layout.panels()[panel].columns.iter().enumerate() {
            let shown = sections.iter().copied().enumerate();
            let shown: Vec<(usize, MidwaySection)> = shown.filter(|(_, one)| seen(one)).collect();
            let widths = shown.iter().map(|(_, one)| natural_width(*one, layout));
            let natural = widths.fold(0.0, f32::max);
            if !shown.is_empty() {
                // The controls of a section need more room than some of its views.
                let least = if editing { 118.0 / view.k } else { 0.0 };
                columns.push((column, shown, natural.max(least)));
            }
        }
        let whole: f32 = columns.iter().map(|column| column.2).sum();
        let gaps = gap * columns.len().saturating_sub(1) as f32;
        let k = width.map_or(view.k, |width| ((width - gaps) / whole.max(1.0)).max(0.1));
        let corner = ui.cursor().min;
        let height = ui.available_height();
        let mut x = corner.x;
        let mut areas = Vec::new();
        for (column, shown, natural) in columns {
            let width = natural * k;
            let area = Rect::from_min_size(pos2(x, corner.y), vec2(width, height));
            x += width + gap;
            let builder = UiBuilder::new()
                .id_salt(("midway_column", panel, column))
                .max_rect(area)
                .layout(Layout::top_down(Align::Min));
            let mut ui = ui.new_child(builder);
            let mut sections = Vec::new();
            let fill = |ui: &mut Ui| {
                ui.set_max_width(width);
                ui.spacing_mut().item_spacing.y = 4.0 * view.k;
                for (row, section) in shown {
                    let drawn =
                        ui.scope(|ui| self.midway_framed(ui, section, view, editing, action));
                    sections.push((section, row, drawn.response.rect));
                }
            };
            if editing || panel > 0 {
                fill(&mut ui);
            } else {
                ScrollArea::vertical()
                    .id_salt(("midway_scroll", column))
                    .auto_shrink([false, false])
                    .show(&mut ui, fill);
                // What scrolled out does not shape the frame.
                sections.iter_mut().for_each(|s| s.2 = s.2.intersect(area));
                sections.retain(|(.., rect)| rect.is_positive());
            }
            let bottom = sections.last().map_or(corner.y, |(.., rect)| rect.bottom());
            areas.push(ColumnArea {
                column,
                rect: Rect::from_min_max(area.min, pos2(area.right(), bottom)),
                sections,
            });
        }
        areas
    }

    /// A section, with an empty strip for its controls while editing.
    fn midway_framed(
        &self,
        ui: &mut Ui,
        section: MidwaySection,
        view: View<'_>,
        editing: bool,
        action: &mut Option<MidwayAction>,
    ) {
        if editing {
            ui.allocate_space(vec2(ui.available_width(), TAB_HEIGHT));
            if !self.session.midway_layout.is_shown(section) {
                ui.multiply_opacity(0.35);
            }
            if !self.midway_has(section, view.midway) {
                let hint = t::EDIT_EMPTY.get(self.session.ui_language);
                overlay_scrim_label(ui, hint, 9.0 * view.k, false, skin::pal().muted);
                return;
            }
        }
        self.midway_section(ui, section, view, action);
    }

    /// Draws one panel outside its window with its corner at `corner`. `size` is the least it takes,
    /// for the main panel.
    pub(super) fn midway_piece(
        &self,
        ui: &mut Ui,
        panel: usize,
        corner: Pos2,
        size: Option<Vec2>,
        view: View<'_>,
        editing: bool,
    ) -> PanelArea {
        let layout = &self.session.midway_layout;
        let main = panel == 0;
        let fit = match size {
            Some(size) => skin::overlay_frame_fit(size, false),
            None => LOOSE_FIT,
        };
        let pad = overlay_pad(fit);
        let back = ui.painter().add(Shape::Noop);
        let inner = corner + Vec2::splat(pad);
        let builder = UiBuilder::new()
            .id_salt(("midway_piece", panel))
            .max_rect(Rect::from_min_size(inner, Vec2::splat(2000.0)))
            .layout(Layout::top_down(Align::Min));
        let mut ui = ui.new_child(builder);
        ui.spacing_mut().item_spacing.y = 4.0;
        let joined = layout.panels()[panel].sections().count() > 1;
        let head = (editing && (main || joined)).then(|| {
            let strip = Rect::from_min_size(inner, vec2(0.0, TAB_HEIGHT));
            ui.advance_cursor_after_rect(strip);
            strip
        });
        let width = size.map(|size| size.x - 2.0 * pad);
        let mut ignored = None;
        let columns = self.midway_columns(&mut ui, panel, width, view, editing, &mut ignored);
        let ends = columns.iter().map(|column| column.rect);
        let drawn = ends.chain(head).reduce(|a, b| a.union(b));
        let drawn = drawn.unwrap_or(Rect::from_min_size(inner, Vec2::ZERO));
        let least = match size {
            // Alone, the header of the main panel is enough.
            Some(size) if columns.is_empty() => vec2(size.x - 2.0 * pad, TAB_HEIGHT),
            Some(size) if layout.is_joined() => size - Vec2::splat(2.0 * pad),
            Some(size) => vec2(size.x - 2.0 * pad, 0.0),
            None => Vec2::ZERO,
        };
        let bounds = Rect::from_min_size(inner, drawn.size().max(least));
        let head = head.map(|strip| strip.with_max_x(bounds.right()));
        let boxes = if layout.is_joined() {
            vec![bounds]
        } else {
            panel_shape(head, &columns, bounds)
        };
        let frame = layout.panels()[panel].frame;
        let opacity = crate::AppSession::sanitize_overlay_opacity(self.session.overlay_opacity);
        let shape = overlay_outline(ui.ctx(), &boxes, pad, frame, opacity, fit);
        ui.painter().set(back, shape);
        PanelArea {
            panel,
            rect: bounds.expand(pad),
            head,
            columns,
        }
    }

    /// Draws the loose pieces of a monitor of the size `screen` whose corner is at `origin`. Returns
    /// the box around them, or `None` when none has something to show.
    pub(super) fn midway_loose_pieces(
        &self,
        ui: &mut Ui,
        origin: Pos2,
        screen: Vec2,
        textures: &GuiTextureCache,
    ) -> Option<Rect> {
        let midway = self.session.midway.as_ref()?;
        let layout = &self.session.midway_layout;
        let mut around: Option<Rect> = None;
        for (index, panel) in layout.panels().iter().enumerate().skip(1) {
            let mut sections = panel.sections();
            if !sections.any(|one| layout.is_shown(one) && self.midway_has(one, midway)) {
                continue;
            }
            // Another screen can be smaller than the one the pieces were placed on.
            let pos = pos2(panel.pos.0, panel.pos.1);
            let size = self.midway_editor.piece_size(index);
            let corner = origin + clear_of(pos, size, screen, &[]).to_vec2();
            let view = View {
                midway,
                textures,
                k: panel.zoom,
            };
            let rect = self.midway_piece(ui, index, corner, None, view, false).rect;
            around = Some(around.map_or(rect, |around| around.union(rect)));
        }
        around
    }
}
