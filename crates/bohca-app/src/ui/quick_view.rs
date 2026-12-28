//! Library companions: the "Continue playing" row and the side panel with a game's essentials.

use crate::ui::edits::status_icon;
use crate::ui::reach::Reach;
use crate::ui::{
    BohcaApp,
    assets::Icon,
    cards::{format_playtime, title_tint},
    components::{btn_icon, btn_standard, display_text, icon_svg, provider_mark, section_title},
    details::DetailTab,
    home::{excerpt, fit_box},
    state::{format_relative_time, game_main_hltb_secs, game_playtime},
    theme::{
        GUTTER, RADIUS_CARD, RADIUS_CONTROL, RADIUS_SM, SPACE_2, SPACE_3, TEXT_BASE, TEXT_SM,
        TEXT_XS, TITLEBAR_HEIGHT, ThemeTokens, rgb_u8, rgba_u8,
    },
};
use bohca_core::t;
use bohca_core::{ArtworkKind, Game, Preset};
use gpui::{
    AnyElement, Context, FontWeight, MouseButton, MouseDownEvent, ObjectFit, Role, SharedString,
    div, img, linear_color_stop, linear_gradient, prelude::*, px,
};

pub(super) const QUICK_VIEW_WIDTH: f32 = 348.0;
/// The panel only opens when the covers beside it still get this much room.
const MIN_GRID_WIDTH: f32 = 440.0;
const RECENT_HEIGHT: f32 = 116.0;
const HEADER_HEIGHT: f32 = 206.0;

/// Whether a window leaves enough room for covers next to the side panel.
pub(super) fn quick_view_fits(content_w: f32) -> bool {
    content_w - QUICK_VIEW_WIDTH >= MIN_GRID_WIDTH
}

impl BohcaApp {
    pub(super) fn close_quick_view(&mut self, cx: &mut Context<Self>) {
        self.quick_view = None;
        self.images.drop_prefix("detail-media-", None);
        cx.notify();
    }

