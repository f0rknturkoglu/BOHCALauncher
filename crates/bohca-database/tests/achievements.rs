use anyhow::{Context, Result};
use bohca_core::{
    DiscoveredGame, Snapshot, SnapshotScope, Source,
    achievements::{Achievement, AchievementSet, Mark, Origin, Progress},
    edits::{Change, Edit, Status},
    goal::{read_day, write_day},
};
use bohca_database::Database;
use std::{collections::HashMap, path::Path};

fn one(key: &str, unlocked_at: Option<i64>, rarity: Option<f32>) -> Achievement {
    Achievement {
        key: key.into(),
        name: format!("Name of {key}"),
        unlocked: unlocked_at.is_some(),
        unlocked_at,
        rarity,
        ..Default::default()
    }
}

fn set(origin: Origin, items: Vec<Achievement>) -> AchievementSet {
    AchievementSet {
        source: Source::Steam,
        source_id: "10".into(),
        origin,
        read_at: 100,
        items,
    }
}

/// A library with one Steam and one GOG game; their copies come back in that order.
fn library(path: &Path) -> Result<(Database, [(String, String); 2])> {
    let mut db = Database::open(path)?;
    for (source, id) in [(Source::Steam, "10"), (Source::Gog, "20")] {
        let run = db.begin_sync(source, SnapshotScope::Local)?;
        let game = DiscoveredGame {
            identities: Default::default(),
            source_id: id.into(),
            title: format!("Game {id}"),
            install_path: None,
            executable: None,
            launch: None,
            owned: false,
            subscription: false,
            imported_playtime_seconds: None,
        };
        db.apply_snapshot(
            run,
            &Snapshot {
                source,
                scope: SnapshotScope::Local,
                complete: true,
                warnings: vec![],
                games: vec![game],
            },
        )?;
    }
    let games = db.library()?;
    let find = |source| -> Result<(String, String)> {
        let copies = db.copies_with_achievements()?;
        let copy = copies.iter().find(|c| c.source == source).context("copy")?;
        let game = (games.iter())
            .find(|g| g.records.iter().any(|r| r.id == copy.id))
            .context("game")?;
        Ok((game.id.clone(), copy.id.clone()))
    };
    let both = [find(Source::Steam)?, find(Source::Gog)?];
    Ok((db, both))
}

#[test]
fn a_list_is_kept_with_its_source_and_never_loses_what_was_unlocked() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut db, [(game, copy), _]) = library(&dir.path().join("a.db"))?;
    assert_eq!(db.library()?[0].achievements, None);
    let many = vec![one("A", Some(50), Some(4.5)), one("B", None, None)];
    assert!(db.save_achievements(&copy, &set(Origin::Galaxy, many), "en", "1")?);

    // Shares of players stay when the new source does not tell them.
    let fresh = vec![
        one("A", Some(50), None),
        one("B", Some(70), None),
        one("C", None, None),
    ];
    assert!(db.save_achievements(&copy, &set(Origin::SteamClient, fresh), "en", "2")?);
    let found = &db.achievements(&game)?[0];
    assert_eq!(found.origin, Origin::SteamClient);
    let keys: Vec<_> = found.items.iter().map(|a| &*a.key).collect();
    assert_eq!(keys, ["B", "A", "C"], "newest first");
    assert_eq!(found.items[1].rarity, Some(4.5));

    // Another source that knows less does not take over.
    let less = set(Origin::Galaxy, vec![one("A", None, None)]);
    assert!(!db.save_achievements(&copy, &less, "en", "3")?);
    let progress = Progress {
        unlocked: 2,
        total: 3,
    };
    let games = db.library()?;
    let with = games.iter().find(|g| g.id == game).context("game")?;
    assert_eq!(with.achievements, Some(progress));

    db.save_achievement_shares(&copy, &HashMap::from([("C".into(), 12.0)]))?;
    let known = &db.known_achievements(Some(&copy))?[&copy];
    assert_eq!((&*known.stamp, known.progress), ("2", progress));
    assert!(known.rarity_at.is_some());
    assert_eq!(db.achievements(&game)?[0].items[2].rarity, Some(12.0));

    db.forget_achievements(Source::Gog)?;
    assert_eq!(db.achievements(&game)?.len(), 1);
    db.forget_achievements(Source::Steam)?;
    assert!(db.achievements(&game)?.is_empty());
    Ok(())
}

#[test]
fn games_without_any_show_nothing() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut db, [(game, copy), _]) = library(&dir.path().join("a.db"))?;
    db.save_achievements(&copy, &set(Origin::SteamWeb, vec![]), "en", "1")?;
    assert!(db.achievements(&game)?.is_empty());
    assert!(db.library()?.iter().all(|g| g.achievements.is_none()));
    assert_eq!(db.known_achievements(None)?.len(), 1, "not asked again");
    assert_eq!(db.achievement_overview()?, Default::default());
    Ok(())
}

