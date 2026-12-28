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
            times,
        })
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
                .send()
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
        let mut body = json!({"searchType":"games","searchTerms":title.split_whitespace().collect::<Vec<_>>(),"searchPage":1,"size":20,"searchOptions":{"games":{"userId":0,"platform":"","sortCategory":"popular","rangeCategory":"main","rangeTime":{"min":null,"max":null},"gameplay":{"perspective":"","flow":"","genre":"","difficulty":""},"rangeYear":{"min":"","max":""},"modifier":""},"users":{"sortCategory":"postcount"},"lists":{"sortCategory":"follows"},"filter":"","sort":0,"randomizer":0},"useCache":true});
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
        let response = request.json(&body).send().await.map_err(safe_http)?;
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
