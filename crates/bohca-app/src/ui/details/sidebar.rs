//! Side column of the overview tab: how the game is installed, and what it is.

use super::{DetailTab, hero::metadata_or, page_card};
use crate::ui::reach::Reach;
use crate::{
    ui::{
        BohcaApp,
        assets::Icon,
        components::{btn_compact, btn_icon, icon_svg, pill, section_title},
        state::Surface,
        theme::{RADIUS_MD, SPACE_2, SPACE_3, TEXT_BASE, TEXT_SM, ThemeTokens},
    },
    worker::Command,
};
use bohca_core::t;
use bohca_core::{Game, LaunchTarget, Source};
use bohca_metadata::GameMediaBundle;
use gpui::{
    AnyElement, ClipboardItem, Context, FontWeight, Role, SharedString, div, prelude::*, px,
};
use std::path::{Path, PathBuf};

impl BohcaApp {
    pub(super) fn render_setup_card(
        &self,
        game: &Game,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let profile = self.preferred_profile(game);
        let location = install_location(game);
        let saves = self.save_snapshot_count(game);
        let text = |value: String| {
            div()
                .min_w_0()
                .truncate()
                .text_color(theme.text)
                .child(value)
                .into_any_element()
        };

        let mut stores: Vec<&str> = Vec::new();
        for record in &game.records {
            if !stores.contains(&record.source.name()) {
                stores.push(record.source.name());
            }
        }

        page_card(theme)
            .gap(px(4.0))
            .child(section_title(theme, t!("sidebar.installation_setup")).pb(px(6.0)))
            .child(fact_row(
                theme,
                t!("common.status"),
                text(self.usability(game)),
            ))
            .when_some(location, |d, path| {
                let full = path.display().to_string();
                let copied = full.clone();
                d.child(fact_row(
                    theme,
                    t!("sidebar.location"),
                    div()
                        .id("setup-location")
                        .reach(Role::Button, full.clone())
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .min_w_0()
                        .cursor_pointer()
                        .named(t!("sidebar.click_to_copy", full = full))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                        }))
                        .child(icon_svg(Icon::Folder, 13.0, theme.text_muted))
                        .child(text(short_path(&path)))
                        .into_any_element(),
                ))
            })
            .child(fact_row(
                theme,
                t!("common.library"),
                text(stores.join(", ")),
            ))
            .when_some(profile, |d, profile| {
                d.child(fact_row(
                    theme,
                    t!("sidebar.launches_with"),
                    text(profile.label.clone()),
                ))
            })
            .when(saves > 0, |d| {
                d.child(fact_row(
                    theme,
                    t!("common.saves"),
                    text(format!(
                        "{saves} {}",
                        if saves == 1 { "backup" } else { "backups" }
                    )),
                ))
            })
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(SPACE_2)
                    .pt(px(10.0))
                    .child(
                        btn_compact(
                            "setup-options",
                            theme,
                            t!("sidebar.all_options"),
                            Some(Icon::Filter),
                            false,
                        )
                        .h(px(32.0))
                        .on_click(
                            cx.listener(|this, _, _, cx| {
                                this.show_detail_tab(DetailTab::Launch, cx)
                            }),
                        ),
                    )
                    .child(
                        btn_compact(
                            "setup-saves",
                            theme,
                            t!("common.saves"),
                            Some(Icon::Save),
                            false,
                        )
                        .h(px(32.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.show_detail_tab(DetailTab::Saves, cx);
                        })),
                    ),
            )
    }

    pub(super) fn render_facts_card(
        &self,
        game: &Game,
        media: Option<&GameMediaBundle>,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let joined = |list: Option<&Vec<String>>| {
            list.filter(|values| !values.is_empty())
                .map(|values| values.join(", "))
        };
        let facts: [(&str, &str, Option<String>); 5] = [
            (
                "release_date",
                t!("sidebar.released"),
                media.and_then(|m| m.release_date.clone()),
            ),
            (
                "developers",
                t!("sidebar.developer"),
                joined(media.map(|m| &m.developers)),
            ),
            (
                "publishers",
                t!("common.publisher"),
                joined(media.map(|m| &m.publishers)),
            ),
            (
                "genres",
                t!("sidebar.genres"),
                joined(media.map(|m| &m.genres)),
            ),
            (
                "platforms",
                t!("sidebar.platforms"),
                joined(media.map(|m| &m.platforms)),
            ),
        ];

        let mut card = page_card(theme).gap(px(4.0)).child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .pb(px(6.0))
                .child(section_title(theme, t!("common.details")))
                .child(
                    btn_icon("facts-edit", theme, Icon::Edit, 28.0, false)
                        .named(t!("sidebar.edit_information"))
                        .on_click(cx.listener(|this, _, _, cx| this.open_edit_game(cx))),
                ),
        );
        let mut any = false;
        for (key, label, fallback) in facts {
            // Others list everything that the game was ever made for.
            let console = game.only_console().filter(|_| key == "platforms");
            let value = console.map(|console| console.name().to_owned());
            let Some(value) = value.or_else(|| metadata_or(game, key, fallback)) else {
                continue;
            };
            any = true;
            let locked = game.metadata_locked.iter().any(|k| k == key);
            let value: AnyElement = if key == "genres" {
                chips(theme, value.split(','))
            } else {
                div().text_color(theme.text).child(value).into_any_element()
            };
            card = card.child(fact_row(
                theme,
                label,
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(4.0))
                    .child(value)
                    .when(locked, |d| {
                        d.child(pill(
                            t!("sidebar.edited_by_you"),
                            theme.accent_text,
                            theme.selection_bg,
                        ))
                    })
                    .into_any_element(),
            ));
        }
        for def in &self.settings.custom_fields {
            let Some(value) = game.custom_field(&def.key) else {
                continue;
            };
            any = true;
            card = card.child(fact_row(
                theme,
                def.label.clone(),
                div()
                    .text_color(theme.text)
                    .child(value.to_owned())
                    .into_any_element(),
            ));
        }
        if let Some(features) = media.map(|m| &m.categories).filter(|c| !c.is_empty()) {
            any = true;
            card = card.child(fact_row(
                theme,
                t!("sidebar.features"),
                chips(theme, features.iter().take(8).map(String::as_str)),
            ));
        }
        if !game.tags.is_empty() {
            any = true;
            let mut row = div().flex().flex_row().flex_wrap().gap(px(5.0));
            for tag in &game.tags {
                let target = tag.clone();
                row = row.child(
                    btn_compact(
                        SharedString::from(format!("detail-tag-{tag}")),
                        theme,
                        tag.clone(),
                        None,
                        self.filters.tag == *tag,
                    )
                    .h(px(24.0))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.close_game_details(cx);
                        this.filters.tag = target.clone();
                        this.surface = Surface::Library;
                        this.refilter();
                        cx.notify();
                    })),
                );
            }
            card = card.child(fact_row(
                theme,
                t!("sidebar.collections"),
                row.into_any_element(),
            ));
        }

        let info_id = game.id.clone();
        card.when(!any, |d| {
            d.child(
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(SPACE_3)
                    .child(
                        div()
                            .text_size(TEXT_BASE)
                            .text_color(theme.text_muted)
                            .child(t!("sidebar.nothing_is_known_about_this_game")),
                    )
                    .when(!self.settings.offline, |d| {
                        d.child(
                            btn_compact(
                                "facts-find",
                                theme,
                                t!("sidebar.find_information"),
                                Some(Icon::Search),
                                false,
                            )
                            .h(px(32.0))
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.send(Command::QueueMissing {
                                        games: vec![info_id.clone()],
                                        kinds: vec![],
                                        information: true,
                                        hltb: false,
                                    });
                                    cx.notify();
                                },
                            )),
                        )
                    }),
            )
        })
        .when_some(media.and_then(|m| m.website.clone()), |d, website| {
            d.child(
                div().flex().pt(px(8.0)).child(
                    btn_compact(
                        "details-official-site",
                        theme,
                        t!("sidebar.official_website"),
                        Some(Icon::External),
                        false,
                    )
                    .h(px(32.0))
                    .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&website))),
                ),
            )
        })
    }
}

