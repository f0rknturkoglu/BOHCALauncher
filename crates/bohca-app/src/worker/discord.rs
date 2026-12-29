//! Tells the Discord program on this PC which game runs, if the person wants that. Discord shows
//! it to others; BOHCA itself sends nothing over the network. Discord may be closed, may start
//! later and may be restarted: all of that is quietly put up with.
use super::{Result, Uuid};
use anyhow::{Context, bail, ensure};
use bohca_core::Game;
use serde_json::{Value, json};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    os::windows::fs::OpenOptionsExt,
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    time::Duration,
};

/// The number under which Discord knows BOHCA. It is public, not a secret, and comes from
/// <https://discord.com/developers/applications>. Without one the switch is not shown.
const APPLICATION: Option<&str> = None;
/// How long to wait before looking for Discord again, and for a sign that it was restarted.
const AGAIN: Duration = Duration::from_secs(30);
const LONGEST_ANSWER: u32 = 64 * 1024;
/// Discord takes no longer and no shorter text.
const LONGEST_TITLE: usize = 128;
const SECURITY_IDENTIFICATION: u32 = 0x0001_0000;

/// Tests use a pipe of their own, never that of the person's Discord.
fn stand_in() -> Option<String> {
    let name = std::env::var("BOHCA_TEST_DISCORD").ok()?;
    (cfg!(debug_assertions) && name.starts_with("bohca-test-")).then_some(name)
}

fn application() -> Option<&'static str> {
    if stand_in().is_some() {
        return Some("1");
    }
    let is_test = cfg!(test) || std::env::args().any(|arg| arg.starts_with("--smoke"));
    APPLICATION.filter(|_| !is_test)
}

