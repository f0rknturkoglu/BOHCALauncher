//! Anonymous website lookup, independently implemented from the public Playnite
//! adapter's protocol. No HLTB account, user cookies or playtime upload.
use super::*;
use bohca_core::t;
use serde_json::{Value, json};

pub(super) struct SearchAuth {
    expires: tokio::time::Instant,
    token: String,
    hp_key: Option<String>,
    hp_value: Option<String>,
}
#[derive(Clone, Debug)]
pub struct HltbMatch {
    pub id: u64,
    pub title: String,
    /// What else it is called.
    pub aliases: Vec<String>,
    pub year: Option<u16>,
    pub times: Vec<CompletionTime>,
}
#[derive(Deserialize)]
struct SearchResponse {
    data: Vec<SearchRow>,
}
#[derive(Deserialize)]
struct SearchRow {
    game_id: u64,
    game_name: String,
    #[serde(default)]
    game_alias: Option<String>,
    /// The year, or 0.
    #[serde(default)]
    release_world: Option<i64>,
    #[serde(default)]
    comp_main: i64,
    #[serde(default)]
    comp_plus: i64,
    #[serde(default)]
    comp_100: i64,
    #[serde(default)]
    comp_all: i64,
}
impl SearchRow {
    fn into_match(self) -> Result<HltbMatch> {
        ensure!(
            self.game_id > 0 && !self.game_name.trim().is_empty() && self.game_name.len() <= 512,
            t!("metadata.invalid_hltb_identity")
        );
        let mut times = Vec::new();
        for (style, seconds) in [
            (CompletionStyle::MainStory, self.comp_main),
            (CompletionStyle::MainExtra, self.comp_plus),
            (CompletionStyle::Completionist, self.comp_100),
            (CompletionStyle::AllStyles, self.comp_all),
        ] {
            ensure!(
                (0..=360_000_000).contains(&seconds),
                t!("metadata.invalid_hltb_duration")
            );
            if seconds > 0 {
                times.push(CompletionTime {
                    style,
                    seconds,
                    source: "hltb".into(),
                    source_url: Some(format!("https://howlongtobeat.com/game/{}", self.game_id)),
                    confidence: "unverified".into(),
                    provided_by: t!("metadata.howlongtobeat_community").into(),
                    updated_at: now(),
                });
            }
        }
        Ok(HltbMatch {
            id: self.game_id,
            title: self.game_name,
            aliases: self
                .game_alias
                .iter()
                .flat_map(|names| names.split(','))
                .map(|name| name.trim().to_owned())
                .filter(|name| !name.is_empty() && name.len() <= 512)
                .take(20)
                .collect(),
            year: self
                .release_world
                .and_then(|year| u16::try_from(year).ok())
                .filter(|&year| year > 0),
            times,
        })
    }
}
/// The words to search for. Every one has to be in the name there, so a dash that stands alone, a
/// trademark or a curved apostrophe finds nothing.
fn terms(title: &str) -> Vec<String> {
    let plain: String = title
        .chars()
        .map(|c| match c {
            '’' | '‘' | '`' | '´' | 'ʻ' | 'ʼ' => '\'',
            c if c.is_ascii() || c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect();
    let words: Vec<String> = plain
        .split_whitespace()
        .map(|word| word.trim_matches(|c: char| c.is_ascii_punctuation()))
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect();
    if words.is_empty() {
        vec![title.trim().to_owned()]
    } else {
        words
    }
}

impl Providers {
    pub async fn search_hltb(&self, title: &str) -> Result<Vec<HltbMatch>> {
        ensure!(
            !title.trim().is_empty() && title.len() <= 512,
            t!("common.enter_a_game_title")
        );
        let mut auth = self.hltb_auth.lock().await;
        if auth
            .as_ref()
            .is_none_or(|a| a.expires <= tokio::time::Instant::now())
        {
            self.throttle().await;
            let response = self
                .client
                .get("https://howlongtobeat.com/api/search/site/init")
                .header("Referer", "https://howlongtobeat.com/")
                .send_told()
                .await
                .map_err(safe_http)?;
            ensure!(
                response.status().is_success(),
                t!(
                    "metadata.howlongtobeat_search_initialization",
                    status = response.status().as_u16()
                )
            );
            let data: Value = self.receive_json(response).await?;
            let token = data
                .get("token")
                .and_then(Value::as_str)
                .filter(|v| !v.is_empty() && v.len() <= 8192)
                .context(t!("metadata.howlongtobeat_search_protocol_changed"))?;
            *auth = Some(SearchAuth {
                expires: tokio::time::Instant::now() + Duration::from_secs(80),
                token: token.into(),
                hp_key: data.get("hpKey").and_then(Value::as_str).map(str::to_owned),
                hp_value: data.get("hpVal").and_then(Value::as_str).map(str::to_owned),
            });
        }
        let current = auth
            .as_ref()
            .context(t!("metadata.hltb_search_session_unavailable"))?;
        let mut body = json!({"searchType":"games","searchTerms":terms(title),"searchPage":1,"size":20,"searchOptions":{"games":{"userId":0,"platform":"","sortCategory":"popular","rangeCategory":"main","rangeTime":{"min":null,"max":null},"gameplay":{"perspective":"","flow":"","genre":"","difficulty":""},"rangeYear":{"min":"","max":""},"modifier":""},"users":{"sortCategory":"postcount"},"lists":{"sortCategory":"follows"},"filter":"","sort":0,"randomizer":0},"useCache":true});
        let mut request = self
            .client
            .post("https://howlongtobeat.com/api/search/site")
            .header("Origin", "https://howlongtobeat.com")
            .header("Referer", "https://howlongtobeat.com/")
            .header("x-auth-token", &current.token);
        if let (Some(key), Some(value)) = (&current.hp_key, &current.hp_value)
            && !key.is_empty()
            && key.len() <= 128
            && value.len() <= 4096
        {
            request = request.header("x-hp-key", key).header("x-hp-val", value);
            body[key] = json!(value);
        }
        self.throttle().await;
        let response = request.json(&body).send_told().await.map_err(safe_http)?;
        let status = response.status();
        if !status.is_success() {
            *auth = None;
            bail!(t!(
                "metadata.howlongtobeat_lookup_unavailable_http",
                status = status.as_u16()
            ));
        }
        let response: SearchResponse = self.receive_json(response).await?;
        ensure!(
            response.data.len() <= 100,
            t!("metadata.hltb_response_is_too_large")
        );
        response
            .data
            .into_iter()
            .map(SearchRow::into_match)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn marks_are_left_out_of_a_search() {
        assert_eq!(
            terms("STAR WARS™ Jedi Knight - Jedi Academy"),
            ["STAR", "WARS", "Jedi", "Knight", "Jedi", "Academy"]
        );
        assert_eq!(
            terms("The Outer Worlds: Spacer’s Choice"),
            ["The", "Outer", "Worlds", "Spacer's", "Choice"]
        );
        assert_eq!(terms("F.E.A.R. 2"), ["F.E.A.R", "2"]);
        assert_eq!(terms(" ??? "), ["???"]);
    }
    #[test]
    fn a_row_tells_its_year_and_other_names() -> Result<()> {
        let row: SearchRow = serde_json::from_str(
            r#"{"game_id":1,"game_name":"BioShock","game_alias":"BioShock: Remastered, BS","release_world":2007}"#,
        )?;
        let found = row.into_match()?;
        assert_eq!(found.aliases, ["BioShock: Remastered", "BS"]);
        assert_eq!(found.year, Some(2007));
        let row: SearchRow =
            serde_json::from_str(r#"{"game_id":1,"game_name":"A","release_world":0}"#)?;
        assert_eq!(row.into_match()?.year, None);
        Ok(())
    }
    #[test]
    fn missing_metrics_are_not_zero_hour_estimates() -> Result<()> {
        let row: SearchRow = serde_json::from_str(
            r#"{"game_id":7231,"game_name":"Portal 2","comp_main":30883,"comp_plus":0}"#,
        )?;
        let result = row.into_match()?;
        assert_eq!(result.times.len(), 1);
        assert_eq!(result.times[0].seconds, 30883);
        assert_eq!(
            result.times[0].source_url.as_deref(),
            Some("https://howlongtobeat.com/game/7231")
        );
        let row: SearchRow =
            serde_json::from_str(r#"{"game_id":1,"game_name":"Bad","comp_main":-1}"#)?;
        assert!(row.into_match().is_err());
        Ok(())
    }
}
