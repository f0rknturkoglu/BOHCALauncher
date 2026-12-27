use crate::{
    ui::{
        BohcaApp,
        assets::Icon,
        cards::{COVER_CAPTION_HEIGHT, CoverSlot, format_playtime, title_tint},
        collections::COLLECTIONS_WIDTH,
        components::{
            accordion_header, btn_compact, btn_danger, btn_icon, btn_primary, btn_standard,
            checkbox, icon_svg, page_header, provider_mark, segment, segmented, spinner,
            surface_card, surface_elevated, tip,
        },
        home::grid_metrics,
        state::{CardDensity, InstallFilter, SortBy, Surface},
        theme::{
            GUTTER, RADIUS_MD, RADIUS_SM, SPACE_1, SPACE_2, SPACE_3, SPACE_4, TEXT_BASE, TEXT_LG,
            TEXT_MD, TEXT_SM, TEXT_XS, TITLEBAR_HEIGHT, ThemeTokens,
        },
    },
    worker::Command,
};
use bohca_core::{ArtworkKind, Preset, Source};
use gpui::{
    AnyElement, Context, FontWeight, MouseButton, MouseDownEvent, ObjectFit, SharedString, Window,
    deferred, div, img, prelude::*, px, uniform_list,
};

const GRID_GAP: f32 = 20.0;
/// Below this width the collections panel is opened on demand instead of docked.
const DOCKED_COLLECTIONS_MIN: f32 = 1120.0;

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
        if self.surface == Surface::GameDetails {
            self.close_game_details(cx);
        }
        self.surface = Surface::Library;
        self.send(Command::Settings(self.settings.clone()));
        cx.notify();
    }

    fn reset_library_view(&mut self, cx: &mut Context<Self>) {
        self.open_preset(Preset::All, cx);
    }

    fn sync_all_stores(&mut self, cx: &mut Context<Self>) {
        for source in [
            Source::Steam,
            Source::Epic,
            Source::Gog,
            Source::Amazon,
            Source::Ubisoft,
            Source::BattleNet,
            Source::Ea,
            Source::Rockstar,
        ] {
            self.send(Command::Scan(source));
        }
        cx.notify();
    }

    pub(super) fn render_library(
        &mut self,
        theme: &ThemeTokens,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let viewport_w: f32 = window.viewport_size().width.into();
        let docked = viewport_w >= DOCKED_COLLECTIONS_MIN;
        let show_collections = docked || self.collections_open;
        let panel_w = if show_collections {
            COLLECTIONS_WIDTH
        } else {
            0.0
        };
        let left = if show_collections { 14.0 } else { GUTTER };
        let avail = (viewport_w - self.rail_width() - panel_w - left - GUTTER).max(220.0);

        let title: String = if self.filters.tag.is_empty() {
            self.preset.label().into()
        } else {
            self.filters.tag.clone()
        };
        let hidden = self.hidden_duplicate_ids.len();
        let mut subtitle = format!("{} games", self.filtered.len());
        if hidden > 0 {
            subtitle.push_str(&format!(", {hidden} duplicates hidden"));
        }
        if !self.query.is_empty() {
            subtitle.push_str(&format!(" matching \u{201c}{}\u{201d}", self.query));
        }

        let header = page_header(theme, title, subtitle).child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(SPACE_2)
                .child(
                    btn_standard("lib-sync", theme, "Sync stores", Some(Icon::Refresh), false)
                        .on_click(cx.listener(|this, _, _, cx| this.sync_all_stores(cx))),
                )
                .child(
                    btn_standard("lib-add-game", theme, "Add game", Some(Icon::Plus), false)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.send(Command::PickExecutable(None));
                            cx.notify();
                        })),
                ),
        );

        let content: AnyElement = if !self.loaded || self.data.games.is_empty() {
            centered(self.render_library_placeholder(theme, cx))
        } else if self.filtered.is_empty() {
            centered(self.render_no_matches(theme, cx))
        } else if self.settings.grid {
            self.render_cover_grid(theme, avail, cx).into_any_element()
        } else {
            self.render_list_rows(theme, cx).into_any_element()
        };
        let toolbar = self.render_library_toolbar(theme, docked, cx);
        let filters = self
            .library_filter_open
            .then(|| self.render_filter_panel(theme, cx).into_any_element());
        let collections =
            show_collections.then(|| self.render_collections(theme, cx).into_any_element());

        div()
            .flex()
            .flex_row()
            .size_full()
            .pl(px(self.rail_width()))
            .children(collections)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .pt(px(TITLEBAR_HEIGHT + 12.0))
                    .pl(px(left))
                    .pr(px(GUTTER))
                    .gap(px(18.0))
                    .child(header)
                    .child(toolbar)
                    .children(filters)
                    .child(content),
            )
    }

    fn render_library_toolbar(
        &mut self,
        theme: &ThemeTokens,
        docked_collections: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        // One-tap store switch for the stores that actually hold games.
        let mut stores = segmented(theme).child(
            segment(
                "lib-store-all",
                theme,
                "All stores",
                None,
                self.filters.source.is_none(),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.filters.source = None;
                this.refilter();
                cx.notify();
            })),
        );
        let owned: Vec<Source> = self
            .summary
            .stats
            .store_counts
            .iter()
            .filter(|(_, total, _)| *total > 0)
            .map(|(source, _, _)| *source)
            .take(6)
            .collect();
        for source in &owned {
            let source = *source;
            let selected = self.filters.source == Some(source);
            stores = stores.child(
                segment(("lib-store", source as usize), theme, "", None, selected)
                    .tooltip(tip(source.name()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.filters.source = (!selected).then_some(source);
                        this.refilter();
                        cx.notify();
                    }))
                    .child(provider_mark(source, 17.0, theme.text_muted)),
            );
        }

        let mut density = segmented(theme);
        for (option, letter) in [
            (CardDensity::Compact, "S"),
            (CardDensity::Standard, "M"),
            (CardDensity::Large, "L"),
        ] {
            density = density.child(
                segment(
                    ("lib-density", option as usize),
                    theme,
                    letter,
                    None,
                    self.card_density == option,
                )
                .tooltip(tip(format!("{} covers", option.label())))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.card_density = option;
                    cx.notify();
                })),
            );
        }

        let grid = self.settings.grid;
        let view = segmented(theme)
            .child(
                segment("lib-view-grid", theme, "", Some(Icon::Grid), grid)
                    .tooltip(tip("Covers"))
                    .on_click(cx.listener(|this, _, _, cx| this.set_library_view(true, cx))),
            )
            .child(
                segment("lib-view-list", theme, "", Some(Icon::List), !grid)
                    .tooltip(tip("List"))
                    .on_click(cx.listener(|this, _, _, cx| this.set_library_view(false, cx))),
            );

        let filtering = self.filters.is_active();
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .flex_shrink_0()
            .items_center()
            .gap(SPACE_2)
            .when(!docked_collections, |d| {
                d.child(
                    btn_standard(
                        "lib-collections",
                        theme,
                        "Collections",
                        Some(Icon::Collections),
                        self.collections_open,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.collections_open = !this.collections_open;
                        cx.notify();
                    })),
                )
            })
            .when(owned.len() > 1, |d| d.child(stores))
            .child(
                btn_standard(
                    "lib-filters",
                    theme,
                    "Filters",
                    Some(Icon::Filter),
                    self.library_filter_open || filtering,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.library_filter_open = !this.library_filter_open;
                    cx.notify();
                })),
            )
            .when(filtering, |d| {
                d.child(
                    btn_standard("lib-reset", theme, "Reset", Some(Icon::Close), false).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.filters.reset();
                            this.refilter();
                            cx.notify();
                        }),
                    ),
                )
            })
            .child(
                div()
                    .ml_auto()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_2)
                    .child(self.render_sort_menu(theme, cx))
                    .when(grid, |d| d.child(density))
                    .child(view),
            )
    }

    fn render_sort_menu(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> impl IntoElement {
        let hover_bg = theme.glass_hover;
        let menu = self.sort_menu_open.then(|| {
            let mut list = surface_elevated(theme)
                .id("sort-menu")
                .occlude()
                .absolute()
                .top(px(42.0))
                .right_0()
                .w(px(220.0))
                .p(px(6.0))
                .gap(px(2.0))
                .rounded(px(16.0))
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.sort_menu_open = false;
                    cx.notify();
                }));
            for (index, option) in SortBy::ALL.into_iter().enumerate() {
                let selected = self.sort_by == option;
                list = list.child(
                    div()
                        .id(("sort-option", index))
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .h(px(36.0))
                        .px(SPACE_3)
                        .rounded(RADIUS_SM)
                        .text_size(TEXT_BASE)
                        .text_color(theme.text)
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover_bg))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.sort_by = option;
                            this.sort_ascending =
                                matches!(option, SortBy::Title | SortBy::ShortestHltb);
                            this.sort_menu_open = false;
                            this.refilter();
                            cx.notify();
                        }))
                        .child(option.label())
                        .when(selected, |d| {
                            d.child(icon_svg(Icon::Check, 14.0, theme.accent_text))
                        }),
                );
            }
            deferred(list).with_priority(1)
        });

        div()
            .relative()
            .flex()
            .flex_row()
            .items_center()
            .gap(SPACE_1)
            .child(
                btn_standard(
                    "lib-sort",
                    theme,
                    self.sort_by.label(),
                    Some(Icon::Sort),
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.sort_menu_open = !this.sort_menu_open;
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
                    36.0,
                    false,
                )
                .tooltip(tip("Reverse order"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.sort_ascending = !this.sort_ascending;
                    this.refilter();
                    cx.notify();
                })),
            )
            .children(menu)
    }

    /// Loading and first-run states, shared by the home stage and the library.
    pub(super) fn render_library_placeholder(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if !self.loaded {
            return div()
                .flex()
                .flex_col()
                .items_center()
                .gap(SPACE_4)
                .child(spinner("library-loading", 26.0, theme.accent_text))
                .child(
                    div()
                        .text_size(TEXT_MD)
                        .text_color(theme.text_muted)
                        .child("Opening your library…"),
                )
                .into_any_element();
        }
        div()
            .flex()
            .flex_col()
            .items_center()
            .max_w(px(520.0))
            .gap(SPACE_4)
            .child(
                img(SharedString::from("brand/bohca-logo.svg"))
                    .size(px(72.0))
                    .object_fit(ObjectFit::Contain),
            )
            .child(crate::ui::components::display_text(
                32.0,
                theme.text,
                "Bring your games together",
            ))
            .child(
                div()
                    .text_center()
                    .text_size(px(15.0))
                    .line_height(px(23.0))
                    .text_color(theme.text_muted)
                    .child("Connect a store or add a game yourself. Everything you own shows up here, in one place."),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(SPACE_2)
                    .pt(SPACE_2)
                    .child(
                        btn_primary("empty-setup", theme, "Connect your stores", None)
                            .on_click(cx.listener(|this, _, _, cx| this.open_setup(cx))),
                    )
                    .child(
                        btn_standard(
                            "empty-scan",
                            theme,
                            "Find Steam games",
                            Some(Icon::Refresh),
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.send(Command::Scan(Source::Steam));
                            cx.notify();
                        })),
                    )
                    .child(
                        btn_standard("empty-add", theme, "Add a game", Some(Icon::Plus), false)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.send(Command::PickExecutable(None));
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }

    fn render_no_matches(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(SPACE_3)
            .child(icon_svg(Icon::Search, 28.0, theme.text_muted))
            .child(
                div()
                    .text_size(TEXT_LG)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child("No games match"),
            )
            .child(
                btn_standard("empty-reset", theme, "Show all games", None, false)
                    .on_click(cx.listener(|this, _, _, cx| this.reset_library_view(cx))),
            )
            .into_any_element()
    }

    fn render_filter_panel(
        &mut self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let mut panel = surface_card(theme).flex_shrink_0().gap(SPACE_3);

        // Services chips
        let mut services_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(SPACE_1)
            .child(filter_label(theme, "Store"))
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
            .gap(SPACE_1)
            .child(filter_label(theme, "State"));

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
                .child(filter_label(theme, "Tag"))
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
                "Manage tags",
                self.tags_accordion_open,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.tags_accordion_open = !this.tags_accordion_open;
                cx.notify();
            })),
        );

        if self.tags_accordion_open {
            let sel_count = self.tag_selection.len();
            let mut tag_mgmt = div().flex().flex_col().gap(SPACE_2).p(SPACE_2);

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
        avail: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (cols, card_w) = grid_metrics(avail, self.card_density.card_width(), GRID_GAP);
        self.last_grid_cols = cols;
        let row_count = self.filtered.len().div_ceil(cols);
        let row_h = (card_w * 1.5).round() + COVER_CAPTION_HEIGHT + GRID_GAP;
        self.perf.visible_cards_max = self.perf.visible_cards_max.max(cols * 3);

        let tokens = *theme;
        let source = self.filters.source;
        uniform_list(
            "library-grid",
            row_count,
            cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                this.prefetch_covers(&range, cols, row_count);
                let mut rows = Vec::with_capacity(range.len());
                for row in range {
                    let mut line = div()
                        .flex()
                        .flex_row()
                        .w_full()
                        .h(px(row_h))
                        // Room for the hover glow, which would otherwise clip on the first row.
                        .pt(px(4.0))
                        .gap(px(GRID_GAP));
                    for position in row * cols..((row + 1) * cols).min(this.filtered.len()) {
                        let Some(&game) = this.filtered.get(position) else {
                            continue;
                        };
                        let slot = CoverSlot {
                            group: "library-card",
                            position,
                            width: card_w,
                            source,
                            gamepad_focused: this.gamepad_active
                                && this.gamepad_focus_index == Some(position),
                        };
                        line = line.children(this.render_cover_card(game, slot, &tokens, cx));
                    }
                    rows.push(line);
                }
                rows
            }),
        )
        .track_scroll(&self.library_grid_scroll)
        .flex_1()
        .min_h_0()
        .w_full()
    }

    /// Two rows ahead of the scroll direction and one behind.
    fn prefetch_covers(&mut self, range: &std::ops::Range<usize>, cols: usize, row_count: usize) {
        self.scroll_direction_down = range.start >= self.last_scroll_row;
        self.last_scroll_row = range.start;
        let (behind, ahead) = if self.scroll_direction_down {
            (1, 2)
        } else {
            (2, 1)
        };
        let rows = (range.start.saturating_sub(behind)..range.start)
            .chain(range.end..range.end.saturating_add(ahead).min(row_count));
        for row in rows {
            for position in row * cols..((row + 1) * cols).min(self.filtered.len()) {
                if let Some(meta) = self
                    .filtered
                    .get(position)
                    .and_then(|&game| self.card_meta.get(game))
                {
                    let _ = self.images.get_or_request(
                        meta.thumbnail.as_deref(),
                        &self.worker.thumbnails,
                        1,
                    );
                }
            }
        }
    }

    fn render_list_rows(
        &mut self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let tokens = *theme;
        uniform_list(
            "library-list",
            self.filtered.len(),
            cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                range
                    .filter_map(|row| this.list_row(row, &tokens, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .flex_1()
        .min_h_0()
        .w_full()
    }

    fn list_row(
        &mut self,
        row: usize,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let game = *self.filtered.get(row)?;
        let meta = self.card_meta.get(game)?.clone();
        let cover =
            self.images
                .get_or_request(meta.thumbnail.as_deref(), &self.worker.thumbnails, 0);
        let installed = meta.installed_for(self.filters.source);
        let launchable = installed && meta.launchable;
        let selected = self.tag_selection_mode && self.tag_selection.contains(&meta.id);
        let favorite = meta.favorite;
        let hover_bg = theme.glass;
        let (click_id, menu_id, play_id, fav_id) = (
            meta.id.clone(),
            meta.id.clone(),
            meta.id.clone(),
            meta.id.clone(),
        );
        let mut stores = div().flex().flex_row().items_center().gap(px(5.0));
        for (source, _) in meta.source_marks.iter().take(4) {
            stores = stores.child(provider_mark(*source, 14.0, theme.text_muted));
        }

        Some(
            div()
                .id(("lib-list-row", row))
                .flex()
                .flex_row()
                .items_center()
                .w_full()
                .h(px(72.0))
                .px(SPACE_3)
                .gap(SPACE_4)
                .rounded(RADIUS_MD)
                .cursor_pointer()
                .when(selected, |d| d.bg(theme.selection_bg))
                .hover(move |s| s.bg(hover_bg))
                .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                    this.card_click(&click_id, event.click_count(), cx);
                }))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        this.context_menu = Some((menu_id.clone(), event.position));
                        cx.notify();
                    }),
                )
                .child(match cover {
                    Some(image) => img(image)
                        .w(px(40.0))
                        .h(px(56.0))
                        .rounded(px(7.0))
                        .object_fit(ObjectFit::Cover)
                        .flex_shrink_0()
                        .into_any_element(),
                    None => div()
                        .w(px(40.0))
                        .h(px(56.0))
                        .rounded(px(7.0))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(title_tint(&meta.title))
                        .text_size(TEXT_XS)
                        .font_weight(FontWeight::BOLD)
                        .text_color(gpui::white())
                        .child(meta.initials.clone())
                        .into_any_element(),
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(5.0))
                        .child(
                            div()
                                .truncate()
                                .text_size(px(15.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                .child(meta.title.clone()),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(SPACE_2)
                                .child(stores)
                                .child(
                                    div().text_size(TEXT_SM).text_color(theme.text_muted).child(
                                        if installed {
                                            "Installed"
                                        } else {
                                            "Not installed"
                                        },
                                    ),
                                ),
                        ),
                )
                .when_some(format_playtime(meta.playtime_minutes), |d, played| {
                    d.child(
                        div()
                            .flex_shrink_0()
                            .text_size(TEXT_BASE)
                            .text_color(theme.text_muted)
                            .child(played),
                    )
                })
                .when(launchable, |d| {
                    d.child(
                        btn_standard(("list-play", row), theme, "Play", Some(Icon::Play), false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.launch_game(&play_id);
                                cx.notify();
                            })),
                    )
                })
                .child(
                    btn_icon(
                        ("list-fav", row),
                        theme,
                        if favorite {
                            Icon::HeartFilled
                        } else {
                            Icon::Heart
                        },
                        36.0,
                        false,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_favorite(&fav_id, favorite);
                        cx.notify();
                    })),
                ),
        )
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
        let hover_bg = theme.glass_hover;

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
                .h(px(36.0))
                .px(SPACE_3)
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
                        .p(px(6.0))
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

fn centered(child: AnyElement) -> AnyElement {
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .items_center()
        .justify_center()
        .child(child)
        .into_any_element()
}

fn filter_label(theme: &ThemeTokens, label: &'static str) -> gpui::Div {
    div()
        .w(px(52.0))
        .flex_shrink_0()
        .text_size(TEXT_BASE)
        .text_color(theme.text_muted)
        .child(label)
}
