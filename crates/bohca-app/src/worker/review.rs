//! The picture of a year: drawn on this PC and only ever saved where the person wants it.
use super::{Context, Database, DecodedImage, Path, PathBuf, Result, decode_with_ambient};
use bohca_core::{
    activity::{Day, Review, day, level, month_name, short_month, weekday},
    i18n::decimal,
    t,
};
use resvg::{tiny_skia, usvg};
use std::{fmt::Write, sync::Arc};

const WIDTH: u32 = 1080;
const HEIGHT: u32 = 1350;
const EDGE: f32 = 72.0;
const MOST_GAMES: usize = 5;
const GOLD: &str = "#f7be4e";
const TEXT: &str = "#f4f5f8";
const MUTED: &str = "#a7adbb";

/// What a finished picture is made of.
pub struct Picture {
    pub year: i32,
    /// Every year there is one for, the newest first.
    pub years: Vec<i32>,
    /// Nothing when there is nothing to show about the year.
    pub drawn: Option<Drawn>,
    /// The same as a story, a page for each thing. Empty when there is nothing to tell.
    pub story: Vec<Slide>,
}

/// One page of the story.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Slide {
    pub kicker: String,
    pub big: String,
    pub line: String,
    /// Whose pictures belong to it.
    pub game: Option<String>,
    /// Names with an amount, and how long its bar is.
    pub bars: Vec<(String, String, f32)>,
}

pub struct Drawn {
    pub png: Arc<Vec<u8>>,
    pub preview: DecodedImage,
}

/// Everything the drawing needs, so that it does not hold up the library.
pub struct Facts {
    review: Review,
    years: Vec<i32>,
    /// The title of the most played games with the time, or without any time
    /// with the achievements unlocked in them.
    games: Vec<(String, i64)>,
    /// The first of them.
    most_played: Option<String>,
    cover: Option<PathBuf>,
    rarest_game: Option<String>,
}

/// A game that was begun on New Year's Eve belongs to the old year, but its hours after
/// midnight are in the new one.
fn games_in(review: &Review) -> usize {
    (review.games.len())
        .max(review.unlocked_in.len())
        .max(usize::from(review.days_played() > 0))
}

pub fn facts(db: &Database, year: Option<i32>) -> Result<Facts> {
    let years = db.review_years()?;
    let newest = years.first().copied().unwrap_or_default();
    // In January there is more to see in the year before.
    let year = match year {
        Some(year) => year,
        None if db.review(newest)?.activity.days.is_empty() => {
            years.get(1).copied().unwrap_or(newest)
        }
        None => newest,
    };
    let review = db.review(year)?;
    let library = db.library()?;
    let game = |id: &str| library.iter().find(|game| game.id == id);
    // Before BOHCA counted time, achievements still tell what was played.
    let by_time = !review.games.is_empty();
    let ranked: Vec<_> = if by_time {
        review.games.clone()
    } else {
        (review.unlocked_in.iter())
            .map(|(id, unlocked)| (id.clone(), i64::from(*unlocked)))
            .collect()
    };
    let mut cover = None;
    let mut most_played = None;
    let mut games = Vec::new();
    for (id, amount) in &ranked {
        let Some(game) = game(id) else { continue };
        if games.is_empty() {
            cover = game.thumbnail.clone();
            most_played = Some(id.clone());
        }
        games.push((game.title.clone(), *amount));
        if games.len() == MOST_GAMES {
            break;
        }
    }
    let rarest_game = (review.rarest.as_ref())
        .and_then(|rarest| game(&rarest.game))
        .map(|game| game.title.clone());
    Ok(Facts {
        review,
        years,
        games,
        most_played,
        cover,
        rarest_game,
    })
}

pub fn draw(facts: &Facts) -> Result<Picture> {
    let review = &facts.review;
    let drawn = if review.activity.days.is_empty() {
        None
    } else {
        Some(paint(facts)?)
    };
    Ok(Picture {
        year: review.year,
        years: facts.years.clone(),
        drawn,
        story: story(facts),
    })
}

