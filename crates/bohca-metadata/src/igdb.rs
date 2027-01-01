//! IGDB belongs to Twitch. An app there has an ID and a secret, and IGDB wants neither of them
//! but a pass that Twitch gives for both and that ends after about two months.
use super::{Providers, bounded_response, safe_http};
use crate::Told as _;
use anyhow::{Context, Result};
use bohca_core::t;
use serde::{Deserialize, de::DeserializeOwned};
use std::{sync::Arc, time::Duration};
use tokio::{sync::Mutex, time::Instant};

pub(super) type Pass = Arc<Mutex<Option<Access>>>;

pub(super) struct Access {
    client_id: String,
    /// What the person typed: the secret, or a pass that they got from Twitch themselves.
    given: String,
    token: String,
    /// When a new one is due.
    until: Instant,
}

#[derive(Deserialize)]
struct Granted {
    access_token: String,
    expires_in: u64,
}

/// A pass is not asked for again within this time, however short it is meant to last.
const AT_LEAST: Duration = Duration::from_secs(60);
const BEFORE_THE_END: Duration = Duration::from_secs(60 * 60);
/// Twitch may know a secret tomorrow that it does not know today.
const OWN_PASS: Duration = Duration::from_secs(60 * 60);

fn lasts(seconds: u64) -> Duration {
    Duration::from_secs(seconds.min(90 * 24 * 60 * 60))
        .saturating_sub(BEFORE_THE_END)
        .max(AT_LEAST)
}

impl Providers {
    /// The pass, and whether it was made just now.
    async fn igdb_pass(&self, client_id: &str, given: &str) -> Result<(String, bool)> {
        // Held meanwhile, so that several downloads do not ask Twitch at once.
        let mut pass = self.igdb_pass.lock().await;
        if let Some(access) = pass.as_ref()
            && access.client_id == client_id
            && access.given == given
            && Instant::now() < access.until
        {
            return Ok((access.token.clone(), false));
        }
        let response = (self.client)
            .post("https://id.twitch.tv/oauth2/token")
            .form(&[
                ("client_id", client_id),
                ("client_secret", given),
                ("grant_type", "client_credentials"),
            ])
            .send_told()
            .await
            .map_err(safe_http)?;
        let (token, time) = if matches!(response.status().as_u16(), 400 | 401 | 403) {
            // No secret of this app. IGDB decides whether it is a pass.
            (given.to_owned(), OWN_PASS)
        } else {
            let answer = bounded_response(response, 64 * 1024).await?;
            let granted: Granted = serde_json::from_slice(&answer)
                .context(t!("metadata.provider_returned_an_invalid_response"))?;
            (granted.access_token, lasts(granted.expires_in))
        };
        *pass = Some(Access {
            client_id: client_id.to_owned(),
            given: given.to_owned(),
            token: token.clone(),
            until: Instant::now() + time,
        });
        Ok((token, true))
    }

    pub(super) async fn igdb_request<T: DeserializeOwned>(
        &self,
        client_id: &str,
        given: &str,
        body: String,
    ) -> Result<T> {
        let (client_id, given) = (client_id.trim(), given.trim());
        loop {
            let (token, is_new) = self.igdb_pass(client_id, given).await?;
            self.throttle().await;
            let response = (self.client)
                .post("https://api.igdb.com/v4/games")
                .header("Client-ID", client_id)
                .bearer_auth(&token)
                .body(body.clone())
                .send_told()
                .await
                .map_err(safe_http)?;
            if response.status().as_u16() == 401 {
                // Twitch takes passes back before their time, for example for a new secret.
                let mut pass = self.igdb_pass.lock().await;
                if pass.as_ref().is_some_and(|access| access.token == token) {
                    *pass = None;
                }
                if !is_new {
                    continue;
                }
            }
            return self.receive_json(response).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pass_is_renewed_before_it_ends() {
        let two_months = 60 * 24 * 60 * 60;
        assert_eq!(lasts(two_months).as_secs(), two_months - 60 * 60);
        assert_eq!(lasts(10), AT_LEAST);
        assert!(lasts(u64::MAX) < Duration::from_secs(91 * 24 * 60 * 60));
    }

    #[tokio::test]
    async fn a_pass_belongs_to_what_was_typed() -> Result<()> {
        let providers = Providers::new()?;
        *providers.igdb_pass.lock().await = Some(Access {
            client_id: "app".into(),
            given: "secret".into(),
            token: "pass".into(),
            until: Instant::now() + AT_LEAST,
        });
        assert_eq!(
            providers.igdb_pass("app", "secret").await?,
            ("pass".to_owned(), false)
        );
        Ok(())
    }

    #[tokio::test]
    #[ignore = "Asks Twitch and IGDB, with values that nobody has"]
    async fn wrong_values_are_told_as_such() -> Result<()> {
        let providers = Providers::new()?;
        let error = (providers.search_igdb("abc", "abc", "Portal").await)
            .err()
            .context("accepted")?;
        assert!(error.is::<super::super::AuthorizationError>(), "{error:#}");
        Ok(())
    }
}
