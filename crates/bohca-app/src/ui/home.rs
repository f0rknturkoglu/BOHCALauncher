//! Home stage: one game in the spotlight, shelves underneath, then the whole library.

use crate::ui::reach::Reach;
use crate::{
    ui::{
        BohcaApp,
        assets::Icon,
        cards::{COVER_CAPTION_HEIGHT, CoverSlot, format_playtime, title_tint},
        components::{
            btn_icon, btn_on_art, btn_standard, display_text, icon_svg, provider_mark,
            section_title,
        },
        state::{Surface, format_relative_time, game_playtime},
        theme::{GUTTER, SPACE_2, SPACE_3, SPACE_5, TEXT_BASE, TEXT_MD, ThemeTokens, rgba_u8},
    },
    worker::Command,
};
use bohca_core::t;
use bohca_core::{ArtworkKind, Game, Preset, ThemePalette};
use gpui::{
    Animation, AnimationExt, AnyElement, Context, FontWeight, ListState, ObjectFit, RenderImage,
    Role, SharedString, Window, div, ease_out_quint, img, linear_color_stop, linear_gradient, list,
    prelude::*, px,
};
use std::{ops::Range, sync::Arc, time::Duration};

const GRID_GAP: f32 = 22.0;
pub(super) const SHELF_GAP: f32 = 18.0;
const WIDE_CARD_TARGET: f32 = 330.0;
pub(super) const WIDE_CARD_MAX: f32 = 440.0;

/// Column count and exact card width for a row that spans `avail` pixels.
pub(super) fn grid_metrics(avail: f32, target: f32, gap: f32) -> (usize, f32) {
    let cols = ((avail + gap) / (target + gap)).floor().max(1.0);
    let width = ((avail - gap * (cols - 1.0)) / cols).floor();
    (cols as usize, width)
}

/// Scale an image to fit a box without upscaling, so it can be left-aligned.
pub(super) fn fit_box(image: &RenderImage, max_w: f32, max_h: f32) -> (f32, f32) {
    let size = image.size(0);
    let (w, h) = (
        (i32::from(size.width) as f32).max(1.0),
        (i32::from(size.height) as f32).max(1.0),
    );
    let scale = (max_w / w).min(max_h / h).min(1.0);
    (w * scale, h * scale)
}

/// What the virtual list currently contains; compared each frame to splice it minimally.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct HomeLayout {
    pub shelves: usize,
    /// Whether there is a shelf of news.
    pub news: bool,
    /// Whether there is a shelf of friends.
    pub friends: bool,
    pub rows: usize,
    pub width: f32,
    pub height: f32,
}

/// What one entry of the home list is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Stage,
    Shelf(usize),
    News,
    Friends,
    Heading,
    Row(usize),
    End,
}

impl HomeLayout {
    /// Friends and news come after the first shelf, which shows what is being played.
    fn between(&self) -> Range<usize> {
        let start = 1 + self.shelves.min(1);
        start..start + usize::from(self.friends) + usize::from(self.news)
    }
    /// Stage + shelves + friends + news + library heading.
    pub(super) fn first_row(&self) -> usize {
        self.shelves + 2 + self.between().len()
    }
    fn part(&self, index: usize) -> Part {
        let between = self.between();
        if between.contains(&index) {
            return if self.friends && index == between.start {
                Part::Friends
            } else {
                Part::News
            };
        }
        let first_row = self.first_row();
        if index >= first_row {
            let row = index - first_row;
            return if row < self.rows {
                Part::Row(row)
            } else {
                Part::End
            };
        }
        let before = if index >= between.end {
            between.len()
        } else {
            0
        };
        match index - before {
            0 => Part::Stage,
            shelf if shelf <= self.shelves => Part::Shelf(shelf - 1),
            _ => Part::Heading,
        }
    }
    fn item_count(&self) -> usize {
        self.first_row() + self.rows + 1
    }
}

