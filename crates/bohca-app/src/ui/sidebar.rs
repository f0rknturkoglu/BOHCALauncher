use crate::{
    ui::{
        BohcaApp,
        assets::Icon,
        components::{accordion_header, btn_compact, btn_icon, btn_standard, icon_svg},
        state::{InstallFilter, Surface},
        theme::{
            RADIUS_MD, RADIUS_PILL, RADIUS_SM, SIDEBAR_WIDTH_COLLAPSED, SIDEBAR_WIDTH_EXPANDED,
            SPACE_1, SPACE_2, SPACE_3, TEXT_BASE, TEXT_MD, TEXT_SM, TEXT_XS, ThemeTokens,
        },
    },
    worker::Command,
};
use bohca_core::Preset;
use gpui::{
    Context, Focusable, FontWeight, ObjectFit, SharedString, div, img, prelude::*, px, uniform_list,
};

impl BohcaApp {
    pub(super) fn render_sidebar(
        &mut self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let collapsed = self.settings.sidebar_collapsed;
        let width = if collapsed {
            SIDEBAR_WIDTH_COLLAPSED
        } else {
            SIDEBAR_WIDTH_EXPANDED
        };

        let mut sidebar = div()
            .flex()
            .flex_col()
            .h_full()
            .w(px(width))
            .flex_shrink_0()
            .bg(theme.sidebar_bg)
            .border_r_1()
            .border_color(theme.border_subtle)
            .p(SPACE_2)
            .gap(SPACE_2);

        // Compact sidebar navigation header
        let toggle_btn = btn_icon(
            "sidebar-toggle",
            theme,
            if collapsed {
                Icon::Expand
            } else {
                Icon::Collapse
            },
            28.0,
            false,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.settings.sidebar_collapsed = !this.settings.sidebar_collapsed;
            this.send(Command::Settings(this.settings.clone()));
            cx.notify();
        }));

        let header = if collapsed {
            div()
                .flex()
                .items_center()
                .justify_center()
                .h(px(32.0))
                .child(toggle_btn)
        } else {
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .h(px(32.0))
                .px(SPACE_2)
                .child(
                    div()
                        .text_size(TEXT_XS)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_muted)
                        .child("NAVIGATION"),
                )
                .child(toggle_btn)
        };
        sidebar = sidebar.child(header);

        // Primary navigation items
        for &(target, label) in Surface::nav_items() {
            let selected = self.surface == target
                || (target == Surface::Library && self.surface == Surface::GameDetails);
            let fg = if selected {
                theme.accent_text
            } else {
                theme.text_muted
            };
            let bg = if selected {
                theme.selection_bg
            } else {
                gpui::hsla(0.0, 0.0, 0.0, 0.0)
            };
            let hover_bg = theme.widget_hover_weak_bg;

            let nav_item = div()
                .id(("nav", target as usize))
                .relative()
                .flex()
                .flex_row()
                .items_center()
                .gap(SPACE_3)
                .h(px(36.0))
                .px(if collapsed { px(0.0) } else { SPACE_3 })
                .when(collapsed, |d| d.justify_center())
                .rounded(RADIUS_MD)
                .bg(bg)
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if target == Surface::Library && this.surface == Surface::GameDetails {
                        this.close_game_details(cx);
                    } else {
                        this.surface = target;
                    }
                    cx.notify();
                }))
                .when(selected && !collapsed, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left(px(3.0))
                            .w(px(3.0))
                            .h(px(16.0))
                            .rounded(px(2.0))
                            .bg(theme.accent),
                    )
                })
                .child(icon_svg(Self::surface_icon(target), 16.0, fg))
                .when(!collapsed, |d| {
                    d.child(
                        div()
                            .text_size(TEXT_MD)
                            .font_weight(if selected {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(if selected { theme.text } else { fg })
                            .child(label),
                    )
                });
            sidebar = sidebar.child(nav_item);
        }

        if collapsed {
            return sidebar;
        }

        // Divider
        sidebar = sidebar.child(
            div()
                .w_full()
                .h(px(1.0))
                .bg(theme.border_subtle)
                .my(SPACE_1),
        );

        // Dual-mode game list when viewing GameDetails in List/Master-Detail mode
        if !self.settings.grid && self.surface == Surface::GameDetails {
            return sidebar.child(self.render_sidebar_games(theme, cx));
        }

        // Collections tree
        let mut collections = div()
            .id("sidebar-collections")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap(px(2.0))
            .pr(px(2.0));

        collections = collections
            .child(Self::sidebar_section_label(theme, "COLLECTIONS"))
            .child(self.sidebar_preset_row(theme, Preset::All, Icon::Library, cx))
            .child(self.sidebar_preset_row(theme, Preset::Installed, Icon::Installed, cx))
            .child(self.sidebar_preset_row(theme, Preset::Favorites, Icon::HeartFilled, cx))
            .child(self.sidebar_preset_row(theme, Preset::Recent, Icon::Clock, cx))
            .child(self.sidebar_preset_row(theme, Preset::Unplayed, Icon::Play, cx))
            .child(div().h(SPACE_2))
            .child(Self::sidebar_section_label(theme, "SMART PLAYLISTS"))
            .child(self.sidebar_preset_row(theme, Preset::ReadyToPlay, Icon::Play, cx))
            .child(self.sidebar_preset_row(theme, Preset::QuickBites, Icon::Clock, cx))
            .child(self.sidebar_preset_row(theme, Preset::EpicJourneys, Icon::Stats, cx))
            .child(div().h(SPACE_2));

        // MY COLLECTIONS header + "+ New" button
        collections = collections.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .px(SPACE_2)
                .py(px(2.0))
                .child(
                    div()
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_muted)
                        .child("MY COLLECTIONS"),
                )
                .child(
                    btn_compact(
                        "sidebar-new-collection-toggle",
                        theme,
                        if self.show_new_collection {
                            "Cancel"
                        } else {
                            "+ New"
                        },
                        None,
                        self.show_new_collection,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.show_new_collection = !this.show_new_collection;
                        if this.show_new_collection {
                            let h = this.new_collection_input.focus_handle(cx);
                            window.focus(&h, cx);
                        }
                        cx.notify();
                    })),
                ),
        );

        if self.show_new_collection {
            collections = collections.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_1)
                    .px(SPACE_1)
                    .py(SPACE_1)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(self.new_collection_input.clone()),
                    )
                    .child(
                        btn_compact("sidebar-add-collection", theme, "Add", None, false).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.commit_new_collection(window, cx);
                            }),
                        ),
                    ),
            );
        }

        for tag in self.known_tags.clone() {
            let count = self.summary.tag_count(&tag);
            let is_selected = self.filters.tag == tag && self.surface == Surface::Library;
            collections =
                collections.child(self.sidebar_tag_row(theme, &tag, count, is_selected, cx));
        }

        // More collections accordion
        collections = collections.child(div().h(SPACE_1)).child(
            accordion_header(
                "sidebar-more-collections",
                theme,
                "More collections",
                self.more_collections_open,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.more_collections_open = !this.more_collections_open;
                cx.notify();
            })),
        );

        if self.more_collections_open {
            for preset in Preset::ALL {
                if matches!(
                    preset,
                    Preset::All
                        | Preset::Installed
                        | Preset::Favorites
                        | Preset::Recent
                        | Preset::Unplayed
                        | Preset::ReadyToPlay
                        | Preset::QuickBites
                        | Preset::EpicJourneys
                ) {
                    continue;
                }
                collections =
                    collections.child(self.sidebar_preset_row(theme, preset, Icon::Library, cx));
            }
        }

        // Saved views accordion
        if !self.settings.saved_filters.is_empty() {
            collections = collections.child(
                accordion_header(
                    "sidebar-saved-views",
                    theme,
                    "Saved views",
                    self.saved_views_open,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.saved_views_open = !this.saved_views_open;
                    cx.notify();
                })),
            );

            if self.saved_views_open {
                for (idx, saved) in self.settings.saved_filters.clone().into_iter().enumerate() {
                    let hover_bg = theme.widget_hover_weak_bg;
                    collections = collections.child(
                        div()
                            .id(("saved-view", idx))
                            .flex()
                            .items_center()
                            .px(SPACE_3)
                            .h(px(30.0))
                            .rounded(RADIUS_SM)
                            .text_size(px(13.0))
                            .text_color(theme.text)
                            .cursor_pointer()
                            .hover(move |s| s.bg(hover_bg))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.query = saved.query.clone();
                                this.search_input.update(cx, |input, cx| {
                                    input.set_text(saved.query.clone(), cx);
                                });
                                this.preset = saved.preset;
                                this.surface = Surface::Library;
                                this.refilter();
                                cx.notify();
                            }))
                            .child(saved.name),
                    );
                }
            }
        }

        collections = collections
            .child(div().w_full().h(px(1.0)).bg(theme.border).my(SPACE_2))
            .child(
                btn_standard(
                    "sidebar-setup-cta",
                    theme,
                    if self.settings.setup_complete {
                        "Setup guide"
                    } else {
                        "Continue setup"
                    },
                    Some(Icon::Settings),
                    false,
                )
                .w_full()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.surface = Surface::Settings;
                    this.settings_section = 5;
                    cx.notify();
                })),
            );

        sidebar.child(collections)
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

    fn sidebar_section_label(theme: &ThemeTokens, label: &str) -> gpui::Div {
        div()
            .px(SPACE_2)
            .py(px(2.0))
            .text_size(px(11.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.text_muted)
            .child(label.to_string())
    }

    fn sidebar_preset_row(
        &self,
        theme: &ThemeTokens,
        preset: Preset,
        icon: Icon,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let count = self.summary.preset_count(preset);
        let selected = self.preset == preset
            && self.filters.tag.is_empty()
            && matches!(self.surface, Surface::Library | Surface::GameDetails);
        Self::sidebar_count_row(
            ("sidebar-preset", preset as usize),
            theme,
            icon,
            preset.label(),
            count,
            selected,
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.preset = preset;
            this.filters.tag.clear();
            this.surface = Surface::Library;
            this.refilter();
            cx.notify();
        }))
    }

    fn sidebar_tag_row(
        &self,
        theme: &ThemeTokens,
        tag: &str,
        count: usize,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let tag_owned = tag.to_string();
        Self::sidebar_count_row(
            SharedString::from(format!("sidebar-tag-{tag}")),
            theme,
            Icon::Collections,
            tag.to_string(),
            count,
            selected,
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            if this.filters.tag == tag_owned {
                this.filters.tag.clear();
            } else {
                this.filters.tag = tag_owned.clone();
                this.preset = Preset::All;
            }
            this.surface = Surface::Library;
            this.refilter();
            cx.notify();
        }))
    }

    fn sidebar_count_row(
        id: impl Into<gpui::ElementId>,
        theme: &ThemeTokens,
        icon: Icon,
        label: impl Into<SharedString>,
        count: usize,
        selected: bool,
    ) -> gpui::Stateful<gpui::Div> {
        let icon_color = if selected {
            theme.accent_text
        } else {
            theme.text_muted
        };
        let row_bg = if selected {
            theme.widget_weak_bg
        } else {
            gpui::hsla(0.0, 0.0, 0.0, 0.0)
        };
        let hover_bg = theme.widget_hover_weak_bg;
        let pill_bg = if selected {
            theme.selection_bg
        } else {
            theme.extreme_bg
        };

        div()
            .id(id)
            .relative()
            .flex()
            .flex_row()
            .items_center()
            .gap(SPACE_2)
            .w_full()
            .h(px(32.0))
            .pl(SPACE_3)
            .pr(SPACE_2)
            .rounded(RADIUS_SM)
            .bg(row_bg)
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg))
            .when(selected, |d| {
                d.child(
                    div()
                        .absolute()
                        .left(px(3.0))
                        .w(px(3.0))
                        .h(px(14.0))
                        .rounded(px(2.0))
                        .bg(theme.accent),
                )
            })
            .child(icon_svg(icon, 14.0, icon_color))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(TEXT_BASE)
                    .font_weight(if selected {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(if selected {
                        theme.text
                    } else {
                        theme.text_muted
                    })
                    .child(label.into()),
            )
            .child(
                div()
                    .px(px(7.0))
                    .py(px(1.5))
                    .rounded(RADIUS_PILL)
                    .bg(pill_bg)
                    .text_size(TEXT_XS)
                    .text_color(if selected {
                        theme.accent_text
                    } else {
                        theme.text_muted
                    })
                    .child(count.to_string()),
            )
    }

    fn render_sidebar_games(
        &mut self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let count = self.filtered.len();
        let theme_copy = *theme;

        let mut container = div().flex().flex_col().flex_1().min_h_0().gap(SPACE_2);

        // Header + return to Grid
        container = container.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .px(SPACE_1)
                .child(
                    div()
                        .text_size(px(13.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text)
                        .child(format!("Games · {count}")),
                )
                .child(
                    btn_icon("sidebar-to-grid", theme, Icon::Grid, 28.0, false).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.set_library_view(true, cx);
                        }),
                    ),
                ),
        );

        container = container.child(self.search_input.clone()).child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(4.0))
                .child(
                    btn_compact(
                        "sb-preset-all",
                        theme,
                        "All",
                        None,
                        self.preset == Preset::All,
                    )
                    .h(px(24.0))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.preset = Preset::All;
                        this.refilter();
                        cx.notify();
                    })),
                )
                .child(
                    btn_compact(
                        "sb-preset-inst",
                        theme,
                        "Installed",
                        None,
                        self.preset == Preset::Installed,
                    )
                    .h(px(24.0))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.preset = Preset::Installed;
                        this.refilter();
                        cx.notify();
                    })),
                )
                .child(
                    btn_compact(
                        "sb-preset-fav",
                        theme,
                        "Favs",
                        None,
                        self.preset == Preset::Favorites,
                    )
                    .h(px(24.0))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.preset = Preset::Favorites;
                        this.refilter();
                        cx.notify();
                    })),
                ),
        );

        container = container.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(SPACE_1)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(TEXT_SM)
                        .text_color(theme.text_muted)
                        .child(self.preset.label()),
                )
                .child(
                    btn_compact(
                        "sidebar-filter-toggle",
                        theme,
                        if self.filters.is_active() {
                            "Filters (Active)"
                        } else {
                            "Filters"
                        },
                        Some(Icon::Filter),
                        self.sidebar_filter_open,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.sidebar_filter_open = !this.sidebar_filter_open;
                        cx.notify();
                    })),
                ),
        );

        if self.sidebar_filter_open {
            container = container.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(SPACE_1)
                    .p(SPACE_2)
                    .rounded(RADIUS_MD)
                    .bg(theme.extreme_bg)
                    .border_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap(SPACE_1)
                            .child(
                                btn_compact(
                                    "sb-flt-inst",
                                    theme,
                                    "Installed",
                                    None,
                                    self.filters.installed == InstallFilter::Installed,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.filters.installed =
                                            if this.filters.installed == InstallFilter::Installed {
                                                InstallFilter::Any
                                            } else {
                                                InstallFilter::Installed
                                            };
                                        this.refilter();
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                btn_compact(
                                    "sb-flt-fav",
                                    theme,
                                    "Favorites",
                                    None,
                                    self.filters.favorite,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.filters.favorite = !this.filters.favorite;
                                        this.refilter();
                                        cx.notify();
                                    },
                                )),
                            )
                            .when(self.filters.is_active(), |d| {
                                d.child(
                                    btn_compact("sb-flt-reset", theme, "Reset", None, false)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.filters.reset();
                                            this.refilter();
                                            cx.notify();
                                        })),
                                )
                            }),
                    ),
            );
        }

        let scroll_handle = self.sidebar_games_scroll.clone();
        container.child(
            uniform_list(
                "sidebar-games-list",
                count,
                cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                    let mut rows = Vec::with_capacity(range.len());
                    for row_idx in range {
                        let Some(&game_idx) = this.filtered.get(row_idx) else {
                            continue;
                        };
                        let Some(meta) = this.card_meta.get(game_idx) else {
                            continue;
                        };
                        let id = meta.id.clone();
                        let title = meta.title.clone();
                        let icon_path = meta.icon.clone();
                        let thumb_img = this.images.get_or_request(
                            icon_path.as_deref(),
                            &this.worker.thumbnails,
                            0,
                        );
                        let is_selected = if this.tag_selection_mode {
                            this.tag_selection.contains(&id)
                        } else {
                            this.selected.as_deref() == Some(id.as_str())
                        };
                        let bg = if is_selected {
                            theme_copy.selection_bg
                        } else {
                            gpui::hsla(0.0, 0.0, 0.0, 0.0)
                        };
                        let hover_bg = theme_copy.widget_hover_weak_bg;

                        let icon_el = div()
                            .size(px(22.0))
                            .rounded(px(4.0))
                            .bg(theme_copy.extreme_bg)
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .justify_center()
                            .flex_shrink_0()
                            .child(if let Some(render_img) = thumb_img {
                                img(render_img)
                                    .size_full()
                                    .object_fit(ObjectFit::Cover)
                                    .into_any_element()
                            } else {
                                icon_svg(Icon::Library, 14.0, theme_copy.text_muted)
                                    .into_any_element()
                            });

                        rows.push(
                            div()
                                .id(("sb-game", row_idx))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(SPACE_2)
                                .h(px(36.0))
                                .px(SPACE_2)
                                .rounded(RADIUS_SM)
                                .bg(bg)
                                .cursor_pointer()
                                .hover(move |s| s.bg(hover_bg))
                                .on_click(cx.listener(
                                    move |this, event: &gpui::ClickEvent, _, cx| {
                                        if this.tag_selection_mode {
                                            if !this.tag_selection.remove(&id) {
                                                this.tag_selection.insert(id.clone());
                                            }
                                        } else if event.click_count() >= 2 {
                                            this.launch_game(&id);
                                        } else {
                                            this.open_game_details(id.clone(), cx);
                                        }
                                        cx.notify();
                                    },
                                ))
                                .child(icon_el)
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .text_size(px(13.5))
                                        .font_weight(if is_selected {
                                            FontWeight::SEMIBOLD
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .text_color(theme_copy.text)
                                        .child(title),
                                ),
                        );
                    }
                    rows
                }),
            )
            .track_scroll(&scroll_handle)
            .flex_1()
            .w_full(),
        )
    }
}
