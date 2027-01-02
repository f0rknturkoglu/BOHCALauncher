//! Collections panel beside the library grid, and the docked game list used in list mode.

use crate::ui::edits::status_icon;
use crate::ui::reach::Reach;
use crate::ui::{
    BohcaApp,
    assets::Icon,
    cards::title_tint,
    components::{
        accordion_header, btn_compact, btn_icon, btn_standard, icon_svg, segment, segmented,
    },
    state::Surface,
    theme::{
        RADIUS_SM, SPACE_1, SPACE_2, SPACE_3, TEXT_BASE, TEXT_LG, TEXT_SM, TITLEBAR_HEIGHT,
        ThemeTokens,
    },
};
use bohca_core::Preset;
use bohca_core::edits::Status;
use bohca_core::t;
use gpui::{
    Context, Focusable, FontWeight, ObjectFit, Role, SharedString, div, img, prelude::*, px,
    uniform_list,
};

pub(super) const COLLECTIONS_WIDTH: f32 = 236.0;

/// Collections that deserve a permanent spot; everything else lives under "More".
const MAIN_PRESETS: [(Preset, Icon); 8] = [
    (Preset::All, Icon::Library),
    (Preset::Installed, Icon::Installed),
    (Preset::Favorites, Icon::Heart),
    (Preset::Recent, Icon::Clock),
    (Preset::Unplayed, Icon::Play),
    (Preset::ReadyToPlay, Icon::Check),
    (Preset::QuickBites, Icon::Clock),
    (Preset::EpicJourneys, Icon::Stats),
];

/// Series that stand in the panel before the person asks for all.
const FEW_SERIES: usize = 6;