    /// Landscape row of the last games, so getting back into one takes a single click.
    pub(super) fn render_recent_row(
        &mut self,
        theme: &ThemeTokens,
        avail: f32,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let recent = self
            .home
            .shelves
            .iter()
            .find(|s| s.preset == Preset::Recent)?
            .games
            .clone();
        let mut row = div().flex().flex_row().gap(px(14.0));
        for (position, width) in recent_widths(avail, recent.len()).into_iter().enumerate() {
            let index = recent[position];
            row = row.children(self.render_recent_card(index, position, width, theme, cx));
        }
        Some(
            div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .gap(px(10.0))
                .child(
                    div()
                        .text_size(TEXT_XS)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_muted)
                        .child(t!("quick_view.continue_playing")),
                )
                .child(row)
                .into_any_element(),
        )
    }

    fn render_recent_card(
        &mut self,
        index: usize,
        position: usize,
        width: f32,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let meta = self.card_meta.get(index)?.clone();
        let last_played = self.data.games.get(index)?.last_played;
        let backdrop = self
            .images
            .get_or_request(meta.hero.as_deref(), &self.worker.thumbnails, 0)
            .or_else(|| {
                self.images
                    .get_or_request(meta.thumbnail.as_deref(), &self.worker.thumbnails, 0)
            });
        let logo = self
            .images
            .get_or_request(meta.logo.as_deref(), &self.worker.thumbnails, 0);
        let line = [
            last_played.map(format_relative_time),
            format_playtime(meta.playtime_minutes),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
        let title = match logo {
            Some(logo) => {
                let (w, h) = fit_box(&logo, width * 0.52, 48.0);
                img(logo).w(px(w)).h(px(h)).into_any_element()
            }
            None => div()
                .line_clamp(2)
                .text_size(px(16.0))
                .line_height(px(20.0))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb_u8(255, 255, 255))
                .child(meta.title.clone())
                .into_any_element(),
        };
        let border_hover = theme.accent;
        let featured = position == 0;
        let accent_hover = theme.accent_hover;
        let (click_id, menu_id, play_id) = (meta.id.clone(), meta.id.clone(), meta.id.clone());
        Some(
            div()
                .id(("recent", position))
                .reach(Role::Button, meta.title.clone())
                .relative()
                .flex_shrink_0()
                .w(px(width))
                .h(px(RECENT_HEIGHT))
                .rounded(RADIUS_CARD)
                .bg(title_tint(&meta.title))
                .cursor_pointer()
                .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                    this.card_click(&click_id, event, cx);
                }))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        this.context_menu = Some((menu_id.clone(), event.position));
                        cx.notify();
                    }),
                )
                .when_some(backdrop, |d, image| {
                    d.child(
                        img(image)
                            .absolute()
                            .inset_0()
                            .size_full()
                            .rounded(RADIUS_CARD)
                            .object_fit(ObjectFit::Cover),
                    )
                })
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(RADIUS_CARD)
                        .bg(linear_gradient(
                            90.0,
                            linear_color_stop(rgba_u8(6, 8, 12, 215), 0.0),
                            linear_color_stop(rgba_u8(6, 8, 12, 40), 1.0),
                        ))
                        .border_1()
                        .border_color(theme.glass_border)
                        .hover(move |s| s.border_color(border_hover)),
                )
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .p(px(14.0))
                        .flex()
                        .flex_col()
                        .justify_between()
                        .child(div().max_w(px(width * 0.62)).child(title))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .gap(SPACE_2)
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(TEXT_SM)
                                        .text_color(rgba_u8(255, 255, 255, 205))
                                        .child(line),
                                )
                                .when(meta.launchable, |d| {
                                    let ink = if featured {
                                        theme.accent_contrast
                                    } else {
                                        rgba_u8(255, 255, 255, 240)
                                    };
                                    d.child(
                                        div()
                                            .id(("recent-play", position))
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .justify_center()
                                            .flex_shrink_0()
                                            .h(px(36.0))
                                            .gap(px(7.0))
                                            .rounded(RADIUS_CONTROL)
                                            .text_size(TEXT_BASE)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(ink)
                                            .map(|d| {
                                                if featured {
                                                    d.px(px(18.0))
                                                        .bg(theme.accent)
                                                        .hover(move |s| s.bg(accent_hover))
                                                } else {
                                                    d.w(px(36.0))
                                                        .bg(rgba_u8(8, 10, 14, 165))
                                                        .border_1()
                                                        .border_color(rgba_u8(255, 255, 255, 60))
                                                        .hover(|s| s.bg(rgba_u8(8, 10, 14, 235)))
                                                }
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.launch_game(&play_id);
                                                cx.notify();
                                            }))
                                            .child(icon_svg(Icon::Play, 14.0, ink))
                                            .when(featured, |d| d.child(t!("common.play"))),
                                    )
                                }),
                        ),
                )
                .into_any_element(),
        )
    }

    /// Essentials of the clicked game beside the library.
    pub(super) fn render_quick_view(
        &mut self,
        base: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let id = self.quick_view.clone()?;
        let Some(game) = self.data.games.iter().find(|g| g.id == id).cloned() else {
            self.quick_view = None;
            return None;
        };
        self.request_game_media(&game);
        let tinted = self.game_theme(&game, base);
        let theme = &tinted;
        let media = self.game_media.get(&game.id).cloned();

        let header = self.render_quick_header(&game, theme, cx);
        let favorite = game.favorite;
        let (fav_id, open_id, launch_id, saves_id) = (
            game.id.clone(),
            game.id.clone(),
            game.id.clone(),
            game.id.clone(),
        );
        let actions = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(SPACE_2)
            .child(
                btn_icon(
                    "quick-fav",
                    theme,
                    if favorite {
                        Icon::HeartFilled
                    } else {
                        Icon::Heart
                    },
                    36.0,
                    false,
                )
                .named(if favorite {
                    t!("common.remove_favorite")
                } else {
                    t!("common.favorite")
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_favorite(&fav_id, favorite, cx);
                    cx.notify();
                })),
            )
            .child(
                btn_icon("quick-launch", theme, Icon::Filter, 36.0, false)
                    .named(t!("common.install_launch_options"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_game_details(launch_id.clone(), cx);
                        this.show_detail_tab(DetailTab::Launch, cx);
                    })),
            )
            .child(
                btn_icon("quick-saves", theme, Icon::Save, 36.0, false)
                    .named(t!("common.save_backups"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_game_details(saves_id.clone(), cx);
                        this.show_detail_tab(DetailTab::Saves, cx);
                    })),
            );

        let status = self.render_status_choice("quick-status", &game, theme, cx);
        let notes = game.notes.clone();
        let tile = |label: &'static str, value: String| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .px(px(11.0))
                .py(px(9.0))
                .rounded(RADIUS_SM)
                .bg(theme.extreme_bg)
                .border_1()
                .border_color(theme.border_subtle)
                .child(
                    div()
                        .text_size(TEXT_XS)
                        .text_color(theme.text_muted)
                        .child(label),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(TEXT_BASE)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text)
                        .child(value),
                )
        };
        let story = game_main_hltb_secs(&game);
        let tiles = div()
            .flex()
            .flex_row()
            .gap(px(6.0))
            .child(tile(
                t!("common.playtime"),
                format_playtime(game_playtime(&game) / 60)
                    .unwrap_or_else(|| t!("quick_view.none_yet").into()),
            ))
            .when_some(game.last_played, |d, ts| {
                d.child(tile(t!("common.last_played"), format_relative_time(ts)))
            })
            .when(story > 0 && story != i64::MAX, |d| {
                d.child(tile(
                    t!("quick_view.main_story"),
                    t!(
                        "quick_view.story_h",
                        story = format_args!("{:.0}", story as f64 / 3600.0)
                    ),
                ))
            });

        let summary = media
            .as_ref()
            .and_then(|m| m.short_description.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| game.description.clone());

        let thumb_w = ((QUICK_VIEW_WIDTH - 14.0 - 32.0 - 2.0 - 8.0) / 2.0).floor();
        let mut shots = div().flex().flex_row().flex_wrap().gap(px(8.0));
        let mut has_shots = false;
        for (position, shot) in media
            .iter()
            .flat_map(|m| &m.screenshots)
            .take(4)
            .enumerate()
        {
            has_shots = true;
            let thumb = self.remote_media_image("thumb", &shot.thumbnail_url, 320, 180);
            let id = game.id.clone();
            shots = shots.child(
                div()
                    .id(("quick-shot", position))
                    .reach(Role::Button, t!("reach.screenshot", number = position + 1))
                    .w(px(thumb_w))
                    .h(px((thumb_w * 9.0 / 16.0).floor()))
                    .rounded(RADIUS_SM)
                    .bg(theme.cinema_bg)
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_game_details(id.clone(), cx);
                        this.detail_lightbox_index = Some(position);
                        cx.notify();
                    }))
                    .when_some(thumb, |d, image| {
                        d.child(
                            img(image)
                                .size_full()
                                .rounded(RADIUS_SM)
                                .object_fit(ObjectFit::Cover),
                        )
                    }),
            );
        }

        let body = div()
            .id("quick-view-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .p(px(16.0))
                    .child(div().flex().flex_col().child(self.primary_cta(
                        "quick-cta",
                        &game,
                        42.0,
                        theme,
                        cx,
                    )))
                    .child(actions)
                    .child(status)
                    .child(tiles)
                    .when(!notes.is_empty(), |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .text_size(TEXT_XS)
                                        .text_color(theme.text_muted)
                                        .child(t!("edits.your_notes")),
                                )
                                .child(
                                    div()
                                        .text_size(TEXT_BASE)
                                        .line_height(px(20.0))
                                        .text_color(theme.text)
                                        .child(excerpt(&notes, 400)),
                                ),
                        )
                    })
                    .when(!summary.trim().is_empty(), |d| {
                        d.child(
                            div()
                                .text_size(TEXT_BASE)
                                .line_height(px(20.0))
                                .text_color(theme.text_muted)
                                .child(excerpt(&summary, 260)),
                        )
                    })
                    .when(has_shots, |d| {
                        d.child(section_title(theme, t!("quick_view.screenshots")))
                            .child(shots)
                    }),
            );

        let footer = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .flex_shrink_0()
            .gap(SPACE_3)
            .px(px(16.0))
            .py(px(12.0))
            .border_t_1()
            .border_color(theme.border_subtle)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(TEXT_SM)
                    .text_color(theme.text_muted)
                    .child(self.usability(&game)),
            )
            .child(
                btn_standard(
                    "quick-open",
                    theme,
                    t!("common.open_game_page"),
                    Some(Icon::Forward),
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_game_details(open_id.clone(), cx);
                })),
            );

        Some(
            div()
                .flex_shrink_0()
                .w(px(QUICK_VIEW_WIDTH))
                .h_full()
                .pt(px(TITLEBAR_HEIGHT + 4.0))
                .pb(px(14.0))
                .pr(px(14.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .size_full()
                        .rounded(RADIUS_CARD)
                        .bg(theme.faint_bg.opacity(if theme.dark { 0.72 } else { 0.9 }))
                        .border_1()
                        .border_color(theme.border)
                        .child(header)
                        .child(body)
                        .child(footer),
                )
                .into_any_element(),
        )
    }

    fn render_quick_header(
        &mut self,
        game: &Game,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let backdrop = self.detail_asset(game, ArtworkKind::Hero);
        let cover = self
            .card_meta
            .iter()
            .find(|m| m.id == game.id)
            .cloned()
            .map(|meta| {
                div()
                    .w(px(84.0))
                    .h(px(126.0))
                    .flex_shrink_0()
                    .child(self.cover_art(&meta, 126.0, theme))
            });
        let light = rgba_u8(255, 255, 255, 245);
        let line = ["release_date", "genres"]
            .into_iter()
            .filter_map(|key| game.metadata.get(key))
            .filter(|v| !v.trim().is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join(" · ");
        let mut stores = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .h(px(28.0))
            .px(px(10.0))
            .rounded(RADIUS_SM)
            .bg(rgba_u8(10, 12, 16, 150));
        let mut seen = Vec::new();
        for record in &game.records {
            if !seen.contains(&record.source) {
                seen.push(record.source);
                stores = stores.child(provider_mark(record.source, 15.0, light));
            }
        }
        let stars = self.render_rating_stars(game, 14.0, rgba_u8(255, 255, 255, 150), theme, cx);
        div()
            .relative()
            .flex_shrink_0()
            .w_full()
            .h(px(HEADER_HEIGHT))
            .rounded_t(RADIUS_CARD)
            .bg(theme.cinema_bg.blend(title_tint(&game.title).opacity(0.6)))
            .when_some(backdrop, |d, image| {
                d.child(
                    img(image)
                        .absolute()
                        .inset_0()
                        .size_full()
                        .rounded_t(RADIUS_CARD)
                        .object_fit(ObjectFit::Cover),
                )
            })
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded_t(RADIUS_CARD)
                    .bg(linear_gradient(
                        180.0,
                        linear_color_stop(theme.cinema_bg.opacity(0.15), 0.0),
                        linear_color_stop(theme.cinema_bg.opacity(0.95), 1.0),
                    )),
            )
            .child(
                div()
                    .absolute()
                    .top(px(12.0))
                    .left(px(12.0))
                    .right(px(12.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(stores)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(RADIUS_SM)
                            .bg(rgba_u8(10, 12, 16, 150))
                            .child(stars),
                    )
                    .child(
                        div()
                            .id("quick-close")
                            .reach(Role::Button, t!("common.close"))
                            .ml_auto()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(28.0))
                            .rounded(RADIUS_SM)
                            .bg(rgba_u8(10, 12, 16, 150))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgba_u8(10, 12, 16, 230)))
                            .named(t!("common.close"))
                            .on_click(cx.listener(|this, _, _, cx| this.close_quick_view(cx)))
                            .child(icon_svg(Icon::Close, 13.0, light)),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .left(px(16.0))
                    .right(px(16.0))
                    .bottom(px(14.0))
                    .flex()
                    .flex_row()
                    .items_end()
                    .gap(px(14.0))
                    .children(cover)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(5.0))
                            .child(display_text(20.0, light, game.title.clone()).line_clamp(3))
                            .when(!line.is_empty(), |d| {
                                d.child(
                                    div()
                                        .truncate()
                                        .text_size(TEXT_SM)
                                        .text_color(rgba_u8(255, 255, 255, 190))
                                        .child(line),
                                )
                            }),
                    ),
            )
    }

    /// Collection tabs above the covers. Everything else stays one click away in the panel.
    pub(super) fn render_collection_tabs(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        // Next to the side panel there is only room for the names.
        let compact = self.quick_view.is_some() && self.quick_view_fits;
        let mut tabs = vec![
            (Preset::All, t!("common.all"), Icon::Grid),
            (Preset::Installed, t!("common.installed"), Icon::Installed),
            (Preset::Favorites, t!("common.favorites"), Icon::Heart),
            (Preset::Recent, t!("quick_view.recent"), Icon::Clock),
            (Preset::Unplayed, t!("common.unplayed"), Icon::Play),
        ];
        for preset in [Preset::Playing, Preset::Backlog] {
            if self.summary.preset_count(preset) > 0
                && let Some(status) = preset.status()
            {
                tabs.push((preset, preset.label(), status_icon(status)));
            }
        }
        let tag_active = !self.filters.tag.is_empty() || self.filters.smart.is_some();
        // Narrow windows scroll the tabs sideways, so the covers never move down.
        let mut row = div()
            .id("collection-tabs")
            .flex()
            .flex_row()
            .flex_1()
            .min_w_0()
            .overflow_x_scroll()
            .track_scroll(&self.tabs_scroll)
            .items_center()
            .gap(px(4.0));
        let mut count = 0;
        let mut chosen = 0;
        if !tabs.iter().any(|(preset, _, _)| *preset == self.preset) {
            let icon = self.preset.status().map_or(Icon::Collections, status_icon);
            tabs.push((self.preset, self.preset.label(), icon));
        }
        for (preset, label, icon) in tabs {
            let selected = !tag_active && self.preset == preset;
            chosen = if selected { count } else { chosen };
            count += 1;
            row = row.child(
                collection_tab(
                    ("collection-tab", preset as usize),
                    theme,
                    label,
                    (!compact).then_some(icon),
                    self.summary.preset_count(preset),
                    selected,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.preset = preset;
                    this.filters.leave_collection();
                    this.refilter();
                    cx.notify();
                })),
            );
        }
        let shown = self.filters.smart.as_ref().map(|smart| smart.id);
        for (at, smart) in self.settings.smart_collections.iter().enumerate() {
            let selected = shown == Some(smart.id);
            // The rest is one click away in the panel.
            if at >= 4 && !selected {
                continue;
            }
            let id = smart.id;
            chosen = if selected { count } else { chosen };
            count += 1;
            row = row.child(
                collection_tab(
                    ("smart-tab", id as usize),
                    theme,
                    &smart.name,
                    (!compact).then_some(Icon::Filter),
                    self.smart_counts.get(at).copied().unwrap_or(0),
                    selected,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.open_smart(id, cx))),
            );
        }
        let mut tags: Vec<&String> = self.known_tags.iter().take(4).collect();
        if !self.filters.tag.is_empty() && !tags.contains(&&self.filters.tag) {
            tags.push(&self.filters.tag);
        }
        for tag in tags {
            let selected = self.filters.tag == *tag;
            let target = tag.clone();
            chosen = if selected { count } else { chosen };
            count += 1;
            row = row.child(
                collection_tab(
                    SharedString::from(format!("collection-tab-{tag}")),
                    theme,
                    tag,
                    (!compact).then_some(Icon::Collections),
                    self.summary.tag_count(tag),
                    selected,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.preset = Preset::All;
                    this.filters.leave_collection();
                    this.filters.tag = target.clone();
                    this.refilter();
                    cx.notify();
                })),
            );
        }
        // Only when the choice or the room changes, so the tabs can still be scrolled by hand.
        let in_view = (chosen, self.collections_open);
        if self.tab_in_view.replace(in_view) != in_view {
            self.tabs_scroll.scroll_to_item(chosen);
        }
        row
    }
}

