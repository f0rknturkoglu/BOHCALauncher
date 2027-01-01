//! Several PCs that only see each other's files.
use anyhow::{Context, Result};
use bohca_core::{
    DiscoveredGame, Game, Settings, Snapshot, SnapshotScope, Source,
    collections::{Rule, SmartCollection},
    edits::{Change, Edit, Status},
    pc_sync::{Pc, Shared},
    wishes::{Item, Money, Shop, Wish},
};
use bohca_database::Database;
use tempfile::TempDir;

struct Computer {
    db: Database,
    pc: Pc,
    /// What it wrote last.
    file: Shared,
    _dir: TempDir,
}

impl Computer {
    fn new(name: &str, games: &[&str]) -> Result<Self> {
        let dir = tempfile::tempdir()?;
        let mut computer = Self {
            db: Database::open(&dir.path().join("library.sqlite3"))?,
            pc: Pc {
                id: name.into(),
                name: name.into(),
            },
            file: Shared::default(),
            _dir: dir,
        };
        computer.add(games)?;
        Ok(computer)
    }

    fn add(&mut self, games: &[&str]) -> Result<()> {
        let run = self.db.begin_sync(Source::Steam, SnapshotScope::Local)?;
        let games = games.iter().map(|id| DiscoveredGame {
            identities: Default::default(),
            source_id: (*id).into(),
            title: format!("Game {id}"),
            install_path: None,
            executable: None,
            launch: None,
            owned: true,
            subscription: false,
            imported_playtime_seconds: None,
        });
        let snapshot = Snapshot {
            source: Source::Steam,
            scope: SnapshotScope::Local,
            complete: false,
            warnings: vec![],
            games: games.collect(),
        };
        self.db.apply_snapshot(run, &snapshot)?;
        Ok(())
    }

    fn game(&self, id: &str) -> Result<Game> {
        let mut games = self.db.library()?.into_iter();
        games
            .find(|g| g.records.iter().any(|r| r.source_id == id))
            .context("game")
    }

    fn edit(&mut self, id: &str, edit: Edit) -> Result<()> {
        let games = vec![self.game(id)?.id];
        self.db.edit_games(&[Change { games, edit }])?;
        Ok(())
    }

    fn play(&mut self, id: &str, seconds: i64) -> Result<()> {
        let session = self.db.start_session(&self.game(id)?.id, None, true)?;
        self.db.end_session(&session, Some(seconds), 0)
    }

    /// Reads the files of others and writes its own. Returns whether something changed here.
    fn meet(&mut self, others: &[&Shared], now: i64) -> Result<bool> {
        let others: Vec<Shared> = others.iter().map(|o| (*o).clone()).collect();
        let result = self.db.exchange(&self.pc, &others, now)?;
        assert!(result.trouble.is_none(), "{:?}", result.trouble);
        self.file = result.shared;
        Ok(result.games_changed || result.settings_changed || result.wishes_changed)
    }
}

#[test]
fn what_was_there_before_comes_together_and_nothing_is_lost() -> Result<()> {
    let (mut a, mut b) = (
        Computer::new("a", &["1", "2"])?,
        Computer::new("b", &["1"])?,
    );
    a.edit("1", Edit::Favorite(true))?;
    a.edit("1", Edit::AddTag("RPG".into()))?;
    a.edit("1", Edit::Notes("Finish the tower".into()))?;
    a.edit("2", Edit::Status(Some(Status::Backlog)))?;
    a.play("1", 600)?;
    a.play("2", 60)?;
    b.edit("1", Edit::AddTag("Co-op".into()))?;
    b.edit("1", Edit::Notes("Ask Ada".into()))?;
    b.play("1", 300)?;

    assert!(!a.meet(&[], 10_000)?);
    assert!(b.meet(&[&a.file.clone()], 20_000)?);
    assert!(a.meet(&[&b.file.clone()], 30_000)?);
    for computer in [&a, &b] {
        let game = computer.game("1")?;
        assert!(game.favorite);
        assert_eq!(game.tags, ["Co-op", "RPG"]);
        assert_eq!(game.notes, "Ask Ada\n\nFinish the tower");
        assert_eq!(game.observed_seconds, 900);
    }
    // Everybody has everything, so nothing goes back and forth.
    assert!(!b.meet(&[&a.file.clone()], 40_000)?);
    assert!(!a.meet(&[&b.file.clone()], 50_000)?);
    assert_eq!(a.file.values, b.file.values);

    // A game that is only on the other PC gets its things once it is here.
    b.add(&["2"])?;
    assert!(b.meet(&[], 60_000)?);
    let game = b.game("2")?;
    assert_eq!(game.status, Some(Status::Backlog));
    assert_eq!(game.observed_seconds, 60);
    assert!(!b.meet(&[&a.file], 70_000)?);
    assert_eq!(b.game("2")?.observed_seconds, 60);
    Ok(())
}