impl BohcaApp {
    pub(super) fn render_collections(
        &mut self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let mut panel = div()
            .id("collections")
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(px(COLLECTIONS_WIDTH))
            // Below the title bar also when it is scrolled.
            .mt(px(TITLEBAR_HEIGHT))
            .pt(px(14.0))
            .pb(px(24.0))
            .pl(px(8.0))
            .pr(px(10.0))
            .gap(px(2.0))
            .overflow_y_scroll();

        for (preset, icon) in MAIN_PRESETS {
            panel = panel.child(self.preset_row(theme, preset, icon, cx));
        }

        let statuses: Vec<_> = (Status::ALL.into_iter())
            .filter(|status| {
                let preset = Preset::of_status(*status);
                self.summary.preset_count(preset) > 0 || self.preset == preset
            })
            .collect();
        if !statuses.is_empty() {
            panel = panel.child(
                div()
                    .pt(px(22.0))
                    .pb(px(6.0))
                    .pl(SPACE_3)
                    .child(panel_heading(theme, t!("common.status"))),
            );
            for status in statuses {
                let preset = Preset::of_status(status);
                panel = panel.child(self.preset_row(theme, preset, status_icon(status), cx));
            }
        }

        panel = panel.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .pt(px(22.0))
                .pb(px(6.0))
                .pl(SPACE_3)
                .child(panel_heading(theme, t!("collections.my_collections")))
                .child(
                    btn_icon(
                        "collections-new",
                        theme,
                        if self.show_new_collection {
                            Icon::Close
                        } else {
                            Icon::Plus
                        },
                        28.0,
                        self.show_new_collection,
                    )
                    .named(t!("reach.new_collection"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.show_new_collection = !this.show_new_collection;
                        if this.show_new_collection {
                            let handle = this.new_collection_input.focus_handle(cx);
                            window.focus(&handle, cx);
                        }
                        cx.notify();
                    })),
                ),
        );

        if self.show_new_collection {
            panel = panel.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_1)
                    .pb(SPACE_2)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(self.new_collection_input.clone()),
                    )
                    .child(
                        btn_compact("collections-add", theme, t!("common.add"), None, false)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.commit_new_collection(window, cx);
                            })),
                    ),
            );
        } else if self.known_tags.is_empty() {
            panel = panel.child(
                div()
                    .px(SPACE_3)
                    .text_size(TEXT_SM)
                    .line_height(px(18.0))
                    .text_color(theme.text_muted)
                    .child(t!("collections.group_games_your_way_create_a")),
            );
        }

        for tag in self.known_tags.clone() {
            let count = self.summary.tag_count(&tag);
            let selected = self.filters.tag == tag;
            panel = panel.child(self.tag_row(theme, &tag, count, selected, cx));
        }

        panel = panel.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .pt(px(22.0))
                .pb(px(6.0))
                .pl(SPACE_3)
                .child(panel_heading(theme, t!("smart.smart_collections")))
                .child(
                    btn_icon("smart-new", theme, Icon::Plus, 28.0, false)
                        .named(t!("smart.new_smart_collection"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.new_smart(Vec::new(), cx);
                        })),
                ),
        );
        if self.settings.smart_collections.is_empty() {
            panel = panel.child(
                div()
                    .px(SPACE_3)
                    .text_size(TEXT_SM)
                    .line_height(px(18.0))
                    .text_color(theme.text_muted)
                    .child(t!("smart.they_fill_themselves")),
            );
        }
        let shown = self.filters.smart.as_ref().map(|smart| smart.id);
        for (at, smart) in self.settings.smart_collections.iter().enumerate() {
            let id = smart.id;
            let selected = shown == Some(id);
            panel = panel.child(
                panel_row(
                    ("smart", id as usize),
                    theme,
                    Icon::Filter,
                    smart.name.clone(),
                    self.smart_counts.get(at).copied(),
                    selected,
                )
                .when(selected, |d| {
                    d.child(
                        btn_icon("smart-edit", theme, Icon::Edit, 26.0, false)
                            .named(t!("smart.edit_rules"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.edit_smart_by_id(id, cx);
                            })),
                    )
                })
                .on_click(cx.listener(move |this, _, _, cx| this.open_smart(id, cx))),
            );
        }

        if !self.series.is_empty() {
            let all = self.more_series_open;
            let shown = self.shown_series();
            panel = panel.child(
                div()
                    .pt(px(22.0))
                    .pb(px(6.0))
                    .pl(SPACE_3)
                    .child(panel_heading(theme, t!("facts.series"))),
            );
            let most = if all { usize::MAX } else { FEW_SERIES };
            for (at, (name, count)) in self.series.iter().enumerate().take(most) {
                let selected = shown == Some(name.as_str());
                let open = name.clone();
                panel = panel.child(
                    panel_row(
                        ("series", at),
                        theme,
                        Icon::Library,
                        name.clone(),
                        Some(*count),
                        selected,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.show_series(&open, cx))),
                );
            }
            if self.series.len() > FEW_SERIES {
                panel = panel.child(
                    accordion_header("series-more", theme, t!("facts.all_series"), all)
                        .px(px(12.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.more_series_open = !this.more_series_open;
                            cx.notify();
                        })),
                );
            }
        }

        panel = panel.child(div().h(px(14.0)).flex_shrink_0()).child(
            accordion_header(
                "collections-more",
                theme,
                t!("common.more"),
                self.more_collections_open,
            )
            .px(px(12.0))
            .on_click(cx.listener(|this, _, _, cx| {
                this.more_collections_open = !this.more_collections_open;
                cx.notify();
            })),
        );
        if self.more_collections_open {
            for preset in Preset::ALL {
                if MAIN_PRESETS.iter().any(|(main, _)| *main == preset) {
                    continue;
                }
                panel = panel.child(self.preset_row(theme, preset, Icon::Collections, cx));
            }
        }

        if !self.settings.saved_filters.is_empty() {
            panel = panel.child(
                accordion_header(
                    "collections-saved",
                    theme,
                    t!("collections.saved_views"),
                    self.saved_views_open,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.saved_views_open = !this.saved_views_open;
                    cx.notify();
                })),
            );
            if self.saved_views_open {
                for (index, saved) in self.settings.saved_filters.clone().into_iter().enumerate() {
                    panel = panel.child(
                        panel_row(
                            ("saved-view", index),
                            theme,
                            Icon::Filter,
                            saved.name.clone(),
                            None,
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.query = saved.query.clone();
                            this.search_input.update(cx, |input, cx| {
                                input.set_text(saved.query.clone(), cx);
                            });
                            this.preset = saved.preset;
                            this.surface = Surface::Library;
                            this.refilter();
                            cx.notify();
                        })),
                    );
                }
            }
        }

        panel.child(div().mt_auto().pt(px(20.0)).flex_shrink_0().when(
            !self.settings.setup_complete,
            |d| {
                d.child(
                    btn_standard(
                        "collections-setup",
                        theme,
                        t!("common.continue_setup"),
                        Some(Icon::Settings),
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.open_setup(cx))),
                )
            },
        ))
    }

    pub(super) fn commit_new_collection(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let name = self.new_collection_input.read(cx).text().trim().to_string();
        if name.is_empty() {
            return;
        }
        if !self.known_tags.contains(&name) {
            self.known_tags.push(name.clone());
            self.known_tags.sort();
        }
        self.filters.tag = name;
        self.new_collection_input
            .update(cx, |input, cx| input.clear(window, cx));
        self.show_new_collection = false;
        self.surface = Surface::Library;
        self.refilter();
        cx.notify();
    }

    fn preset_row(
        &self,
        theme: &ThemeTokens,
        preset: Preset,
        icon: Icon,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let selected =
            self.preset == preset && self.filters.tag.is_empty() && self.filters.smart.is_none();
        panel_row(
            ("collection", preset as usize),
            theme,
            icon,
            preset.label(),
            Some(self.summary.preset_count(preset)),
            selected,
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.preset = preset;
            this.filters.leave_collection();
            this.refilter();
            cx.notify();
        }))
    }

    fn tag_row(
        &self,
        theme: &ThemeTokens,
        tag: &str,
        count: usize,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let owned = tag.to_owned();
        panel_row(
            SharedString::from(format!("collection-tag-{tag}")),
            theme,
            Icon::Collections,
            tag.to_owned(),
            Some(count),
            selected,
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            if this.filters.tag == owned {
                this.filters.tag.clear();
            } else {
                this.filters.leave_collection();
                this.filters.tag = owned.clone();
                this.preset = Preset::All;
            }
            this.refilter();
            cx.notify();
        }))
    }

    /// Compact game list shown beside the details page while the library is in list mode.
    pub(super) fn render_docked_games(
        &mut self,
        theme: &ThemeTokens,
        width: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let count = self.filtered.len();
        let mut quick = segmented(theme);
        for (preset, label) in [
            (Preset::All, t!("common.all")),
            (Preset::Installed, t!("common.installed")),
            (Preset::Favorites, t!("common.favorites")),
        ] {
            quick = quick.child(
                segment(
                    ("dock-preset", preset as usize),
                    theme,
                    label,
                    None,
                    self.preset == preset,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.preset = preset;
                    this.refilter();
                    cx.notify();
                })),
            );
        }

        let tokens = *theme;
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(px(width))
            .h_full()
            .pt(px(TITLEBAR_HEIGHT + 8.0))
            .px(px(10.0))
            .gap(SPACE_3)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .pl(SPACE_2)
                    .child(
                        div()
                            .text_size(TEXT_LG)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(t!("collections.count_games", count = count)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(SPACE_1)
                            .when(self.filters.is_active(), |d| {
                                d.child(
                                    btn_compact(
                                        "dock-reset",
                                        theme,
                                        t!("collections.reset_filters"),
                                        None,
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.filters.reset();
                                            this.refilter();
                                            cx.notify();
                                        },
                                    )),
                                )
                            })
                            .child(
                                btn_icon("dock-to-grid", theme, Icon::Grid, 30.0, false)
                                    .named(t!("reach.back_to_covers"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.set_library_view(true, cx)
                                    })),
                            ),
                    ),
            )
            .child(div().flex().child(quick))
            .child(
                uniform_list(
                    "docked-games",
                    count,
                    cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                        range
                            .filter_map(|row| this.docked_row(row, &tokens, cx))
                            .collect::<Vec<_>>()
                    }),
                )
                .track_scroll(&self.docked_games_scroll)
                .flex_1()
                .w_full(),
            )
    }

    fn docked_row(
        &mut self,
        row: usize,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let game = *self.filtered.get(row)?;
        let meta = self.card_meta.get(game)?.clone();
        let icon = self
            .images
            .get_or_request(meta.icon.as_deref(), &self.worker.thumbnails, 0);
        let selected = self.selected.as_deref() == Some(meta.id.as_str());
        let hover_bg = theme.glass;
        let id = meta.id.clone();
        Some(
            div()
                .id(("docked-game", row))
                .reach(Role::Button, meta.title.clone())
                .flex()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .h(px(42.0))
                .w_full()
                .px(SPACE_2)
                .rounded(RADIUS_SM)
                .cursor_pointer()
                .map(|d| {
                    if selected {
                        d.bg(theme.selection_bg)
                    } else {
                        d.hover(move |s| s.bg(hover_bg))
                    }
                })
                .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                    this.card_click(&id, event, cx);
                }))
                .child(match icon {
                    Some(image) => img(image)
                        .size(px(26.0))
                        .rounded(px(5.0))
                        .object_fit(ObjectFit::Cover)
                        .flex_shrink_0()
                        .into_any_element(),
                    None => div()
                        .size(px(26.0))
                        .rounded(px(5.0))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(title_tint(&meta.title))
                        .text_size(px(10.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui::white())
                        .child(meta.initials)
                        .into_any_element(),
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(TEXT_BASE)
                        .font_weight(if selected {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if meta.installed || selected {
                            theme.text
                        } else {
                            theme.text_muted
                        })
                        .child(meta.title),
                ),
        )
    }
}

