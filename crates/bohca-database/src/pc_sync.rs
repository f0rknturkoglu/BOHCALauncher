//! Brings together what the person did with the library on several PCs.
use crate::{Database, edits, normalize, now, wishes as wish_list};
use anyhow::{Context, Result, bail};
use bohca_core::{
    CompletionStyle, CompletionTime, SavedFilter, Settings,
    collections::SmartCollection,
    edits::{Edit, Status},
    pc_sync::{
        COLLECTION, FAVORITE, FILTER, FORMAT, FROM_BEFORE, OVERRIDES, Pc, Session, Shared, TAG,
        TIME, Value, WISH,
    },
    t,
    wishes::{SharedWish, Wish},
};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The library itself, among the games.
const LIBRARY: &str = "";
/// The field that says that a copy was looked at before.
const SEEN: &str = "";

#[derive(Debug, Default)]
pub struct Exchanged {
    /// All that this PC knows now, for the others.
    pub shared: Shared,
    pub games_changed: bool,
    pub settings_changed: bool,
    pub wishes_changed: bool,
    /// Something of another PC that does not fit here. The rest was taken over.
    pub trouble: Option<anyhow::Error>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Known {
    value: Value,
    applied: bool,
}

type Fields = BTreeMap<String, String>;
/// By copy and field.
type Knowledge = BTreeMap<(String, String), Known>;

impl Database {
    /// Changes in the library since it was opened, by anything.
    pub fn writes(&self) -> u64 {
        self.conn.total_changes()
    }

    /// Notes what changed here since the last time, takes over what is newer elsewhere and
    /// returns everything. `now_ms` is in milliseconds.
    pub fn exchange(&mut self, me: &Pc, others: &[Shared], now_ms: i64) -> Result<Exchanged> {
        let old_settings = self.settings()?;
        let tx = self.conn.transaction()?;
        let copies = copies(&tx)?;
        let mut here = fields_here(&tx, &old_settings)?;
        let before = knowledge(&tx)?;
        let mut known = before.clone();

        for (copy, game) in &copies {
            note_changes(&mut known, copy, here.get(game), me, now_ms);
        }
        for value in others.iter().flat_map(|other| &other.values) {
            if value.is_sound() {
                hear(&mut known, value);
            }
        }

        let mut settings = old_settings.clone();
        let mut exchanged = Exchanged::default();
        let mut copies_of: HashMap<&str, Vec<&str>> = HashMap::new();
        for (copy, game) in &copies {
            copies_of.entry(game).or_default().push(copy);
        }
        for (game, copies) in &copies_of {
            let here = here.remove(*game).unwrap_or_default();
            for (field, target) in winners(&known, copies) {
                let current = here.get(&field).map(String::as_str);
                if !same(&field, current, target.value.as_deref()) {
                    let result = if let Some(name) = field.strip_prefix(WISH) {
                        exchanged.wishes_changed = true;
                        apply_wish(&tx, name, target.value.as_deref())
                    } else if *game == LIBRARY {
                        apply_to_settings(&mut settings, &field, target.value.as_deref())
                    } else {
                        apply(&tx, game, &field, target.value.as_deref())
                    };
                    if let Err(error) = result {
                        // One game with too many tags does not stop the others.
                        exchanged.trouble.get_or_insert(error.context(field));
                        continue;
                    }
                    exchanged.games_changed |= *game != LIBRARY;
                }
                for copy in copies {
                    let key = ((*copy).to_owned(), field.clone());
                    if target.value.is_some() || known.contains_key(&key) {
                        let value = Value {
                            copy: key.0.clone(),
                            ..target.clone()
                        };
                        let applied = true;
                        known.insert(key, Known { value, applied });
                    }
                }
            }
        }
        exchanged.settings_changed = (&settings.smart_collections, &settings.saved_filters)
            != (&old_settings.smart_collections, &old_settings.saved_filters);
        if exchanged.settings_changed {
            tx.execute(
                "INSERT INTO settings VALUES('application',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                [serde_json::to_string(&settings)?],
            )?;
        }

        let (sessions, added) = exchange_sessions(&tx, &copies, &copies_of, others)?;
        exchanged.games_changed |= added;
        for (key, row) in &known {
            if before.get(key) != Some(row) {
                store(&tx, row)?;
            }
        }
        tx.commit()?;
        exchanged.shared = Shared {
            format: FORMAT,
            pc: me.clone(),
            values: (known.into_values())
                .map(|row| row.value)
                .filter(|value| value.field != SEEN)
                .collect(),
            sessions,
            saves: Vec::new(),
        };
        Ok(exchanged)
    }

