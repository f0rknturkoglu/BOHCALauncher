//! Achievements of a store copy: where they were read, what is unlocked and how rare it is.

use crate::{Source, t};
use serde::{Deserialize, Serialize};

/// Where a list of achievements was read. The first ones are preferred.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    /// Files that the Steam client keeps on this PC.
    SteamClient,
    /// Steam's Web API, with the person's own key.
    SteamWeb,
    /// The Epic Games Store, which shows public profiles to everyone.
    EpicStore,
    /// The person's public profile on gog.com.
    GogProfile,
    /// Xbox services, with a sign-in of their own.
    Xbox,
    /// EA, with a sign-in of its own.
    Ea,
    /// Ubisoft Connect, with a sign-in of its own.
    Ubisoft,
    /// RetroAchievements, with the person's own key.
    RetroAchievements,
    /// The database that GOG Galaxy keeps on this PC, for every store connected there.
    Galaxy,
}

impl Origin {
    pub const ALL: [Self; 9] = [
        Self::SteamClient,
        Self::SteamWeb,
        Self::EpicStore,
        Self::GogProfile,
        Self::Xbox,
        Self::Ea,
        Self::Ubisoft,
        Self::RetroAchievements,
        Self::Galaxy,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::SteamClient => "steam_client",
            Self::SteamWeb => "steam_web",
            Self::EpicStore => "epic_store",
            Self::GogProfile => "gog_profile",
            Self::Xbox => "xbox",
            Self::Ea => "ea",
            Self::Ubisoft => "ubisoft",
            Self::RetroAchievements => "retro_achievements",
            Self::Galaxy => "galaxy",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|origin| origin.key() == key)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::SteamClient => t!("achievements.from_steam_client"),
            Self::SteamWeb => t!("achievements.from_steam_web"),
            Self::EpicStore => t!("achievements.from_epic_store"),
            Self::GogProfile => t!("achievements.from_gog_profile"),
            Self::Xbox => "Xbox",
            Self::Ea => "EA",
            Self::Ubisoft => "Ubisoft Connect",
            Self::RetroAchievements => "RetroAchievements",
            Self::Galaxy => t!("achievements.from_galaxy"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Achievement {
    /// The name inside the game.
    pub key: String,
    pub name: String,
    pub description: String,
    /// The store keeps it secret until it is unlocked.
    pub hidden: bool,
    /// Addresses of the pictures, empty when there is none.
    pub icon: String,
    pub icon_locked: String,
    pub unlocked: bool,
    /// Unix seconds. Some stores do not know when.
    pub unlocked_at: Option<i64>,
    /// How many of a hundred players have it.
    pub rarity: Option<f32>,
}

impl Achievement {
    /// Fewer than one in ten players have it.
    pub fn is_rare(&self) -> bool {
        self.rarity.is_some_and(|share| share < RARE)
    }

    /// The text may tell what the person did not find out yet.
    pub fn is_secret(&self) -> bool {
        self.hidden && !self.unlocked
    }
}

pub const RARE: f32 = 10.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Progress {
    pub unlocked: u32,
    pub total: u32,
}

impl Progress {
    pub fn share(self) -> f32 {
        if self.total == 0 {
            return 0.0;
        }
        self.unlocked as f32 / self.total as f32
    }

    /// Whole percent. Neither "0 %" with one unlocked nor "100 %" with one missing.
    pub fn percent(self) -> u32 {
        match self.unlocked {
            0 => 0,
            n if n >= self.total => 100,
            _ => ((self.share() * 100.0).round() as u32).clamp(1, 99),
        }
    }

    pub fn is_complete(self) -> bool {
        self.total > 0 && self.unlocked >= self.total
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AchievementSet {
    pub source: Source,
    pub source_id: String,
    pub origin: Origin,
    pub read_at: i64,
    pub items: Vec<Achievement>,
}

impl AchievementSet {
    pub fn progress(&self) -> Progress {
        Progress {
            unlocked: self.items.iter().filter(|a| a.unlocked).count() as u32,
            total: self.items.len() as u32,
        }
    }

    /// The newest unlocked first, then what most players have.
    pub fn sort(&mut self) {
        self.items.sort_by(|a, b| {
            b.unlocked
                .cmp(&a.unlocked)
                .then_with(|| b.unlocked_at.cmp(&a.unlocked_at))
                .then_with(|| b.rarity.unwrap_or(0.0).total_cmp(&a.rarity.unwrap_or(0.0)))
        });
    }
}

/// Whether a newly read list takes the place of the known one. What was unlocked once does
/// not get lost, for example when a client forgot its files or shows another account.
pub fn replaces(new: (Origin, Progress), known: (Origin, Progress)) -> bool {
    if new.0 == known.0 {
        return true;
    }
    match new.1.unlocked.cmp(&known.1.unlocked) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Equal => new.0 <= known.0,
        std::cmp::Ordering::Less => false,
    }
}

/// An achievement together with its game.
#[derive(Clone, Debug, PartialEq)]
pub struct Unlocked {
    pub game: String,
    pub achievement: Achievement,
}

/// What the achievement page shows about the whole library.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overview {
    pub unlocked: u32,
    /// Unlocked ones that few players have, once it is known how many do.
    pub rare: Option<u32>,
    pub recent: Vec<Unlocked>,
    pub rarest: Vec<Unlocked>,
    /// Started games and how far they are, the furthest first.
    pub games: Vec<(String, Progress)>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_never_claims_nothing_or_everything_wrongly() {
        let of = |unlocked, total| Progress { unlocked, total }.percent();
        assert_eq!([of(0, 80), of(1, 900), of(40, 80)], [0, 1, 50]);
        assert_eq!([of(899, 900), of(80, 80), of(0, 0)], [99, 100, 0]);
    }

    #[test]
    fn another_source_only_takes_over_with_as_much_unlocked() {
        let with = |origin, unlocked| {
            let total = 10;
            (origin, Progress { unlocked, total })
        };
        use Origin::{Galaxy, SteamClient};
        assert!(replaces(with(Galaxy, 1), with(Galaxy, 5)));
        assert!(replaces(with(SteamClient, 5), with(Galaxy, 5)));
        assert!(!replaces(with(Galaxy, 5), with(SteamClient, 5)));
        assert!(!replaces(with(SteamClient, 0), with(Galaxy, 5)));
        assert!(replaces(with(Galaxy, 6), with(SteamClient, 5)));
    }
}
