//! Window chrome shared by every surface: navigation rail, floating title bar,
//! background activity dock and error toast.

use crate::ui::edits::Selection;
use crate::ui::reach::Reach;
use crate::{
    ui::{
        BohcaApp,
        assets::Icon,
        components::{btn_compact, btn_icon, icon_svg, progress_bar, spinner, surface_elevated},
        state::Surface,
        theme::{
            RADIUS_CONTROL, RADIUS_MD, RADIUS_PILL, RADIUS_SM, RADIUS_SURFACE, RAIL_WIDTH,
            RAIL_WIDTH_OPEN, SPACE_2, SPACE_3, TEXT_BASE, TEXT_MD, TEXT_SM, TEXT_XS,
            TITLEBAR_HEIGHT, ThemeTokens, font_family, rgb_u8,
        },
    },
    worker::Command,
};
use bohca_core::t;
use gpui::{
    AnyElement, Context, FontWeight, Hsla, MouseButton, ObjectFit, Role, SharedString, Window,
    WindowControlArea, div, img, linear_color_stop, linear_gradient, prelude::*, px,
};

/// Rail shortcuts only appear when the window is tall enough to keep navigation uncluttered.
const PINNED_MIN_HEIGHT: f32 = 760.0;
const PINNED_LIMIT: usize = 4;

impl BohcaApp {
    pub(super) fn rail_width(&self) -> f32 {
        if self.settings.sidebar_collapsed {
            RAIL_WIDTH
        } else {
            RAIL_WIDTH_OPEN
        }
    }

    /// Surfaces whose artwork runs underneath the rail and title bar.
    pub(super) fn is_immersive(&self) -> bool {
        matches!(self.surface, Surface::Home | Surface::GameDetails)
    }

    pub(super) fn go_to(&mut self, target: Surface, cx: &mut Context<Self>) {
        if self.surface == Surface::GameDetails {
            self.close_game_details(cx);
        }
        if target != Surface::Library {
            self.selection = Selection::default();
        }
        self.surface = target;
        self.sort_menu_open = false;
        if target == Surface::Storage {
            self.look_at_storage(false, cx);
        }
        if target == Surface::Wishes {
            self.open_wishes();
        }
        self.look_for_emulators();
        cx.notify();
    }

    /// The entry in the rail that the page belongs to.
    pub(super) fn rail_entry(&self) -> Surface {
        let page = match self.surface {
            Surface::GameDetails => self.details_return,
            page => page,
        };
        match page {
            Surface::Storage => Surface::Downloads,
            page => page,
        }
    }

