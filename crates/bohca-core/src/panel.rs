//! What the in-game panel shows, and which buttons of a controller do something while a game
//! runs.
use crate::t;
use serde::{Deserialize, Serialize};

/// A part of the panel that somebody may not want to see. Its name, the way out and the
/// buttons are always there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelPart {
    Time,
    Smoothness,
    Song,
    Volume,
    Achievements,
    Notes,
}

impl PanelPart {
    pub const ALL: [Self; 6] = [
        Self::Time,
        Self::Smoothness,
        Self::Song,
        Self::Volume,
        Self::Achievements,
        Self::Notes,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Time => t!("common.playtime"),
            Self::Smoothness => t!("frames.title"),
            Self::Song => t!("song.title"),
            Self::Volume => t!("overlay.volume"),
            Self::Achievements => t!("overlay.tab_achievements"),
            Self::Notes => t!("overlay.tab_notes"),
        }
    }
}

/// What can be asked for from a controller without leaving the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadAct {
    Panel,
    Clip,
    Picture,
}

impl PadAct {
    pub const ALL: [Self; 3] = [Self::Panel, Self::Clip, Self::Picture];

    pub fn label(self) -> &'static str {
        match self {
            Self::Panel => t!("pad_keys.panel"),
            Self::Clip => t!("pad_keys.clip"),
            Self::Picture => t!("overlay.screenshot"),
        }
    }
}

/// The second button, pressed while the View button is held. One alone belongs to the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PadKey {
    LeftShoulder,
    RightShoulder,
    Bottom,
    Right,
    Left,
    Top,
}

impl PadKey {
    pub const ALL: [Self; 6] = [
        Self::LeftShoulder,
        Self::RightShoulder,
        Self::Bottom,
        Self::Right,
        Self::Left,
        Self::Top,
    ];

    /// The sign on an Xbox controller.
    pub fn sign(self) -> &'static str {
        match self {
            Self::LeftShoulder => "LB",
            Self::RightShoulder => "RB",
            Self::Bottom => "A",
            Self::Right => "B",
            Self::Left => "X",
            Self::Top => "Y",
        }
    }
}

/// Which button does what. Nothing is chosen at first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PadKeys {
    panel: Option<PadKey>,
    clip: Option<PadKey>,
    picture: Option<PadKey>,
}

impl PadKeys {
    pub fn of(&self, act: PadAct) -> Option<PadKey> {
        match act {
            PadAct::Panel => self.panel,
            PadAct::Clip => self.clip,
            PadAct::Picture => self.picture,
        }
    }

    /// A button does one thing, so it is taken away from what it did before.
    pub fn choose(&mut self, act: PadAct, key: Option<PadKey>) {
        for (other, place) in [
            (PadAct::Panel, &mut self.panel),
            (PadAct::Clip, &mut self.clip),
            (PadAct::Picture, &mut self.picture),
        ] {
            if other == act {
                *place = key;
            } else if *place == key {
                *place = None;
            }
        }
    }

    pub fn act(&self, key: PadKey) -> Option<PadAct> {
        (PadAct::ALL.into_iter()).find(|act| self.of(*act) == Some(key))
    }

    pub fn is_empty(&self) -> bool {
        PadAct::ALL.iter().all(|act| self.of(*act).is_none())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Settings;

    #[test]
    fn a_button_does_one_thing() {
        let mut keys = PadKeys::default();
        assert!(keys.is_empty());
        keys.choose(PadAct::Panel, Some(PadKey::LeftShoulder));
        keys.choose(PadAct::Clip, Some(PadKey::Top));
        assert_eq!(keys.act(PadKey::Top), Some(PadAct::Clip));
        keys.choose(PadAct::Picture, Some(PadKey::Top));
        assert_eq!(keys.act(PadKey::Top), Some(PadAct::Picture));
        assert_eq!(keys.of(PadAct::Clip), None);
        assert_eq!(keys.of(PadAct::Panel), Some(PadKey::LeftShoulder));
        // Choosing nothing for one leaves the others alone.
        keys.choose(PadAct::Clip, None);
        assert_eq!(keys.act(PadKey::Top), Some(PadAct::Picture));
        keys.choose(PadAct::Picture, None);
        keys.choose(PadAct::Panel, None);
        assert!(keys.is_empty());
    }

    #[test]
    fn settings_of_an_older_bohca_show_the_whole_panel() -> Result<(), serde_json::Error> {
        let mut settings: Settings = serde_json::from_str("{}")?;
        assert!(settings.panel_hides.is_empty() && settings.pad_keys.is_empty());
        settings.panel_hides.push(PanelPart::Song);
        settings
            .pad_keys
            .choose(PadAct::Clip, Some(PadKey::RightShoulder));
        let kept: Settings = serde_json::from_str(&serde_json::to_string(&settings)?)?;
        assert_eq!(kept.panel_hides, [PanelPart::Song]);
        assert_eq!(kept.pad_keys, settings.pad_keys);
        Ok(())
    }
}