fn collection_tab(
    id: impl Into<gpui::ElementId>,
    theme: &ThemeTokens,
    label: &str,
    icon: Option<Icon>,
    count: usize,
    selected: bool,
) -> gpui::Stateful<gpui::Div> {
    let hover_bg = theme.glass;
    div()
        .id(id)
        .reach(Role::Tab, label.to_owned())
        .flex()
        .flex_row()
        .items_center()
        .flex_shrink_0()
        .gap(px(7.0))
        .h(px(34.0))
        .px(px(13.0))
        .rounded(RADIUS_CONTROL)
        .border_1()
        .border_color(if selected {
            theme.accent.opacity(0.55)
        } else {
            gpui::transparent_black()
        })
        .cursor_pointer()
        .map(|d| {
            if selected {
                d.bg(theme.selection_bg)
            } else {
                d.hover(move |s| s.bg(hover_bg))
            }
        })
        .text_size(TEXT_BASE)
        .font_weight(FontWeight::MEDIUM)
        .text_color(if selected {
            theme.text
        } else {
            theme.text_muted
        })
        .children(icon.map(|icon| {
            icon_svg(
                icon,
                14.0,
                if selected {
                    theme.accent_text
                } else {
                    theme.text_muted
                },
            )
        }))
        .child(label.to_owned())
        .child(
            div()
                .text_size(TEXT_XS)
                .text_color(theme.text_muted)
                .child(count.to_string()),
        )
}