    /// The names under which other PCs know the copies of a game.
    pub fn shared_names(&self, game: &str) -> Result<Vec<String>> {
        Ok(copies(&self.conn)?
            .into_iter()
            .filter(|(_, owner)| owner == game)
            .map(|(copy, _)| copy)
            .collect())
    }
}

/// Every store copy under a name that is the same on all PCs, and its game. Programs the person
/// added have random ids, so they go by their title; two of the same title are left out.
fn copies(conn: &Connection) -> Result<BTreeMap<String, String>> {
    let mut copies = BTreeMap::from([(String::new(), LIBRARY.to_owned())]);
    let mut twice = HashSet::new();
    let mut query =
        conn.prepare_cached("SELECT source,source_id,title,game_id FROM catalog_entries")?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        let (source, id): (String, String) = (row.get(0)?, row.get(1)?);
        let id = if source == "manual" {
            normalize(&row.get::<_, String>(2)?)
        } else {
            id
        };
        let (name, game) = (format!("{source}:{id}"), row.get::<_, String>(3)?);
        if let Some(other) = copies.insert(name.clone(), game.clone())
            && other != game
        {
            twice.insert(name);
        }
    }
    copies.retain(|name, _| !twice.contains(name));
    Ok(copies)
}

/// What the person entered, by game.
fn fields_here(conn: &Connection, settings: &Settings) -> Result<HashMap<String, Fields>> {
    let mut here: HashMap<String, Fields> = HashMap::new();
    let mut add = |sql: &str, name: &dyn Fn(String) -> Option<String>| -> Result<()> {
        let mut query = conn.prepare_cached(sql)?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            if let Some(field) = name(row.get(1)?) {
                here.entry(row.get(0)?)
                    .or_default()
                    .insert(field, row.get(2)?);
            }
        }
        Ok(())
    };
    add(
        "SELECT id,'favorite','1' FROM games WHERE favorite=1",
        &Some,
    )?;
    add("SELECT game_id,field,value FROM user_overrides", &|field| {
        OVERRIDES.contains(&field.as_str()).then_some(field)
    })?;
    add(
        "SELECT game_id,name,'1' FROM game_tags JOIN tags ON id=tag_id",
        &|tag| Some(format!("{TAG}{tag}")),
    )?;
    add(
        "SELECT game_id,style,CAST(seconds AS TEXT) FROM completion_times WHERE source='manual'",
        &|style| Some(format!("{TIME}{style}")),
    )?;
    let library = here.entry(LIBRARY.to_owned()).or_default();
    // Of two with the same name the first is the one.
    for collection in settings.smart_collections.iter().rev() {
        // The number is only right on this PC.
        let shared = SmartCollection {
            id: 0,
            ..collection.clone()
        };
        let field = format!("{COLLECTION}{}", collection.name);
        library.insert(field, serde_json::to_string(&shared)?);
    }
    for filter in settings.saved_filters.iter().rev() {
        let field = format!("{FILTER}{}", filter.name);
        library.insert(field, serde_json::to_string(filter)?);
    }
    for wish in wish_list::read(conn)? {
        if let Some((key, shared)) = wish.key().zip(wish.shared()) {
            library.insert(format!("{WISH}{key}"), serde_json::to_string(&shared)?);
        }
    }
    Ok(here)
}