#[test]
fn lists_follow_their_copy_through_merges_exports_and_the_overview() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut db, [(steam, a), (gog, b)]) = library(&dir.path().join("a.db"))?;
    let first = vec![one("A", Some(50), Some(40.0)), one("B", None, Some(1.0))];
    let second = vec![one("X", Some(60), Some(3.0))];
    db.save_achievements(&a, &set(Origin::SteamClient, first), "en", "1")?;
    db.save_achievements(&b, &set(Origin::Galaxy, second), "en", "1")?;

    let overview = db.achievement_overview()?;
    assert_eq!((overview.unlocked, overview.rare), (2, Some(1)));
    let names = |list: &[bohca_core::achievements::Unlocked]| -> Vec<String> {
        list.iter().map(|u| u.achievement.key.clone()).collect()
    };
    assert_eq!(names(&overview.recent), ["X", "A"]);
    assert_eq!(names(&overview.rarest), ["X", "A"]);
    assert_eq!(overview.games[0].0, gog, "the complete game comes first");

    let back = db.edit_games(&[Change {
        games: vec![steam.clone()],
        edit: Edit::Merge(gog.clone()),
    }])?;
    let sets = db.achievements(&steam)?;
    assert_eq!(sets.len(), 2);
    assert_eq!(sets[0].source, Source::Gog, "the furthest copy first");
    db.edit_games(&back)?;
    assert_eq!(db.achievements(&steam)?.len(), 1);

    let back = db.edit_games(&[Change {
        games: vec![gog.clone()],
        edit: Edit::Hidden(true),
    }])?;
    assert_eq!(db.hidden_copies()?.len(), 1);
    let left = db.achievement_overview()?;
    assert_eq!((left.unlocked, left.rare), (1, Some(0)));
    assert_eq!(names(&left.recent), ["A"]);
    db.edit_games(&back)?;
    assert!(db.hidden_copies()?.is_empty());

    let file = dir.path().join("library.json");
    db.export_json(&file)?;
    let mut other = Database::open(&dir.path().join("b.db"))?;
    other.import_json(&file)?;
    assert_eq!(other.achievement_overview()?.unlocked, 2);
    assert_eq!(other.achievements(&gog)?, db.achievements(&gog)?);
    Ok(())
}

#[test]
fn copies_tell_what_stores_ask_for_and_leave_out_extra_content() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut db, _) = library(&dir.path().join("a.db"))?;
    let part = |id: &str, kind: &str| DiscoveredGame {
        identities: [
            ("namespace".to_owned(), "space".to_owned()),
            ("content_type".to_owned(), kind.to_owned()),
        ]
        .into(),
        source_id: id.into(),
        title: format!("Epic {id}"),
        install_path: None,
        executable: None,
        launch: None,
        owned: false,
        subscription: false,
        imported_playtime_seconds: None,
    };
    let run = db.begin_sync(Source::Epic, SnapshotScope::Local)?;
    db.apply_snapshot(
        run,
        &Snapshot {
            source: Source::Epic,
            scope: SnapshotScope::Local,
            complete: true,
            warnings: vec![],
            games: vec![part("game", "game"), part("extra", "dlc")],
        },
    )?;
    let copies = db.copies_with_achievements()?;
    assert_eq!(copies.len(), 3);
    let epic = (copies.iter().find(|c| c.source == Source::Epic)).context("copy")?;
    assert_eq!((&*epic.source_id, &*epic.title), ("game", "Epic game"));
    assert_eq!(epic.namespace.as_deref(), Some("space"));
    assert_eq!(epic.last_played, None);
    let games = db.library()?;
    let game = (games
        .iter()
        .find(|g| g.records.iter().any(|r| r.id == epic.id)))
    .context("game")?;
    assert_eq!(db.copies_of(&game.id)?, [(epic.id.clone(), Source::Epic)]);
    Ok(())
}

#[test]
fn a_console_game_comes_with_its_console_and_file() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut db, _) = library(&dir.path().join("a.db"))?;
    let game = DiscoveredGame {
        identities: [("platform".to_owned(), "snes".to_owned())].into(),
        source_id: "snes:example".into(),
        title: "Example".into(),
        install_path: Some("C:/Games/Example.sfc".into()),
        executable: None,
        launch: None,
        owned: false,
        subscription: false,
        imported_playtime_seconds: None,
    };
    let run = db.begin_sync(Source::Emulated, SnapshotScope::Local)?;
    db.apply_snapshot(
        run,
        &Snapshot {
            source: Source::Emulated,
            scope: SnapshotScope::Local,
            complete: true,
            warnings: vec![],
            games: vec![game],
        },
    )?;
    let copies = db.copies_with_achievements()?;
    let copy = (copies.iter().find(|c| c.source == Source::Emulated)).context("copy")?;
    let (platform, file) = copy.console.clone().context("console")?;
    assert_eq!(platform, bohca_core::emulation::Platform::Snes);
    assert!(file.ends_with("Example.sfc"));
    assert!((copies.iter()).all(|c| c.console.is_none() || c.source == Source::Emulated));
    Ok(())
}

