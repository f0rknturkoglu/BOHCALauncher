//! News of a game, as its makers write them for its page in Steam.

use crate::{Providers, asset_url, safe_http};
use anyhow::{Context, Result};
use bohca_core::{i18n::Language, t};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::Duration,
};

/// Of so many games the news are kept.
const MOST_GAMES: usize = 80;
/// Longer texts are cut here.
const MOST_BLOCKS: usize = 300;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Story {
    pub title: String,
    /// Its page in Steam.
    pub link: String,
    /// When it was published, in seconds since 1970.
    pub at: i64,
    pub picture: Option<String>,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Block {
    Heading(String),
    Text(String),
    Point(String),
    Picture(String),
}

impl Story {
    /// How it begins.
    pub fn opening(&self) -> Option<&str> {
        self.blocks.iter().find_map(|block| match block {
            Block::Text(text) | Block::Point(text) => Some(text.as_str()),
            Block::Heading(_) | Block::Picture(_) => None,
        })
    }
}

/// The news that were read before, so that they are there at once and without internet.
pub struct Archive {
    file: PathBuf,
    kept: Kept,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    language: String,
    games: BTreeMap<u32, Page>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Page {
    looked: i64,
    stories: Vec<Story>,
}

impl Archive {
    /// One that cannot be read counts as empty.
    pub fn open(file: &Path) -> Self {
        let kept = fs::read(file).ok();
        let kept = kept.and_then(|bytes| serde_json::from_slice(&bytes).ok());
        Self {
            file: file.to_owned(),
            kept: kept.unwrap_or_default(),
        }
    }

    pub fn stories(&self, app: u32, language: Language) -> &[Story] {
        self.page(app, language)
            .map_or(&[], |page| page.stories.as_slice())
    }

    /// Whether the shop was asked within this time.
    pub fn is_fresh(&self, app: u32, language: Language, now: i64, within: Duration) -> bool {
        self.page(app, language).is_some_and(|page| {
            u64::try_from(now - page.looked).is_ok_and(|age| age < within.as_secs())
        })
    }

    fn page(&self, app: u32, language: Language) -> Option<&Page> {
        (self.kept.language == language.code())
            .then(|| self.kept.games.get(&app))
            .flatten()
    }

    pub fn keep(
        &mut self,
        app: u32,
        language: Language,
        now: i64,
        stories: Vec<Story>,
    ) -> Result<()> {
        if self.kept.language != language.code() {
            self.kept = Kept {
                language: language.code().to_owned(),
                games: BTreeMap::new(),
            };
        }
        let page = Page {
            looked: now,
            stories,
        };
        self.kept.games.insert(app, page);
        while self.kept.games.len() > MOST_GAMES
            && let Some((&oldest, _)) = (self.kept.games.iter()).min_by_key(|(_, page)| page.looked)
        {
            self.kept.games.remove(&oldest);
        }
        let folder = self.file.parent().unwrap_or(Path::new("."));
        let mut file = tempfile::NamedTempFile::new_in(folder)?;
        file.write_all(&serde_json::to_vec(&self.kept)?)?;
        file.persist(&self.file)?;
        Ok(())
    }
}

impl Providers {
    /// The newest news first. A game that Steam does not know has none.
    pub async fn news(&self, app: u32, language: Language) -> Result<Vec<Story>> {
        self.throttle().await;
        let language = match language {
            Language::English => "english",
            Language::Turkish => "turkish",
        };
        let response = (self.client)
            .get(format!(
                "https://store.steampowered.com/feeds/news/app/{app}/"
            ))
            .query(&[("l", language)])
            .send()
            .await
            .map_err(safe_http)?;
        if response.status().as_u16() == 404 {
            return Ok(Vec::new());
        }
        let bytes = self.receive_bytes(response, 4 * 1024 * 1024).await?;
        let feed = std::str::from_utf8(&bytes);
        stories(feed.context(t!("metadata.provider_returned_an_invalid_response"))?)
    }
}

fn stories(feed: &str) -> Result<Vec<Story>> {
    let feed = roxmltree::Document::parse(feed)
        .context(t!("metadata.provider_returned_an_invalid_response"))?;
    let mut stories: Vec<_> = (feed.descendants())
        .filter(|node| node.has_tag_name("item"))
        .filter_map(|item| {
            let part = |name: &str| {
                let node = item.children().find(|node| node.has_tag_name(name))?;
                node.text().map(str::trim).filter(|text| !text.is_empty())
            };
            let link = part("link")?;
            let format = &time::format_description::well_known::Rfc2822;
            let at = time::OffsetDateTime::parse(part("pubDate")?, format).ok()?;
            let mut blocks = blocks(part("description").unwrap_or_default());
            let picture = (item.children())
                .find(|node| node.has_tag_name("enclosure"))
                .and_then(|node| node.attribute("url"))
                .filter(|url| asset_url(url).is_ok())
                .map(str::to_owned);
            // The picture at the top would only be there twice.
            if let (Some(top), Some(Block::Picture(first))) = (&picture, blocks.first())
                && top == first
            {
                blocks.remove(0);
            }
            let first = blocks.iter().find_map(|block| match block {
                Block::Picture(url) => Some(url.clone()),
                _ => None,
            });
            Some(Story {
                title: plain(part("title")?),
                link: link
                    .starts_with("https://store.steampowered.com/")
                    .then(|| link.to_owned())?,
                at: at.unix_timestamp(),
                picture: picture.or(first),
                blocks,
            })
        })
        .collect();
    stories.sort_by_key(|story| std::cmp::Reverse(story.at));
    Ok(stories)
}

/// What is being read at the moment.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Text,
    Heading,
    Point,
}

struct Reader {
    blocks: Vec<Block>,
    kind: Kind,
    line: String,
    /// Whether everything in the line was bold so far.
    all_bold: bool,
    bold: usize,
}

impl Reader {
    fn text(&mut self, text: &str) {
        if self.bold == 0 && !text.trim().is_empty() {
            self.all_bold = false;
        }
        self.line.push_str(text);
    }

    /// Ends the block and begins the next one.
    fn next(&mut self, kind: Kind) {
        let line = plain(&std::mem::take(&mut self.line));
        let is_heading = self.kind == Kind::Heading
            // Many write their headings as a bold line.
            || (self.kind == Kind::Text && self.all_bold && line.chars().count() <= 90);
        if !line.is_empty() {
            self.blocks.push(match self.kind {
                _ if is_heading => Block::Heading(line),
                Kind::Point => Block::Point(line),
                _ => Block::Text(line),
            });
        }
        self.kind = kind;
        self.all_bold = true;
    }
}

/// Breaks the page of a story into what BOHCA can show.
fn blocks(page: &str) -> Vec<Block> {
    let mut reader = Reader {
        blocks: Vec::new(),
        kind: Kind::Text,
        line: String::new(),
        all_bold: true,
        bold: 0,
    };
    let mut rest = page;
    while let Some(start) = rest.find('<')
        && reader.blocks.len() < MOST_BLOCKS
    {
        reader.text(&rest[..start]);
        let Some(end) = rest[start..].find('>') else {
            rest = "";
            break;
        };
        let tag = &rest[start + 1..start + end];
        rest = &rest[start + end + 1..];
        let name: String = (tag.chars())
            .take_while(|c| *c == '/' || c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_lowercase())
            .collect();
        match name.as_str() {
            // Also a bold line at the start of a paragraph is a heading.
            "br" if reader.kind == Kind::Text
                && reader.all_bold
                && !reader.line.trim().is_empty() =>
            {
                reader.next(Kind::Text);
            }
            "br" => reader.line.push('\n'),
            "b" | "strong" => reader.bold += 1,
            "/b" | "/strong" => reader.bold = reader.bold.saturating_sub(1),
            "li" => reader.next(Kind::Point),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => reader.next(Kind::Heading),
            "div" if attribute(tag, "class").is_some_and(|class| class.starts_with("bb_h")) => {
                reader.next(Kind::Heading);
            }
            // A paragraph in a point of a list still belongs to it.
            "p" | "/p" if reader.kind == Kind::Point => reader.line.push('\n'),
            "p" | "/p" | "div" | "/div" | "ul" | "/ul" | "ol" | "/ol" | "/li" | "tr" | "/tr"
            | "hr" | "blockquote" | "/blockquote" | "/h1" | "/h2" | "/h3" | "/h4" | "/h5"
            | "/h6" => reader.next(Kind::Text),
            "td" | "th" => reader.line.push(' '),
            "img" => {
                // Steam names one for the language, and one that is always there.
                let url = attribute(tag, "data-fallback-src").or_else(|| attribute(tag, "src"));
                if let Some(url) = url.filter(|url| asset_url(url).is_ok()) {
                    let kind = reader.kind;
                    reader.next(kind);
                    reader.blocks.push(Block::Picture(url));
                }
            }
            "iframe" | "script" | "style" | "video" => {
                let end = rest.find(&format!("</{name}"));
                rest = end.map_or("", |end| &rest[end..]);
            }
            _ => {}
        }
    }
    reader.text(if reader.blocks.len() < MOST_BLOCKS {
        rest
    } else {
        ""
    });
    reader.next(Kind::Text);
    reader.blocks
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let start = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    let end = tag[start..].find('"')?;
    Some(plain(&tag[start..start + end]))
}

/// Turns `&amp;` and the like into what they stand for, and drops needless room.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let sign = rest.find(';').filter(|end| *end <= 10).and_then(|end| {
            let name = &rest[1..end];
            let sign = match name {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => ' ',
                _ => {
                    let number = name.strip_prefix('#')?;
                    let number = match number.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16),
                        None => number.parse(),
                    };
                    char::from_u32(number.ok()?).filter(|c| !c.is_control())?
                }
            };
            Some((sign, end + 1))
        });
        let (sign, len) = sign.unwrap_or(('&', 1));
        out.push(sign);
        rest = &rest[len..];
    }
    out.push_str(rest);
    let lines = out
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "));
    let mut tidy = String::with_capacity(out.len());
    let mut gap = 0;
    for line in lines {
        if line.is_empty() {
            gap += 1;
            continue;
        }
        if !tidy.is_empty() {
            tidy.push_str(if gap > 0 { "\n\n" } else { "\n" });
        }
        gap = 0;
        tidy.push_str(&line);
    }
    tidy
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEED: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0"><channel><title>News</title><link>https://store.steampowered.com/news/app/1/</link>
<item><title>Older &amp;amp; shorter</title><description>&lt;p&gt;Hello&lt;/p&gt;</description>
<link><![CDATA[https://store.steampowered.com/news/app/1/view/1]]></link>
<pubDate>Fri, 11 Dec 2026 03:25:51 +0000</pubDate></item>
<item><title>From elsewhere</title><link>https://example.com/1</link>
<pubDate>Fri, 11 Dec 2026 03:25:51 +0000</pubDate></item>
<item><title>Patch 2.0</title><description>&lt;p class="bb_paragraph"&gt;&lt;img src="https://clan.fastly.steamstatic.com/images/1/a/turkish.png" data-fallback-src="https://clan.fastly.steamstatic.com/images/1/a.png"&gt;&lt;/p&gt;&lt;p&gt;&lt;b&gt;New things&lt;/b&gt;&lt;/p&gt;&lt;p&gt;One &lt;b&gt;bold&lt;/b&gt; word&lt;br&gt;next line&lt;/p&gt;</description>
<link><![CDATA[https://store.steampowered.com/news/app/1/view/2]]></link>
<pubDate>Sat, 12 Dec 2026 03:25:51 +0000</pubDate>
<enclosure url="https://clan.fastly.steamstatic.com/images/1/a.png" length="0" type="image/png" /></item>
</channel></rss>"#;

    #[test]
    fn a_feed_becomes_stories() -> Result<()> {
        let stories = stories(FEED)?;
        let titles: Vec<_> = stories.iter().map(|story| story.title.as_str()).collect();
        assert_eq!(titles, ["Patch 2.0", "Older & shorter"]);
        let picture = "https://clan.fastly.steamstatic.com/images/1/a.png";
        assert_eq!(stories[0].picture.as_deref(), Some(picture));
        assert_eq!(stories[0].at, 1_797_045_951);
        assert_eq!(
            stories[0].blocks,
            [
                Block::Heading("New things".into()),
                Block::Text("One bold word\nnext line".into()),
            ]
        );
        assert_eq!(stories[0].opening(), Some("One bold word\nnext line"));
        assert_eq!(stories[1].picture, None);
        assert!(super::stories("<rss><channel>").is_err());
        Ok(())
    }

    #[test]
    fn pages_are_broken_into_blocks() {
        let page = concat!(
            "<div class=\"bb_h3\">Fixes</div><ul class=\"bb_ul\"><li><p class=\"bb_paragraph\">",
            "It&#39;s &lt;fixed&gt; &unknown; &amp; R&D</p></li><li>Two</li></ul>",
            "<iframe src=\"https://example.com\"><p>hidden</p></iframe>",
            "<img src=\"https://example.com/spy.png\">",
            "<p><b>LOUD</b><br><br>quiet<br>line</p>",
            "<p>  a <a href=\"https://example.com\">link</a> &#x15f;<br><br><br>end</p><p> </p>rest<"
        );
        assert_eq!(
            blocks(page),
            [
                Block::Heading("Fixes".into()),
                Block::Point("It's <fixed> &unknown; & R&D".into()),
                Block::Point("Two".into()),
                Block::Heading("LOUD".into()),
                Block::Text("quiet\nline".into()),
                Block::Text("a link ş\n\nend".into()),
                Block::Text("rest".into()),
            ]
        );
        assert_eq!(blocks(&"<p>x</p>".repeat(1000)).len(), MOST_BLOCKS);
    }

    #[test]
    fn news_are_kept_for_later() -> Result<()> {
        let place = tempfile::tempdir()?;
        let file = place.path().join("news.json");
        let (english, turkish) = (Language::English, Language::Turkish);
        let hour = Duration::from_secs(3600);
        let mut archive = Archive::open(&file);
        assert!(!archive.is_fresh(1, english, 5000, hour));
        archive.keep(1, english, 5000, stories(FEED)?)?;
        let mut archive = Archive::open(&file);
        assert_eq!(archive.stories(1, english).len(), 2);
        assert!(archive.is_fresh(1, english, 5001, hour));
        assert!(!archive.is_fresh(1, english, 9000, hour));
        // A clock that was put back must not stop the news.
        assert!(!archive.is_fresh(1, english, 4000, hour));
        assert!(archive.stories(1, turkish).is_empty());

        for app in 2..200 {
            archive.keep(app, english, 5000 + i64::from(app), Vec::new())?;
        }
        assert_eq!(archive.kept.games.len(), MOST_GAMES);
        assert!(archive.stories(1, english).is_empty());
        archive.keep(7, turkish, 1, stories(FEED)?)?;
        assert_eq!(archive.kept.games.len(), 1);

        std::fs::write(&file, "broken")?;
        assert!(Archive::open(&file).kept.games.is_empty());
        Ok(())
    }

    /// Asks Steam itself.
    #[tokio::test]
    #[ignore = "needs the internet"]
    async fn steam_answers() -> Result<()> {
        let providers = Providers::new()?;
        for app in [730, 1_091_500, 48_700] {
            let stories = providers.news(app, Language::Turkish).await?;
            anyhow::ensure!(!stories.is_empty(), "{app} has no news");
            for story in &stories {
                println!(
                    "{app} {} {} {:?} {:?}",
                    story.at,
                    story.title,
                    story.blocks.len(),
                    story.picture
                );
            }
        }
        assert!(
            providers
                .news(999_999_999, Language::English)
                .await?
                .is_empty()
        );
        Ok(())
    }
}
