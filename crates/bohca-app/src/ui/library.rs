use crate::{
    ui::{
        BohcaApp,
        assets::Icon,
        components::{
            accordion_header, btn_compact, btn_danger, btn_icon, btn_primary, btn_standard,
            checkbox, icon_svg, pill, provider_mark, surface_card, surface_elevated,
        },
        state::{CardDensity, InstallFilter, SortBy, Surface},
        theme::{
            RADIUS_CARD, RADIUS_MD, RADIUS_PILL, RADIUS_SM, SIDEBAR_WIDTH_COLLAPSED,
            SIDEBAR_WIDTH_EXPANDED, SPACE_1, SPACE_2, SPACE_3, SPACE_5, TEXT_BASE, TEXT_MD,
            TEXT_SM, TEXT_XL, TEXT_XS, ThemeTokens, rgba_u8,
        },
    },
    worker::Command,
};
use bohca_core::{ArtworkKind, Preset, Source};
use gpui::{
    Context, FontWeight, MouseButton, MouseDownEvent, ObjectFit, SharedString, Window, div, img,
    prelude::*, px, uniform_list,
};

const SOURCE_ORDER: [Source; 11] = [
    Source::Steam,
    Source::Epic,
    Source::Gog,
    Source::Amazon,
    Source::Xbox,
    Source::Ubisoft,
    Source::BattleNet,
    Source::Itch,
    Source::Ea,
    Source::Rockstar,
    Source::Manual,
];

impl BohcaApp {
    pub(super) fn set_library_view(&mut self, grid: bool, cx: &mut Context<Self>) {
        self.settings.grid = grid;
        self.surface = Surface::Library;
        self.send(Command::Settings(self.settings.clone()));
        cx.notify();
    }

