use crate::{Database, normalize, now, store_completion_time};
use anyhow::{Context, Result, ensure};
use bohca_core::{
    ArtworkKind, CompletionTime, METADATA_FIELDS,
    edits::{Change, Edit, FINISHED_ON, LONGEST_NOTES, Merged, Picture, Status, UserProfile},
    goal::read_day,
    is_custom_field, t,
};
use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;
use uuid::Uuid;

const TAGS_PER_GAME: i64 = 32;

impl Database {
    /// Makes every change or none of them, and returns the changes that take them back.
    /// Games that already were that way are not in there; games that are gone are skipped.
    pub fn edit_games(&mut self, changes: &[Change]) -> Result<Vec<Change>> {
        let tx = self.conn.transaction()?;
        let mut back: Vec<Change> = Vec::new();
        for change in changes {
            check(&change.edit)?;
            let mut days = Vec::new();
            let first = back.len();
            for game in &change.games {
                let Some(before) = edit(&tx, game, &change.edit)? else {
                    continue;
                };
                if let Edit::Status(status) = change.edit {
                    let alone = change.games.len() == 1;
                    days.extend(follow_status(&tx, game, status, alone)?);
                }
                match back[first..].iter_mut().find(|c| c.edit == before) {
                    Some(same) => same.games.push(game.clone()),
                    None => back.push(Change {
                        games: vec![game.clone()],
                        edit: before,
                    }),
                }
            }
            // The list is turned around, so the days are put back after the status.
            back.splice(first..first, days);
        }
        tx.commit()?;
        back.reverse();
        Ok(back)
    }
}

/// Notes the day a game was finished when its status changes, and returns what takes that back.
///
/// It is the last day the game was played, or today if nobody knows; not if many games are
/// sorted at once. The day goes when the game is not completed after all, and stays when it was
/// played again since.
fn follow_status(
    conn: &Connection,
    game: &str,
    status: Option<Status>,
    alone: bool,
) -> Result<Option<Change>> {
    let before: Option<String> = conn
        .prepare_cached("SELECT value FROM user_overrides WHERE game_id=?1 AND field=?2")?
        .query_row([game, FINISHED_ON], |r| r.get(0))
        .optional()?;
    let day = |at: &str| format!("SELECT date({at},'unixepoch','localtime')");
    let played: Option<String> = conn
        .prepare_cached(&format!(
            "{} FROM play_sessions WHERE game_id=?1",
            day("max(started_at+duration_seconds)")
        ))?
        .query_row([game], |r| r.get(0))?;
    let after = if status == Some(Status::Completed) {
        match played {
            Some(played) => Some(played),
            None if alone => conn
                .prepare_cached(&day("?1"))?
                .query_row([now()], |r| r.get(0))?,
            None => before.clone(),
        }
    } else {
        // Written with the year first, so the later day is the greater text.
        before.clone().filter(|day| played > Some(day.clone()))
    };
    if before != after {
        replace(conn, game, FINISHED_ON, after.as_deref())?;
    }
    Ok((before.is_some() || after.is_some()).then(|| Change {
        games: vec![game.to_owned()],
        edit: Edit::Field {
            field: FINISHED_ON.into(),
            value: before,
        },
    }))
}

pub(super) fn check(edit: &Edit) -> Result<()> {
    match edit {
        Edit::AddTag(tag) => check_tag(tag)?,
        Edit::Tags(tags) => {
            ensure!(tags.len() <= 32, t!("database.use_up_to_32_tags_each"));
            tags.iter().try_for_each(|tag| check_tag(tag))?;
        }
        Edit::Field { field, value } if field == FINISHED_ON => ensure!(
            (value.as_ref()).is_none_or(|value| read_day(value).is_some()),
            t!("goal.not_a_date")
        ),
        Edit::Field { field, value } => {
            let custom = is_custom_field(field);
            let known = ["title", "description"].contains(&field.as_str())
                || METADATA_FIELDS.contains(&field.as_str())
                || custom;
            ensure!(known, t!("database.unsupported_override_field"));
            let longest = if custom {
                1024
            } else if field == "title" {
                2048
            } else {
                65_536
            };
            ensure!(
                value.as_ref().is_none_or(|value| {
                    value.len() <= longest && (field != "title" || !value.trim().is_empty())
                }),
                t!("database.invalid_game_details")
            );
        }
        Edit::Artwork {
            picture: Some(picture),
            ..
        } => ensure!(
            Path::new(&picture.path).is_file(),
            t!("database.the_picture_is_gone")
        ),
        Edit::AddProfile(profile) => profile.target.validate()?,
        Edit::Rating(score) => ensure!(
            score.is_none_or(|v| (1..=10).contains(&v)),
            t!("database.rating_must_be_between_1_and")
        ),
        Edit::Notes(notes) => ensure!(
            notes.len() <= LONGEST_NOTES,
            t!("database.the_notes_are_too_long")
        ),
        _ => {}
    }
    Ok(())
}