impl BohcaApp {
    pub(super) fn set_spotlight(&mut self, id: String, cx: &mut Context<Self>) {
        if self.spotlight.as_deref() == Some(id.as_str()) {
            return;
        }
        self.spotlight_prev = self.spotlight.replace(id);
        cx.notify();
    }

    /// Theme tinted by the artwork of whichever game currently owns the screen.
    pub(super) fn ambient_theme(&self, base: &ThemeTokens) -> ThemeTokens {
        let id = match self.surface {
            Surface::Home => self.spotlight.as_ref(),
            Surface::GameDetails => self.selected.as_ref(),
            _ => None,
        };
        id.and_then(|id| self.data.games.iter().find(|g| &g.id == id))
            .map_or(*base, |game| self.game_theme(game, base))
    }

    /// Theme tinted by one game's artwork, as strongly as the ambience setting allows.
    pub(super) fn game_theme(&self, game: &Game, base: &ThemeTokens) -> ThemeTokens {
        let intensity = self.settings.game_ambience.intensity();
        if intensity <= 0.0 {
            return *base;
        }
        let oled = base.dark && self.settings.theme_palette == ThemePalette::OledBlack;
        self.resolve_game_ambience(game, self.game_media.get(&game.id))
            .map_or(*base, |c| {
                base.with_game_ambience(c.dominant, c.accent, intensity, oled)
            })
    }

    fn sync_home_list(&mut self, next: HomeLayout) {
        let prev = self.home_layout;
        if prev == next && self.home_list.item_count() == next.item_count() {
            return;
        }
        if prev.shelves == next.shelves && self.home_list.item_count() == prev.item_count() {
            // Only the grid changed: keep the reader's position in the page.
            if (prev.friends, prev.news) != (next.friends, next.news) {
                self.home_list.splice(prev.between(), next.between().len());
            }
            let first_row = next.first_row();
            self.home_list
                .splice(first_row..first_row + prev.rows, next.rows);
            self.home_list.remeasure();
        } else {
            self.home_list.reset(next.item_count());
        }
        self.home_layout = next;
    }

    pub(super) fn render_home(
        &mut self,
        theme: &ThemeTokens,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if !self.loaded || self.data.games.is_empty() {
            return div()
                .size_full()
                .pl(px(self.rail_width()))
                .flex()
                .items_center()
                .justify_center()
                .child(self.render_library_placeholder(theme, cx))
                .into_any_element();
        }

        let viewport = window.viewport_size();
        let (vw, vh): (f32, f32) = (viewport.width.into(), viewport.height.into());
        let left = self.rail_width() + GUTTER;
        let avail = (vw - left - GUTTER).max(260.0);
        let (cols, card_w) = grid_metrics(avail, self.card_density.card_width(), GRID_GAP);
        self.last_grid_cols = cols;
        let layout = HomeLayout {
            shelves: self.home.shelves.len(),
            news: self.home_has_news(),
            friends: self.friends.is_shown(),
            rows: self.home.all.len().div_ceil(cols),
            width: avail,
            height: vh,
        };
        self.sync_home_list(layout);

        let stage_h = (vh * 0.64).clamp(400.0, 680.0);
        let tokens = *theme;
        let state: ListState = self.home_list.clone();
        let scrolled = {
            let top = state.logical_scroll_top();
            let offset: f32 = top.offset_in_item.into();
            top.item_ix > 0 || offset > stage_h * 0.35
        };

        let rows = list(
            state,
            cx.processor(move |this, index: usize, _window: &mut Window, cx| {
                match layout.part(index) {
                    Part::Stage => {
                        let stage = this.render_stage(&tokens, left, avail, stage_h, cx);
                        div()
                            .when(!tokens.dark, |d| d.pb(px(STAGE_GAP_LIGHT)))
                            .child(stage)
                            .into_any_element()
                    }
                    Part::Shelf(slot) => this.render_shelf(slot, &tokens, left, avail, card_w, cx),
                    Part::News => this.render_news_shelf(&tokens, left, avail, cx),
                    Part::Friends => this.render_friends_shelf(&tokens, left, avail, cx),
                    Part::Heading => this.render_home_heading(&tokens, left, cx),
                    Part::Row(row) => {
                        this.render_home_row(row * cols, cols, card_w, left, &tokens, cx)
                    }
                    Part::End => div().h(px(56.0)).into_any_element(),
                }
            }),
        )
        .size_full();

        div()
            .relative()
            .size_full()
            .child(rows)
            .when(scrolled, |d| d.child(top_scrim(theme)))
            .into_any_element()
    }

