//! Reversible presentation preference; never merges or deletes source identities.
use crate::{Game, Source};
use std::collections::{BTreeMap, HashSet};
pub fn hidden_lower_priority_duplicates<'a>(
    games: impl IntoIterator<Item = &'a Game>,
) -> HashSet<String> {
    let mut groups = BTreeMap::<String, Vec<&Game>>::new();
    for game in games {
        let key = game
            .title
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>();
        // The same name on a console is another game, or at least another version of it.
        let console = (game.records.iter())
            .all(|r| r.source == Source::Emulated)
            .then(|| game.records.first()?.identities.get("platform"))
            .flatten();
        let key = console.map_or(key.clone(), |platform| format!("{platform}:{key}"));
        if !key.is_empty() {
            groups.entry(key).or_default().push(game);
        }
    }
    let mut hidden = HashSet::new();
    for mut copies in groups.into_values().filter(|g| g.len() > 1) {
        let steam_ids: HashSet<_> = copies
            .iter()
            .flat_map(|g| &g.records)
            .filter(|r| r.source == Source::Steam)
            .map(|r| r.source_id.as_str())
            .collect();
        let years: HashSet<_> = copies
            .iter()
            .filter_map(|g| g.metadata.get("release_date"))
            .filter_map(|s| {
                s.split(|c: char| !c.is_ascii_digit())
                    .find(|v| v.len() == 4)
                    .and_then(|v| v.parse::<u32>().ok())
            })
            .collect();
        if steam_ids.len() > 1 || years.len() > 1 {
            continue;
        }
        copies.sort_by_key(|g| {
            (
                g.records
                    .iter()
                    .map(|r| source_priority(r.source))
                    .min()
                    .unwrap_or(9),
                !g.installed(),
                !g.favorite,
                g.id.as_str(),
            )
        });
        hidden.extend(copies.into_iter().skip(1).map(|g| g.id.clone()));
    }
    hidden
}
fn source_priority(source: Source) -> u8 {
    match source {
        Source::Steam => 0,
        Source::Xbox => 1,
        Source::Epic => 2,
        Source::Gog => 3,
        Source::Amazon => 4,
        Source::Ubisoft => 5,
        Source::BattleNet => 6,
        Source::Itch => 7,
        Source::Ea => 8,
        Source::Rockstar => 9,
        Source::Manual => 10,
        Source::Emulated => 11,
    }
}