/// What a page has nothing to say about is left out.
fn story(facts: &Facts) -> Vec<Slide> {
    let review = &facts.review;
    let mut all = Vec::new();
    if review.activity.days.is_empty() {
        return all;
    }
    let seconds = review.seconds();
    let games = games_in(review);
    all.push(Slide {
        kicker: t!("review.my_year_in_games").into(),
        big: review.year.to_string(),
        game: facts.most_played.clone(),
        ..Slide::default()
    });
    let amount = |amount: i64| {
        if seconds > 0 {
            whole_hours(amount)
        } else {
            amount.to_string()
        }
    };
    if seconds > 0 {
        let days = review.days_played();
        all.push(Slide {
            kicker: t!("story.in_all").into(),
            big: whole_hours(seconds),
            line: format!(
                "{}  ·  {}",
                t!("collections.count_games", count = games),
                t!("wishes.days", count = days)
            ),
            ..Slide::default()
        });
    }
    if let Some((title, most)) = facts.games.first() {
        all.push(Slide {
            kicker: t!("story.game_of_the_year").into(),
            big: title.clone(),
            line: if seconds > 0 {
                whole_hours(*most)
            } else {
                t!("review.unlocked", count = *most)
            },
            game: facts.most_played.clone(),
            ..Slide::default()
        });
        if facts.games.len() > 2 {
            let longest = (*most).max(1) as f32;
            all.push(Slide {
                kicker: t!("story.most_played").into(),
                big: t!("story.top", count = facts.games.len()),
                bars: (facts.games.iter())
                    .map(|(title, time)| (title.clone(), amount(*time), *time as f32 / longest))
                    .collect(),
                ..Slide::default()
            });
        }
    }
    if let Some((best, time)) = review.best_month() {
        let months: Vec<(u32, i64)> = (1..=12).map(|month| (month, review.month(month))).collect();
        all.push(Slide {
            kicker: t!("story.busiest_month").into(),
            big: month_name(best).into(),
            line: whole_hours(time),
            bars: (months.into_iter())
                .filter(|(_, seconds)| *seconds > 0)
                .map(|(month, seconds)| {
                    let share = seconds as f32 / time.max(1) as f32;
                    (month_name(month).into(), whole_hours(seconds), share)
                })
                .collect(),
            ..Slide::default()
        });
    }
    let streak = review.activity.streaks().0;
    if streak > 2 {
        all.push(Slide {
            kicker: t!("story.longest_run").into(),
            big: t!("wishes.days", count = streak),
            line: t!("story.without_a_break").into(),
            ..Slide::default()
        });
    }
    if review.unlocked > 0 {
        let rarest = (review.rarest.as_ref()).zip(facts.rarest_game.as_ref());
        all.push(Slide {
            kicker: t!("review.achievements").into(),
            big: t!("review.unlocked", count = review.unlocked),
            line: rarest.map_or_else(String::new, |(rarest, game)| {
                let share = rarest.achievement.rarity.unwrap_or_default();
                t!(
                    "review.rarest",
                    name = rarest.achievement.name,
                    game = game,
                    percent = decimal(f64::from(share), 1)
                )
            }),
            game: (review.rarest.as_ref()).map(|rarest| rarest.game.clone()),
            ..Slide::default()
        });
    }
    all
}

fn paint(facts: &Facts) -> Result<Drawn> {
    // Without a cover the picture simply has none.
    let cover = (facts.cover.as_deref()).and_then(|path| read_cover(path).ok());
    let (cover, glow) = match cover {
        Some((png, glow)) => (Some(png), glow),
        None => (None, [247, 190, 78]),
    };
    let svg = layout(facts, cover.is_some(), glow);
    let mut fonts = usvg::fontdb::Database::new();
    // Titles may be in scripts the interface's own typeface does not have.
    fonts.load_system_fonts();
    for font in crate::ui::assets::interface_fonts() {
        fonts.load_font_data(font.into_owned());
    }
    let logo = usvg::Tree::from_data(
        include_bytes!("../../assets/brand/bohca-logo.svg"),
        &usvg::Options::default(),
    )
    .context(t!("worker.the_picture_could_not_be_drawn"))?;
    let options = usvg::Options {
        font_family: "Geist".into(),
        fontdb: Arc::new(fonts),
        image_href_resolver: usvg::ImageHrefResolver {
            // Nothing is ever read from disk or the network by the drawing itself.
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(move |name, _| match name {
                "cover" => cover.clone().map(usvg::ImageKind::PNG),
                "logo" => Some(usvg::ImageKind::SVG(logo.clone())),
                _ => None,
            }),
        },
        ..Default::default()
    };
    let tree = usvg::Tree::from_str(&svg, &options)
        .context(t!("worker.the_picture_could_not_be_drawn"))?;
    let mut canvas = tiny_skia::Pixmap::new(WIDTH, HEIGHT)
        .context(t!("worker.the_picture_could_not_be_drawn"))?;
    resvg::render(
        &tree,
        tiny_skia::Transform::identity(),
        &mut canvas.as_mut(),
    );
    let png = canvas
        .encode_png()
        .context(t!("worker.the_picture_could_not_be_drawn"))?;
    // The background covers everything, so no pixel is transparent.
    let preview = decode_with_ambient(WIDTH as usize, HEIGHT as usize, canvas.take(), true);
    Ok(Drawn {
        png: Arc::new(png),
        preview,
    })
}