fn check_tag(tag: &str) -> Result<()> {
    ensure!(
        !tag.trim().is_empty() && tag.len() <= 64 && !tag.chars().any(char::is_control),
        t!("database.tag_must_be_1_64_bytes")
    );
    Ok(())
}

/// Returns how the game was before, or nothing if that stays as it is.
pub(super) fn edit(conn: &Connection, game: &str, edit: &Edit) -> Result<Option<Edit>> {
    let favorite: Option<bool> = conn
        .prepare_cached("SELECT favorite FROM games WHERE id=?1")?
        .query_row([game], |r| r.get(0))
        .optional()?;
    let Some(favorite) = favorite else {
        return Ok(None);
    };
    let before = match edit {
        Edit::Status(status) => {
            let old = replace(conn, game, "status", status.map(Status::key))?;
            Edit::Status(old.as_deref().and_then(Status::parse))
        }
        Edit::Notes(notes) => {
            let notes = notes.trim();
            let new = (!notes.is_empty()).then_some(notes);
            let old = replace(conn, game, "notes", new)?.unwrap_or_default();
            return Ok((old != notes).then_some(Edit::Notes(old)));
        }
        Edit::Rating(score) => {
            let new = score.map(|v| v.to_string());
            let old = replace(conn, game, "user_rating", new.as_deref())?;
            Edit::Rating(old.and_then(|v| v.parse().ok()))
        }
        Edit::Favorite(value) => {
            conn.prepare_cached("UPDATE games SET favorite=?2 WHERE id=?1")?
                .execute(params![game, value])?;
            Edit::Favorite(favorite)
        }
        Edit::Hidden(hidden) => {
            let old = replace(conn, game, "hidden", hidden.then_some("true"))?;
            if *hidden {
                conn.prepare_cached("UPDATE jobs SET state='cancelled',generation=generation+1 WHERE game_id=?1 AND state IN('pending','running')")?
                    .execute([game])?;
            }
            Edit::Hidden(old.is_some())
        }
        Edit::AddTag(tag) => {
            let tag = tag.trim();
            conn.prepare_cached("INSERT OR IGNORE INTO tags VALUES(?1,?2)")?
                .execute(params![Uuid::new_v4().to_string(), tag])?;
            let added = conn
                .prepare_cached(
                    "INSERT OR IGNORE INTO game_tags SELECT ?1,id FROM tags WHERE name=?2",
                )?
                .execute(params![game, tag])?;
            if added == 0 {
                return Ok(None);
            }
            let tags: i64 = conn
                .prepare_cached("SELECT count(*) FROM game_tags WHERE game_id=?1")?
                .query_row([game], |r| r.get(0))?;
            ensure!(
                tags <= TAGS_PER_GAME,
                t!("database.a_game_already_has_32_tags")
            );
            return Ok(Some(Edit::RemoveTag(tag.to_owned())));
        }
        Edit::RemoveTag(tag) => {
            let removed = conn
                .prepare_cached(
                    "DELETE FROM game_tags WHERE game_id=?1 AND tag_id IN(SELECT id FROM tags WHERE name=?2)",
                )?
                .execute(params![game, tag])?;
            return Ok((removed > 0).then(|| Edit::AddTag(tag.clone())));
        }
        Edit::Tags(tags) => {
            let old = tags_of(conn, game)?;
            conn.prepare_cached("DELETE FROM game_tags WHERE game_id=?1")?
                .execute([game])?;
            for tag in tags {
                conn.prepare_cached("INSERT OR IGNORE INTO tags VALUES(?1,?2)")?
                    .execute(params![Uuid::new_v4().to_string(), tag.trim()])?;
                conn.prepare_cached(
                    "INSERT OR IGNORE INTO game_tags SELECT ?1,id FROM tags WHERE name=?2",
                )?
                .execute(params![game, tag.trim()])?;
            }
            return Ok((old != tags_of(conn, game)?).then_some(Edit::Tags(old)));
        }
        Edit::Field { field, value } => Edit::Field {
            field: field.clone(),
            value: replace(conn, game, field, value.as_deref())?,
        },
        Edit::Completion { style, time } => {
            let old = (conn.prepare_cached("SELECT seconds,source,source_url,confidence,provided_by,updated_at FROM completion_times WHERE game_id=?1 AND style=?2")?)
                .query_row([game, style.key()], |r| {
                    Ok(CompletionTime {
                        style: *style,
                        seconds: r.get(0)?,
                        source: r.get(1)?,
                        source_url: r.get(2)?,
                        confidence: r.get(3)?,
                        provided_by: r.get(4)?,
                        updated_at: r.get(5)?,
                    })
                })
                .optional()?;
            match time {
                Some(time) => {
                    ensure!(time.style == *style, t!("core.unknown_completion_style"));
                    store_completion_time(conn, game, time, time.updated_at)?;
                }
                None => {
                    conn.execute(
                        "DELETE FROM completion_times WHERE game_id=?1 AND style=?2",
                        [game, style.key()],
                    )?;
                }
            }
            Edit::Completion {
                style: *style,
                time: old,
            }
        }
        Edit::Artwork {
            kind,
            picture,
            locked,
        } => {
            let old = picture_of(conn, game, *kind)?;
            match picture {
                Some(p) => conn.execute(
                    "INSERT OR REPLACE INTO artwork_assets VALUES(?1,?2,?3,?4,?5,?6,?7)",
                    params![
                        game,
                        kind.key(),
                        p.provider,
                        p.path,
                        p.thumbnail,
                        p.source_url,
                        now()
                    ],
                )?,
                None => conn.execute(
                    "DELETE FROM artwork_assets WHERE game_id=?1 AND kind=?2",
                    [game, kind.key()],
                )?,
            };
            let lock = (picture.as_ref().filter(|_| *locked)).map(|p| p.path.as_str());
            let was_locked = replace(conn, game, &lock_field(*kind), lock)?.is_some();
            Edit::Artwork {
                kind: *kind,
                picture: old,
                locked: was_locked,
            }
        }
        Edit::UnlockArtwork(kind) => {
            let picture = picture_of(conn, game, *kind)?;
            let was_locked = replace(conn, game, &lock_field(*kind), None)?.is_some();
            return Ok(was_locked.then_some(Edit::Artwork {
                kind: *kind,
                picture,
                locked: true,
            }));
        }
        Edit::Prefer(profile) => {
            let old = conn
                .prepare_cached("SELECT id FROM launch_profiles WHERE game_id=?1 AND preferred=1")?
                .query_row([game], |r| r.get(0))
                .optional()?;
            conn.prepare_cached(
                "UPDATE launch_profiles SET preferred=(id IS ?2) WHERE game_id=?1",
            )?
            .execute(params![game, profile])?;
            Edit::Prefer(old)
        }
        Edit::AddProfile(profile) => {
            conn.execute("INSERT INTO launch_profiles(id,game_id,label,target_json,preferred,origin) VALUES(?1,?2,?3,?4,0,'user')",params![profile.id,game,profile.label,serde_json::to_string(&profile.target)?])?;
            Edit::RemoveProfile(profile.id.clone())
        }
        Edit::RemoveProfile(id) => {
            let old: Option<(String, String)> = conn
                .query_row(
                    "SELECT label,target_json FROM launch_profiles WHERE id=?1 AND game_id=?2 AND origin='user'",
                    [id, game],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let Some((label, target)) = old else {
                return Ok(None);
            };
            // The time played with it stays.
            conn.execute(
                "UPDATE play_sessions SET profile_id=NULL WHERE profile_id=?1",
                [id],
            )?;
            conn.execute("DELETE FROM launch_profiles WHERE id=?1", [id])?;
            Edit::AddProfile(UserProfile {
                id: id.clone(),
                label,
                target: serde_json::from_str(&target)?,
            })
        }
        Edit::Merge(other) => Edit::Unmerge(Box::new(merge(conn, game, other)?)),
        Edit::Unmerge(merged) => {
            unmerge(conn, game, merged)?;
            Edit::Merge(merged.other.clone())
        }
        Edit::Split(catalog) => Edit::Merge(split(conn, game, catalog)?),
    };
    Ok((before != *edit).then_some(before))
}

/// Sets or clears what the person entered in a field, and returns what was there.
fn replace(
    conn: &Connection,
    game: &str,
    field: &str,
    new: Option<&str>,
) -> Result<Option<String>> {
    let old: Option<String> = conn
        .prepare_cached("SELECT value FROM user_overrides WHERE game_id=?1 AND field=?2")?
        .query_row([game, field], |r| r.get(0))
        .optional()?;
    match new {
        Some(value) => conn
            .prepare_cached("INSERT INTO user_overrides VALUES(?1,?2,?3,1) ON CONFLICT(game_id,field) DO UPDATE SET value=excluded.value")?
            .execute([game, field, value])?,
        None => conn
            .prepare_cached("DELETE FROM user_overrides WHERE game_id=?1 AND field=?2")?
            .execute([game, field])?,
    };
    Ok(old)
}

fn tags_of(conn: &Connection, game: &str) -> Result<Vec<String>> {
    let tags = conn
        .prepare_cached(
            "SELECT name FROM tags JOIN game_tags ON tag_id=id WHERE game_id=?1 ORDER BY name",
        )?
        .query_map([game], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(tags)
}

fn lock_field(kind: ArtworkKind) -> String {
    format!("artwork.{}", kind.key())
}

fn picture_of(conn: &Connection, game: &str, kind: ArtworkKind) -> Result<Option<Picture>> {
    let picture = conn
        .prepare_cached("SELECT provider,path,thumbnail,source_url FROM artwork_assets WHERE game_id=?1 AND kind=?2")?
        .query_row([game, kind.key()], |r| {
            Ok(Picture {
                provider: r.get(0)?,
                path: r.get(1)?,
                thumbnail: r.get(2)?,
                source_url: r.get(3)?,
            })
        })
        .optional()?;
    Ok(picture)
}

/// Rows that belong to one game each and move over in a merge.
const MOVED: [&str; 3] = ["catalog_entries", "launch_profiles", "play_sessions"];
/// Rows that are copied where the game has none yet: table, its key, its other columns.
const COPIED: [(&str, &str, &str); 6] = [
    ("game_tags", "tag_id", ",tag_id"),
    (
        "metadata_values",
        "field||'/'||provider",
        ",field,provider,value,fetched_at",
    ),
    ("user_overrides", "field", ",field,value,locked"),
    (
        "external_ids",
        "provider",
        ",provider,external_id,user_approved",
    ),
    (
        "artwork_assets",
        "kind",
        ",kind,provider,path,thumbnail,source_url,selected_at",
    ),
    (
        "completion_times",
        "style",
        ",style,seconds,source,source_url,confidence,provided_by,updated_at",
    ),
];

fn merge(conn: &Connection, into: &str, other: &str) -> Result<Merged> {
    ensure!(into != other, t!("database.choose_two_different_games"));
    let there: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM games WHERE id=?1)",
        [other],
        |r| r.get(0),
    )?;
    ensure!(there, t!("common.game_no_longer_exists"));
    let running: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM play_sessions WHERE game_id IN(?1,?2) AND state='running')",
        [into, other],
        |r| r.get(0),
    )?;
    ensure!(
        !running,
        t!("database.finish_directly_tracked_play_sessions")
    );
    let (favorite, notes) = conn.query_row(
        "SELECT favorite,(SELECT value FROM user_overrides WHERE game_id=id AND field='notes') FROM games WHERE id=?1",
        [into],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let decisions = conn
        .prepare("SELECT catalog_id,i.game_id FROM identity_overrides i JOIN catalog_entries c ON c.id=catalog_id WHERE c.game_id=?1")?
        .query_map([other], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;

    conn.execute(
        "UPDATE jobs SET state='cancelled' WHERE game_id=?1 AND state IN('pending','running')",
        [other],
    )?;
    conn.execute("INSERT OR REPLACE INTO identity_overrides SELECT id,?1,?3 FROM catalog_entries WHERE game_id=?2",params![into,other,now()])?;
    let mut moved = Vec::new();
    for table in MOVED {
        let ids = keys(
            conn,
            &format!("SELECT id FROM {table} WHERE game_id=?1"),
            &[other],
        )?;
        conn.execute(
            &format!("UPDATE {table} SET game_id=?1 WHERE game_id=?2"),
            [into, other],
        )?;
        moved.push((table, ids));
    }
    // Both notes were written by the person, so neither is lost.
    conn.execute("UPDATE user_overrides SET value=value||char(10)||char(10)||(SELECT value FROM user_overrides WHERE game_id=?2 AND field='notes') WHERE game_id=?1 AND field='notes' AND value<>(SELECT value FROM user_overrides WHERE game_id=?2 AND field='notes')",[into,other])?;
    let mut copied = Vec::new();
    for (table, key, columns) in COPIED {
        let new = keys(
            conn,
            &format!(
                "SELECT {key} FROM {table} WHERE game_id=?1 EXCEPT SELECT {key} FROM {table} WHERE game_id=?2"
            ),
            &[other, into],
        )?;
        conn.execute(&format!("INSERT OR IGNORE INTO {table}(game_id{columns}) SELECT ?1{columns} FROM {table} WHERE game_id=?2"),[into,other])?;
        copied.push((table, new));
    }
    // The other game stays behind without copies; library() leaves such games out.
    conn.execute(
        "UPDATE games SET favorite=MAX(favorite,(SELECT favorite FROM games WHERE id=?2)) WHERE id=?1",
        [into, other],
    )?;
    Ok(Merged {
        other: other.to_owned(),
        moved,
        copied,
        decisions,
        favorite,
        notes,
    })
}

/// What came after the merge, such as newer sessions, stays with the game.
fn unmerge(conn: &Connection, game: &str, merged: &Merged) -> Result<()> {
    let running: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM play_sessions WHERE game_id=?1 AND state='running')",
        [game],
        |r| r.get(0),
    )?;
    ensure!(
        !running,
        t!("database.finish_directly_tracked_play_sessions")
    );
    for (table, ids) in &merged.moved {
        for id in ids {
            conn.execute(
                &format!("UPDATE {table} SET game_id=?1 WHERE id=?2 AND game_id=?3"),
                [&merged.other, id, game],
            )?;
            if *table == "catalog_entries" {
                conn.execute("DELETE FROM identity_overrides WHERE catalog_id=?1", [id])?;
            }
        }
    }
    for (catalog, belongs) in &merged.decisions {
        conn.execute(
            "INSERT OR REPLACE INTO identity_overrides VALUES(?1,?2,?3)",
            params![catalog, belongs, now()],
        )?;
    }
    for (table, new) in &merged.copied {
        let Some((_, key, _)) = COPIED.iter().find(|(name, ..)| name == table) else {
            continue;
        };
        for value in new {
            conn.execute(
                &format!("DELETE FROM {table} WHERE game_id=?1 AND {key}=?2"),
                [game, value],
            )?;
        }
    }
    replace(conn, game, "notes", merged.notes.as_deref())?;
    conn.execute(
        "UPDATE games SET favorite=?2 WHERE id=?1",
        params![game, merged.favorite],
    )?;
    Ok(())
}