    fn rail_item(
        &self,
        theme: &ThemeTokens,
        target: Surface,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = !self.settings.sidebar_collapsed;
        let selected = self.rail_entry() == target;
        let hover_bg = theme.glass;
        let fg = if selected {
            theme.accent_text
        } else {
            theme.text_muted
        };
        div()
            .id(("rail", target as usize))
            .reach(Role::Button, label)
            .relative()
            .flex()
            .flex_row()
            .items_center()
            .flex_shrink_0()
            .h(px(44.0))
            .gap(SPACE_3)
            .rounded(RADIUS_MD)
            .cursor_pointer()
            .map(|d| {
                if open {
                    d.w_full().px(px(12.0))
                } else {
                    d.w(px(44.0)).justify_center().named(label)
                }
            })
            .map(|d| {
                if selected {
                    d.bg(theme.selection_bg)
                        .border_1()
                        .border_color(theme.accent.opacity(0.38))
                } else {
                    d.hover(move |s| s.bg(hover_bg))
                }
            })
            .when(selected && open, |d| {
                d.child(
                    div()
                        .absolute()
                        .left(px(3.0))
                        .w(px(3.0))
                        .h(px(18.0))
                        .rounded(px(2.0))
                        .bg(theme.accent),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| this.go_to(target, cx)))
            .child(
                icon_svg(Self::surface_icon(target), 21.0, fg).when(selected, |s| {
                    s.path(Self::surface_icon(target).solid_path())
                }),
            )
            .children(
                (target == Surface::Downloads)
                    .then(|| self.downloads_share())
                    .flatten()
                    .map(|share| {
                        div()
                            .absolute()
                            .bottom(px(3.0))
                            .left(px(8.0))
                            .right(px(8.0))
                            .child(progress_bar(theme, share, 3.0))
                    }),
            )
            .when(open, |d| {
                d.child(
                    div()
                        .text_size(TEXT_MD)
                        .font_weight(if selected {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(if selected {
                            theme.text
                        } else {
                            theme.text_muted
                        })
                        .child(label),
                )
            })
            .into_any_element()
    }

    pub(super) fn render_rail(
        &mut self,
        theme: &ThemeTokens,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let open = !self.settings.sidebar_collapsed;
        let window_h: f32 = window.viewport_size().height.into();

        let brand = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(SPACE_3)
            .h(px(44.0))
            .mb(px(14.0))
            .flex_shrink_0()
            .when(open, |d| d.px(px(8.0)))
            .child(
                img(SharedString::from("brand/bohca-logo.svg"))
                    .size(px(34.0))
                    .object_fit(ObjectFit::Contain)
                    .flex_shrink_0(),
            )
            .when(open, |d| {
                d.child(
                    div()
                        .font_family(font_family())
                        .text_size(px(18.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.text)
                        .child("BOHCA"),
                )
            });

        let mut nav = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .when(!open, |d| d.items_center());
        for (target, label) in Surface::nav_items() {
            nav = nav.child(self.rail_item(theme, target, bohca_core::i18n::text(label), cx));
        }

        let pinned = (window_h >= PINNED_MIN_HEIGHT)
            .then(|| self.render_pinned(theme, open, cx))
            .flatten();

        let toggle_hover = theme.glass;
        let footer = div()
            .mt_auto()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .when(!open, |d| d.items_center())
            .child(self.rail_item(theme, Surface::Settings, t!("common.settings"), cx))
            .child(
                div()
                    .id("rail-toggle")
                    .reach(
                        Role::Button,
                        if open {
                            t!("shell.collapse")
                        } else {
                            t!("shell.expand")
                        },
                    )
                    .flex()
                    .flex_row()
                    .items_center()
                    .h(px(36.0))
                    .gap(SPACE_3)
                    .rounded(RADIUS_MD)
                    .cursor_pointer()
                    .hover(move |s| s.bg(toggle_hover))
                    .map(|d| {
                        if open {
                            d.w_full().px(px(12.0))
                        } else {
                            d.w(px(44.0)).justify_center().named(t!("shell.expand"))
                        }
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings.sidebar_collapsed = !this.settings.sidebar_collapsed;
                        this.send(Command::Settings(Box::new(this.settings.clone())));
                        cx.notify();
                    }))
                    .child(icon_svg(
                        if open { Icon::Collapse } else { Icon::Expand },
                        18.0,
                        theme.text_muted,
                    ))
                    .when(open, |d| {
                        d.child(
                            div()
                                .text_size(TEXT_BASE)
                                .text_color(theme.text_muted)
                                .child(t!("shell.collapse")),
                        )
                    }),
            );

        div()
            .absolute()
            .top_0()
            .left_0()
            .bottom_0()
            .w(px(self.rail_width()))
            .flex()
            .flex_col()
            .px(px(if open { 12.0 } else { 16.0 }))
            .pt(px(8.0))
            .pb(px(14.0))
            .map(|d| {
                if self.is_immersive() {
                    d.bg(linear_gradient(
                        90.0,
                        linear_color_stop(theme.panel_fill.opacity(0.82), 0.0),
                        linear_color_stop(theme.panel_fill.opacity(0.0), 1.0),
                    ))
                } else {
                    d.bg(theme.panel_fill.opacity(0.62))
                        .border_r_1()
                        .border_color(theme.border_subtle)
                }
            })
            .child(brand)
            .child(nav)
            .children(pinned)
            .child(footer)
    }

    /// Shortcuts to the most relevant games: favorites first, then recently played.
    fn render_pinned(
        &mut self,
        theme: &ThemeTokens,
        open: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let mut order: Vec<usize> = (0..self.data.games.len())
            .filter(|&i| {
                let g = &self.data.games[i];
                g.favorite || g.last_played.is_some()
            })
            .collect();
        order.sort_by_key(|&i| {
            let g = &self.data.games[i];
            std::cmp::Reverse((g.favorite, g.last_played.unwrap_or(0)))
        });
        order.truncate(PINNED_LIMIT);
        if order.is_empty() {
            return None;
        }

        let mut col = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .mt(px(14.0))
            .pt(px(14.0))
            .border_t_1()
            .border_color(theme.border_subtle)
            .when(!open, |d| d.items_center())
            .when(open, |d| {
                d.child(
                    div()
                        .px(px(12.0))
                        .pb(px(4.0))
                        .text_size(TEXT_XS)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_muted)
                        .child(t!("shell.favorites_recent")),
                )
            });
        for (slot, index) in order.into_iter().enumerate() {
            let Some(meta) = self.card_meta.get(index).cloned() else {
                continue;
            };
            let art = self.game_icon(&meta, 36.0);
            let id = meta.id.clone();
            let hover_bg = theme.glass;
            col = col.child(
                div()
                    .id(("rail-pin", slot))
                    .reach(Role::Button, meta.title.clone())
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_3)
                    .p(px(4.0))
                    .rounded(RADIUS_MD)
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .when(!open, |d| d.named(meta.title.clone()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_game_details(id.clone(), cx);
                    }))
                    .child(art)
                    .when(open, |d| {
                        d.child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(TEXT_BASE)
                                .text_color(theme.text_muted)
                                .child(meta.title),
                        )
                    }),
            );
        }
        Some(col.into_any_element())
    }

    pub(super) fn is_busy(&self) -> bool {
        self.summary.source_busy
            || self.metadata_busy
            || !self.account_busy.is_empty()
            // Queued jobs wait quietly while downloads are paused or offline.
            || (self.summary.active_jobs > 0
                && !self.settings.offline
                && !self.settings.jobs_paused)
    }

    fn render_search(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> impl IntoElement {
        let hover_clear = theme.glass_hover;
        div()
            .id("global-search")
            .occlude()
            .flex()
            .flex_row()
            .items_center()
            .w(px(360.0))
            .flex_shrink_1()
            .min_w(px(180.0))
            .h(px(38.0))
            .px(px(14.0))
            .gap(SPACE_2)
            .rounded(RADIUS_CONTROL)
            .bg(if self.is_immersive() {
                theme.panel_fill.opacity(0.62)
            } else {
                theme.glass
            })
            .border_1()
            .border_color(theme.glass_border)
            .child(icon_svg(Icon::Search, 15.0, theme.text_muted))
            .child(div().flex_1().min_w_0().child(self.search_input.clone()))
            .when(self.query.is_empty(), |d| {
                d.child(
                    div()
                        .id("global-search-palette")
                        .reach(Role::Button, t!("reach.open_palette"))
                        .flex_shrink_0()
                        .px(px(6.0))
                        .py(px(3.0))
                        .rounded(RADIUS_SM)
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover_clear))
                        .text_size(TEXT_XS)
                        .text_color(theme.text_muted)
                        .on_click(cx.listener(|this, _, window, cx| this.open_palette(window, cx)))
                        .child("Ctrl K"),
                )
            })
            .when(!self.query.is_empty(), |d| {
                d.child(
                    div()
                        .id("global-search-clear")
                        .reach(Role::Button, t!("reach.clear_search"))
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(22.0))
                        .rounded(RADIUS_SM)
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
            })
    }

    /// Minimize, maximize and close.
    pub(super) fn window_controls(&self, theme: &ThemeTokens, window: &Window) -> gpui::Div {
        let control = |id: &'static str, icon: Icon, area: WindowControlArea, hover: Hsla| {
            let ink = theme.text;
            let hover_ink = if area == WindowControlArea::Close {
                rgb_u8(255, 255, 255)
            } else {
                ink
            };
            div()
                .id(id)
                .group(id)
                .flex()
                .items_center()
                .justify_center()
                .w(px(46.0))
                .h(px(36.0))
                .window_control_area(area)
                .hover(move |s| s.bg(hover))
                .child(
                    icon_svg(icon, 12.0, ink.opacity(0.8))
                        .group_hover(id, move |s| s.text_color(hover_ink)),
                )
        };

        div()
            .flex()
            .flex_row()
            .self_start()
            .flex_shrink_0()
            .child(control(
                "win-min",
                Icon::WindowMinimize,
                WindowControlArea::Min,
                theme.glass_hover,
            ))
            .child(control(
                "win-max",
                if window.is_maximized() {
                    Icon::WindowRestore
                } else {
                    Icon::WindowMaximize
                },
                WindowControlArea::Max,
                theme.glass_hover,
            ))
            .child(control(
                "win-close",
                Icon::WindowClose,
                WindowControlArea::Close,
                rgb_u8(196, 43, 28),
            ))
    }

    pub(super) fn render_titlebar(
        &self,
        theme: &ThemeTokens,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let drag = |id: &'static str| {
            div()
                .id(id)
                .flex_1()
                .h_full()
                .window_control_area(WindowControlArea::Drag)
        };

        let failed_jobs = self.summary.failed_jobs;
        let (unread, alarm) = self.bell.unread();
        let bell = div()
            .relative()
            .flex_shrink_0()
            .child(
                btn_icon(
                    "title-bell",
                    theme,
                    Icon::Bell,
                    38.0,
                    self.notifications_open,
                )
                .named(t!("notifications.notifications"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.notifications_open = !this.notifications_open;
                    if this.notifications_open {
                        this.job_filter = if failed_jobs > 0 { "failed" } else { "all" }.into();
                    }
                    cx.notify();
                })),
            )
            .when(unread > 0, |d| {
                d.child(
                    div()
                        .absolute()
                        .top(px(-2.0))
                        .right(px(-3.0))
                        .min_w(px(17.0))
                        .h(px(17.0))
                        .px(px(4.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(RADIUS_PILL)
                        .bg(if alarm {
                            theme.bell_error_bg
                        } else {
                            theme.accent
                        })
                        .text_size(px(10.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(if alarm {
                            rgb_u8(255, 255, 255)
                        } else {
                            theme.accent_contrast
                        })
                        .child(unread.min(99).to_string()),
                )
            });

        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(TITLEBAR_HEIGHT))
            .pl(px(self.rail_width()))
            .flex()
            .flex_row()
            .items_center()
            .child(drag("drag-left"))
            .child(self.render_search(theme, cx))
            .child(drag("drag-right"))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_shrink_0()
                    .gap(SPACE_2)
                    .pr(SPACE_3)
                    .when(self.settings.offline || self.settings.jobs_paused, |d| {
                        d.child(
                            div()
                                .px(px(12.0))
                                .py(px(5.0))
                                .rounded(RADIUS_SM)
                                .bg(theme.elevated_bg)
                                .text_size(TEXT_SM)
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.warning_text)
                                .child(if self.settings.offline {
                                    t!("common.offline")
                                } else {
                                    t!("shell.downloads_paused")
                                }),
                        )
                    })
                    .children(self.render_update_button(theme, cx))
                    .child(
                        btn_icon("titlebar-couch", theme, Icon::Television, 38.0, false)
                            .named(t!("couch.open_mode"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_couch(window, cx);
                            })),
                    )
                    .child(bell),
            )
            .child(self.window_controls(theme, window))
    }

    /// Floating pill that exists only while background work is running.
    pub(super) fn render_activity_dock(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.is_busy() || self.notifications_open {
            return None;
        }
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(18.0))
                .flex()
                .justify_center()
                .child(
                    div()
                        .id("activity-dock")
                        .occlude()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(SPACE_3)
                        .max_w(px(520.0))
                        .h(px(44.0))
                        .pl(px(16.0))
                        .pr(px(8.0))
                        .rounded(RADIUS_SURFACE)
                        .bg(theme.elevated_bg)
                        .border_1()
                        .border_color(theme.border)
                        .shadow_xl()
                        .child(spinner("dock-spinner", 15.0, theme.accent_text))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(TEXT_BASE)
                                .text_color(theme.text)
                                .child(self.status.clone()),
                        )
                        .child(
                            btn_compact("dock-cancel", theme, t!("common.cancel"), None, false)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.send(Command::Cancel);
                                    cx.notify();
                                })),
                        ),
                )
                .into_any_element(),
        )
    }

    pub(super) fn render_error_toast(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let error = self.error.as_ref()?;
        Some(
            surface_elevated(theme)
                .id("error-toast")
                .occlude()
                .absolute()
                .right(px(20.0))
                .bottom(px(20.0))
                .w(px(400.0))
                .flex_row()
                .items_start()
                .gap(SPACE_3)
                .p(px(16.0))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(icon_svg(Icon::Info, 18.0, theme.error_text))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .child(
                            div()
                                .text_size(TEXT_BASE)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                .child(t!("shell.that_didnt_work")),
                        )
                        .child(
                            div()
                                .text_size(TEXT_SM)
                                .text_color(theme.text_muted)
                                .child(error.clone()),
                        ),
                )
                .child(
                    btn_icon("dismiss-error", theme, Icon::Close, 28.0, false)
                        .named(t!("common.close"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.error = None;
                            cx.notify();
                        })),
                )
                .into_any_element(),
        )
    }
}
