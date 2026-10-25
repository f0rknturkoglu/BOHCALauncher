//! Library statistics and analytics view.
use super::*;
use bohca_core::{ArtworkKind, CompletionStyle, Source};
use std::collections::BTreeMap;

impl App {
    pub(super) fn stats(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default()
            .frame(branding::page_frame(ui))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Library Statistics & Analytics").heading().size(22.));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(egui::Button::new("← Back to Library").min_size(Vec2::new(130., 32.)))
                            .on_hover_text("Return to your games library")
                            .clicked()
                        {
                            self.surface = Surface::Library;
                        }
                    });
                });
                ui.weak("Comprehensive breakdown of your unified multi-store catalog, backlog hours, and storefront distribution.");
                ui.add_space(12.);

                egui::ScrollArea::vertical()
                    .id_salt("stats-scroll-area")
                    .show(ui, |ui| {
                        self.render_stats_content(ui);
                    });
            });
    }

    fn render_stats_content(&mut self, ui: &mut egui::Ui) {
        let total_games = self.data.games.len();
        if total_games == 0 {
            ui.label("Your library is currently empty. Connect your storefront accounts or scan local games to see analytics.");
            return;
        }

        let installed_games = self.data.games.iter().filter(|g| g.installed()).count();
        let installed_pct = (installed_games as f32 / total_games as f32 * 100.0).round() as u32;

        let total_playtime_secs: i64 = self
            .data
            .games
            .iter()
            .map(|g| {
                let imported = g
                    .records
                    .iter()
                    .filter_map(|r| r.imported_playtime_seconds)
                    .sum::<i64>();
                imported + g.observed_seconds
            })
            .sum();
        let total_playtime_hours = total_playtime_secs / 3600;
        let total_playtime_days = total_playtime_hours / 24;

        // Backlog calculations (sum of MainStory for uninstalled or unplayed games)
        let mut backlog_main_secs: i64 = 0;
        let mut backlog_extra_secs: i64 = 0;
        let mut backlog_comp_secs: i64 = 0;
        let mut games_with_hltb = 0;

        let mut quick_bites = 0; // < 5h
        let mut short_games = 0; // 5-15h
        let mut medium_games = 0; // 15-40h
        let mut long_games = 0; // 40-100h
        let mut epic_games = 0; // > 100h

        for game in &self.data.games {
            let mut has_hltb = false;
            for ct in &game.completion_times {
                has_hltb = true;
                match ct.style {
                    CompletionStyle::MainStory => {
                        backlog_main_secs += ct.seconds;
                        let h = ct.seconds / 3600;
                        if h < 5 {
                            quick_bites += 1;
                        } else if h < 15 {
                            short_games += 1;
                        } else if h < 40 {
                            medium_games += 1;
                        } else if h < 100 {
                            long_games += 1;
                        } else {
                            epic_games += 1;
                        }
                    }
                    CompletionStyle::MainExtra => backlog_extra_secs += ct.seconds,
                    CompletionStyle::Completionist => backlog_comp_secs += ct.seconds,
                    CompletionStyle::AllStyles => {}
                }
            }
            if has_hltb {
                games_with_hltb += 1;
            }
        }

        let backlog_hours = backlog_main_secs / 3600;
        let backlog_days = backlog_hours / 24;

        // 1. KPI Cards Row
        let cols = if ui.available_width() >= 960. {
            4
        } else if ui.available_width() >= 520. {
            2
        } else {
            1
        };
        let card_w = (ui.available_width() - 12.0 * (cols - 1) as f32) / cols as f32;

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;

            // Card 1: Total Games
            self.stat_kpi_card(
                ui,
                card_w,
                "TOTAL GAMES",
                &total_games.to_string(),
                &format!("{} uninstalled", total_games - installed_games),
                ui.visuals().selection.stroke.color,
            );

            // Card 2: Installed
            self.stat_kpi_card(
                ui,
                card_w,
                "INSTALLED",
                &format!("{installed_games} ({installed_pct}%)"),
                "Ready to play immediately",
                Color32::from_rgb(52, 199, 89),
            );

            if cols >= 3 {
                // Card 3: Total Playtime
                self.stat_kpi_card(
                    ui,
                    card_w,
                    "PLAYTIME LOGGED",
                    &format!("{total_playtime_hours} hrs"),
                    &format!("{total_playtime_days} days of recorded play"),
                    Color32::from_rgb(0, 122, 255),
                );
            }

            if cols >= 4 {
                // Card 4: Backlog
                self.stat_kpi_card(
                    ui,
                    card_w,
                    "BACKLOG ESTIMATE",
                    &format!("{backlog_hours} hrs"),
                    &format!("{backlog_days} days to beat main stories"),
                    GOLD,
                );
            }
        });

        ui.add_space(18.);

        // 2. Storefront Ecosystem Breakdown
        branding::group(
            ui,
            "Storefront Distribution",
            "Game distribution across connected launcher ecosystems and local stores",
            |ui| {
                let mut counts = BTreeMap::new();
                for &source in &Source::ALL {
                    let total = self
                        .data
                        .games
                        .iter()
                        .filter(|g| g.records.iter().any(|r| r.source == source))
                        .count();
                    let installed = self
                        .data
                        .games
                        .iter()
                        .filter(|g| g.records.iter().any(|r| r.source == source && r.installed))
                        .count();
                    if total > 0 {
                        counts.insert(source, (total, installed));
                    }
                }

                if counts.is_empty() {
                    ui.weak("No store connections observed yet.");
                    return;
                }

                // Render colored proportional distribution bar
                let bar_h = 16.0;
                let (bar_rect, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), bar_h),
                    egui::Sense::hover(),
                );
                ui.painter()
                    .rect_filled(bar_rect, 6.0, ui.visuals().faint_bg_color);

                let total_observations: usize = counts.values().map(|(t, _)| *t).sum();
                if total_observations > 0 {
                    let mut cur_x = bar_rect.left();
                    for (&source, &(count, _)) in &counts {
                        let width = (count as f32 / total_observations as f32) * bar_rect.width();
                        if width > 1.0 {
                            let seg_rect = egui::Rect::from_min_max(
                                egui::pos2(cur_x, bar_rect.top()),
                                egui::pos2(cur_x + width, bar_rect.bottom()),
                            );
                            let color = store_brand_color(source);
                            ui.painter().rect_filled(seg_rect, 3.0, color);
                            cur_x += width;
                        }
                    }
                }

                ui.add_space(12.);

                // Store Cards Grid
                let store_cols = if ui.available_width() >= 1000. {
                    4
                } else if ui.available_width() >= 680. {
                    3
                } else if ui.available_width() >= 440. {
                    2
                } else {
                    1
                };
                let store_w =
                    (ui.available_width() - 10.0 * (store_cols - 1) as f32) / store_cols as f32;

                let entries: Vec<_> = counts.into_iter().collect();
                for chunk in entries.chunks(store_cols) {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        for &(source, (total, installed)) in chunk {
                            let (card_rect, _) = ui.allocate_exact_size(
                                egui::vec2(store_w, 72.0),
                                egui::Sense::hover(),
                            );
                            ui.painter()
                                .rect_filled(card_rect, 8.0, ui.visuals().faint_bg_color);
                            ui.painter().rect_stroke(
                                card_rect,
                                8.0,
                                ui.visuals().widgets.noninteractive.bg_stroke,
                                egui::StrokeKind::Inside,
                            );

                            let mut inner = ui.new_child(
                                egui::UiBuilder::new()
                                    .id_salt(("store-stat", source.key()))
                                    .max_rect(card_rect.shrink(10.0))
                                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                            );
                            branding::source_logo(&mut inner, source, 28.0);
                            inner.add_space(8.0);
                            inner.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(source.name()).strong().size(14.0));
                                    let badge_color = store_brand_color(source);
                                    let (dot_rect, _) = ui.allocate_exact_size(
                                        egui::vec2(8.0, 8.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter()
                                        .circle_filled(dot_rect.center(), 4.0, badge_color);
                                });
                                ui.label(
                                    RichText::new(format!("{total} games · {installed} installed"))
                                        .small()
                                        .weak(),
                                );
                            });
                        }
                    });
                    ui.add_space(8.0);
                }
            },
        );

        ui.add_space(14.);

        // 3. HowLongToBeat Backlog & Time Investment Analytics
        branding::group(
            ui,
            "HowLongToBeat™ Backlog & Time Investment",
            &format!("{games_with_hltb} of {total_games} games have community completion times"),
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    let pill_w = (ui.available_width() - 20.0) / 3.0;

                    // Main Story
                    self.backlog_style_pill(
                        ui,
                        pill_w,
                        "Main Story",
                        backlog_main_secs / 3600,
                        "Average campaign run time",
                        GOLD,
                    );

                    // Main + Extra
                    self.backlog_style_pill(
                        ui,
                        pill_w,
                        "Main + Extra",
                        backlog_extra_secs / 3600,
                        "Story plus side quests and extras",
                        Color32::from_rgb(88, 86, 214),
                    );

                    // Completionist
                    self.backlog_style_pill(
                        ui,
                        pill_w,
                        "Completionist",
                        backlog_comp_secs / 3600,
                        "100% achievements & full exploration",
                        Color32::from_rgb(255, 149, 0),
                    );
                });

                ui.add_space(14.);
                ui.label(RichText::new("Game Duration Breakdown (Main Story)").strong());
                ui.add_space(4.);

                ui.horizontal_wrapped(|ui| {
                    duration_tag(
                        ui,
                        "Quick Bites (< 5h)",
                        quick_bites,
                        Color32::from_rgb(52, 199, 89),
                    );
                    duration_tag(
                        ui,
                        "Short (5–15h)",
                        short_games,
                        Color32::from_rgb(0, 199, 190),
                    );
                    duration_tag(
                        ui,
                        "Medium (15–40h)",
                        medium_games,
                        Color32::from_rgb(0, 122, 255),
                    );
                    duration_tag(
                        ui,
                        "Long (40–100h)",
                        long_games,
                        Color32::from_rgb(175, 82, 222),
                    );
                    duration_tag(
                        ui,
                        "Endless (> 100h)",
                        epic_games,
                        Color32::from_rgb(255, 45, 85),
                    );
                });
            },
        );

        ui.add_space(14.);

        // 4. Library Completeness & Curation Health
        branding::group(
            ui,
            "Library Quality & Coverage",
            "Artwork, descriptions, and structured metadata coverage",
            |ui| {
                let grid_covers = self
                    .data
                    .games
                    .iter()
                    .filter(|g| g.assets.iter().any(|a| a.kind == ArtworkKind::Grid))
                    .count();
                let hero_backgrounds = self
                    .data
                    .games
                    .iter()
                    .filter(|g| g.assets.iter().any(|a| a.kind == ArtworkKind::Hero))
                    .count();
                let logos = self
                    .data
                    .games
                    .iter()
                    .filter(|g| g.assets.iter().any(|a| a.kind == ArtworkKind::Logo))
                    .count();
                let descriptions = self
                    .data
                    .games
                    .iter()
                    .filter(|g| !g.description.trim().is_empty())
                    .count();

                let avail = ui.available_width();
                let card_w = if avail > 560. {
                    (avail - 16.0) / 2.0
                } else {
                    avail - 8.0
                };
                ui.horizontal_wrapped(|ui| {
                    coverage_bar(
                        ui,
                        card_w,
                        "Cover Artwork (Grids)",
                        grid_covers,
                        total_games,
                    );
                    coverage_bar(
                        ui,
                        card_w,
                        "Hero Backgrounds",
                        hero_backgrounds,
                        total_games,
                    );
                    coverage_bar(ui, card_w, "Clear Logos", logos, total_games);
                    coverage_bar(ui, card_w, "Descriptions", descriptions, total_games);
                });

                ui.add_space(10.);
                if ui
                    .add_enabled(
                        !self.settings.offline,
                        egui::Button::new("✨ Fill Missing Metadata & Artwork"),
                    )
                    .on_hover_text("Automatically query SteamGridDB and IGDB for games lacking artwork or details")
                    .clicked()
                {
                    self.fill_missing(self.data.games.iter().map(|g| g.id.clone()).collect(), true);
                }
            },
        );
    }

    fn stat_kpi_card(
        &self,
        ui: &mut egui::Ui,
        width: f32,
        title: &str,
        value: &str,
        subtitle: &str,
        accent: Color32,
    ) {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 88.0), egui::Sense::hover());
        ui.painter()
            .rect_filled(rect, 10.0, ui.visuals().faint_bg_color);
        ui.painter().rect_stroke(
            rect,
            10.0,
            egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color),
            egui::StrokeKind::Inside,
        );

        // Accent top line
        let line_rect =
            egui::Rect::from_min_max(rect.min, egui::pos2(rect.max.x, rect.min.y + 3.0));
        ui.painter().rect_filled(line_rect, 2.0, accent);

        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("kpi", title))
                .max_rect(rect.shrink(12.0))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.label(RichText::new(title).size(11.0).strong().weak());
        child.add_space(2.0);
        child.label(RichText::new(value).font(egui::FontId::new(
            22.0,
            egui::FontFamily::Name("BOHCA Strong".into()),
        )));
        child.label(RichText::new(subtitle).size(11.0).weak());
    }

    fn backlog_style_pill(
        &self,
        ui: &mut egui::Ui,
        width: f32,
        label: &str,
        hours: i64,
        description: &str,
        accent: Color32,
    ) {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 76.0), egui::Sense::hover());
        ui.painter()
            .rect_filled(rect, 8.0, ui.visuals().faint_bg_color);
        ui.painter().rect_stroke(
            rect,
            8.0,
            ui.visuals().widgets.noninteractive.bg_stroke,
            egui::StrokeKind::Inside,
        );

        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("backlog-pill", label))
                .max_rect(rect.shrink(10.0))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.horizontal(|ui| {
            ui.label(RichText::new(label).strong().size(13.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{hours} hrs"))
                        .color(accent)
                        .strong()
                        .size(15.0),
                );
            });
        });
        child.add_space(4.0);
        child.label(RichText::new(description).small().weak());
    }
}