#[test]
fn the_last_change_counts_also_when_something_was_taken_away() -> Result<()> {
    let (mut a, mut b) = (Computer::new("a", &["1"])?, Computer::new("b", &["1"])?);
    a.edit("1", Edit::Status(Some(Status::Playing)))?;
    a.edit("1", Edit::AddTag("RPG".into()))?;
    a.meet(&[], 10_000)?;
    b.meet(&[&a.file.clone()], 11_000)?;
    let late = a.file.clone();

    // Both change the same field without knowing of each other; b does it later.
    a.edit("1", Edit::Status(Some(Status::Dropped)))?;
    a.meet(&[], 20_000)?;
    b.edit("1", Edit::Status(Some(Status::Completed)))?;
    b.edit("1", Edit::RemoveTag("RPG".into()))?;
    b.edit("1", Edit::Rating(Some(9)))?;
    b.meet(&[], 21_000)?;
    a.meet(&[&b.file.clone()], 22_000)?;
    b.meet(&[&a.file.clone()], 23_000)?;
    for computer in [&a, &b] {
        let game = computer.game("1")?;
        assert_eq!(game.status, Some(Status::Completed));
        assert!(game.tags.is_empty());
    }
    // An old file that turns up again changes nothing.
    assert!(!a.meet(&[&late], 24_000)?);

    // A clock that is behind does not lose what is done on that PC.
    a.edit("1", Edit::Status(None))?;
    a.meet(&[], 500)?;
    assert!(b.meet(&[&a.file], 25_000)?);
    assert_eq!(b.game("1")?.status, None);
    Ok(())
}

#[test]
fn copies_that_are_one_game_on_one_pc_only_agree_in_the_end() -> Result<()> {
    let (mut a, mut b) = (
        Computer::new("a", &["1", "2"])?,
        Computer::new("b", &["1", "2"])?,
    );
    let (one, two) = (a.game("1")?.id, a.game("2")?.id);
    a.db.merge(&one, &two)?;
    b.edit("2", Edit::Favorite(true))?;
    a.meet(&[], 10_000)?;
    b.meet(&[&a.file.clone()], 11_000)?;
    assert!(a.meet(&[&b.file.clone()], 12_000)?);
    assert!(a.game("1")?.favorite);
    b.meet(&[&a.file.clone()], 13_000)?;
    assert!(b.game("1")?.favorite && b.game("2")?.favorite);
    a.edit("1", Edit::Favorite(false))?;
    a.meet(&[&b.file.clone()], 14_000)?;
    b.meet(&[&a.file.clone()], 15_000)?;
    assert!(!b.game("1")?.favorite && !b.game("2")?.favorite);
    assert!(!a.meet(&[&b.file], 16_000)?);
    Ok(())
}

#[test]
fn collections_go_along_but_the_settings_of_the_pc_stay() -> Result<()> {
    let (mut a, mut b) = (Computer::new("a", &["1"])?, Computer::new("b", &["1"])?);
    let collection = |id, name: &str| SmartCollection {
        id,
        name: name.into(),
        any: false,
        rules: vec![Rule::Favorite { is: true }],
    };
    a.db.save_settings(&Settings {
        smart_collections: vec![collection(1, "Loved")],
        offline: true,
        ..Default::default()
    })?;
    b.db.save_settings(&Settings {
        smart_collections: vec![collection(1, "Mine")],
        ..Default::default()
    })?;
    a.meet(&[], 10_000)?;
    assert!(b.meet(&[&a.file.clone()], 11_000)?);
    let settings = b.db.settings()?;
    assert!(!settings.offline);
    assert_eq!(
        settings.smart_collections,
        [collection(1, "Mine"), collection(2, "Loved")]
    );
    assert!(!b.meet(&[&a.file.clone()], 12_000)?);

    let mut settings = a.db.settings()?;
    settings.smart_collections.clear();
    a.db.save_settings(&settings)?;
    a.meet(&[&b.file.clone()], 13_000)?;
    b.meet(&[&a.file.clone()], 14_000)?;
    for computer in [&a, &b] {
        let left = computer.db.settings()?.smart_collections;
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].name, "Mine");
    }
    Ok(())
}