fn read_cover(path: &Path) -> Result<(Arc<Vec<u8>>, [u8; 3])> {
    let (width, height, pixels) = bohca_metadata::decode_thumbnail(path)?;
    let image = image::RgbaImage::from_raw(width as u32, height as u32, pixels.clone())
        .context(t!("worker.the_picture_could_not_be_drawn"))?;
    let mut png = std::io::Cursor::new(Vec::new());
    image.write_to(&mut png, image::ImageFormat::Png)?;
    let colors = decode_with_ambient(width, height, pixels, false).ambient;
    let glow = colors.map_or([247, 190, 78], |colors| colors.dominant);
    Ok((Arc::new(png.into_inner()), glow))
}

fn escaped(text: &str) -> String {
    (text.chars().filter(|c| !c.is_control()))
        .map(|c| match c {
            '&' => "&amp;".to_owned(),
            '<' => "&lt;".to_owned(),
            '>' => "&gt;".to_owned(),
            other => other.to_string(),
        })
        .collect()
}

/// Shortens a text that would be wider than `room`, by how wide letters usually are.
fn fitting(text: &str, size: f32, room: f32) -> String {
    let wide = |c: char| match c {
        'i' | 'l' | 'j' | 't' | 'f' | 'r' | 'I' | ' ' | '.' | ',' | ':' | '\'' | '-' => 0.33,
        'm' | 'w' | 'M' | 'W' => 0.88,
        c if c.is_uppercase() => 0.7,
        c if c as u32 > 0x2e80 => 1.0,
        _ => 0.58,
    };
    let mut used = 0.0;
    for (at, c) in text.char_indices() {
        used += wide(c) * size;
        if used > room {
            let mut short = text[..at].trim_end().to_owned();
            // Room for the dots.
            short.pop();
            return format!("{}…", short.trim_end());
        }
    }
    text.to_owned()
}

struct Page(String);

impl Page {
    fn text(&mut self, x: f32, y: f32, size: f32, weight: u32, color: &str, text: &str) {
        let text = escaped(text);
        let _ = write!(
            self.0,
            r#"<text x="{x}" y="{y}" font-size="{size}" font-weight="{weight}" fill="{color}">{text}</text>"#
        );
    }

    fn block(&mut self, [x, y, w, h]: [f32; 4], round: f32, fill: &str, opacity: f32) {
        let _ = write!(
            self.0,
            r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{round}" fill="{fill}" fill-opacity="{opacity}"/>"#
        );
    }
}

