//! Friends at Steam and Xbox: who is there, and what they play. Nothing of it is kept on the
//! disk.
use crate::Source;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Presence {
    Online,
    Away,
    #[default]
    Offline,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Playing {
    /// Its number at Steam; nothing for a program the friend added, or at Xbox.
    pub app: Option<u64>,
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