fn panel_heading(theme: &ThemeTokens, label: &'static str) -> gpui::Div {
    div()
        .text_size(TEXT_BASE)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text)
        .child(label)
}

fn panel_row(
    id: impl Into<gpui::ElementId>,
    theme: &ThemeTokens,
    icon: Icon,
    label: impl Into<SharedString>,
    count: Option<usize>,
    selected: bool,
) -> gpui::Stateful<gpui::Div> {
    let hover_bg = theme.glass;
    let label = label.into();
    div()
        .id(id)
        .reach(Role::Button, label.clone())
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .gap(px(11.0))
        .w_full()
        .h(px(36.0))
        .px(SPACE_3)
        .rounded(RADIUS_SM)
        .cursor_pointer()
        .map(|d| {
            if selected {
                d.bg(theme.selection_bg)
            } else {
                d.hover(move |s| s.bg(hover_bg))
            }
        })
        .child(icon_svg(
            icon,
            15.0,
            if selected {
                theme.accent_text
            } else {
                theme.text_muted
            },
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(TEXT_BASE)
                .font_weight(if selected {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(theme.text)
                .child(label),
        )
        .when_some(count.filter(|&c| c > 0), |d, count| {
            d.child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(theme.text_muted)
                    .child(count.to_string()),
            )
        })
}
