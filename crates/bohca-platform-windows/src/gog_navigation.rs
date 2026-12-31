//! Stateful top-level sign-in policy, verified against GOG's own Google init route.
use url::Url;
#[derive(Clone, Default)]
pub struct NavigationPolicy {
    interactive: bool,
    seen_gog: bool,
    google_pending: bool,
    /// Google's page was reached the right way and may lead on to its others.
    google_open: bool,
    google_state: Option<String>,
}
fn safe_url(uri: &str) -> Option<Url> {
    let u = Url::parse(uri).ok()?;
    (uri.len() <= 16384
        && u.scheme() == "https"
        && u.username().is_empty()
        && u.password().is_none()
        && u.port().is_none_or(|p| p == 443))
    .then_some(u)
}
pub fn gog_origin(u: &Url) -> bool {
    matches!(
        u.host_str(),
        Some("www.gog.com" | "gog.com" | "auth.gog.com" | "login.gog.com" | "menu.gog.com")
    )
}
/// Pages Google sends a person through while signing in. Afterwards it sets its cookies on
/// YouTube and on the address of the person's country before it returns to the store.
pub fn google_page(u: &Url) -> bool {
    let Some(host) = u.host_str() else {
        return false;
    };
    let country = |end: &str| {
        let end = (end.strip_prefix("com.").or_else(|| end.strip_prefix("co."))).unwrap_or(end);
        end.len() == 2 && end.bytes().all(|b| b.is_ascii_lowercase())
    };
    matches!(
        host,
        "accounts.google.com" | "accounts.youtube.com" | "gds.google.com"
    ) || (host.strip_prefix("accounts.google.")).is_some_and(country)
        && u.path().starts_with("/accounts/")
}
fn google_return(uri: &str) -> bool {
    safe_url(uri).is_some_and(|u| {
        u.host_str() == Some("external-accounts.gog.com")
            && u.path() == "/login/providers/google/back"
            && u.query().is_none()
    })
}
impl NavigationPolicy {
    pub fn new(interactive: bool) -> Self {
        Self {
            interactive,
            ..Default::default()
        }
    }
    pub fn allow(&mut self, uri: &str) -> bool {
        let Some(u) = safe_url(uri) else { return false };
        if gog_origin(&u) {
            self.seen_gog = true;
            return true;
        }
        if !self.interactive || !self.seen_gog {
            return false;
        }
        match (u.host_str(), u.path()) {
            (Some("external-accounts.gog.com"), "/login/providers/google/init") => {
                self.google_pending = true;
                self.google_open = false;
                self.google_state = None;
                true
            }
            (Some("accounts.google.com"), "/o/oauth2/v2/auth" | "/o/oauth2/auth")
                if self.google_pending && !self.google_open =>
            {
                let pairs: Vec<_> = u.query_pairs().collect();
                let query: std::collections::HashMap<_, _> = pairs.iter().cloned().collect();
                // GOG sent a `state` once; since late 2026 it is a `nonce`, which comes back
                // to GOG inside of Google's signed answer.
                let marked = |key: &str| {
                    (query.get(key)).filter(|value| !value.is_empty() && value.len() <= 8192)
                };
                let valid = query.get("redirect_uri").is_some_and(|s| google_return(s))
                    && pairs.len() == query.len()
                    && query.get("response_type").is_some_and(|s| s == "code")
                    && (marked("state").is_some()
                        || !query.contains_key("state") && marked("nonce").is_some());
                if valid {
                    self.google_open = true;
                    self.google_state = marked("state").map(|s| s.to_string());
                }
                valid
            }
            _ if self.google_open && google_page(&u) => true,
            (Some("external-accounts.gog.com"), "/login/providers/google/back") => {
                let states: Vec<_> = (u.query_pairs())
                    .filter(|(k, _)| k == "state")
                    .map(|(_, value)| value.into_owned())
                    .collect();
                let valid = self.google_open && states.iter().eq(self.google_state.iter());
                if valid {
                    self.google_state = None;
                    self.google_open = false;
                    self.google_pending = false;
                }
                valid
            }
            _ => false,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const AUTH: &str = "https://accounts.google.com/o/oauth2/v2/auth?response_type=code&state=fixture-state&redirect_uri=https%3A%2F%2Fexternal-accounts.gog.com%2Flogin%2Fproviders%2Fgoogle%2Fback";
    #[test]
    fn google_flow_requires_gog_init_valid_return_and_matching_state() {
        let mut p = NavigationPolicy::new(true);
        assert!(!p.allow(AUTH));
        assert!(p.allow("https://login.gog.com/"));
        assert!(!p.allow(AUTH));
        assert!(p.allow("https://external-accounts.gog.com/login/providers/google/init"));
        assert!(!p.allow(&AUTH.replace("external-accounts.gog.com", "evil.example")));
        assert!(p.allow(AUTH));
        assert!(p.allow("https://accounts.google.com/v3/signin/challenge/pwd"));
        assert!(
            !p.allow("https://external-accounts.gog.com/login/providers/google/back?state=wrong")
        );
        assert!(p.allow("https://external-accounts.gog.com/login/providers/google/back?state=fixture-state&code=not-a-real-code"));
        assert!(p.allow("https://www.gog.com/account/"));
        assert!(!p.allow("https://accounts.google.com/v3/signin/challenge/pwd"));
    }
    #[test]
    fn google_is_reached_with_a_nonce_and_left_through_its_own_pages() {
        let auth = AUTH.replace("state=fixture-state", "nonce=fixture-nonce");
        let mut p = NavigationPolicy::new(true);
        assert!(p.allow("https://login.gog.com/"));
        assert!(p.allow("https://external-accounts.gog.com/login/providers/google/init"));
        assert!(!p.allow("https://accounts.google.com.tr/accounts/SetSID"));
        assert!(!p.allow(&AUTH.replace("state=fixture-state&", "")));
        assert!(p.allow(&auth));
        for uri in [
            "https://accounts.google.com/v3/signin/identifier?flowName=GeneralOAuthFlow",
            "https://accounts.google.com/signin/oauth/consent",
            "https://accounts.google.com.tr/accounts/SetSID",
            "https://accounts.google.de/accounts/SetSID",
            "https://accounts.youtube.com/accounts/SetSID",
        ] {
            assert!(p.allow(uri), "{uri}");
        }
        for uri in [
            "https://accounts.google.com.evil.example/accounts/SetSID",
            "https://accounts.google.evil.co/accounts/SetSID",
            "https://mail.google.com/",
            "https://external-accounts.gog.com/login/providers/google/back?state=other",
        ] {
            assert!(!p.allow(uri), "{uri}");
        }
        assert!(p.allow(
            "https://external-accounts.gog.com/login/providers/google/back?code=not-a-real-code"
        ));
        assert!(!p.allow("https://accounts.youtube.com/accounts/SetSID"));
    }
    #[test]
    fn saved_session_never_accepts_identity_providers_or_spoofed_domains() {
        let mut p = NavigationPolicy::new(false);
        assert!(p.allow("https://www.gog.com/account/"));
        for uri in [
            AUTH,
            "https://external-accounts.gog.com/login/providers/google/init",
            "https://www.gog.com.evil.example/",
            "https://user:secret@www.gog.com/account/",
            "http://www.gog.com/account/",
            "https://appleid.apple.com/auth/authorize",
        ] {
            assert!(!p.allow(uri));
        }
    }
}