    fn render_stage(
        &mut self,
        theme: &ThemeTokens,
        left: f32,
        avail: f32,
        height: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let find = |app: &Self, id: &Option<String>| -> Option<Game> {
            let id = id.as_ref()?;
            app.data.games.iter().find(|g| &g.id == id).cloned()
        };
        let Some(game) = find(self, &self.spotlight) else {
            return div().h(px(height)).into_any_element();
        };
        let previous =
            find(self, &self.spotlight_prev).and_then(|g| self.detail_asset(&g, ArtworkKind::Hero));
        let current = self.detail_asset(&game, ArtworkKind::Hero);
        // Portrait covers are never stretched into a backdrop; the ambient wash carries those.
        let show_previous =
            previous.filter(|_| game.assets.iter().any(|a| a.kind == ArtworkKind::Hero));

        let art = |image: Arc<RenderImage>| {
            div()
                .absolute()
                .inset_0()
                .child(img(image).size_full().object_fit(ObjectFit::Cover))
        };
        let fade_id = SharedString::from(format!("stage-{}", game.id));

        let wash = if current.is_some() {
            theme.accent.opacity(0.20)
        } else {
            title_tint(&game.title).opacity(0.75)
        };
        let ink = theme.cinema_bg;
        let content = self.render_stage_content(&game, theme, avail, cx);

        div()
            .relative()
            .w_full()
            .h(px(height))
            .overflow_hidden()
            .bg(linear_gradient(
                120.0,
                linear_color_stop(theme.cinema_bg, 0.0),
                linear_color_stop(theme.cinema_bg.blend(wash), 1.0),
            ))
            .when_some(show_previous, |d, image| d.child(art(image)))
            .when_some(current, |d, image| {
                d.child(art(image).with_animation(
                    fade_id,
                    Animation::new(Duration::from_millis(420)).with_easing(ease_out_quint()),
                    |el, delta| el.opacity(delta),
                ))
            })
            // Legibility from the left, then the floor the page stands on.
            .child(div().absolute().inset_0().bg(linear_gradient(
                90.0,
                linear_color_stop(ink.opacity(0.88), 0.0),
                linear_color_stop(ink.opacity(0.0), 0.72),
            )))
            .child(stage_floor(theme, height * 0.42))
            .child(
                div()
                    .absolute()
                    .left(px(left))
                    .right(px(GUTTER))
                    .bottom(px(36.0))
                    .child(content),
            )
            .into_any_element()
    }