#[test]
fn what_does_not_fit_is_left_out_and_told() -> Result<()> {
    let (mut a, mut b) = (Computer::new("a", &["1"])?, Computer::new("b", &["1"])?);
    b.edit(
        "1",
        Edit::Tags((0..32).map(|n| format!("Tag {n}")).collect()),
    )?;
    a.edit("1", Edit::AddTag("One more".into()))?;
    a.edit("1", Edit::Favorite(true))?;
    a.meet(&[], 10_000)?;
    let mut file = a.file.clone();
    for value in &mut file.values {
        if value.field == "favorite" {
            let mut foreign = value.clone();
            foreign.field = "status".into();
            foreign.value = Some("sold".into());
            file.values.push(foreign);
            break;
        }
    }
    let result = b.db.exchange(&b.pc, &[file], 11_000)?;
    assert!(result.trouble.is_some());
    let game = b.game("1")?;
    assert!(game.favorite);
    assert_eq!(game.tags.len(), 32);
    assert_eq!(game.status, None);
    Ok(())
}

#[test]
fn the_wish_list_goes_along_without_its_prices() -> Result<()> {
    let (mut a, mut b) = (Computer::new("a", &["1"])?, Computer::new("b", &["1"])?);
    let wish = |id: u64, title: &str| {
        let item = Item {
            shop: Shop::Steam,
            id: id.to_string(),
            title: title.into(),
            makers: vec!["Paper Team".into()],
            picture: None,
            page: String::new(),
            soon: false,
            due: None,
            offer: None,
        };
        Wish::new(format!("{title}-{id}"), &[item], 5)
    };
    let titles = |computer: &Computer| -> Result<Vec<(String, bool, Option<i64>)>> {
        let mut all: Vec<_> = (computer.db.wishes()?.into_iter())
            .map(|w| (w.title, w.dropped, w.target.map(|t| t.amount)))
            .collect();
        all.sort();
        Ok(all)
    };
    let entry = |title: &str, target| (title.to_owned(), false, target);
    let mut listed = wish(9, "Listed");
    listed.from_steam = true;
    a.db.save_wishes(&[wish(1, "Boxes"), wish(2, "Bags"), listed.clone()])?;
    // The other PC names the game in its own language.
    b.db.save_wishes(&[wish(1, "Kutular")])?;
    a.meet(&[], 10_000)?;
    assert!(b.meet(&[&a.file.clone()], 11_000)?);
    assert_eq!(titles(&b)?, [entry("Bags", None), entry("Kutular", None)]);
    assert!(!a.meet(&[&b.file.clone()], 12_000)?);
    assert!(!b.meet(&[&a.file.clone()], 13_000)?);

    // A limit makes one of the list at Steam worth telling.
    listed.target = Some(Money::new(500, "USD"));
    a.db.save_wishes(&[listed.clone()])?;
    a.db.delete_wish("Bags-2")?;
    a.meet(&[&b.file.clone()], 14_000)?;
    assert!(b.meet(&[&a.file.clone()], 15_000)?);
    assert_eq!(
        titles(&b)?,
        [entry("Kutular", None), entry("Listed", Some(500))]
    );

    // Taken off there, it is taken off here, and no list at Steam brings it back.
    let mut theirs = b.db.wishes()?;
    for wish in theirs.iter_mut().filter(|wish| wish.title == "Listed") {
        (wish.dropped, wish.target) = (true, None);
    }
    b.db.save_wishes(&theirs)?;
    b.meet(&[&a.file.clone()], 16_000)?;
    assert!(a.meet(&[&b.file.clone()], 17_000)?);
    assert_eq!(
        titles(&a)?,
        [entry("Boxes", None), ("Listed".to_owned(), true, None)]
    );
    assert!(!b.meet(&[&a.file.clone()], 18_000)?);
    Ok(())
}
