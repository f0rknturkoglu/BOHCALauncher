use crate::ui::reach::Reach;
use crate::{
    ui::{
        BohcaApp,
        assets::Icon,
        cards::{COVER_CAPTION_HEIGHT, CoverSlot},
        collections::COLLECTIONS_WIDTH,
        components::{
            accordion_header, btn_compact, btn_danger, btn_icon, btn_primary, btn_standard,
            checkbox, icon_svg, segment, segmented, spinner, surface_card, surface_elevated,
        },
        home::grid_metrics,
        letters::LETTERS_WIDTH,
        quick_view::{QUICK_VIEW_WIDTH, library_content_width, quick_view_fits},
        state::{CardDensity, InstallFilter, SortBy, Surface},
        theme::{
            GUTTER, RADIUS_SM, SPACE_1, SPACE_2, SPACE_3, SPACE_4, TEXT_BASE, TEXT_LG, TEXT_MD,
            TEXT_SM, TEXT_XS, TITLEBAR_HEIGHT, ThemeTokens,
        },
    },
    worker::Command,
};
use bohca_core::edits::Edit;
use bohca_core::t;
use bohca_core::{ArtworkKind, Preset, Source, emulation::Platform, listing};
use bohca_platform_windows::shortcuts;
use gpui::{
    AnyElement, Context, FontWeight, MouseButton, ObjectFit, Role, ScrollStrategy, SharedString,
    Window, deferred, div, img, prelude::*, px, uniform_list,
};
use std::collections::BTreeMap;

pub(super) const GRID_GAP: f32 = 20.0;
pub(super) const GRID_BLEED: f32 = 6.0;
/// Shorter windows keep the space of the "Continue playing" row for covers.
const RECENT_MIN_HEIGHT: f32 = 660.0;
/// Where the menu of the view begins when the last played games are shown above it.
const VIEW_MENU_TOP_BELOW_RECENT: f32 = 270.0;

const SOURCE_ORDER: [Source; 13] = [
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
    Source::Others,
    Source::Emulated,
    Source::Manual,
];

impl BohcaApp {
    pub(super) fn set_library_view(&mut self, grid: bool, cx: &mut Context<Self>) {
        self.settings.grid = grid;
        if self.surface == Surface::GameDetails {
            self.close_game_details(cx);
        }
        self.surface = Surface::Library;
        self.send(Command::Settings(Box::new(self.settings.clone())));
        cx.notify();
    }

    /// The tab or collection that is shown, by the name that its order is kept under.
    fn view_name(&self) -> String {
        let smart = self.filters.smart.as_ref().map(|smart| smart.id);
        listing::view(self.preset, &self.filters.tag, smart)
    }

    pub(super) fn order(&self) -> listing::Order {
        self.settings.order_of(&self.view_name())
    }

    /// Orders what is shown; choosing the current order again reverses it.
    pub(super) fn sort_library(&mut self, by: SortBy, cx: &mut Context<Self>) {
        let view = self.view_name();
        self.settings.sort_view(&view, by);
        self.refilter();
        self.send(Command::Settings(Box::new(self.settings.clone())));
        cx.notify();
    }

    fn reset_library_view(&mut self, cx: &mut Context<Self>) {
        self.open_preset(Preset::All, cx);
    }

    pub(super) fn sync_all_stores(&mut self, cx: &mut Context<Self>) {
        for source in [
            Source::Steam,
            Source::Epic,
            Source::Gog,
            Source::Amazon,
            Source::Ubisoft,
            Source::BattleNet,
            Source::Ea,
            Source::Rockstar,
            Source::Others,
            Source::Itch,
        ] {
            self.send(Command::Scan(source));
        }
        if !self.settings.rom_folders.is_empty() {
            self.send(Command::Scan(Source::Emulated));
        }
        cx.notify();
    }