    pub(super) fn render_library(
        &mut self,
        theme: &ThemeTokens,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let header_title: String = if !self.filters.tag.is_empty() {
            format!("Collection · {}", self.filters.tag)
        } else {
            self.preset.label().to_string()
        };
        let hidden_dups = self.hidden_duplicate_ids.len();

        let mut root = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .p(SPACE_5)
            .gap(SPACE_3)
            .overflow_hidden();

        // Decluttered Header Row
        root = root.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap(SPACE_3)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(SPACE_2)
                        .child(
                            div()
                                .text_size(TEXT_XL)
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme.text)
                                .child(header_title),
                        )
                        .child(pill(
                            format!("{} titles", self.filtered.len()),
                            theme.accent_text,
                            theme.selection_bg,
                        ))
                        .when(hidden_dups > 0, |d| {
                            d.child(pill(
                                format!("{hidden_dups} duplicates hidden"),
                                theme.text_muted,
                                theme.extreme_bg,
                            ))
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(SPACE_2)
                        .child(
                            btn_standard(
                                "lib-discover-sync",
                                theme,
                                "Discover & Sync",
                                Some(Icon::Refresh),
                                false,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                for src in [
                                    Source::Steam,
                                    Source::Epic,
                                    Source::Gog,
                                    Source::Amazon,
                                    Source::Ubisoft,
                                    Source::BattleNet,
                                    Source::Ea,
                                    Source::Rockstar,
                                ] {
                                    this.send(Command::Scan(src));
                                }
                                cx.notify();
                            })),
                        )
                        .child(
                            btn_standard(
                                "lib-add-game",
                                theme,
                                "Add game",
                                Some(Icon::Plus),
                                false,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.send(Command::PickExecutable(None));
                                cx.notify();
                            })),
                        ),
                ),
        );

        // Modern Unified Toolbar Row
        let search_pill = div()
            .flex()
            .flex_row()
            .items_center()
            .w(px(280.0))
            .max_w_full()
            .h(px(32.0))
            .px(SPACE_2)
            .gap(px(6.0))
            .rounded(RADIUS_MD)
            .bg(theme.extreme_bg)
            .border_1()
            .border_color(theme.border)
            .child(icon_svg(Icon::Search, 14.0, theme.text_muted))
            .child(div().flex_1().min_w_0().child(self.search_input.clone()))
            .when(!self.query.is_empty(), |d| {
                let hover_clear = theme.widget_hover_bg;
                d.child(
                    div()
                        .id("lib-clear-search")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(20.0))
                        .rounded(px(10.0))
                        .text_size(TEXT_SM)
                        .text_color(theme.text_muted)
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover_clear))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.query.clear();
                            this.search_input
                                .update(cx, |input, cx| input.clear(window, cx));
                            this.refilter();
                            cx.notify();
                        }))
                        .child(icon_svg(Icon::Close, 12.0, theme.text_muted)),
                )
            });

        let mut density_group = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(2.0))
            .p(px(2.0))
            .rounded(RADIUS_MD)
            .bg(theme.extreme_bg)
            .border_1()
            .border_color(theme.border_subtle);
        for density in [
            CardDensity::Compact,
            CardDensity::Standard,
            CardDensity::Large,
        ] {
            density_group = density_group.child(
                btn_compact(
                    ("lib-density", density as usize),
                    theme,
                    density.label(),
                    None,
                    self.card_density == density,
                )
                .h(px(26.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.card_density = density;
                    cx.notify();
                })),
            );
        }

        root = root.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .flex_wrap()
                .gap(SPACE_2)
                .child(search_pill)
                .child(
                    btn_standard(
                        "lib-toggle-filters",
                        theme,
                        if self.filters.is_active() {
                            "Filters (Active)"
                        } else {
                            "Filters"
                        },
                        Some(Icon::Filter),
                        self.library_filter_open || self.filters.is_active(),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.library_filter_open = !this.library_filter_open;
                        cx.notify();
                    })),
                )
                .child(
                    btn_standard(
                        "lib-sort-cycle",
                        theme,
                        format!("Sort: {}", self.sort_by.label()),
                        None,
                        self.sort_by != SortBy::Title,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        let idx = SortBy::ALL
                            .iter()
                            .position(|&s| s == this.sort_by)
                            .unwrap_or(0);
                        let next = SortBy::ALL[(idx + 1) % SortBy::ALL.len()];
                        this.sort_by = next;
                        this.sort_ascending = next == SortBy::Title || next == SortBy::ShortestHltb;
                        this.refilter();
                        cx.notify();
                    })),
                )
                .child(
                    btn_icon(
                        "lib-sort-dir",
                        theme,
                        if self.sort_ascending {
                            Icon::ArrowUp
                        } else {
                            Icon::ArrowDown
                        },
                        32.0,
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.sort_ascending = !this.sort_ascending;
                        this.refilter();
                        cx.notify();
                    })),
                )
                .child(
                    div()
                        .ml_auto()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(SPACE_2)
                        .when(self.settings.grid, |d| d.child(density_group))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(2.0))
                                .p(px(2.0))
                                .rounded(RADIUS_MD)
                                .bg(theme.extreme_bg)
                                .border_1()
                                .border_color(theme.border_subtle)
                                .child(
                                    btn_icon(
                                        "lib-view-grid",
                                        theme,
                                        Icon::Grid,
                                        26.0,
                                        self.settings.grid,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.set_library_view(true, cx);
                                        },
                                    )),
                                )
                                .child(
                                    btn_icon(
                                        "lib-view-list",
                                        theme,
                                        Icon::List,
                                        26.0,
                                        !self.settings.grid,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.set_library_view(false, cx);
                                        },
                                    )),
                                ),
                        ),
                ),
        );

        // Expandable Filter Drawer
        if self.library_filter_open {
            root = root.child(self.render_filter_panel(theme, cx));
        }

        // Empty / Loading / Grid / List content
        if !self.loaded {
            return root.child(
                div().flex_1().flex().items_center().justify_center().child(
                    surface_card(theme)
                        .items_center()
                        .gap(SPACE_2)
                        .child(icon_svg(Icon::Refresh, 24.0, theme.accent))
                        .child(
                            div()
                                .text_size(px(15.0))
                                .text_color(theme.text)
                                .child("Loading library…"),
                        ),
                ),
            );
        }

        if self.data.games.is_empty() {
            return root.child(
                div().flex_1().flex().items_center().justify_center().child(
                    surface_card(theme)
                        .w(px(460.0))
                        .items_center()
                        .gap(SPACE_3)
                        .child(
                            img(SharedString::from("brand/bohca-logo.svg"))
                                .size(px(56.0))
                                .object_fit(ObjectFit::Contain),
                        )
                        .child(
                            div()
                                .text_size(px(18.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                .child("Your library is empty"),
                        )
                        .child(
                            div()
                                .text_size(px(13.5))
                                .text_color(theme.text_muted)
                                .child("Add a Windows game executable or scan your local Steam, Epic, GOG, and Amazon installations."),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .gap(SPACE_2)
                                .child(
                                    btn_primary(
                                        "empty-add-exe",
                                        theme,
                                        "Choose a Windows executable",
                                        None,
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.send(Command::PickExecutable(None));
                                        cx.notify();
                                    })),
                                )
                                .child(
                                    btn_standard(
                                        "empty-scan-steam",
                                        theme,
                                        "Discover Steam games",
                                        Some(Icon::Refresh),
                                        false,
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.send(Command::Scan(Source::Steam));
                                        cx.notify();
                                    })),
                                ),
                        ),
                ),
            );
        }

        if self.filtered.is_empty() {
            return root.child(
                div().flex_1().flex().items_center().justify_center().child(
                    surface_card(theme)
                        .items_center()
                        .gap(SPACE_3)
                        .child(
                            div()
                                .text_size(px(16.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                .child("No games match this view."),
                        )
                        .child(
                            btn_standard(
                                "empty-reset-filters",
                                theme,
                                "Reset filters",
                                None,
                                false,
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    this.query.clear();
                                    this.search_input
                                        .update(cx, |input, cx| input.clear(window, cx));
                                    this.preset = Preset::All;
                                    this.filters.reset();
                                    this.refilter();
                                    cx.notify();
                                },
                            )),
                        ),
                ),
            );
        }

        if self.settings.grid {
            root.child(self.render_cover_grid(theme, window, cx))
        } else {
            root.child(self.render_list_rows(theme, cx))
        }
    }

    fn render_filter_panel(
        &mut self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut panel = surface_card(theme).gap(SPACE_2).p(SPACE_3);

        // Services chips
        let mut services_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(SPACE_1)
            .child(icon_svg(Icon::Filter, 14.0, theme.text_muted))
            .child(
                div()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .mr(SPACE_1)
                    .child("Services:"),
            )
            .child(
                btn_compact(
                    "flt-src-all",
                    theme,
                    "All",
                    None,
                    self.filters.source.is_none(),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.filters.source = None;
                    this.refilter();
                    cx.notify();
                })),
            );

        for source in SOURCE_ORDER {
            let selected = self.filters.source == Some(source);
            services_row = services_row.child(
                btn_compact(
                    ("flt-src", source as usize),
                    theme,
                    source.name(),
                    None,
                    selected,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.filters.source = if selected { None } else { Some(source) };
                    if matches!(
                        this.preset,
                        Preset::SteamOwned
                            | Preset::EpicOwned
                            | Preset::GogOwned
                            | Preset::AmazonOwned
                            | Preset::XboxOwned
                            | Preset::UbisoftLibrary
                            | Preset::BattleNetLibrary
                            | Preset::ItchOwned
                            | Preset::EaLibrary
                            | Preset::RockstarLibrary
                    ) {
                        this.preset = Preset::All;
                    }
                    this.refilter();
                    cx.notify();
                })),
            );
        }
        panel = panel.child(services_row);

        // Install, Rating, Favorites, Reset row
        let min_rating = self.filters.minimum_rating;
        let mut controls_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(SPACE_2);

        for install_opt in [
            InstallFilter::Any,
            InstallFilter::Installed,
            InstallFilter::NotInstalled,
        ] {
            let selected = self.filters.installed == install_opt;
            controls_row = controls_row.child(
                btn_compact(
                    ("flt-inst", install_opt.as_u8() as usize),
                    theme,
                    install_opt.label(),
                    None,
                    selected,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.filters.installed = install_opt;
                    this.refilter();
                    cx.notify();
                })),
            );
        }

        controls_row = controls_row
            .child(
                checkbox(
                    "flt-fav-only",
                    theme,
                    "Favorites only",
                    self.filters.favorite,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.filters.favorite = !this.filters.favorite;
                    this.refilter();
                    cx.notify();
                })),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_1)
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(theme.text_muted)
                            .child("My rating ≥"),
                    )
                    .child(
                        btn_compact("flt-rate-dec", theme, "−", None, false).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.filters.minimum_rating =
                                    this.filters.minimum_rating.saturating_sub(1);
                                this.refilter();
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        div()
                            .min_w(px(22.0))
                            .text_center()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(min_rating.to_string()),
                    )
                    .child(
                        btn_compact("flt-rate-inc", theme, "+", None, false).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.filters.minimum_rating =
                                    (this.filters.minimum_rating + 1).min(10);
                                this.refilter();
                                cx.notify();
                            },
                        )),
                    ),
            )
            .when(self.filters.is_active(), |d| {
                d.child(
                    btn_compact("flt-reset-all", theme, "Reset all", None, false).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.filters.reset();
                            this.refilter();
                            cx.notify();
                        }),
                    ),
                )
            });
        panel = panel.child(controls_row);

        // Tag chips when known_tags exist
        if !self.known_tags.is_empty() {
            let mut tags_row = div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(SPACE_1)
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(theme.text_muted)
                        .mr(SPACE_1)
                        .child("Tag:"),
                )
                .child(
                    btn_compact(
                        "flt-tag-all",
                        theme,
                        "All tags",
                        None,
                        self.filters.tag.is_empty(),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.filters.tag.clear();
                        this.refilter();
                        cx.notify();
                    })),
                );
            for tag in self.known_tags.clone() {
                let active = self.filters.tag == tag;
                let tag_clone = tag.clone();
                tags_row = tags_row.child(
                    btn_compact(
                        SharedString::from(format!("flt-tag-{tag}")),
                        theme,
                        tag,
                        None,
                        active,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if active {
                            this.filters.tag.clear();
                        } else {
                            this.filters.tag = tag_clone.clone();
                        }
                        this.refilter();
                        cx.notify();
                    })),
                );
            }
            panel = panel.child(tags_row);
        }

        // Tags management accordion (Bulk tag + Rename/remove)
        panel = panel.child(
            accordion_header(
                "flt-tags-accordion",
                theme,
                "Tags management",
                self.tags_accordion_open,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.tags_accordion_open = !this.tags_accordion_open;
                cx.notify();
            })),
        );

        if self.tags_accordion_open {
            let sel_count = self.tag_selection.len();
            let mut tag_mgmt = div()
                .flex()
                .flex_col()
                .gap(SPACE_2)
                .p(SPACE_2)
                .rounded(RADIUS_MD)
                .bg(theme.extreme_bg);

            tag_mgmt = tag_mgmt.child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(SPACE_2)
                    .child(
                        btn_standard(
                            "flt-tag-select-mode",
                            theme,
                            if self.tag_selection_mode {
                                "Finish selecting"
                            } else {
                                "Select games"
                            },
                            None,
                            self.tag_selection_mode,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.tag_selection_mode = !this.tag_selection_mode;
                            if !this.tag_selection_mode {
                                this.tag_selection.clear();
                            }
                            cx.notify();
                        })),
                    )
                    .child(div().w(px(200.0)).child(self.bulk_tag_input.clone()))
                    .child(
                        btn_standard(
                            "flt-apply-bulk-tag",
                            theme,
                            format!("Apply to {sel_count} selected games"),
                            None,
                            false,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            let tag = this.bulk_tag_input.read(cx).text().trim().to_string();
                            if !tag.is_empty() && !this.tag_selection.is_empty() {
                                let games: Vec<String> =
                                    this.tag_selection.iter().cloned().collect();
                                this.send(Command::TagView { games, tag });
                                this.bulk_tag_input
                                    .update(cx, |input, cx| input.clear(window, cx));
                                this.tag_selection.clear();
                                this.tag_selection_mode = false;
                                cx.notify();
                            }
                        })),
                    ),
            );

            if !self.known_tags.is_empty() {
                tag_mgmt = tag_mgmt.child(
                    accordion_header(
                        "flt-tag-rename-acc",
                        theme,
                        "Rename or remove a library tag",
                        self.tag_rename_open,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.tag_rename_open = !this.tag_rename_open;
                        if this.tag_old.is_empty()
                            && let Some(first) = this.known_tags.first()
                        {
                            this.tag_old = first.clone();
                        }
                        cx.notify();
                    })),
                );

                if self.tag_rename_open {
                    let mut picker = div().flex().flex_row().flex_wrap().gap(SPACE_1);
                    for tag in self.known_tags.clone() {
                        let active = self.tag_old == tag;
                        let tag_val = tag.clone();
                        picker = picker.child(
                            btn_compact(
                                SharedString::from(format!("rename-src-{tag}")),
                                theme,
                                tag,
                                None,
                                active,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.tag_old = tag_val.clone();
                                    this.tag_confirm = false;
                                    cx.notify();
                                },
                            )),
                        );
                    }
                    tag_mgmt = tag_mgmt.child(picker).child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap(SPACE_2)
                            .child(div().w(px(200.0)).child(self.tag_new_input.clone()))
                            .child(
                                btn_standard(
                                    "flt-tag-rename-btn",
                                    theme,
                                    "Rename / merge",
                                    None,
                                    false,
                                )
                                .on_click(cx.listener(
                                    |this, _, window, cx| {
                                        let new_name =
                                            this.tag_new_input.read(cx).text().trim().to_string();
                                        if !this.tag_old.is_empty() && !new_name.is_empty() {
                                            this.send(Command::RenameTag {
                                                old: this.tag_old.clone(),
                                                new: Some(new_name),
                                            });
                                            this.tag_new_input
                                                .update(cx, |input, cx| input.clear(window, cx));
                                            this.tag_confirm = false;
                                            cx.notify();
                                        }
                                    },
                                )),
                            )
                            .child(
                                checkbox(
                                    "flt-tag-confirm-rm",
                                    theme,
                                    "Confirm removal",
                                    self.tag_confirm,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.tag_confirm = !this.tag_confirm;
                                        cx.notify();
                                    },
                                )),
                            )
                            .when(self.tag_confirm && !self.tag_old.is_empty(), |d| {
                                d.child(
                                    btn_danger(
                                        "flt-tag-remove-btn",
                                        theme,
                                        "Remove from all games",
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.send(Command::RenameTag {
                                                old: this.tag_old.clone(),
                                                new: None,
                                            });
                                            this.tag_confirm = false;
                                            cx.notify();
                                        },
                                    )),
                                )
                            }),
                    );
                }
            }

            panel = panel.child(tag_mgmt);
        }

        panel
    }

    fn render_cover_grid(
        &mut self,
        theme: &ThemeTokens,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let viewport_w: f32 = window.viewport_size().width.into();
        let sidebar_w = if self.settings.sidebar_collapsed {
            SIDEBAR_WIDTH_COLLAPSED
        } else {
            SIDEBAR_WIDTH_EXPANDED
        };
        let avail_w = (viewport_w - sidebar_w - 48.0).max(200.0);
        let gap = 14.0_f32;
        let target_w = self.card_density.card_width();
        let cols = ((avail_w + gap) / (target_w + gap)).floor().max(1.0) as usize;
        self.last_grid_cols = cols;
        let card_w = ((avail_w - gap * (cols.saturating_sub(1) as f32)) / cols as f32).max(148.0);
        let cover_h = (card_w * 1.5).round();
        let footer_h = 56.0_f32;
        let card_h = cover_h + footer_h;

        let total_items = self.filtered.len();
        let row_count = total_items.div_ceil(cols);
        self.perf.visible_cards_max = self.perf.visible_cards_max.max(cols * 3);

        let theme_copy = *theme;
        let scroll_handle = self.library_grid_scroll.clone();
        let filter_source = self.filters.source;

        uniform_list(
            "library-grid",
            row_count,
            cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                this.scroll_direction_down = range.start >= this.last_scroll_row;
                this.last_scroll_row = range.start;

                // Directional prefetch: 2 rows ahead, 1 row behind
                let prefetch_rows: Vec<usize> = if this.scroll_direction_down {
                    (range.end..range.end.saturating_add(2).min(row_count))
                        .chain(range.start.saturating_sub(1)..range.start)
                        .collect()
                } else {
                    (range.start.saturating_sub(2)..range.start)
                        .chain(range.end..range.end.saturating_add(1).min(row_count))
                        .collect()
                };
                for prow in prefetch_rows {
                    let start = prow * cols;
                    let end = (start + cols).min(this.filtered.len());
                    for idx in start..end {
                        if let Some(&game_idx) = this.filtered.get(idx)
                            && let Some(meta) = this.card_meta.get(game_idx)
                        {
                            let _ = this.images.get_or_request(
                                meta.thumbnail.as_deref(),
                                &this.worker.thumbnails,
                                1,
                            );
                        }
                    }
                }

                let mut row_elements = Vec::with_capacity(range.len());
                for row_idx in range {
                    let start = row_idx * cols;
                    let end = (start + cols).min(this.filtered.len());

                    let mut row_div = div().flex().flex_row().w_full().gap(px(gap)).pb(px(gap));

                    for filtered_pos in start..end {
                        let Some(&game_idx) = this.filtered.get(filtered_pos) else {
                            continue;
                        };
                        let Some(meta) = this.card_meta.get(game_idx).cloned() else {
                            continue;
                        };
                        let cover_img = this.images.get_or_request(
                            meta.thumbnail.as_deref(),
                            &this.worker.thumbnails,
                            0,
                        );
                        let is_gamepad_focused =
                            this.gamepad_active && this.gamepad_focus_index == Some(filtered_pos);
                        let is_tag_selected =
                            this.tag_selection_mode && this.tag_selection.contains(&meta.id);
                        let installed = meta.installed_for(filter_source);
                        let launchable = installed && meta.launchable;
                        let card_id = meta.id.clone();
                        let launch_id = meta.id.clone();
                        let fav_id = meta.id.clone();
                        let ctx_id = meta.id.clone();
                        let was_fav = meta.favorite;
                        let group_name: SharedString = format!("card-grp-{filtered_pos}").into();

                        let border_color = if is_gamepad_focused || is_tag_selected {
                            theme_copy.accent
                        } else {
                            theme_copy.border_subtle
                        };
                        let hover_border = theme_copy.border_hover;
                        let hover_bg = theme_copy.widget_weak_bg;

                        let cover_el = if let Some(render_img) = cover_img {
                            img(render_img)
                                .size_full()
                                .object_fit(ObjectFit::Cover)
                                .when(!installed, |el| el.opacity(0.84))
                                .into_any_element()
                        } else {
                            div()
                                .size_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(theme_copy.extreme_bg)
                                .text_size(px(28.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme_copy.text_muted)
                                .child(meta.initials.clone())
                                .into_any_element()
                        };

                        let mut store_row = div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(4.0))
                            .min_w_0();
                        for (src, _) in meta.source_marks.iter().take(4) {
                            store_row =
                                store_row.child(provider_mark(*src, 14.0, theme_copy.text_muted));
                        }
                        if meta.source_marks.len() > 4 {
                            store_row = store_row.child(
                                div()
                                    .px(px(4.0))
                                    .rounded(RADIUS_PILL)
                                    .bg(theme_copy.extreme_bg)
                                    .text_size(px(10.0))
                                    .text_color(theme_copy.text_muted)
                                    .child(format!("+{}", meta.source_marks.len() - 4)),
                            );
                        }

                        let playtime_label = if meta.playtime_minutes >= 60 {
                            format!("{}h", meta.playtime_minutes / 60)
                        } else if meta.playtime_minutes > 0 {
                            format!("{}m", meta.playtime_minutes)
                        } else if installed {
                            "Ready".to_owned()
                        } else {
                            String::new()
                        };

                        let status_chip = div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(4.0))
                            .when(installed, |d| {
                                d.child(
                                    div()
                                        .size(px(6.0))
                                        .rounded(px(3.0))
                                        .bg(theme_copy.installed_green),
                                )
                            })
                            .when(!playtime_label.is_empty(), |d| {
                                d.child(
                                    div()
                                        .text_size(TEXT_XS)
                                        .text_color(if installed {
                                            theme_copy.text_muted
                                        } else {
                                            theme_copy.text_muted.opacity(0.8)
                                        })
                                        .child(playtime_label),
                                )
                            });

                        let card = div()
                            .id(("game-card", filtered_pos))
                            .group(group_name.clone())
                            .flex()
                            .flex_col()
                            .w(px(card_w))
                            .h(px(card_h))
                            .rounded(RADIUS_CARD)
                            .overflow_hidden()
                            .bg(theme_copy.faint_bg)
                            .border_1()
                            .border_color(border_color)
                            .when(is_gamepad_focused, |d| d.shadow_lg())
                            .cursor_pointer()
                            .hover(move |s| s.bg(hover_bg).border_color(hover_border).shadow_md())
                            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                                this.context_menu = None;
                                if this.tag_selection_mode {
                                    if !this.tag_selection.remove(&card_id) {
                                        this.tag_selection.insert(card_id.clone());
                                    }
                                } else if event.click_count() >= 2 {
                                    this.launch_game(&card_id);
                                } else {
                                    this.open_game_details(card_id.clone(), cx);
                                }
                                cx.notify();
                            }))
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, event: &MouseDownEvent, _window, cx| {
                                    this.context_menu = Some((ctx_id.clone(), event.position));
                                    cx.notify();
                                }),
                            )
                            .child(
                                div()
                                    .relative()
                                    .w_full()
                                    .h(px(cover_h))
                                    .overflow_hidden()
                                    .bg(theme_copy.extreme_bg)
                                    .child(cover_el)
                                    .child(
                                        div()
                                            .id(("card-fav", filtered_pos))
                                            .absolute()
                                            .top(SPACE_2)
                                            .right(SPACE_2)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .size(px(28.0))
                                            .rounded(px(14.0))
                                            .bg(rgba_u8(12, 16, 22, 175))
                                            .opacity(if was_fav { 1.0 } else { 0.0 })
                                            .group_hover(group_name.clone(), |s| s.opacity(1.0))
                                            .cursor_pointer()
                                            .hover(|s| s.bg(rgba_u8(12, 16, 22, 225)))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.toggle_favorite(&fav_id, was_fav);
                                                cx.notify();
                                            }))
                                            .child(icon_svg(
                                                if was_fav {
                                                    Icon::HeartFilled
                                                } else {
                                                    Icon::Heart
                                                },
                                                14.0,
                                                if was_fav {
                                                    theme_copy.heart_pink
                                                } else {
                                                    rgba_u8(245, 247, 250, 230)
                                                },
                                            )),
                                    )
                                    .when(launchable && !this.tag_selection_mode, |d| {
                                        let hover_accent = theme_copy.accent_hover;
                                        d.child(
                                            div()
                                                .id(("card-play", filtered_pos))
                                                .absolute()
                                                .bottom(SPACE_2)
                                                .right(SPACE_2)
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .size(px(36.0))
                                                .rounded(px(18.0))
                                                .bg(theme_copy.accent)
                                                .shadow_lg()
                                                .opacity(0.0)
                                                .group_hover(group_name.clone(), |s| s.opacity(1.0))
                                                .hover(move |s| s.bg(hover_accent))
                                                .cursor_pointer()
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    this.launch_game(&launch_id);
                                                    cx.notify();
                                                }))
                                                .child(icon_svg(
                                                    Icon::Play,
                                                    16.0,
                                                    theme_copy.accent_contrast,
                                                )),
                                        )
                                    })
                                    .when(this.tag_selection_mode, |d| {
                                        d.child(
                                            div()
                                                .absolute()
                                                .top(SPACE_2)
                                                .left(SPACE_2)
                                                .size(px(22.0))
                                                .rounded(px(6.0))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .bg(if is_tag_selected {
                                                    theme_copy.accent
                                                } else {
                                                    rgba_u8(0, 0, 0, 170)
                                                })
                                                .border_1()
                                                .border_color(if is_tag_selected {
                                                    theme_copy.accent
                                                } else {
                                                    rgba_u8(255, 255, 255, 140)
                                                })
                                                .when(is_tag_selected, |b| {
                                                    b.child(icon_svg(
                                                        Icon::Check,
                                                        12.0,
                                                        theme_copy.accent_contrast,
                                                    ))
                                                }),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .justify_between()
                                    .px(SPACE_3)
                                    .py(SPACE_2)
                                    .min_w_0()
                                    .child(
                                        div()
                                            .w_full()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .text_size(TEXT_BASE)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme_copy.text)
                                            .child(meta.title),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .justify_between()
                                            .gap(SPACE_2)
                                            .child(store_row)
                                            .child(status_chip),
                                    ),
                            );

                        row_div = row_div.child(card);
                    }
                    row_elements.push(row_div);
                }
                row_elements
            }),
        )
        .track_scroll(&scroll_handle)
        .flex_1()
        .w_full()
    }

    fn render_list_rows(
        &mut self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let count = self.filtered.len();
        let theme_copy = *theme;
        let filter_source = self.filters.source;

        uniform_list(
            "library-list",
            count,
            cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                let mut rows = Vec::with_capacity(range.len());
                for row_idx in range {
                    let Some(&game_idx) = this.filtered.get(row_idx) else {
                        continue;
                    };
                    let Some(meta) = this.card_meta.get(game_idx).cloned() else {
                        continue;
                    };
                    let thumb = this.images.get_or_request(
                        meta.thumbnail.as_deref(),
                        &this.worker.thumbnails,
                        0,
                    );
                    let id = meta.id.clone();
                    let launch_id = meta.id.clone();
                    let fav_id = meta.id.clone();
                    let ctx_id = meta.id.clone();
                    let was_fav = meta.favorite;
                    let installed = meta.installed_for(filter_source);
                    let launchable = installed && meta.launchable;
                    let row_bg = if row_idx % 2 == 0 {
                        theme_copy.faint_bg
                    } else {
                        theme_copy.panel_fill
                    };
                    let hover_bg = theme_copy.widget_hover_weak_bg;

                    let thumb_el = if let Some(img_handle) = thumb {
                        img(img_handle)
                            .w(px(30.0))
                            .h(px(42.0))
                            .rounded(px(4.0))
                            .object_fit(ObjectFit::Cover)
                            .flex_shrink_0()
                            .into_any_element()
                    } else {
                        div()
                            .w(px(30.0))
                            .h(px(42.0))
                            .rounded(px(4.0))
                            .bg(theme_copy.extreme_bg)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(TEXT_XS)
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme_copy.text_muted)
                            .child(meta.initials.clone())
                            .into_any_element()
                    };

                    let mut stores = div().flex().flex_row().items_center().gap(px(4.0));
                    for (src, _) in meta.source_marks.iter().take(4) {
                        stores = stores.child(provider_mark(*src, 14.0, theme_copy.text_muted));
                    }

                    let playtime_str = if meta.playtime_minutes >= 60 {
                        format!(
                            "{}h {}m",
                            meta.playtime_minutes / 60,
                            meta.playtime_minutes % 60
                        )
                    } else if meta.playtime_minutes > 0 {
                        format!("{}m", meta.playtime_minutes)
                    } else {
                        "—".to_owned()
                    };

                    rows.push(
                        div()
                            .id(("lib-list-row", row_idx))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .w_full()
                            .h(px(56.0))
                            .px(SPACE_3)
                            .gap(SPACE_3)
                            .rounded(RADIUS_MD)
                            .bg(row_bg)
                            .cursor_pointer()
                            .hover(move |s| s.bg(hover_bg))
                            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                                if event.click_count() >= 2 {
                                    this.launch_game(&id);
                                } else {
                                    this.open_game_details(id.clone(), cx);
                                }
                            }))
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, event: &MouseDownEvent, _window, cx| {
                                    this.context_menu = Some((ctx_id.clone(), event.position));
                                    cx.notify();
                                }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(SPACE_3)
                                    .min_w_0()
                                    .flex_1()
                                    .child(thumb_el)
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .overflow_hidden()
                                                    .whitespace_nowrap()
                                                    .text_ellipsis()
                                                    .text_size(TEXT_MD)
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(theme_copy.text)
                                                    .child(meta.title),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .gap(SPACE_2)
                                                    .child(stores)
                                                    .child(
                                                        div()
                                                            .text_size(TEXT_SM)
                                                            .text_color(if installed {
                                                                theme_copy.installed_green
                                                            } else {
                                                                theme_copy.text_muted
                                                            })
                                                            .child(if installed {
                                                                "Installed"
                                                            } else {
                                                                "Library"
                                                            }),
                                                    ),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(SPACE_2)
                                    .flex_shrink_0()
                                    .child(
                                        div()
                                            .text_size(TEXT_SM)
                                            .text_color(theme_copy.text_muted)
                                            .child(playtime_str),
                                    )
                                    .when(launchable, |d| {
                                        d.child(
                                            btn_compact(
                                                ("list-play", row_idx),
                                                &theme_copy,
                                                "Play",
                                                Some(Icon::Play),
                                                false,
                                            )
                                            .on_click(
                                                cx.listener(move |this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    this.launch_game(&launch_id);
                                                    cx.notify();
                                                }),
                                            ),
                                        )
                                    })
                                    .child(
                                        btn_icon(
                                            ("list-fav", row_idx),
                                            &theme_copy,
                                            if was_fav {
                                                Icon::HeartFilled
                                            } else {
                                                Icon::Heart
                                            },
                                            28.0,
                                            was_fav,
                                        )
                                        .on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.toggle_favorite(&fav_id, was_fav);
                                                cx.notify();
                                            }),
                                        ),
                                    ),
                            ),
                    );
                }
                rows
            }),
        )
        .flex_1()
        .w_full()
    }

    pub(super) fn render_context_menu(
        &self,
        theme: &ThemeTokens,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        let (game_id, pos) = self.context_menu.clone()?;
        let game = self.data.games.iter().find(|g| g.id == game_id)?;
        let can_launch = self.preferred_ready(game);
        let is_fav = game.favorite;
        let hover_bg = theme.widget_hover_bg;

        let vp = window.viewport_size();
        let vw: f32 = vp.width.into();
        let vh: f32 = vp.height.into();
        let px_x: f32 = pos.x.into();
        let px_y: f32 = pos.y.into();
        let clamped_x = px_x.clamp(8.0, (vw - 224.0).max(8.0));
        let clamped_y = px_y.clamp(8.0, (vh - 180.0).max(8.0));

        let item = |id: &'static str, label: &'static str, icon: Icon| {
            div()
                .id(id)
                .flex()
                .flex_row()
                .items_center()
                .gap(SPACE_2)
                .w_full()
                .h(px(32.0))
                .px(SPACE_2)
                .rounded(RADIUS_SM)
                .text_size(TEXT_BASE)
                .text_color(theme.text)
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .child(icon_svg(icon, 14.0, theme.text_muted))
                .child(label)
        };

        let gid_open = game_id.clone();
        let gid_launch = game_id.clone();
        let gid_fav = game_id.clone();
        let gid_art = game_id.clone();

        Some(
            div()
                .id("context-menu-overlay")
                .absolute()
                .inset_0()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.context_menu = None;
                        cx.notify();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, _, _, cx| {
                        this.context_menu = None;
                        cx.notify();
                    }),
                )
                .child(
                    surface_elevated(theme)
                        .id("context-menu-box")
                        .absolute()
                        .left(px(clamped_x))
                        .top(px(clamped_y))
                        .w(px(214.0))
                        .p(SPACE_1)
                        .gap(px(2.0))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            item("ctx-open", "Open details", Icon::Info).on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.context_menu = None;
                                    this.open_game_details(gid_open.clone(), cx);
                                },
                            )),
                        )
                        .when(can_launch, |d| {
                            d.child(
                                item("ctx-launch", "Launch preferred copy", Icon::Play).on_click(
                                    cx.listener(move |this, _, _, cx| {
                                        this.context_menu = None;
                                        this.launch_game(&gid_launch);
                                        cx.notify();
                                    }),
                                ),
                            )
                        })
                        .child(
                            item(
                                "ctx-fav",
                                if is_fav {
                                    "Remove favorite"
                                } else {
                                    "Favorite"
                                },
                                if is_fav {
                                    Icon::HeartFilled
                                } else {
                                    Icon::Heart
                                },
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.context_menu = None;
                                    this.toggle_favorite(&gid_fav, is_fav);
                                    cx.notify();
                                },
                            )),
                        )
                        .child(
                            item("ctx-artwork", "Search artwork", Icon::Search).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.context_menu = None;
                                    this.send(Command::Search {
                                        game: gid_art.clone(),
                                        provider: "steamgriddb".into(),
                                        kind: ArtworkKind::Grid,
                                    });
                                    cx.notify();
                                }),
                            ),
                        ),
                ),
        )
    }
}