/// Returns the new game.
fn split(conn: &Connection, game: &str, catalog: &str) -> Result<String> {
    let title: String = conn
        .query_row(
            "SELECT title FROM catalog_entries WHERE id=?1 AND game_id=?2",
            [catalog, game],
            |r| r.get(0),
        )
        .optional()?
        .context(t!("common.game_no_longer_exists"))?;
    let new = Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO games VALUES(?1,?2,?3,0,?4)",
        params![new, title, normalize(&title), now()],
    )?;
    conn.execute(
        "UPDATE catalog_entries SET game_id=?2 WHERE id=?1",
        [catalog, &new],
    )?;
    conn.execute(
        "UPDATE launch_profiles SET game_id=?2 WHERE catalog_id=?1",
        [catalog, &new],
    )?;
    conn.execute(
        "INSERT OR REPLACE INTO identity_overrides VALUES(?1,?2,?3)",
        params![catalog, new, now()],
    )?;
    conn.execute(
        "INSERT OR IGNORE INTO game_tags SELECT ?1,tag_id FROM game_tags WHERE game_id=?2",
        [&new, game],
    )?;
    Ok(new)
}

fn keys(conn: &Connection, sql: &str, games: &[&str]) -> Result<Vec<String>> {
    let keys = conn
        .prepare(sql)?
        .query_map(rusqlite::params_from_iter(games), |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(keys)
}