    fn render_stage_content(
        &mut self,
        game: &Game,
        theme: &ThemeTokens,
        avail: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let light = rgba_u8(255, 255, 255, 245);
        let soft = rgba_u8(255, 255, 255, 190);
        let title = match self.detail_asset(game, ArtworkKind::Logo) {
            Some(logo) => {
                let (w, h) = fit_box(&logo, avail.min(460.0), 150.0);
                img(logo).w(px(w)).h(px(h)).into_any_element()
            }
            None => display_text(
                if avail < 720.0 { 40.0 } else { 56.0 },
                light,
                game.title.clone(),
            )
            .max_w(px(760.0))
            .line_clamp(2)
            .text_ellipsis()
            .into_any_element(),
        };

        let mut facts: Vec<String> = Vec::new();
        if let Some(time) = format_playtime(game_playtime(game) / 60) {
            facts.push(t!("common.time_played", time = time));
        }
        if let Some(ts) = game.last_played {
            facts.push(t!("home.last_played", when = format_relative_time(ts)));
        }
        for key in ["release_date", "genres"] {
            if let Some(value) = game.metadata.get(key).filter(|v| !v.trim().is_empty()) {
                facts.push(value.clone());
            }
        }
        if facts.is_empty() {
            facts.push(self.usability(game));
        }

        let mut meta = div().flex().flex_row().items_center().gap(SPACE_2);
        let mut seen = std::collections::HashSet::new();
        for record in &game.records {
            if seen.insert(record.source) {
                meta = meta.child(provider_mark(record.source, 17.0, soft));
            }
        }
        meta = meta.child(
            div()
                .min_w_0()
                .truncate()
                .text_size(TEXT_MD)
                .font_weight(FontWeight::MEDIUM)
                .text_color(soft)
                .child(facts.join("   ·   ")),
        );

        let details_id = game.id.clone();
        let fav_id = game.id.clone();
        let favorite = game.favorite;
        let actions = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(SPACE_3)
            .pt(px(6.0))
            .child(self.primary_cta("stage-cta", game, 50.0, theme, cx))
            .child(
                btn_on_art("stage-details", t!("common.details"), Icon::Info, light).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.open_game_details(details_id.clone(), cx)
                    }),
                ),
            )
            .child(
                btn_on_art("stage-suggest", "", Icon::Dice, light)
                    .named(t!("suggest.what_should_i_play"))
                    .on_click(cx.listener(|this, _, _, cx| this.open_suggestions(cx))),
            )
            .child(
                btn_on_art(
                    "stage-favorite",
                    "",
                    if favorite {
                        Icon::HeartFilled
                    } else {
                        Icon::Heart
                    },
                    if favorite { theme.heart_pink } else { light },
                )
                .named(t!("common.favorite"))
                .aria_selected(favorite)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_favorite(&fav_id, favorite, cx);
                    cx.notify();
                })),
            );

        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(16.0))
            .child(title)
            .child(meta)
            .children(self.last_time_line(game).map(|line| {
                div()
                    .max_w(px(760.0))
                    .truncate()
                    .text_size(TEXT_MD)
                    .text_color(soft)
                    .child(line)
            }))
            .when(!game.description.trim().is_empty(), |d| {
                d.child(
                    div()
                        .max_w(px(580.0))
                        .line_clamp(2)
                        .text_size(px(15.0))
                        .line_height(px(23.0))
                        .text_color(soft)
                        .child(excerpt(&game.description, 140)),
                )
            })
            .child(actions)
            .into_any_element()
    }

    fn render_shelf(
        &mut self,
        slot: usize,
        theme: &ThemeTokens,
        left: f32,
        avail: f32,
        cover_w: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(shelf) = self.home.shelves.get(slot).cloned() else {
            return div().into_any_element();
        };
        let (per_page, card_w) = if shelf.wide {
            let (cols, width) = grid_metrics(avail, WIDE_CARD_TARGET, SHELF_GAP);
            (cols, width.min(WIDE_CARD_MAX))
        } else {
            (grid_metrics(avail, cover_w, GRID_GAP).0, cover_w)
        };
        let pages = shelf.games.len().div_ceil(per_page).max(1);
        let page = self
            .shelf_pages
            .get(&slot)
            .copied()
            .unwrap_or(0)
            .min(pages - 1);
        // The last page stays full instead of trailing off with one lonely card.
        let start = (page * per_page).min(shelf.games.len().saturating_sub(per_page));

        let preset = shelf.preset;
        let ink = theme.accent_text;
        let heading = div()
            .id(("shelf-open", slot))
            .reach(Role::Button, shelf.title)
            .group(format!("shelf-{slot}"))
            .flex()
            .flex_row()
            .items_center()
            .gap(SPACE_2)
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.open_preset(preset, cx)))
            .child(section_title(theme, shelf.title))
            .child(
                icon_svg(Icon::ChevronRight, 16.0, theme.text_muted)
                    .group_hover(format!("shelf-{slot}"), move |s| s.text_color(ink)),
            );

        let pager = (pages > 1).then(|| {
            div()
                .flex()
                .flex_row()
                .gap(SPACE_2)
                .child(
                    btn_icon(("shelf-prev", slot), theme, Icon::Back, 32.0, false)
                        .named(t!("reach.earlier_games"))
                        .when(page == 0, |d| d.opacity(0.35))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.shelf_pages.insert(slot, page.saturating_sub(1));
                            cx.notify();
                        })),
                )
                .child(
                    btn_icon(("shelf-next", slot), theme, Icon::Forward, 32.0, false)
                        .named(t!("reach.more_games"))
                        .when(page + 1 >= pages, |d| d.opacity(0.35))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.shelf_pages.insert(slot, (page + 1).min(pages - 1));
                            cx.notify();
                        })),
                )
        });

        let mut row =
            div()
                .flex()
                .flex_row()
                .gap(px(if shelf.wide { SHELF_GAP } else { GRID_GAP }));
        for (offset, &game) in shelf.games.iter().skip(start).take(per_page).enumerate() {
            let card = if shelf.wide {
                self.render_wide_card(game, start + offset, card_w, theme, cx)
            } else {
                self.render_cover_card(
                    game,
                    CoverSlot {
                        group: preset.label(),
                        position: start + offset,
                        width: card_w,
                        source: None,
                        gamepad_focused: false,
                    },
                    theme,
                    cx,
                )
            };
            row = row.children(card);
        }

        div()
            .flex()
            .flex_col()
            .w_full()
            .pl(px(left))
            .pr(px(GUTTER))
            .pt(px(if slot == 0 { 4.0 } else { 26.0 }))
            .pb(px(14.0))
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .h(px(34.0))
                    .child(heading)
                    .children(pager),
            )
            .child(row)
            .into_any_element()
    }

    fn render_home_heading(
        &mut self,
        theme: &ThemeTokens,
        left: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(SPACE_5)
            .w_full()
            .pl(px(left))
            .pr(px(GUTTER))
            .pt(px(34.0))
            .pb(px(18.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_baseline()
                    .gap(SPACE_3)
                    .child(section_title(theme, t!("home.your_library")))
                    .child(
                        div()
                            .text_size(TEXT_BASE)
                            .text_color(theme.text_muted)
                            .child(t!("home.all_games", all = self.home.all.len())),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(SPACE_2)
                    .when(!self.settings.setup_complete, |d| {
                        d.child(
                            btn_standard(
                                "home-setup",
                                theme,
                                t!("common.continue_setup"),
                                Some(Icon::Settings),
                                false,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.open_setup(cx))),
                        )
                    })
                    .child(self.suggest_button(theme, cx))
                    .child(
                        btn_standard(
                            "home-add",
                            theme,
                            t!("home.add_game"),
                            Some(Icon::Plus),
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.send(Command::PickExecutable(None));
                            cx.notify();
                        })),
                    )
                    .child(
                        btn_standard(
                            "home-sort",
                            theme,
                            t!("home.sort_filter"),
                            Some(Icon::Filter),
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.open_preset(Preset::All, cx))),
                    ),
            )
            .into_any_element()
    }

    fn render_home_row(
        &mut self,
        start: usize,
        cols: usize,
        width: f32,
        left: f32,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut row = div()
            .flex()
            .flex_row()
            .w_full()
            .h(px((width * 1.5).round() + COVER_CAPTION_HEIGHT + GRID_GAP))
            .pl(px(left))
            .gap(px(GRID_GAP));
        for position in start..(start + cols).min(self.home.all.len()) {
            let Some(&game) = self.home.all.get(position) else {
                continue;
            };
            let slot = CoverSlot {
                group: "home-grid",
                position,
                width,
                source: None,
                gamepad_focused: self.gamepad_active && self.gamepad_focus_index == Some(position),
            };
            row = row.children(self.render_cover_card(game, slot, theme, cx));
        }
        row.into_any_element()
    }

    /// Jump to the library showing one collection, clearing whatever hid its games.
    pub(super) fn open_preset(&mut self, preset: Preset, cx: &mut Context<Self>) {
        self.preset = preset;
        self.filters.reset();
        self.query.clear();
        self.search_input
            .update(cx, |input, cx| input.set_text(String::new(), cx));
        self.refilter();
        self.go_to(Surface::Library, cx);
    }
}

