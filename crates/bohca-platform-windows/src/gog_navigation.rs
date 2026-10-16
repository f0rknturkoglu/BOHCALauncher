//! Stateful top-level sign-in policy, verified against GOG's own Google init route.
use url::Url;
#[derive(Clone, Default)]
pub struct NavigationPolicy {
    interactive: bool,
    seen_gog: bool,
    google_pending: bool,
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
                self.google_state = None;
                true
            }
            (Some("accounts.google.com"), "/o/oauth2/v2/auth" | "/o/oauth2/auth")
                if self.google_pending =>
            {
                let pairs: Vec<_> = u.query_pairs().collect();
                let query: std::collections::HashMap<_, _> = pairs.iter().cloned().collect();
                let valid = query.get("redirect_uri").is_some_and(|s| google_return(s))
                    && pairs.len() == query.len()
                    && query.get("response_type").is_some_and(|s| s == "code")
                    && query
                        .get("state")
                        .is_some_and(|s| !s.is_empty() && s.len() <= 8192);
                if valid {
                    self.google_state = query.get("state").map(|s| s.to_string());
                }
                valid
            }
            (Some("accounts.google.com"), path) if self.google_state.is_some() => {
                path.starts_with("/v3/signin/")
                    || path.starts_with("/signin/")
                    || path.starts_with("/challenge/")
                    || path == "/o/oauth2/approval/v2/approvalnativeapp"
            }
            (Some("external-accounts.gog.com"), "/login/providers/google/back") => {
                let valid = self.google_state.as_ref().is_some_and(|expected| {
                    let states: Vec<_> = u.query_pairs().filter(|(k, _)| k == "state").collect();
                    states.len() == 1 && states[0].1 == expected.as_str()
                });
                if valid {
                    self.google_state = None;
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