fn knowledge(conn: &Connection) -> Result<Knowledge> {
    let mut query =
        conn.prepare_cached("SELECT copy,field,value,stamp,pc,applied FROM pc_values")?;
    let rows = query.query_map([], |r| {
        let value = Value {
            copy: r.get(0)?,
            field: r.get(1)?,
            value: r.get(2)?,
            stamp: r.get(3)?,
            pc: r.get(4)?,
        };
        let applied = r.get(5)?;
        Ok((
            (value.copy.clone(), value.field.clone()),
            Known { value, applied },
        ))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn store(conn: &Connection, row: &Known) -> Result<()> {
    let v = &row.value;
    conn.prepare_cached("INSERT OR REPLACE INTO pc_values VALUES(?1,?2,?3,?4,?5,?6)")?
        .execute(params![
            v.copy,
            v.field,
            v.value,
            v.stamp,
            v.pc,
            row.applied
        ])?;
    Ok(())
}

fn fields_of<'a>(known: &'a Knowledge, copy: &str) -> impl Iterator<Item = &'a Known> {
    let copy = copy.to_owned();
    known
        .range((copy.clone(), String::new())..)
        .take_while(move |((c, _), _)| *c == copy)
        .map(|(_, row)| row)
        .filter(|row| row.value.field != SEEN)
}

/// Gives everything that is not as it was last time the time of now.
fn note_changes(known: &mut Knowledge, copy: &str, here: Option<&Fields>, me: &Pc, now_ms: i64) {
    let seen = (copy.to_owned(), SEEN.to_owned());
    // What a game had before it was looked at for the first time may be old.
    let new_stamp = if known.contains_key(&seen) {
        now_ms
    } else {
        FROM_BEFORE
    };
    let fields: BTreeSet<String> = (here.into_iter().flat_map(|here| here.keys().cloned()))
        .chain(fields_of(known, copy).map(|row| row.value.field.clone()))
        .collect();
    for field in fields {
        let current = here.and_then(|here| here.get(&field)).cloned();
        let key = (copy.to_owned(), field.clone());
        let mine = |stamp| Value {
            copy: copy.to_owned(),
            field: field.clone(),
            value: current.clone(),
            stamp,
            pc: me.id.clone(),
        };
        let row = match known.get(&key) {
            Some(row) if row.applied => {
                if same(&field, current.as_deref(), row.value.value.as_deref()) {
                    continue;
                }
                Known {
                    value: mine(now_ms.max(row.value.stamp + 1)),
                    applied: true,
                }
            }
            _ if current.is_none() => continue,
            Some(waiting) => {
                let value = waiting.value.clone().or(mine(new_stamp));
                let applied = same(&field, current.as_deref(), value.value.as_deref());
                Known { value, applied }
            }
            None => Known {
                value: mine(new_stamp),
                applied: true,
            },
        };
        known.insert(key, row);
    }
    known.entry(seen).or_insert_with(|| Known {
        value: Value {
            copy: copy.to_owned(),
            stamp: now_ms,
            pc: me.id.clone(),
            ..Default::default()
        },
        applied: true,
    });
}

fn hear(known: &mut Knowledge, value: &Value) {
    let key = (value.copy.clone(), value.field.clone());
    match known.get_mut(&key) {
        Some(row) => {
            let newer = row.value.clone().or(value.clone());
            if newer != row.value {
                *row = Known {
                    value: newer,
                    applied: false,
                };
            }
        }
        None => {
            let value = value.clone();
            let applied = false;
            known.insert(key, Known { value, applied });
        }
    }
}

/// What counts for a game whose copies may have been separate games elsewhere. What is taken
/// away comes first, so that there is room for what is added.
fn winners(known: &Knowledge, copies: &[&str]) -> Vec<(String, Value)> {
    let mut winners: BTreeMap<String, Value> = BTreeMap::new();
    for row in copies.iter().flat_map(|copy| fields_of(known, copy)) {
        let value = row.value.clone();
        let value = match winners.remove(&value.field) {
            Some(other) => other.or(value),
            None => value,
        };
        winners.insert(value.field.clone(), value);
    }
    let mut winners: Vec<_> = winners.into_iter().collect();
    winners.sort_by_key(|(_, value)| value.value.is_some());
    winners
}

fn same(field: &str, a: Option<&str>, b: Option<&str>) -> bool {
    fn equal<T: serde::de::DeserializeOwned + PartialEq>(a: &str, b: &str) -> bool {
        matches!((serde_json::from_str::<T>(a), serde_json::from_str::<T>(b)), (Ok(a), Ok(b)) if a == b)
    }
    match (a, b) {
        // Another version may write more into them.
        (Some(a), Some(b)) if field.starts_with(COLLECTION) => {
            a == b || equal::<SmartCollection>(a, b)
        }
        (Some(a), Some(b)) if field.starts_with(WISH) => {
            let read = |text| serde_json::from_str::<SharedWish>(text);
            a == b || matches!((read(a), read(b)), (Ok(a), Ok(b)) if a.is_like(&b))
        }
        (Some(a), Some(b)) if field.starts_with(FILTER) => a == b || equal::<SavedFilter>(a, b),
        _ => a == b,
    }
}

fn apply(conn: &Connection, game: &str, field: &str, value: Option<&str>) -> Result<()> {
    let change = change(field, value)?;
    edits::check(&change)?;
    conn.execute_batch("SAVEPOINT pc_value")?;
    let result = edits::edit(conn, game, &change);
    if result.is_err() {
        conn.execute_batch("ROLLBACK TO pc_value")?;
    }
    conn.execute_batch("RELEASE pc_value")?;
    result.map(|_| ())
}

fn change(field: &str, value: Option<&str>) -> Result<Edit> {
    if let Some(tag) = field.strip_prefix(TAG) {
        return Ok(match value {
            Some(_) => Edit::AddTag(tag.to_owned()),
            None => Edit::RemoveTag(tag.to_owned()),
        });
    }
    if let Some(style) = field.strip_prefix(TIME) {
        let style = CompletionStyle::parse(style)?;
        let seconds = value.map(str::parse::<i64>).transpose()?;
        let time = seconds.map(|seconds| CompletionTime {
            style,
            seconds,
            source: "manual".into(),
            source_url: None,
            confidence: "manual".into(),
            provided_by: "user".into(),
            updated_at: now(),
        });
        return Ok(Edit::Completion { style, time });
    }
    Ok(match field {
        FAVORITE => Edit::Favorite(value.is_some()),
        "hidden" => Edit::Hidden(value.is_some()),
        "notes" => Edit::Notes(value.unwrap_or_default().to_owned()),
        "status" => Edit::Status(match value {
            Some(key) => Some(Status::parse(key).context(t!("pc_sync.not_understood"))?),
            None => None,
        }),
        "user_rating" => Edit::Rating(value.map(str::parse).transpose()?),
        _ => Edit::Field {
            field: field.to_owned(),
            value: value.map(str::to_owned),
        },
    })
}

fn apply_to_settings(settings: &mut Settings, field: &str, value: Option<&str>) -> Result<()> {
    if let Some(name) = field.strip_prefix(COLLECTION) {
        let all = &mut settings.smart_collections;
        let place = all.iter().position(|c| c.name == name);
        let new = value.map(serde_json::from_str).transpose()?;
        let next = all.iter().map(|c| c.id).max().unwrap_or(0) + 1;
        put(all, place, new, |new: &mut SmartCollection, old| {
            new.id = old.map_or(next, |old| old.id);
            new.name = name.to_owned();
        });
    } else if let Some(name) = field.strip_prefix(FILTER) {
        let all = &mut settings.saved_filters;
        let place = all.iter().position(|f| f.name == name);
        let new = value.map(serde_json::from_str).transpose()?;
        put(all, place, new, |new: &mut SavedFilter, _| {
            new.name = name.to_owned();
        });
    } else {
        bail!(t!("pc_sync.not_understood"));
    }
    Ok(())
}

fn apply_wish(conn: &Connection, name: &str, value: Option<&str>) -> Result<()> {
    let mut all = wish_list::read(conn)?;
    let Some(value) = value else {
        let is_it = |wish: &&mut Wish| wish.key().as_deref() == Some(name);
        for wish in all.iter_mut().filter(is_it) {
            if wish.from_steam {
                // It is still on the list at Steam.
                wish.dropped = false;
                wish.target = None;
                wish_list::save(conn, wish)?;
            } else {
                wish_list::delete(conn, &wish.id)?;
            }
        }
        return Ok(());
    };
    let shared: SharedWish = serde_json::from_str(value)?;
    let mut new = Wish {
        id: uuid::Uuid::new_v4().to_string(),
        ..Default::default()
    };
    let wish = all.iter_mut().find(|wish| shared.is_for(wish));
    let wish = wish.unwrap_or(&mut new);
    shared.put_into(wish);
    if wish.title.is_empty() || wish.key().is_none() {
        bail!(t!("pc_sync.not_understood"));
    }
    wish_list::save(conn, wish)
}

fn put<T>(
    all: &mut Vec<T>,
    place: Option<usize>,
    new: Option<T>,
    finish: impl Fn(&mut T, Option<&T>),
) {
    match (new, place) {
        (Some(mut new), place) => {
            finish(&mut new, place.and_then(|i| all.get(i)));
            match place {
                Some(place) => all[place] = new,
                None => all.push(new),
            }
        }
        (None, Some(place)) => drop(all.remove(place)),
        (None, None) => {}
    }
}

/// Adds the time that other PCs counted. Time of games that are not here waits for them.
/// Returns all sessions and whether some were added.
fn exchange_sessions(
    conn: &Connection,
    copies: &BTreeMap<String, String>,
    copies_of: &HashMap<&str, Vec<&str>>,
    others: &[Shared],
) -> Result<(Vec<Session>, bool)> {
    let mut waiting: BTreeMap<String, Session> = BTreeMap::new();
    let mut query = conn.prepare_cached("SELECT data FROM pc_sessions")?;
    for data in query.query_map([], |r| r.get::<_, String>(0))? {
        let session: Session = serde_json::from_str(&data?)?;
        waiting.insert(session.id.clone(), session);
    }
    let old: BTreeSet<String> = waiting.keys().cloned().collect();
    let mut is_here = conn.prepare_cached("SELECT 1 FROM play_sessions WHERE id=?1")?;
    for session in others.iter().flat_map(|other| &other.sessions) {
        let known = waiting.contains_key(&session.id)
            || is_here
                .query_row([&session.id], |_| Ok(()))
                .optional()?
                .is_some();
        if !known && session.is_sound() {
            waiting.insert(session.id.clone(), session.clone());
        }
    }
    let mut added = false;
    let mut still_waiting = BTreeMap::new();
    for (id, session) in waiting {
        let game = session.copies.iter().find_map(|copy| copies.get(copy));
        let Some(game) = game.filter(|game| *game != LIBRARY) else {
            still_waiting.insert(id, session);
            continue;
        };
        conn.prepare_cached("INSERT OR IGNORE INTO play_sessions(id,game_id,started_at,ended_at,duration_seconds,state,idle_seconds) VALUES(?1,?2,?3,?4,?5,'complete',?6)")?
            .execute(params![id, game, session.started_at, session.ended_at, session.seconds, session.idle])?;
        added = true;
    }
    for id in old.iter().filter(|id| !still_waiting.contains_key(*id)) {
        conn.execute("DELETE FROM pc_sessions WHERE id=?1", [id])?;
    }
    for (id, session) in still_waiting.iter().filter(|(id, _)| !old.contains(*id)) {
        conn.prepare_cached("INSERT INTO pc_sessions VALUES(?1,?2)")?
            .execute(params![id, serde_json::to_string(session)?])?;
    }
    let mut query = conn.prepare_cached("SELECT id,game_id,started_at,ended_at,duration_seconds,idle_seconds FROM play_sessions WHERE state='complete' AND duration_seconds>0")?;
    let mut rows = query.query([])?;
    let mut all: Vec<Session> = still_waiting.into_values().collect();
    while let Some(row) = rows.next()? {
        let game: String = row.get(1)?;
        let names = copies_of.get(game.as_str()).into_iter().flatten();
        let session = Session {
            id: row.get(0)?,
            copies: names.map(|name| (*name).to_owned()).collect(),
            started_at: row.get(2)?,
            ended_at: row.get(3)?,
            seconds: row.get(4)?,
            idle: row.get(5)?,
        };
        if session.is_sound() {
            all.push(session);
        }
    }
    all.sort_by(|a, b| a.id.cmp(&b.id));
    Ok((all, added))
}
