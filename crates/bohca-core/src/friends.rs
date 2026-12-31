//! Friends at the stores: who is there, and what they play. Nothing of it is kept on the disk.
use crate::{Settings, Source};

/// The stores that tell about friends.
pub const STORES: [Source; 4] = [Source::Steam, Source::Xbox, Source::Epic, Source::Gog];

/// Where the friends are, not what the library is called.
pub fn store_name(source: Source) -> &'static str {
    match source {
        Source::Xbox => "Xbox",
        _ => source.name(),
    }
}

impl Settings {
    /// Whether the person wants to see the friends from there.
    pub fn shows_friends(&self, source: Source) -> bool {
        match source {
            Source::Steam => self.friends,
            Source::Xbox => self.xbox_friends,
            Source::Epic => self.epic_friends,
            Source::Gog => self.gog_friends,
            _ => false,
        }
    }

    pub fn show_friends(&mut self, source: Source, shows: bool) {
        match source {
            Source::Steam => self.friends = shows,
            Source::Xbox => self.xbox_friends = shows,
            Source::Epic => self.epic_friends = shows,
            Source::Gog => self.gog_friends = shows,
            _ => {}
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Presence {
    Online,
    Away,
    #[default]
    Offline,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Playing {
    /// Its number at that store; nothing for a program the friend added at Steam, or at Xbox.
    pub app: Option<String>,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Friend {
    /// Where this is a friend.
    pub source: Source,
    /// The number of the account there.
    pub id: String,
    pub name: String,
    pub picture: Option<String>,
    pub presence: Presence,
    pub playing: Option<Playing>,
}

impl Default for Friend {
    fn default() -> Self {
        Self {
            source: Source::Steam,
            id: String::new(),
            name: String::new(),
            picture: None,
            presence: Presence::default(),
            playing: None,
        }
    }
}

impl Friend {
    pub fn is_there(&self) -> bool {
        self.playing.is_some() || self.presence != Presence::Offline
    }
}

/// Those who play come first, then those who are there; each by name.
pub fn sort(friends: &mut [Friend]) {
    friends.sort_by_cached_key(|friend| {
        let name = friend.name.to_lowercase();
        (friend.playing.is_none(), friend.presence, name)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_store_has_a_switch_of_its_own() {
        for source in STORES {
            let mut settings = Settings::default();
            assert!(!settings.shows_friends(source));
            settings.show_friends(source, true);
            let shown = STORES
                .iter()
                .filter(|store| settings.shows_friends(**store));
            assert_eq!(shown.collect::<Vec<_>>(), [&source]);
        }
    }

    #[test]
    fn who_plays_comes_first() {
        let friend = |name: &str, presence, plays: bool| Friend {
            name: name.into(),
            presence,
            playing: plays.then(|| Playing {
                app: None,
                title: "Boxes".into(),
            }),
            ..Default::default()
        };
        let mut friends = [
            friend("Off", Presence::Offline, false),
            friend("away", Presence::Away, false),
            friend("Zoe", Presence::Online, false),
            friend("ada", Presence::Online, false),
            friend("Player", Presence::Away, true),
        ];
        sort(&mut friends);
        let names: Vec<_> = friends.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Player", "ada", "Zoe", "away", "Off"]);
        let there = friends.iter().filter(|friend| friend.is_there()).count();
        assert_eq!(there, 4);
    }
}