fn store_brand_color(source: Source) -> Color32 {
    match source {
        Source::Steam => Color32::from_rgb(102, 192, 244),
        Source::Epic => Color32::from_rgb(88, 88, 88),
        Source::Gog => Color32::from_rgb(168, 85, 247),
        Source::Xbox => Color32::from_rgb(34, 197, 94),
        Source::Ubisoft => Color32::from_rgb(0, 112, 255),
        Source::BattleNet => Color32::from_rgb(0, 154, 228),
        Source::Itch => Color32::from_rgb(250, 92, 92),
        Source::Ea => Color32::from_rgb(255, 94, 54),
        Source::Rockstar => Color32::from_rgb(252, 163, 17),
        Source::Amazon => Color32::from_rgb(255, 153, 0),
        Source::Manual => Color32::from_rgb(100, 116, 139),
    }
}

fn duration_tag(ui: &mut egui::Ui, title: &str, count: usize, color: Color32) {
    egui::Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .corner_radius(6)
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                ui.painter().circle_filled(dot.center(), 3.5, color);
                ui.label(RichText::new(title).small());
                ui.label(RichText::new(count.to_string()).strong().small());
            });
        });
}

fn coverage_bar(ui: &mut egui::Ui, width: f32, label: &str, count: usize, total: usize) {
    let pct = if total > 0 {
        (count as f32 / total as f32 * 100.0).round() as u32
    } else {
        0
    };
    egui::Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .corner_radius(8)
        .stroke(egui::Stroke::new(
            1.0,
            ui.visuals().widgets.noninteractive.bg_stroke.color,
        ))
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(width);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(label).strong().size(13.));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{pct}% ({count}/{total})"))
                                .small()
                                .weak(),
                        );
                    });
                });
                ui.add_space(8.0);
                let bar_w = (width - 24.0).max(180.0);
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(bar_w, 6.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(rect, 3.0, Color32::from_black_alpha(40));
                let filled_w = (rect.width() * (pct as f32 / 100.0)).clamp(0.0, rect.width());
                if filled_w > 0.0 {
                    let filled_rect = egui::Rect::from_min_max(
                        rect.min,
                        egui::pos2(rect.min.x + filled_w, rect.max.y),
                    );
                    ui.painter()
                        .rect_filled(filled_rect, 3.0, ui.visuals().selection.stroke.color);
                }
            });
        });
}