fn fact_row(theme: &ThemeTokens, label: impl Into<SharedString>, value: AnyElement) -> gpui::Div {
    div()
        .flex()
        .flex_row()
        .items_start()
        .gap(SPACE_3)
        .py(px(7.0))
        .text_size(TEXT_BASE)
        .line_height(px(19.0))
        .child(
            div()
                .w(px(92.0))
                .flex_shrink_0()
                .text_color(theme.text_muted)
                .child(label.into()),
        )
        .child(div().flex_1().min_w_0().child(value))
}

fn chips<'a>(theme: &ThemeTokens, values: impl Iterator<Item = &'a str>) -> AnyElement {
    let mut row = div().flex().flex_row().flex_wrap().gap(px(5.0));
    for value in values.map(str::trim).filter(|v| !v.is_empty()) {
        row = row.child(
            div()
                .px(px(8.0))
                .py(px(1.0))
                .rounded(RADIUS_MD * 0.5)
                .bg(theme.extreme_bg)
                .border_1()
                .border_color(theme.border_subtle)
                .text_size(TEXT_SM)
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.text)
                .child(value.to_owned()),
        );
    }
    row.into_any_element()
}

/// Folder of the installed copy, or of the executable a manual game starts.
fn install_location(game: &Game) -> Option<PathBuf> {
    game.records
        .iter()
        .filter(|r| r.installed)
        .find_map(|r| {
            let place = r.installations.first()?;
            // A console game is a file, and its folder is what can be opened.
            match r.source {
                Source::Emulated => place.parent().map(Path::to_path_buf),
                _ => Some(place.clone()),
            }
        })
        .or_else(|| {
            game.profiles.iter().find_map(|p| match &p.target {
                LaunchTarget::Executable { path, .. } => path.parent().map(Path::to_path_buf),
                _ => None,
            })
        })
}

/// Last two folders of a path, enough to recognise it in a narrow column.
fn short_path(path: &Path) -> String {
    let parts: Vec<_> = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    match parts.as_slice() {
        [.., parent, name] if parts.len() > 3 => format!("…/{parent}/{name}"),
        _ => path.display().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_paths_keep_their_last_two_folders() {
        assert_eq!(
            short_path(Path::new("C:/Steam/steamapps/common/Portal 2")),
            "…/common/Portal 2"
        );
        assert_eq!(short_path(Path::new("game")), "game");
    }
}
