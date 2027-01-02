use super::*;
use bohca_core::edits::Status;
use bohca_core::playnite::*;
use bohca_core::t;

/// Collapse Playnite's HTML descriptions into readable plain text. Bounded and
/// non-destructive: unknown entities are left as-is.
pub fn strip_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len().min(65536));
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '<' => {
                let mut tag = String::new();
                while let Some(&next) = chars.peek() {
                    if next == '>' {
                        chars.next();
                        break;
                    }
                    tag.push(next);
                    chars.next();
                }
                if tag.starts_with("br")
                    || tag.starts_with("Br")
                    || tag.starts_with("/p")
                    || tag.starts_with("/P")
                    || tag.starts_with("/div")
                    || tag.starts_with("/DIV")
                {
                    out.push('\n');
                }
            }
            '&' => {
                let mut entity = String::new();
                while let Some(&next) = chars.peek() {
                    if next == ';' {
                        chars.next();
                        break;
                    }
                    if entity.len() > 8 {
                        break;
                    }
                    entity.push(next);
                    chars.next();
                }
                out.push_str(match entity.as_str() {
                    "amp" => "&",
                    "lt" => "<",
                    "gt" => ">",
                    "quot" => "\"",
                    "apos" | "#39" => "'",
                    "nbsp" => " ",
                    _ => "",
                });
            }
            _ => out.push(c),
        }
        if out.len() > 65536 {
            break;
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Database {
    fn playnite_source_link(&self, game: &PlayniteGame) -> Result<Option<(String, String)>> {
        let Some(source) = game.source.filter(|s| *s != Source::Manual) else {
            return Ok(None);
        };
        let Some(id) = game.game_id.as_deref().filter(|id| !id.is_empty()) else {
            return Ok(None);
        };
        Ok(self
            .conn
            .query_row(
                "SELECT id,game_id FROM catalog_entries WHERE source=?1 AND source_id=?2",
                params![source.key(), id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }
    fn playnite_existing(&self, game: &PlayniteGame) -> Result<Option<(String, String)>> {
        Ok(self
            .conn
            .query_row(
                "SELECT c.id,c.game_id FROM catalog_identity ci JOIN catalog_entries c ON c.id=ci.catalog_id WHERE ci.field='playnite_id' AND ci.value=?1",
                [&game.playnite_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }
    pub fn playnite_preview(&self, library: &PlayniteLibrary) -> Result<PlaynitePreview> {
        let mut preview = PlaynitePreview {
            total: library.games.len(),
            warnings: library.warnings.clone(),
            ..Default::default()
        };
        for game in &library.games {
            preview.with_playtime += usize::from(game.playtime_seconds.is_some());
            preview.with_favorite += usize::from(game.favorite);
            preview.with_artwork += usize::from(
                game.cover.is_some() || game.background.is_some() || game.icon.is_some(),
            );
            preview.custom_executables +=
                usize::from(game.executable.as_ref().is_some_and(|path| path.is_file()));
            let existing = self.playnite_existing(game)?;
            let source = self.playnite_source_link(game)?;
            if let (Some((a, _)), Some((b, _))) = (&existing, &source)
                && a != b
            {
                preview.warnings.push(t!(
                    "database.playnite_identity_conflicts_with_the",
                    name = game.name
                ));
                continue;
            }
            if let Some((catalog, _)) = &source {
                let prior:Option<String>=self.conn.query_row("SELECT value FROM catalog_identity WHERE catalog_id=?1 AND field='playnite_id'",[catalog],|r|r.get(0)).optional()?;
                if prior.is_some_and(|v| v != game.playnite_id) {
                    preview.warnings.push(t!(
                        "database.provider_copy_has_a_different_playnite",
                        name = game.name
                    ));
                    continue;
                }
            }
            if existing.is_some() {
                preview.already_imported += 1;
            } else if source.is_some() {
                preview.linked += 1;
            } else {
                preview.new_games += 1;
            }
        }
        Ok(preview)
    }
    /// Import validated Playnite records in one transaction. Existing canonical
    /// games, favorites, locks, tags, launch profiles and play history are
    /// preserved; nothing is ever deleted.
    pub fn apply_playnite(
        &mut self,
        library: &PlayniteLibrary,
        options: PlayniteImportOptions,
    ) -> Result<PlayniteApplyReport> {
        ensure!(
            library.games.len() <= 100_000,
            t!("database.playnite_import_exceeds_100_000")
        );
        let mut report = PlayniteApplyReport::default();
        let tx = self.conn.transaction()?;
        for game in &library.games {
            ensure!(
                !game.playnite_id.is_empty()
                    && game.playnite_id.len() <= 128
                    && !game.playnite_id.chars().any(char::is_control),
                t!("database.playnite_record_has_an_invalid")
            );
            ensure!(
                !game.name.trim().is_empty()
                    && game.name.len() <= 2048
                    && !game.name.contains('\0'),
                t!("database.playnite_record_has_an_invalid_title")
            );
            let existing = tx
                .query_row(
                    "SELECT c.id,c.game_id FROM catalog_identity ci JOIN catalog_entries c ON c.id=ci.catalog_id WHERE ci.field='playnite_id' AND ci.value=?1",
                    [&game.playnite_id],
                    |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
                )
                .optional()?;
            let source_link = if let Some(source) = game.source.filter(|s| *s != Source::Manual) {
                game.game_id
                    .as_deref()
                    .filter(|id| !id.is_empty())
                    .map(|id| {
                        tx.query_row(
                            "SELECT id,game_id FROM catalog_entries WHERE source=?1 AND source_id=?2",
                            params![source.key(), id],
                            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
                        )
                        .optional()
                    })
                    .transpose()?
                    .flatten()
            } else {
                None
            };
            if let (Some((existing_catalog, _)), Some((source_catalog, _))) =
                (&existing, &source_link)
            {
                ensure!(
                    existing_catalog == source_catalog,
                    t!("database.playnite_identifier_conflicts_with_the")
                );
            }
            let (catalog, canonical, mapping) = if let Some((catalog, canonical)) = existing {
                (catalog, canonical, PlayniteMapping::AlreadyImported)
            } else if let Some((catalog, canonical)) = source_link {
                (catalog, canonical, PlayniteMapping::LinkExisting)
            } else {
                let game_id = Uuid::new_v4().to_string();
                let catalog = Uuid::new_v4().to_string();
                tx.execute(
                    "INSERT INTO games(id,title,normalized_title,created_at) VALUES(?1,?2,?3,?4)",
                    params![game_id, game.name, normalize(&game.name), now()],
                )?;
                tx.execute("INSERT INTO catalog_entries(id,game_id,source,source_id,title) VALUES(?1,?2,'manual',?3,?4)",params![catalog,game_id,game.catalog_source_id(),game.name])?;
                (catalog, game_id, PlayniteMapping::New)
            };
            let prior:Option<String>=tx.query_row("SELECT value FROM catalog_identity WHERE catalog_id=?1 AND field='playnite_id'",[&catalog],|r|r.get(0)).optional()?;
            ensure!(
                prior.as_ref().is_none_or(|v| v == &game.playnite_id),
                t!("database.provider_copy_already_has_a_different")
            );
            if prior.is_none() {
                tx.execute(
                    "INSERT INTO catalog_identity VALUES(?1,'playnite_id',?2)",
                    params![catalog, game.playnite_id],
                )?;
            }
            match mapping {
                PlayniteMapping::New => report.created += 1,
                PlayniteMapping::LinkExisting => report.linked += 1,
                PlayniteMapping::AlreadyImported => report.updated += 1,
            }
            if options.description
                && let Some(description) = game.description.as_deref()
            {
                let text = strip_html(description);
                if !text.trim().is_empty() {
                    tx.execute("INSERT INTO metadata_values VALUES(?1,'description','playnite',?2,?3) ON CONFLICT(game_id,field,provider) DO UPDATE SET value=excluded.value,fetched_at=excluded.fetched_at",params![canonical,text,now()])?;
                }
            }
            for (field, values) in [
                ("genres", &game.genres),
                ("developers", &game.developers),
                ("publishers", &game.publishers),
            ] {
                if !values.is_empty() {
                    let value = values.join(", ");
                    if value.len() <= 65536 {
                        tx.execute("INSERT INTO metadata_values VALUES(?1,?2,'playnite',?3,?4) ON CONFLICT(game_id,field,provider) DO UPDATE SET value=excluded.value,fetched_at=excluded.fetched_at",params![canonical,field,value,now()])?;
                    }
                }
            }
            if let Some(release) = game.release_date.as_deref() {
                tx.execute("INSERT INTO metadata_values VALUES(?1,'release_date','playnite',?2,?3) ON CONFLICT(game_id,field,provider) DO UPDATE SET value=excluded.value,fetched_at=excluded.fetched_at",params![canonical,release,now()])?;
            }
            if options.tags {
                let mut tags: Vec<&str> = game
                    .tags
                    .iter()
                    .chain(game.categories.iter())
                    .map(String::as_str)
                    .map(str::trim)
                    .filter(|tag| !tag.is_empty() && tag.len() <= 64)
                    .collect();
                tags.sort_unstable();
                tags.dedup();
                for tag in tags.into_iter().take(32) {
                    tx.execute(
                        "INSERT OR IGNORE INTO tags VALUES(?1,?2)",
                        params![Uuid::new_v4().to_string(), tag],
                    )?;
                    tx.execute(
                        "INSERT OR IGNORE INTO game_tags SELECT ?1,id FROM tags WHERE name=?2",
                        params![canonical, tag],
                    )?;
                }
            }
            if options.favorites && game.favorite {
                tx.execute(
                    "UPDATE games SET favorite=1 WHERE id=?1 AND favorite=0",
                    [&canonical],
                )?;
            }
            if options.status {
                // What was decided in BOHCA stays.
                for (field, value) in [
                    ("status", game.status.map(Status::key)),
                    ("notes", game.notes.as_deref()),
                ] {
                    if let Some(value) = value {
                        tx.execute(
                            "INSERT OR IGNORE INTO user_overrides VALUES(?1,?2,?3,1)",
                            params![canonical, field, value],
                        )?;
                    }
                }
            }
            if options.hidden && game.hidden {
                tx.execute("INSERT INTO user_overrides VALUES(?1,'hidden','true',1) ON CONFLICT(game_id,field) DO UPDATE SET value='true'",[&canonical])?;
            }
            if options.playtime
                && let Some(seconds) = game.playtime_seconds
            {
                tx.execute("UPDATE catalog_entries SET imported_playtime_seconds=?2 WHERE id=?1 AND imported_playtime_seconds IS NULL",params![catalog,seconds])?;
            }
            if options.last_played
                && let Some(activity) = game.last_activity
            {
                let known: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM play_sessions WHERE game_id=?1 AND started_at=?2 AND state='untracked')",params![canonical,activity],|r|r.get(0))?;
                if !known {
                    tx.execute("INSERT INTO play_sessions(id,game_id,started_at,state) VALUES(?1,?2,?3,'untracked')",params![Uuid::new_v4().to_string(),canonical,activity])?;
                }
            }
            if options.custom_executables
                && let Some(executable) = game.executable.as_ref().filter(|path| path.is_file())
            {
                let has_admin = tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM launch_profiles WHERE game_id=?1 AND origin='source')",
                    [&canonical],
                    |r| r.get::<_, bool>(0),
                )?;
                let has_user = tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM launch_profiles WHERE game_id=?1 AND origin='user')",
                    [&canonical],
                    |r| r.get::<_, bool>(0),
                )?;
                if !has_admin && !has_user {
                    let target = LaunchTarget::Executable {
                        path: executable.clone(),
                        args: game.arguments.iter().take(128).cloned().collect(),
                        working_dir: game.working_dir.clone(),
                        env: vec![],
                    };
                    if target.validate().is_ok() {
                        tx.execute("INSERT INTO launch_profiles(id,game_id,catalog_id,label,target_json,preferred,origin) VALUES(?1,?2,?3,'Playnite',?4,1,'user')",params![Uuid::new_v4().to_string(),canonical,catalog,serde_json::to_string(&target)?])?;
                    }
                }
            }
            report.games.insert(game.playnite_id.clone(), canonical);
        }
        tx.commit()?;
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bohca_core::edits::{Change, Edit};
    fn library() -> PlayniteLibrary {
        PlayniteLibrary {
            games: vec![PlayniteGame {
                playnite_id: "11111111-2222-3333-4444-555555555555".into(),
                name: "Playnite Fixture".into(),
                playtime_seconds: Some(7200),
                last_activity: Some(1_700_000_000),
                favorite: true,
                tags: vec!["Roguelike".into()],
                categories: vec!["Action".into()],
                status: Some(Status::Completed),
                notes: Some("Beat it twice".into()),
                ..Default::default()
            }],
            warnings: vec![],
        }
    }
    #[test]
    fn second_import_is_idempotent_and_preserves_user_edits() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut db = Database::open(&dir.path().join("library.db"))?;
        let report = db.apply_playnite(&library(), PlayniteImportOptions::default())?;
        assert_eq!(report.created, 1);
        let game_id = report
            .games
            .values()
            .next()
            .context("imported game")?
            .clone();
        db.set_override(&game_id, "title", Some("My Own Title"))?;
        db.edit_games(&[Change {
            games: vec![game_id.clone()],
            edit: Edit::Status(Some(Status::Playing)),
        }])?;
        let again = db.apply_playnite(&library(), PlayniteImportOptions::default())?;
        assert_eq!(again.created, 0);
        assert_eq!(again.updated, 1);
        let games = db.library()?;
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].title, "My Own Title");
        assert_eq!(games[0].tags, ["Action", "Roguelike"]);
        assert!(games[0].favorite);
        assert_eq!(games[0].status, Some(Status::Playing));
        assert_eq!(games[0].notes, "Beat it twice");
        assert_eq!(games[0].last_played, Some(1_700_000_000));
        assert_eq!(games[0].records[0].imported_playtime_seconds, Some(7200));
        drop(db);
        Ok(())
    }
    #[test]
    fn completion_times_are_per_style_and_separate_from_playtime() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut db = Database::open(&dir.path().join("library.db"))?;
        let game = db.add_manual("Completion Fixture", LaunchTarget::Steam { app_id: 440 })?;
        for (style, hours, url) in [
            (CompletionStyle::MainStory, 12, None),
            (
                CompletionStyle::Completionist,
                31,
                Some("https://example.test/hltb".to_owned()),
            ),
        ] {
            db.set_completion_time(
                &game,
                &CompletionTime {
                    style,
                    seconds: hours * 3600,
                    source: "manual".into(),
                    source_url: url,
                    confidence: "manual".into(),
                    provided_by: "user".into(),
                    updated_at: 0,
                },
            )?;
        }
        let games = db.library()?;
        assert_eq!(games[0].completion_times.len(), 2);
        // Community estimates never become BOHCA-tracked playtime.
        assert_eq!(games[0].observed_seconds, 0);
        db.clear_completion_time(&game, CompletionStyle::MainStory)?;
        assert_eq!(db.library()?[0].completion_times.len(), 1);
        // Estimates never leak across same-title games; there is no title match.
        let twin = db.add_manual("Completion Fixture", LaunchTarget::Steam { app_id: 441 })?;
        let twin_times = db
            .library()?
            .into_iter()
            .find(|g| g.id == twin)
            .map(|g| g.completion_times)
            .unwrap_or_default();
        assert!(twin_times.is_empty());
        // Invalid estimates are rejected rather than truncated silently.
        assert!(
            db.set_completion_time(
                &game,
                &CompletionTime {
                    style: CompletionStyle::AllStyles,
                    seconds: -1,
                    source: "manual".into(),
                    source_url: None,
                    confidence: "manual".into(),
                    provided_by: "user".into(),
                    updated_at: 0,
                },
            )
            .is_err()
        );
        Ok(())
    }
    #[test]
    fn strip_html_produces_bounded_plain_text() {
        let text = strip_html("<p>Hello <b>world</b> &amp; friends</p><br>Second line");
        assert_eq!(text, "Hello world & friends Second line");
    }
    #[test]
    fn linked_import_persists_identity_and_rejects_remapping() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut db = Database::open(&dir.path().join("linked.db"))?;
        let run = db.begin_sync(Source::Steam, SnapshotScope::Local)?;
        db.apply_snapshot(
            run,
            &Snapshot {
                source: Source::Steam,
                scope: SnapshotScope::Local,
                complete: true,
                warnings: vec![],
                games: vec![DiscoveredGame {
                    identities: Default::default(),
                    source_id: "440".into(),
                    title: "Existing game".into(),
                    install_path: None,
                    executable: None,
                    launch: None,
                    owned: false,
                    subscription: false,
                    imported_playtime_seconds: None,
                }],
            },
        )?;
        let before = db.library()?.remove(0);
        db.set_override(&before.id, "title", Some("Keep my title"))?;
        db.set_tags(&before.id, &["Keep my tag".into()])?;
        let mut import = library();
        import.games[0].source = Some(Source::Steam);
        import.games[0].game_id = Some("440".into());
        assert_eq!(db.playnite_preview(&import)?.linked, 1);
        assert_eq!(
            db.apply_playnite(&import, PlayniteImportOptions::default())?
                .linked,
            1
        );
        assert_eq!(db.playnite_preview(&import)?.already_imported, 1);
        let again = db.apply_playnite(&import, PlayniteImportOptions::default())?;
        assert_eq!((again.created, again.linked, again.updated), (0, 0, 1));
        let games = db.library()?;
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].id, before.id);
        assert_eq!(games[0].title, "Keep my title");
        assert!(games[0].tags.iter().any(|t| t == "Keep my tag"));
        import.games[0].playnite_id = "different-playnite-id".into();
        assert!(!db.playnite_preview(&import)?.warnings.is_empty());
        assert!(
            db.apply_playnite(&import, PlayniteImportOptions::default())
                .is_err()
        );
        assert_eq!(db.library()?.len(), 1);
        Ok(())
    }
}
