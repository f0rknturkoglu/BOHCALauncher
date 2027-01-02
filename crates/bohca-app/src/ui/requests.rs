//! What BOHCA asked the internet for since it was started, in the settings.
use super::{
    BohcaApp,
    assets::Icon,
    components::{btn_compact, section_group},
    state::format_relative_time,
    theme::{SPACE_1, SPACE_2, SPACE_3, TEXT_BASE, TEXT_SM, ThemeTokens},
};
use bohca_core::{requests, t};
use gpui::{Context, Div, FontWeight, div, prelude::*, px};

const LAST: usize = 20;

/// What a computer is asked for.
fn purpose(host: &str) -> &'static str {
    let is = |names: &[&str]| {
        names.iter().any(|name| {
            (host.strip_suffix(name)).is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
        })
    };
    if is(&["thunderstore.io"]) {
        t!("requests.mods")
    } else if is(&["github.com", "githubusercontent.com"]) {
        t!("requests.updates_and_lists")
    } else if is(&["eikowagenknecht.com"]) {
        t!("wishes.given_away")
    } else if is(&["dolphin-emu.org", "buildbot.libretro.com"]) {
        t!("core.emulators")
    } else if is(&["retroachievements.org"]) {
        t!("achievements.achievements")
    } else if is(&[
        "steamgriddb.com",
        "igdb.com",
        "twitch.tv",
        "howlongtobeat.com",
        "thumbnails.libretro.com",
        "steamstatic.com",
        "ytimg.com",
        "youtube.com",
        "images.gog.com",
        "gog-statics.com",
    ]) {
        t!("requests.pictures_and_information")
    } else if is(&[
        "steampowered.com",
        "steamcommunity.com",
        "gog.com",
        "epicgames.com",
        "epicgames.dev",
        "xboxlive.com",
        "live.com",
        "microsoft.com",
        "gamepass.com",
        "amazon.com",
        "itch.io",
    ]) {
        t!("requests.the_stores")
    } else {
        t!("requests.pictures_and_downloads")
    }
}

impl BohcaApp {
    pub(super) fn render_requests(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> Div {
        let hosts = requests::hosts();
        let mut list = div().flex().flex_col().gap(SPACE_1);
        for (place, host) in hosts.iter().enumerate() {
            let is_open = self.open_host.as_deref() == Some(host.name.as_str());
            let name = host.name.clone();
            list = list.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_3)
                    .py(SPACE_1)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(TEXT_BASE)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text)
                                    .child(host.name.clone()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(TEXT_SM)
                                    .text_color(theme.text_muted)
                                    .child(format!(
                                        "{} · {}",
                                        purpose(&host.name),
                                        format_relative_time(host.last)
                                    )),
                            ),
                    )
                    .child(
                        btn_compact(
                            ("request-host", place),
                            theme,
                            host.count.to_string(),
                            Some(if is_open {
                                Icon::ArrowUp
                            } else {
                                Icon::ArrowDown
                            }),
                            is_open,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_host = (!is_open).then(|| name.clone());
                            cx.notify();
                        })),
                    ),
            );
            if is_open {
                let mut lines = div().flex().flex_col().pl(SPACE_3).pb(SPACE_2).gap(px(2.0));
                for request in requests::last_to(&host.name, LAST) {
                    lines = lines.child(
                        div()
                            .truncate()
                            .text_size(TEXT_SM)
                            .text_color(theme.text_muted)
                            .child(format!(
                                "{}   {} {}",
                                format_relative_time(request.at),
                                request.method,
                                request.path
                            )),
                    );
                }
                list = list.child(lines);
            }
        }
        section_group(theme, t!("requests.title"), t!("requests.note"))
            .when(hosts.is_empty(), |d| {
                d.child(
                    div()
                        .text_size(TEXT_BASE)
                        .text_color(theme.text_muted)
                        .child(t!("requests.none_yet")),
                )
            })
            .child(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_host_is_known_by_its_whole_name() {
        assert_eq!(purpose("thunderstore.io"), t!("requests.mods"));
        assert_eq!(purpose("ccdn.thunderstore.io"), t!("requests.mods"));
        assert_eq!(
            purpose("notthunderstore.io"),
            t!("requests.pictures_and_downloads")
        );
    }
}