#[test]
fn marks_by_hand_outlive_new_lists_until_the_store_tells_itself() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut db, [(game, copy), _]) = library(&dir.path().join("a.db"))?;
    let steam = (Source::Steam, "10");
    let list = |open: &[&str]| {
        let keys = ["a", "b", "c", "d", "e"];
        let item = |key: &&str| one(key, open.contains(key).then_some(50), Some(4.0));
        set(Origin::SteamWeb, keys.iter().map(item).collect())
    };
    db.save_achievements(&copy, &list(&["a"]), "en", "1")?;
    assert!(db.mark_achievement(steam, "b", Some(Mark::ByHand))?);
    assert!(!db.mark_achievement(steam, "b", Some(Mark::ByHand))?);
    // The store knows better about this one, and nothing about that one.
    assert!(!db.mark_achievement(steam, "a", Some(Mark::ByHand))?);
    assert!(!db.mark_achievement(steam, "z", Some(Mark::ByHand))?);

    db.save_achievements(&copy, &list(&["a"]), "en", "2")?;
    let sets = db.achievements(&game)?;
    let b = (sets[0].items.iter()).find(|a| a.key == "b").context("b")?;
    assert!(b.unlocked && b.is_by_hand() && b.unlocked_at.is_none());
    assert_eq!(sets[0].progress().unlocked, 2);
    let progress = db.library()?[0].achievements.context("progress")?;
    assert_eq!(progress.unlocked, 2);
    let told = &db.known_achievements(None)?[&copy];
    assert_eq!(told.progress.unlocked, 1, "what the store tells");
    let overview = db.achievement_overview()?;
    assert_eq!((overview.unlocked, overview.recent.len()), (2, 1));

    // Taking it back locks it again.
    assert!(db.mark_achievement(steam, "b", None)?);
    assert_eq!(db.achievements(&game)?[0].progress().unlocked, 1);

    assert!(db.mark_achievement(steam, "b", Some(Mark::ByHand))?);
    db.save_achievements(&copy, &list(&["a", "b"]), "en", "3")?;
    let sets = db.achievements(&game)?;
    assert!(sets[0].items.iter().all(|a| a.mark.is_none()));
    assert_eq!(sets[0].progress().unlocked, 2);
    Ok(())
}

#[test]
fn three_achievements_of_a_game_can_be_pinned() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut db, [(game, copy), _]) = library(&dir.path().join("a.db"))?;
    let steam = (Source::Steam, "10");
    let keys = ["a", "b", "c", "d"];
    let list = |open: &str| {
        let items = keys.map(|key| one(key, (key == open).then_some(50), None));
        set(Origin::SteamWeb, items.into())
    };
    db.save_achievements(&copy, &list(""), "en", "1")?;
    for key in ["d", "c", "b"] {
        assert!(db.mark_achievement(steam, key, Some(Mark::Pinned))?);
    }
    assert!(db.mark_achievement(steam, "a", Some(Mark::Pinned)).is_err());
    assert_eq!(db.achievements(&game)?[0].items[3].key, "a");
    assert_eq!(db.achievement_overview()?.pinned.len(), 3);
    // What is unlocked makes room.
    db.save_achievements(&copy, &list("d"), "en", "2")?;
    assert!(db.mark_achievement(steam, "a", Some(Mark::Pinned))?);
    let pinned = db.achievement_overview()?.pinned;
    let pinned: Vec<_> = pinned.iter().map(|p| p.achievement.key.as_str()).collect();
    assert_eq!(pinned, ["a", "b", "c"]);
    Ok(())
}

#[test]
fn a_completed_game_remembers_its_day() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut db, [(game, _), (other, _)]) = library(&dir.path().join("a.db"))?;
    let day = |db: &Database, id: &str| -> Result<Option<i32>> {
        let games = db.library()?;
        Ok(games
            .iter()
            .find(|g| g.id == id)
            .context("game")?
            .finished_on)
    };
    let status = |games: &[&String], status| Change {
        games: games.iter().map(|id| (*id).clone()).collect(),
        edit: Edit::Status(status),
    };
    let today = db.today()?;
    let done = Some(Status::Completed);
    let back = db.edit_games(&[status(&[&game], done)])?;
    assert_eq!(day(&db, &game)?, Some(today));
    db.edit_games(&back)?;
    assert_eq!(day(&db, &game)?, None);

    // Sorting many games at once says nothing about when they were finished.
    db.edit_games(&[status(&[&game, &other], done)])?;
    assert_eq!((day(&db, &game)?, day(&db, &other)?), (None, None));

    let finished = |value: &str| Change {
        games: vec![game.clone()],
        edit: Edit::Field {
            field: "finished_on".into(),
            value: Some(value.into()),
        },
    };
    db.edit_games(&[finished("2025-03-04")])?;
    assert!(db.edit_games(&[finished("2025-02-30")]).is_err());
    let march = read_day("2025-03-04");
    assert_eq!(day(&db, &game)?, march);
    // It was not completed after all; taking that back brings the day too.
    let back = db.edit_games(&[status(&[&game], None)])?;
    assert_eq!(day(&db, &game)?, None);
    let again = db.edit_games(&back)?;
    assert_eq!(day(&db, &game)?, march);
    db.edit_games(&again)?;
    assert_eq!(day(&db, &game)?, None);
    assert_eq!(march.map(write_day).as_deref(), Some("2025-03-04"));
    Ok(())
}