/// Whether there is anything to switch on.
pub fn is_possible() -> bool {
    application().is_some()
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Shown {
    title: String,
    since: i64,
}

/// Decides what is shown; a thread of its own does the talking, since a pipe may be silent.
#[derive(Default)]
pub(super) struct Discord {
    playing: Vec<(String, i64)>,
    shown: Option<Shown>,
    talk: Option<Sender<Option<Shown>>>,
}

impl Discord {
    /// The ids of the games that run now.
    pub(super) fn playing(&mut self, ids: &[String], now: i64) {
        self.playing.retain(|(id, _)| ids.contains(id));
        for id in ids {
            if !self.playing.iter().any(|(known, _)| known == id) {
                self.playing.push((id.clone(), now));
            }
        }
    }

    /// Called when a game starts or ends and when the settings or the library change.
    pub(super) fn show(&mut self, on: bool, games: &[Game]) {
        let Some(application) = application() else {
            return;
        };
        let next = on.then(|| self.pick(games)).flatten();
        if next == self.shown {
            return;
        }
        self.shown.clone_from(&next);
        if self.talk.is_none() && next.is_some() {
            let (sender, receiver) = channel();
            let started = std::thread::Builder::new()
                .name("discord".into())
                .spawn(move || talk(&receiver, application));
            match started {
                Ok(_) => self.talk = Some(sender),
                Err(error) => tracing::warn!(%error, "The Discord status could not start"),
            }
        }
        if let Some(talk) = &self.talk {
            let _ = talk.send(next);
        }
    }

    /// The game that was started last. The library is without the hidden ones, which are
    /// nobody's business.
    fn pick(&self, games: &[Game]) -> Option<Shown> {
        self.playing.iter().rev().find_map(|(id, since)| {
            let game = games.iter().find(|game| game.id == *id)?;
            Some(Shown {
                title: game.title.clone(),
                since: *since,
            })
        })
    }
}

fn talk(wishes: &Receiver<Option<Shown>>, application: &str) {
    let mut shown: Option<Shown> = None;
    let mut line: Option<File> = None;
    loop {
        // With nothing to show there is nothing to do until the next game.
        let next = if shown.is_some() {
            wishes.recv_timeout(AGAIN)
        } else {
            wishes.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        match next {
            Ok(next) => shown = next,
            Err(RecvTimeoutError::Timeout) => {}
            // BOHCA closes. Discord takes the status away with the line.
            Err(RecvTimeoutError::Disconnected) => return,
        }
        // The line may be dead, so it is tried once more with a new one.
        for _ in 0..2 {
            if line.is_none() && shown.is_some() {
                line = connect(application);
            }
            let Some(open) = &mut line else { break };
            match tell(open, shown.as_ref()) {
                Ok(()) => break,
                Err(error) => {
                    tracing::debug!(error = %format!("{error:#}"), "Discord hung up");
                    line = None;
                }
            }
        }
        if shown.is_none() {
            line = None;
        }
    }
}

fn connect(application: &str) -> Option<File> {
    let names: Vec<_> = match stand_in() {
        Some(name) => vec![name],
        None => (0..10).map(|n| format!("discord-ipc-{n}")).collect(),
    };
    names.iter().find_map(|name| {
        let mut line = OpenOptions::new()
            .read(true)
            .write(true)
            // Whoever answers may ask who we are, but not act as us.
            .security_qos_flags(SECURITY_IDENTIFICATION)
            .open(format!(r"\\.\pipe\{name}"))
            .ok()?;
        match greet(&mut line, application) {
            Ok(()) => Some(line),
            Err(error) => {
                tracing::warn!(error = %format!("{error:#}"), "Discord did not let BOHCA in");
                None
            }
        }
    })
}

const GREETING: u32 = 0;
const FRAME: u32 = 1;
const PING: u32 = 3;
const PONG: u32 = 4;

fn greet(line: &mut (impl Read + Write), application: &str) -> Result<()> {
    send(line, GREETING, &json!({ "v": 1, "client_id": application }))?;
    let answer = receive(line)?;
    ensure!(
        answer["evt"] == "READY",
        "unexpected greeting: {}",
        answer["evt"]
    );
    Ok(())
}

fn tell(line: &mut (impl Read + Write), shown: Option<&Shown>) -> Result<()> {
    let activity = shown.map(|shown| {
        let mut title: String = shown.title.chars().take(LONGEST_TITLE).collect();
        if title.chars().count() < 2 {
            title.push(' ');
        }
        json!({
            "type": 0,
            "details": title,
            // The title stands beside the name of the person, not that of BOHCA.
            "status_display_type": 2,
            "timestamps": { "start": shown.since },
        })
    });
    let question = json!({
        "cmd": "SET_ACTIVITY",
        "args": { "pid": std::process::id(), "activity": activity },
        "nonce": Uuid::new_v4().to_string(),
    });
    send(line, FRAME, &question)?;
    let answer = receive(line)?;
    ensure!(
        answer["evt"] != "ERROR",
        "refused: {}",
        answer["data"]["message"]
    );
    Ok(())
}

fn send(line: &mut impl Write, kind: u32, body: &Value) -> Result<()> {
    let body = body.to_string();
    let length = u32::try_from(body.len()).context("too long")?;
    // In one piece, as Discord expects it.
    let mut frame = Vec::with_capacity(8 + body.len());
    frame.extend(kind.to_le_bytes());
    frame.extend(length.to_le_bytes());
    frame.extend(body.as_bytes());
    line.write_all(&frame)?;
    line.flush()?;
    Ok(())
}

fn receive(line: &mut (impl Read + Write)) -> Result<Value> {
    loop {
        let (mut kind, mut length) = ([0; 4], [0; 4]);
        line.read_exact(&mut kind)?;
        line.read_exact(&mut length)?;
        let length = u32::from_le_bytes(length);
        ensure!(length <= LONGEST_ANSWER, "an answer of {length} bytes");
        let mut body = vec![0; length as usize];
        line.read_exact(&mut body)?;
        let body: Value = serde_json::from_slice(&body)?;
        match u32::from_le_bytes(kind) {
            FRAME => return Ok(body),
            PING => send(line, PONG, &body)?,
            PONG => {}
            // It hangs up, and says why.
            _ => bail!("closed: {}", body["message"]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// Answers what it was given, and keeps what it was told.
    struct Line {
        answers: Cursor<Vec<u8>>,
        told: Vec<u8>,
    }

    impl Read for Line {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            self.answers.read(buffer)
        }
    }

    impl Write for Line {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.told.write(bytes)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn line(answers: &[(u32, Value)]) -> Result<Line> {
        let mut bytes = Vec::new();
        for (kind, body) in answers {
            send(&mut bytes, *kind, body)?;
        }
        Ok(Line {
            answers: Cursor::new(bytes),
            told: Vec::new(),
        })
    }

    /// The kinds and bodies that were told.
    fn told(line: Line) -> Result<Vec<(u32, Value)>> {
        let mut rest = line.told.as_slice();
        let mut all = Vec::new();
        while let Some((head, more)) = rest.split_first_chunk::<8>() {
            let kind = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
            let length = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
            all.push((kind, serde_json::from_slice(&more[..length])?));
            rest = &more[length..];
        }
        Ok(all)
    }

    #[test]
    fn discord_is_told_the_game_and_that_it_ended() -> Result<()> {
        let mut talk = line(&[
            (FRAME, json!({ "evt": "READY" })),
            (PING, json!({ "n": 1 })),
            (FRAME, json!({ "evt": null })),
            (FRAME, json!({ "evt": null })),
        ])?;
        greet(&mut talk, "42")?;
        let shown = Shown {
            title: "N".into(),
            since: 700,
        };
        tell(&mut talk, Some(&shown))?;
        tell(&mut talk, None)?;
        let told = told(talk)?;
        let kinds: Vec<_> = told.iter().map(|(kind, _)| *kind).collect();
        assert_eq!(kinds, [GREETING, FRAME, PONG, FRAME]);
        assert_eq!(told[0].1, json!({ "v": 1, "client_id": "42" }));
        let activity = &told[1].1["args"]["activity"];
        assert_eq!(activity["details"], "N ");
        assert_eq!(activity["timestamps"]["start"], 700);
        assert!(told[3].1["args"]["activity"].is_null());
        Ok(())
    }

    #[test]
    fn refusals_and_nonsense_are_errors() -> Result<()> {
        assert!(greet(&mut line(&[(2, json!({ "message": "no" }))])?, "42").is_err());
        assert!(greet(&mut line(&[(FRAME, json!({ "evt": "ERROR" }))])?, "42").is_err());
        assert!(tell(&mut line(&[(FRAME, json!({ "evt": "ERROR" }))])?, None).is_err());
        let mut long = line(&[])?;
        long.answers = Cursor::new([FRAME.to_le_bytes(), u32::MAX.to_le_bytes()].concat());
        assert!(receive(&mut long).is_err());
        Ok(())
    }

    #[test]
    fn the_last_started_game_counts_unless_it_is_hidden() {
        let game = |id: &str| Game {
            id: id.into(),
            title: id.to_uppercase(),
            ..Default::default()
        };
        // The third is hidden.
        let games = [game("a"), game("b")];
        let mut discord = Discord::default();
        let ids = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
        discord.playing(&ids(&["a"]), 10);
        discord.playing(&ids(&["c", "b", "a"]), 20);
        let shown = discord.pick(&games).map(|shown| (shown.title, shown.since));
        assert_eq!(shown, Some(("B".into(), 20)));
        discord.playing(&ids(&["c", "a"]), 30);
        let shown = discord.pick(&games).map(|shown| (shown.title, shown.since));
        assert_eq!(shown, Some(("A".into(), 10)));
        discord.playing(&ids(&["c"]), 40);
        assert_eq!(discord.pick(&games), None);
        // Without a number from Discord nobody is told anything.
        discord.show(true, &games);
        assert!(discord.talk.is_none());
    }
}