/// Keeps title bar controls readable once artwork scrolls underneath them.
/// Breathing room below a stage that ends in a hard edge.
pub(super) const STAGE_GAP_LIGHT: f32 = 22.0;

/// Lower edge of a stage. Dark pages dissolve into their canvas; a light canvas would wash
/// out the white text, so there the stage keeps its own dark floor and ends cleanly.
pub(super) fn stage_floor(theme: &ThemeTokens, height: f32) -> gpui::Div {
    let (from, to) = if theme.dark {
        (theme.panel_fill.opacity(0.0), theme.panel_fill)
    } else {
        (theme.cinema_bg.opacity(0.0), theme.cinema_bg.opacity(0.82))
    };
    div()
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .h(px(height))
        .bg(linear_gradient(
            180.0,
            linear_color_stop(from, 0.0),
            linear_color_stop(to, 1.0),
        ))
}

/// Opening of a description, cut between words.
pub(super) fn excerpt(text: &str, max_chars: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max_chars {
        return flat;
    }
    let cut: String = flat.chars().take(max_chars).collect();
    let end = cut.rfind(' ').unwrap_or(cut.len());
    format!(
        "{}…",
        cut[..end].trim_end_matches([',', '.', ';', ':', '-'])
    )
}

pub(super) fn top_scrim(theme: &ThemeTokens) -> gpui::Div {
    div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(px(92.0))
        .bg(linear_gradient(
            180.0,
            linear_color_stop(theme.panel_fill.opacity(0.97), 0.65),
            linear_color_stop(theme.panel_fill.opacity(0.0), 1.0),
        ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excerpt_cuts_between_words() {
        assert_eq!(excerpt("  Short\n text ", 40), "Short text");
        assert_eq!(
            excerpt("Ally with teammates, then win", 22),
            "Ally with teammates…"
        );
        assert_eq!(excerpt("Çöğüşıüö", 4), "Çöğü…");
    }

    #[test]
    fn grid_fills_the_available_width_without_overflow() {
        for avail in [260.0_f32, 700.0, 1180.0, 1820.0, 3300.0] {
            let (cols, width) = grid_metrics(avail, 176.0, GRID_GAP);
            assert!(cols >= 1);
            let used = width * cols as f32 + GRID_GAP * (cols as f32 - 1.0);
            assert!(used <= avail, "{used} > {avail}");
            assert!(avail - used < cols as f32 + 1.0);
        }
    }

    #[test]
    fn home_list_indices_cover_every_section() {
        let mut layout = HomeLayout {
            shelves: 2,
            news: false,
            friends: false,
            rows: 2,
            width: 0.0,
            height: 0.0,
        };
        let parts = |layout: &HomeLayout| -> Vec<Part> {
            (0..layout.item_count()).map(|i| layout.part(i)).collect()
        };
        let rows = [Part::Heading, Part::Row(0), Part::Row(1), Part::End];
        let start = [Part::Stage, Part::Shelf(0), Part::Shelf(1)];
        assert_eq!(parts(&layout), [&start[..], &rows].concat());
        layout.news = true;
        let start = [Part::Stage, Part::Shelf(0), Part::News, Part::Shelf(1)];
        assert_eq!(parts(&layout), [&start[..], &rows].concat());
        layout.friends = true;
        let both = [Part::Friends, Part::News];
        let start = [&[Part::Stage, Part::Shelf(0)][..], &both, &[Part::Shelf(1)]].concat();
        assert_eq!(parts(&layout), [&start[..], &rows].concat());
        layout.friends = false;
        layout.shelves = 0;
        assert_eq!(
            parts(&layout),
            [&[Part::Stage, Part::News][..], &rows].concat()
        );
    }
}