/// Card widths of the "Continue playing" row: the latest game gets the widest card.
fn recent_widths(avail: f32, games: usize) -> Vec<f32> {
    const GAP: f32 = 14.0;
    const FEATURED: f32 = 1.4;
    let unit = |cards: usize| {
        let others = (cards - 1) as f32;
        (avail - GAP * others) / (others + FEATURED)
    };
    let Some(cards) = (1..=games.min(6))
        .rev()
        .find(|&n| n == 1 || unit(n) >= 215.0)
    else {
        return Vec::new();
    };
    let width = unit(cards).min(330.0);
    (0..cards)
        .map(|position| {
            let share = if position == 0 { FEATURED } else { 1.0 };
            (width * share).floor()
        })
        .collect()
}

/// Width left for covers once the rail, an open collections panel and the gutters are placed.
pub(super) fn library_content_width(viewport_w: f32, rail_w: f32, panel_w: f32) -> f32 {
    let left = if panel_w > 0.0 { 14.0 } else { GUTTER };
    (viewport_w - rail_w - panel_w - left - GUTTER).max(220.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_cards_fill_the_row_without_overflowing() {
        assert!(recent_widths(1000.0, 0).is_empty());
        assert_eq!(recent_widths(1800.0, 1), [462.0]);
        for avail in [420.0, 660.0, 1028.0, 1656.0] {
            let widths = recent_widths(avail, 12);
            let total: f32 = widths.iter().sum::<f32>() + 14.0 * (widths.len() - 1) as f32;
            assert!(total <= avail && widths[0] >= widths[widths.len() - 1]);
        }
        assert_eq!(recent_widths(1028.0, 12).len(), 4);
    }

    #[test]
    fn side_panel_needs_room_for_covers() {
        assert!(quick_view_fits(library_content_width(1264.0, 208.0, 0.0)));
        assert!(!quick_view_fits(library_content_width(960.0, 208.0, 0.0)));
        // A 1280 px window is 1264 px inside; with the collections panel too, a click
        // opens the game page instead.
        assert!(!quick_view_fits(library_content_width(
            1264.0, 208.0, 236.0
        )));
    }
}