    pub(super) fn render_library(
        &mut self,
        theme: &ThemeTokens,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let viewport = window.viewport_size();
        let (viewport_w, viewport_h): (f32, f32) = (viewport.width.into(), viewport.height.into());
        let show_collections = self.collections_open;
        let panel_w = if show_collections {
            COLLECTIONS_WIDTH
        } else {
            0.0
        };
        let left = if show_collections { 14.0 } else { GUTTER };
        let full_w = library_content_width(viewport_w, self.rail_width(), panel_w);
        self.quick_view_fits = quick_view_fits(full_w);
        let quick_view = if self.quick_view_fits {
            self.render_quick_view(theme, cx)
        } else {
            None
        };
        let avail = if quick_view.is_some() {
            // The panel brings its own margin, so only half a gutter separates it.
            full_w - QUICK_VIEW_WIDTH + GUTTER * 0.5
        } else {
            full_w
        };

        let browsing_all = self.preset == Preset::All
            && self.filters.tag.is_empty()
            && self.query.is_empty()
            && !self.filters.is_active();
        let recent = (browsing_all && !self.library_filter_open && viewport_h >= RECENT_MIN_HEIGHT)
            .then(|| self.render_recent_row(theme, avail, cx))
            .flatten();

        let above_menu = if recent.is_some() {
            VIEW_MENU_TOP_BELOW_RECENT
        } else {
            TITLEBAR_HEIGHT + 54.0
        };
        let header = self.render_library_header(theme, viewport_h - above_menu - 12.0, cx);
        let content: AnyElement = if !self.loaded || self.data.games.is_empty() {
            centered(self.render_library_placeholder(theme, cx))
        } else if self.games_in_view() == 0 {
            centered(self.render_no_matches(theme, cx))
        } else if self.settings.grid {
            let letters = self.letters();
            let avail = avail - letters.as_ref().map_or(0.0, |_| LETTERS_WIDTH);
            let grid = self.render_cover_grid(theme, avail, cx);
            self.beside_letters(self.games_box(grid), letters, theme, cx)
        } else {
            let letters = self.letters();
            let avail = avail - letters.as_ref().map_or(0.0, |_| LETTERS_WIDTH);
            let list = self.render_list(theme, avail, cx);
            self.beside_letters(self.games_box(list), letters, theme, cx)
        };
        let filters = self
            .library_filter_open
            .then(|| self.render_filter_panel(theme, cx).into_any_element());
        let selection_bar = self.render_selection_bar(theme, cx);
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
                    .pr(px(if quick_view.is_some() {
                        GUTTER * 0.5
                    } else {
                        GUTTER
                    }))
                    .gap(px(14.0))
                    .children(recent)
                    .child(header)
                    .children(filters)
                    .child(content)
                    .children(selection_bar),
            )
            .children(quick_view)
    }

    /// Collections on the left, everything that changes the view on the right.
    /// `room` is the height left for the menu of the view.
    fn render_library_header(
        &self,
        theme: &ThemeTokens,
        room: f32,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let filtering = self.filters.is_active();
        let narrowed = filtering || !self.query.is_empty();
        let found = narrowed.then(|| {
            let count = match self.games_in_view() {
                1 if self.close_matches => t!("library.1_similar_name").to_owned(),
                n if self.close_matches && n > 0 => t!("library.similar_names", n = n),
                1 => t!("library.1_game").to_owned(),
                n => t!("library.n_games", n = n),
            };
            div()
                .flex_shrink_0()
                .text_size(TEXT_BASE)
                .text_color(theme.text_muted)
                .child(count)
        });
        div()
            .flex()
            .flex_row()
            .items_center()
            .flex_shrink_0()
            .gap(SPACE_2)
            .child(self.render_collection_tabs(theme, cx))
            .children(found)
            .when(filtering, |d| {
                d.child(
                    btn_icon("lib-reset", theme, Icon::Close, 36.0, false)
                        .named(t!("library.clear_filters"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.filters.reset();
                            this.refilter();
                            cx.notify();
                        })),
                )
            })
            .child(
                btn_icon(
                    "lib-collections",
                    theme,
                    Icon::Collections,
                    36.0,
                    self.collections_open,
                )
                .named(t!("library.all_collections"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.collections_open = !this.collections_open;
                    cx.notify();
                })),
            )
            .child(
                btn_icon(
                    "lib-filters",
                    theme,
                    Icon::Filter,
                    36.0,
                    self.library_filter_open || filtering,
                )
                .named(t!("library.filter_by_store_state_rating_and"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.library_filter_open = !this.library_filter_open;
                    cx.notify();
                })),
            )
            .child(self.render_view_menu(theme, room, cx))
            .child(
                btn_icon("lib-sync", theme, Icon::Refresh, 36.0, false)
                    .named(t!("common.sync_stores"))
                    .on_click(cx.listener(|this, _, _, cx| this.sync_all_stores(cx))),
            )
            .child(
                btn_standard(
                    "lib-add-game",
                    theme,
                    t!("common.add"),
                    Some(Icon::Plus),
                    false,
                )
                .named(t!("library.add_a_game_yourself"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.send(Command::PickExecutable(None));
                    cx.notify();
                })),
            )
    }

    /// Layout, cover size and order in one place.
    fn render_view_menu(
        &self,
        theme: &ThemeTokens,
        room: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let hover_bg = theme.glass_hover;
        let grid = self.settings.grid;
        let menu = self.sort_menu_open.then(|| {
            let layout = segmented(theme)
                .child(
                    segment(
                        "lib-view-grid",
                        theme,
                        t!("common.covers"),
                        Some(Icon::Grid),
                        grid,
                    )
                    .flex_1()
                    .on_click(cx.listener(|this, _, _, cx| this.set_library_view(true, cx))),
                )
                .child(
                    segment(
                        "lib-view-list",
                        theme,
                        t!("library.list"),
                        Some(Icon::List),
                        !grid,
                    )
                    .flex_1()
                    .on_click(cx.listener(|this, _, _, cx| this.set_library_view(false, cx))),
                );
            let mut density = segmented(theme);
            for option in [
                CardDensity::Compact,
                CardDensity::Standard,
                CardDensity::Large,
            ] {
                density = density.child(
                    segment(
                        ("lib-density", option as usize),
                        theme,
                        option.label(),
                        None,
                        self.card_density == option,
                    )
                    .flex_1()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.card_density = option;
                        cx.notify();
                    })),
                );
            }
            let row = |id: gpui::ElementId, label: &'static str, icon: Option<Icon>| {
                div()
                    .id(id)
                    .reach(Role::MenuItem, label)
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .flex_shrink_0()
                    .h(px(30.0))
                    .px(SPACE_3)
                    .rounded(RADIUS_SM)
                    .text_size(TEXT_BASE)
                    .text_color(theme.text)
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .child(label)
                    .children(icon.map(|icon| icon_svg(icon, 14.0, theme.accent_text)))
            };
            let mut list = surface_elevated(theme)
                .id("view-menu")
                .occlude()
                .absolute()
                .top(px(42.0))
                .right_0()
                .w(px(280.0))
                // The lowest window is not high enough for all of it.
                .max_h(px(room.max(200.0)))
                .overflow_y_scroll()
                .p(px(8.0))
                .gap(px(2.0))
                .rounded(px(10.0))
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.sort_menu_open = false;
                    cx.notify();
                }))
                .child(layout)
                .when(grid, |d| d.child(density.mt(px(6.0))))
                .child(
                    div()
                        .px(SPACE_3)
                        .pt(px(10.0))
                        .pb(px(4.0))
                        .text_size(TEXT_XS)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_muted)
                        .child(t!("library.sort_by")),
                );
            let mut groups = div().flex().flex_row().flex_wrap().gap(px(6.0)).px(SPACE_2);
            for option in listing::GroupBy::ALL {
                let active = self.settings.library_group == option;
                groups = groups.child(
                    btn_compact(
                        ("group-by", option as usize),
                        theme,
                        option.label(),
                        None,
                        active,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.library_group = option;
                        this.gamepad_focus_index = None;
                        this.send(Command::Settings(Box::new(this.settings.clone())));
                        this.refilter();
                        cx.notify();
                    })),
                );
            }
            let (sorted, ascending) = self.order();
            for (index, option) in SortBy::ALL.into_iter().enumerate() {
                let direction = (sorted == option).then_some(if ascending {
                    Icon::ArrowUp
                } else {
                    Icon::ArrowDown
                });
                list = list.child(
                    row(("sort-option", index).into(), option.label(), direction)
                        .on_click(cx.listener(move |this, _, _, cx| this.sort_library(option, cx))),
                );
            }
            let list = list
                .child(
                    div()
                        .px(SPACE_3)
                        .pt(px(10.0))
                        .pb(px(4.0))
                        .text_size(TEXT_XS)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_muted)
                        .child(super::groups::heading()),
                )
                .child(groups.pb(px(6.0)));
            deferred(list).with_priority(1)
        });

        div()
            .relative()
            .flex_shrink_0()
            .child(
                btn_standard(
                    "lib-view",
                    theme,
                    t!("library.view"),
                    Some(if grid { Icon::Grid } else { Icon::List }),
                    self.sort_menu_open,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.sort_menu_open = !this.sort_menu_open;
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
                        .child(t!("library.opening_your_library")),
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
                t!("library.bring_your_games_together"),
            ))
            .child(
                div()
                    .text_center()
                    .text_size(px(15.0))
                    .line_height(px(23.0))
                    .text_color(theme.text_muted)
                    .child(t!("library.connect_a_store_or_add_a")),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(SPACE_2)
                    .pt(SPACE_2)
                    .child(
                        btn_primary(
                            "empty-setup",
                            theme,
                            t!("library.connect_your_stores"),
                            None,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.open_setup(cx))),
                    )
                    .child(
                        btn_standard(
                            "empty-scan",
                            theme,
                            t!("library.find_steam_games"),
                            Some(Icon::Refresh),
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.send(Command::Scan(Source::Steam));
                            cx.notify();
                        })),
                    )
                    .child(
                        btn_standard(
                            "empty-add",
                            theme,
                            t!("common.add_a_game"),
                            Some(Icon::Plus),
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.send(Command::PickExecutable(None));
                            cx.notify();
                        })),
                    ),
            )
            .child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(theme.text_muted)
                    .child(t!("couch.open_hint")),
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
                    .child(t!("library.no_games_match")),
            )
            .child(
                btn_standard(
                    "empty-reset",
                    theme,
                    t!("library.show_all_games"),
                    None,
                    false,
                )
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
            .child(filter_label(theme, t!("library.store")))
            .child(
                btn_compact(
                    "flt-src-all",
                    theme,
                    t!("common.all"),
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
                    if source != Source::Emulated {
                        this.filters.console = None;
                    }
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

        let mut consoles: BTreeMap<Platform, usize> = BTreeMap::new();
        for console in self.card_meta.iter().filter_map(|meta| meta.console) {
            *consoles.entry(console).or_default() += 1;
        }
        if !consoles.is_empty() || self.filters.console.is_some() {
            let mut row = div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(SPACE_1)
                .child(filter_label(theme, t!("library.console")))
                .child(
                    btn_compact(
                        "flt-console-all",
                        theme,
                        t!("common.all"),
                        None,
                        self.filters.console.is_none(),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.filters.console = None;
                        this.refilter();
                        cx.notify();
                    })),
                );
            for (console, count) in consoles {
                let selected = self.filters.console == Some(console);
                row = row.child(
                    btn_compact(
                        ("flt-console", console as usize),
                        theme,
                        format!("{} · {count}", console.name()),
                        None,
                        selected,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.filters.console = (!selected).then_some(console);
                        // Shops have no console games.
                        this.filters.source = None;
                        this.refilter();
                        cx.notify();
                    })),
                );
            }
            panel = panel.child(row);
        }

        // Install, Rating, Favorites, Reset row
        let min_rating = self.filters.minimum_rating;
        let mut controls_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(SPACE_1)
            .child(filter_label(theme, t!("library.state")));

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
                    t!("library.favorites_only"),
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
                            .child(t!("library.my_rating")),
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
                let shown = self.filters.smart.as_ref().map(|smart| smart.id);
                let (label, icon) = if shown.is_some() {
                    (t!("smart.edit_rules"), Icon::Edit)
                } else {
                    (t!("smart.keep_as_smart_collection"), Icon::Plus)
                };
                d.child(
                    btn_compact("flt-smart", theme, label, Some(icon), false).on_click(
                        cx.listener(move |this, _, _, cx| match shown {
                            Some(id) => this.edit_smart_by_id(id, cx),
                            None => this.new_smart_from_filters(cx),
                        }),
                    ),
                )
                .child(
                    btn_compact("flt-reset-all", theme, t!("library.reset_all"), None, false)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.filters.reset();
                            this.refilter();
                            cx.notify();
                        })),
                )
            });
        panel = panel.child(controls_row);

        panel = panel
            .children(self.mode_row(theme, cx))
            .children(self.language_row(theme, cx))
            .children(self.friend_row(theme, cx));

        // Tag chips when known_tags exist
        if !self.known_tags.is_empty() {
            let mut tags_row = div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(SPACE_1)
                .child(filter_label(theme, t!("library.tag")))
                .child(
                    btn_compact(
                        "flt-tag-all",
                        theme,
                        t!("library.all_tags"),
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

        if !self.settings.custom_fields.is_empty() {
            let mut cf_row = div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(SPACE_1)
                .child(filter_label(theme, t!("custom_fields.title")))
                .child(
                    btn_compact(
                        "flt-cf-all",
                        theme,
                        t!("custom_fields.all"),
                        None,
                        self.filters.custom_field.is_none(),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.filters.custom_field = None;
                        this.refilter();
                        cx.notify();
                    })),
                );
            let mut chip_idx = 0usize;
            for def in self.settings.custom_fields.clone() {
                let mut values: Vec<String> = Vec::new();
                for game in &self.data.games {
                    if let Some(val) = game.custom_field(&def.key)
                        && !values.iter().any(|v| v.eq_ignore_ascii_case(val))
                    {
                        values.push(val.to_owned());
                    }
                }
                values.sort_by_key(|v| v.to_lowercase());
                if values.is_empty() {
                    continue;
                }
                for val in values {
                    let active = self
                        .filters
                        .custom_field
                        .as_ref()
                        .is_some_and(|(k, v)| k == &def.key && v.eq_ignore_ascii_case(&val));
                    let key_clone = def.key.clone();
                    let val_clone = val.clone();
                    let label = format!("{}: {val}", def.label);
                    cf_row = cf_row.child(
                        btn_compact(("flt-cf", chip_idx), theme, label, None, active).on_click(
                            cx.listener(move |this, _, _, cx| {
                                if active {
                                    this.filters.custom_field = None;
                                } else {
                                    this.filters.custom_field =
                                        Some((key_clone.clone(), val_clone.clone()));
                                }
                                this.refilter();
                                cx.notify();
                            }),
                        ),
                    );
                    chip_idx += 1;
                }
            }
            if chip_idx > 0 {
                panel = panel.child(cf_row);
            }
        }

        if self.known_tags.is_empty() {
            return panel;
        }
        // Rename or remove a tag everywhere
        panel = panel.child(
            accordion_header(
                "flt-tags-accordion",
                theme,
                t!("library.rename_or_remove_a_library_tag"),
                self.tags_accordion_open,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.tags_accordion_open = !this.tags_accordion_open;
                if this.tag_old.is_empty()
                    && let Some(first) = this.known_tags.first()
                {
                    this.tag_old = first.clone();
                }
                cx.notify();
            })),
        );

        if self.tags_accordion_open {
            let mut tag_mgmt = div().flex().flex_col().gap(SPACE_2).p(SPACE_2);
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
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.tag_old = tag_val.clone();
                        this.tag_confirm = false;
                        cx.notify();
                    })),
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
                            t!("library.rename_merge"),
                            None,
                            false,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            let new_name = this.tag_new_input.read(cx).text().trim().to_string();
                            if !this.tag_old.is_empty() && !new_name.is_empty() {
                                let old = this.tag_old.clone();
                                this.rename_tag_in_smart(&old, &new_name);
                                this.send(Command::RenameTag {
                                    old: this.tag_old.clone(),
                                    new: Some(new_name),
                                });
                                this.tag_new_input
                                    .update(cx, |input, cx| input.clear(window, cx));
                                this.tag_confirm = false;
                                cx.notify();
                            }
                        })),
                    )
                    .child(
                        checkbox(
                            "flt-tag-confirm-rm",
                            theme,
                            t!("library.confirm_removal"),
                            self.tag_confirm,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.tag_confirm = !this.tag_confirm;
                            cx.notify();
                        })),
                    )
                    .when(self.tag_confirm && !self.tag_old.is_empty(), |d| {
                        d.child(
                            btn_danger(
                                "flt-tag-remove-btn",
                                theme,
                                t!("library.remove_from_all_games"),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.send(Command::RenameTag {
                                    old: this.tag_old.clone(),
                                    new: None,
                                });
                                this.tag_confirm = false;
                                cx.notify();
                            })),
                        )
                    }),
            );
            panel = panel.child(tag_mgmt);
        }

        panel
    }

    /// One stop for Tab, in which the arrow keys choose a game.
    fn games_box(&self, games: impl IntoElement) -> AnyElement {
        div()
            .id("games")
            .role(Role::List)
            .aria_label(t!("reach.games"))
            .track_focus(&self.keyboard.games)
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(games)
            .into_any_element()
    }

    fn render_cover_grid(
        &mut self,
        theme: &ThemeTokens,
        avail: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (cols, card_w) = grid_metrics(avail, self.card_density.card_width(), GRID_GAP);
        let row_count = self.filtered.len().div_ceil(cols);
        if self.library_grid_cols != 0 && self.library_grid_cols != cols {
            // Opening the side panel reflows the covers: keep the reader's place.
            let open = self.quick_view.as_deref().and_then(|id| {
                self.filtered
                    .iter()
                    .position(|&i| self.card_meta.get(i).is_some_and(|m| m.id == id))
            });
            let (row, strategy) = match open {
                Some(position) => (position / cols, ScrollStrategy::Center),
                None => (
                    self.last_scroll_row * self.library_grid_cols / cols,
                    ScrollStrategy::Top,
                ),
            };
            self.library_grid_scroll.scroll_to_item(row, strategy);
        }
        self.library_grid_cols = cols;
        self.last_grid_cols = cols;
        let row_h = (card_w * 1.5).round() + COVER_CAPTION_HEIGHT + GRID_GAP;
        self.library_row_height = row_h;
        if self.is_grouped() {
            return self.render_grouped_covers(theme, (cols, card_w, avail), row_h, cx);
        }

        let tokens = *theme;
        let source = self.filters.source;
        uniform_list(
            "library-grid",
            row_count,
            cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                this.prefetch_covers(&range, cols, row_count);
                this.perf.visible_cards_max = this.perf.visible_cards_max.max(range.len() * cols);
                let mut rows = Vec::with_capacity(range.len());
                for row in range {
                    let mut line = div()
                        .flex()
                        .flex_row()
                        .w_full()
                        .h(px(row_h))
                        // Room for the ring and glow, which the list would otherwise clip.
                        .pt(px(4.0))
                        .pl(px(GRID_BLEED))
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
        .w(px(avail + 2.0 * GRID_BLEED))
        .mx(px(-GRID_BLEED))
        .into_any_element()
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
        let clamped_x = px_x.clamp(8.0, (vw - 286.0).max(8.0));
        let clamped_y = px_y.clamp(8.0, (vh - 470.0).max(8.0));

        let item = |id: &'static str, label: &'static str, icon: Icon| {
            div()
                .id(id)
                .reach(Role::MenuItem, label)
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
        let (gid_close, gid_pause) = (game_id.clone(), game_id.clone());
        let (gid_desktop, gid_start) = (game_id.clone(), game_id.clone());
        let runs = self.playing.contains(&game_id);
        let gid_fav = game_id.clone();
        let gid_art = game_id.clone();
        let (gid_select, gid_hide) = (game_id.clone(), game_id.clone());
        let several = self.selection.contains(&game_id) && self.selection.games.len() > 1;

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
                        .w(px(276.0))
                        .p(px(6.0))
                        .gap(px(2.0))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .when(several, |d| {
                            d.child(
                                div()
                                    .px(SPACE_3)
                                    .py(px(6.0))
                                    .text_size(TEXT_SM)
                                    .text_color(theme.text_muted)
                                    .child(t!(
                                        "edits.count_chosen",
                                        count = self.selection.games.len()
                                    )),
                            )
                        })
                        .child(
                            item("ctx-open", t!("common.open_game_page"), Icon::Info).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.context_menu = None;
                                    this.open_game_details(gid_open.clone(), cx);
                                }),
                            ),
                        )
                        .when(runs, |d| {
                            d.child(
                                item("ctx-close", self.close_label(&game_id), Icon::Close)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.close_running_game(&gid_close, cx);
                                    })),
                            )
                        })
                        .when(runs, |d| {
                            let (label, icon) = self.pause_label(&game_id);
                            d.child(item("ctx-pause", label, icon).on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.context_menu = None;
                                    this.pause_count(&gid_pause);
                                    cx.notify();
                                },
                            )))
                        })
                        .when(can_launch && !runs, |d| {
                            d.child(
                                item(
                                    "ctx-launch",
                                    t!("library.launch_preferred_copy"),
                                    Icon::Play,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.context_menu = None;
                                        this.launch_game(&gid_launch);
                                        cx.notify();
                                    },
                                )),
                            )
                        })
                        .child(
                            item(
                                "ctx-fav",
                                if is_fav {
                                    t!("common.remove_favorite")
                                } else {
                                    t!("common.favorite")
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
                                    let games = this.games_meant(&gid_fav);
                                    this.edit_games(games, Edit::Favorite(!is_fav), cx);
                                },
                            )),
                        )
                        .child(
                            div()
                                .px(px(6.0))
                                .py(px(6.0))
                                .child(self.render_status_choice("ctx-status", game, theme, cx)),
                        )
                        .when(
                            self.surface == Surface::Library && !self.selection.on,
                            |d| {
                                d.child(
                                    item("ctx-select", t!("edits.choose_several"), Icon::Check)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.context_menu = None;
                                            this.start_selecting(Some(&gid_select), cx);
                                        })),
                                )
                            },
                        )
                        .child(
                            item("ctx-artwork", t!("common.search_artwork"), Icon::Search)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.context_menu = None;
                                    this.send(Command::Search {
                                        game: gid_art.clone(),
                                        provider: "steamgriddb".into(),
                                        kind: ArtworkKind::Grid,
                                    });
                                    cx.notify();
                                })),
                        )
                        .when(can_launch && !several, |d| {
                            d.child(
                                item(
                                    "ctx-desktop",
                                    t!("shortcuts.on_the_desktop"),
                                    Icon::External,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.make_shortcut(
                                            &gid_desktop,
                                            shortcuts::Place::Desktop,
                                            cx,
                                        );
                                    },
                                )),
                            )
                            .child(
                                item(
                                    "ctx-start",
                                    t!("shortcuts.in_the_start_menu"),
                                    Icon::External,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.make_shortcut(
                                            &gid_start,
                                            shortcuts::Place::StartMenu,
                                            cx,
                                        );
                                    },
                                )),
                            )
                        })
                        .child(item("ctx-hide", t!("edits.hide"), Icon::Close).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.context_menu = None;
                                let games = this.games_meant(&gid_hide);
                                if this.surface == Surface::GameDetails {
                                    this.close_game_details(cx);
                                }
                                this.edit_games(games, Edit::Hidden(true), cx);
                            }),
                        )),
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

pub(super) fn filter_label(theme: &ThemeTokens, label: &'static str) -> gpui::Div {
    div()
        .w(px(52.0))
        .flex_shrink_0()
        .text_size(TEXT_BASE)
        .text_color(theme.text_muted)
        .child(label)
}