fn layout(facts: &Facts, has_cover: bool, [r, g, b]: [u8; 3]) -> String {
    let review = &facts.review;
    let wide = WIDTH as f32 - 2.0 * EDGE;
    let mut page = Page(format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{WIDTH}" height="{HEIGHT}" font-family="Geist"><defs><radialGradient id="glow" cx="0.82" cy="0.1" r="0.85"><stop offset="0" stop-color="rgb({r},{g},{b})" stop-opacity="0.55"/><stop offset="1" stop-color="rgb({r},{g},{b})" stop-opacity="0"/></radialGradient><clipPath id="cover"><rect x="{EDGE}" y="462" width="280" height="420" rx="14"/></clipPath></defs><rect width="{WIDTH}" height="{HEIGHT}" fill="#0a0c11"/><rect width="{WIDTH}" height="{HEIGHT}" fill="url(#glow)"/><image x="{EDGE}" y="64" width="52" height="52" xlink:href="logo"/>"##
    ));
    page.text(140.0, 101.0, 32.0, 700, TEXT, "BOHCA");
    let year = review.year.to_string();
    page.text(EDGE - 8.0, 286.0, 190.0, 700, TEXT, &year);
    page.text(EDGE, 344.0, 34.0, 500, MUTED, t!("review.my_year_in_games"));

    let seconds = review.seconds();
    let headline = if seconds > 0 {
        t!("review.played", time = whole_hours(seconds))
    } else {
        t!("review.unlocked", count = review.unlocked)
    };
    page.text(EDGE, 424.0, 56.0, 700, GOLD, &headline);

    // The most played games, the first with its cover.
    let left = if has_cover { EDGE + 324.0 } else { EDGE };
    let room = EDGE + wide - left;
    if has_cover {
        page.0.push_str(&format!(r##"<image x="{EDGE}" y="462" width="280" height="420" preserveAspectRatio="xMidYMid slice" clip-path="url(#cover)" xlink:href="cover"/>"##));
    }
    let most = facts.games.first().map_or(1, |(_, amount)| *amount).max(1);
    let mut y = 494.0;
    for (title, amount) in &facts.games {
        let told = if seconds > 0 {
            whole_hours(*amount)
        } else {
            amount.to_string()
        };
        page.text(
            left,
            y,
            30.0,
            600,
            TEXT,
            &fitting(title, 30.0, room - 130.0),
        );
        let _ = write!(
            page.0,
            r#"<text x="{}" y="{y}" font-size="26" font-weight="500" fill="{MUTED}" text-anchor="end">{}</text>"#,
            left + room,
            escaped(&told)
        );
        page.block([left, y + 18.0, room, 9.0], 4.5, "#ffffff", 0.1);
        let share = (*amount as f32 / most as f32).clamp(0.02, 1.0);
        page.block([left, y + 18.0, room * share, 9.0], 4.5, GOLD, 1.0);
        y += 84.0;
    }

    // Four numbers.
    let games = games_in(review);
    let figures = [
        (games, t!("review.games")),
        (review.days_played(), t!("review.days_played")),
        (
            review.activity.streaks().0 as usize,
            t!("review.days_in_a_row"),
        ),
        (review.unlocked as usize, t!("review.achievements")),
    ];
    // The days say nothing about a year without any counted time.
    let known = (figures.into_iter().enumerate())
        .filter(|(place, (number, _))| *number > 0 && (seconds > 0 || matches!(place, 0 | 3)))
        .map(|(_, figure)| figure);
    for (place, (number, label)) in known.enumerate() {
        let x = EDGE + place as f32 * wide / 4.0;
        page.text(x, 984.0, 60.0, 700, TEXT, &number.to_string());
        page.text(x, 1020.0, 24.0, 500, MUTED, label);
    }

    draw_days(&mut page, review, wide);

    let mut notes = Vec::new();
    if let Some((month, seconds)) = review.best_month() {
        notes.push(t!(
            "review.best_month",
            month = month_name(month),
            time = whole_hours(seconds)
        ));
    }
    if let (Some(rarest), Some(game)) = (&review.rarest, &facts.rarest_game) {
        let share = rarest.achievement.rarity.unwrap_or_default();
        notes.push(t!(
            "review.rarest",
            name = rarest.achievement.name,
            game = game,
            percent = decimal(f64::from(share), 1)
        ));
    }
    for (place, note) in notes.iter().enumerate() {
        let y = 1268.0 + place as f32 * 36.0;
        page.text(EDGE, y, 25.0, 500, MUTED, &fitting(note, 25.0, wide));
    }
    page.0.push_str("</svg>");
    page.0
}

/// Every day of the year as a small square, a column for each week.
fn draw_days(page: &mut Page, review: &Review, wide: f32) {
    let first = day(review.year, 1, 1);
    let last = day(review.year, 12, 31);
    let start = first - weekday(first);
    let step = wide / 54.0;
    for at in first..=last {
        let (week, row) = ((at - start) / 7, weekday(at));
        let place = [
            EDGE + week as f32 * step,
            1092.0 + row as f32 * step,
            step - 3.4,
            step - 3.4,
        ];
        let total = review.activity.days.get(&at).copied().unwrap_or_default();
        let (fill, opacity) = match level(total) {
            0 => ("#ffffff", 0.08),
            1 => (GOLD, 0.3),
            2 => (GOLD, 0.52),
            3 => (GOLD, 0.76),
            _ => (GOLD, 1.0),
        };
        page.block(place, 3.0, fill, opacity);
    }
    for month in 1..=12 {
        let week: Day = (day(review.year, month, 1) - start) / 7;
        let x = EDGE + week as f32 * step;
        page.text(x, 1080.0, 18.0, 500, MUTED, &short_month(month));
    }
}

fn whole_hours(seconds: i64) -> String {
    match seconds / 3_600 {
        0 => t!("cards.m_min", m = (seconds / 60).max(1)),
        hours => t!("common.hours_h", hours = hours),
    }
}

/// Asks where to and writes the picture there.
pub fn save(year: i32, png: &[u8]) -> Result<Option<PathBuf>> {
    let chosen = rfd::FileDialog::new()
        .add_filter("PNG", &["png"])
        .set_file_name(format!("BOHCA {year}.png"))
        .save_file();
    if let Some(path) = &chosen {
        std::fs::write(path, png)
            .with_context(|| t!("worker.could_not_write", path = path.display()))?;
    }
    Ok(chosen)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bohca_core::activity::{Activity, Played};

    fn sample() -> Facts {
        let mut activity = Activity::default();
        for n in 0..90 {
            let at = i64::from(day(2026, 1, 1) + n * 4) * 86_400 + 60_000;
            let played = Played {
                game: format!("game {}", n % 7),
                started_at: at,
                started_local: at,
                seconds: 900 * i64::from(n % 20 + 1),
            };
            activity.add(&played);
            activity.sessions.push(played);
        }
        Facts {
            review: Review::new(2026, activity),
            years: vec![2026],
            games: vec![
                ("Tom & Jerry <3".into(), 400_000),
                (
                    "A title that is far too long to fit on one line of it".into(),
                    90_000,
                ),
            ],
            most_played: Some("game 1".into()),
            cover: None,
            rarest_game: None,
        }
    }

    #[test]
    fn a_year_becomes_a_story() {
        let mut facts = sample();
        let pages = story(&facts);
        assert_eq!(pages[0].big, "2026");
        assert_eq!(pages[2].big, "Tom & Jerry <3");
        assert_eq!(pages[2].game.as_deref(), Some("game 1"));
        // Two games make no list, and nothing was unlocked.
        let month = &pages[3];
        assert_eq!(month.bars.len(), 12);
        assert!(
            month
                .bars
                .iter()
                .all(|(_, _, share)| (0.0..=1.0).contains(share))
        );
        assert_eq!(pages.len(), 4);
        facts.games.push(("Third".into(), 1));
        assert_eq!(story(&facts).len(), 5);
        facts.review = Review::new(2026, Activity::default());
        assert!(story(&facts).is_empty());
    }

    #[test]
    fn a_year_becomes_a_picture() -> Result<()> {
        let picture = draw(&sample())?;
        let drawn = picture.drawn.context("a picture")?;
        assert!(drawn.png.starts_with(b"\x89PNG"));
        assert_eq!((drawn.preview.width, drawn.preview.height), (WIDTH, HEIGHT));
        assert!(
            drawn
                .preview
                .bgra
                .iter()
                .skip(3)
                .step_by(4)
                .all(|a| *a == 255)
        );
        // The days near the bottom are drawn too.
        let row = 4 * WIDTH as usize;
        let days = &drawn.preview.bgra[1_092 * row..1_210 * row];
        assert!(days.as_chunks::<4>().0.iter().any(|p| p[2] > 200));
        Ok(())
    }

    #[test]
    fn an_empty_year_has_no_picture() -> Result<()> {
        let mut facts = sample();
        facts.review = Review::new(2025, Activity::default());
        assert!(draw(&facts)?.drawn.is_none());
        Ok(())
    }

    #[test]
    fn long_titles_are_cut() {
        assert_eq!(fitting("Portal", 30.0, 400.0), "Portal");
        let cut = fitting(&"Witcher ".repeat(20), 30.0, 400.0);
        assert!(cut.ends_with('…') && cut.len() < 40, "{cut}");
        assert_eq!(escaped("a<b>&\u{1}"), "a&lt;b&gt;&amp;");
    }
}
