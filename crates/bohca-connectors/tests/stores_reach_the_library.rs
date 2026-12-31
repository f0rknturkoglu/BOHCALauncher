//! What the scanners find has to arrive in the library, start from there and survive a backup.
//! Each of these was broken once, while the scanners and the library passed their own tests.
use anyhow::{Context, Result};
use bohca_connectors::{BattleNet, Connector, Ea, Epic, Rockstar, Steam, Ubisoft};
use bohca_core::*;
use bohca_database::Database;
use bohca_platform_windows::{BattleNetUninstallEntry, EaInstall, RockstarInstall, UbisoftInstall};
use std::{
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

fn program(root: &Path, folder: &str, name: &str) -> Result<(PathBuf, PathBuf)> {
    let folder = root.join(folder);
    std::fs::create_dir_all(&folder)?;
    let program = folder.join(name);
    std::fs::write(&program, "MZ")?;
    Ok((folder, program))
}

fn apply(db: &mut Database, snapshot: &Snapshot) -> Result<()> {
    let run = db.begin_sync(snapshot.source, snapshot.scope)?;
    db.apply_snapshot(run, snapshot)
}

#[test]
fn games_of_every_launcher_can_be_started_and_restored() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let (ea, ea_program) = program(root, "Apex", "r5apex.exe")?;
    let (old, old_program) = program(root, "Battlefield 1", "bf1.exe")?;
    let (rockstar, rockstar_program) = program(root, "GTAV", "PlayGTAV.exe")?;
    let (ubisoft, ubisoft_program) = program(root, "Anno", "Anno1800.exe")?;
    let (wow, wow_program) = program(root, "WoW", "World of Warcraft Launcher.exe")?;
    let (diablo, diablo_program) = program(root, "Diablo IV", "Diablo IV.exe")?;
    let blizzard = |uid: &str, title: &str, folder: &Path, program: &Path| {
        let entry = BattleNetUninstallEntry {
            key_name: title.into(),
            title: title.into(),
            install_location: Some(folder.into()),
            executable: Some(program.into()),
            product_uid: Some(uid.into()),
        };
        BattleNet {
            product_db: None,
            uninstall_entries: Some(vec![entry]),
        }
    };
    let connectors: [Box<dyn Connector>; 4] = [
        Box::new(Ea {
            installs: Some(vec![
                EaInstall {
                    id: "1026023".into(),
                    known: true,
                    title: Some("Apex Legends".into()),
                    path: ea,
                    executable: Some(ea_program),
                },
                EaInstall {
                    id: "Battlefield™ 1".into(),
                    known: false,
                    title: Some("Battlefield™ 1".into()),
                    path: old,
                    executable: Some(old_program.clone()),
                },
            ]),
        }),
        Box::new(Rockstar {
            installs: Some(vec![RockstarInstall {
                id: "gta5".into(),
                title: Some("Grand Theft Auto V".into()),
                path: rockstar,
                executable: Some(rockstar_program),
            }]),
        }),
        Box::new(Ubisoft {
            installs: Some(vec![UbisoftInstall {
                id: "4553".into(),
                title: Some("Anno 1800".into()),
                path: ubisoft,
                executable: Some(ubisoft_program),
            }]),
            configurations: None,
        }),
        Box::new(blizzard("fenris", "Diablo IV", &diablo, &diablo_program)),
    ];
    let mut db = Database::open(&root.join("library.sqlite3"))?;
    for connector in &connectors {
        let snapshot = connector.discover(&AtomicBool::new(false))?;
        assert!(snapshot.complete, "{:?}", snapshot.warnings);
        for game in &snapshot.games {
            for field in game.identities.keys() {
                assert!(IDENTITY_FIELDS.contains(&field.as_str()), "{field}");
            }
        }
        // Twice, because the second scan compares with what the first has written.
        apply(&mut db, &snapshot)?;
        apply(&mut db, &snapshot)?;
    }
    let games = db.library()?;
    assert_eq!(games.len(), 5);
    for game in &games {
        // Read alone, a game is the same as among the others.
        let alone = db.game(&game.id)?;
        assert_eq!(format!("{alone:?}"), format!("{:?}", Some(game)));
        for record in &game.records {
            let found = db.game_of(record.source, &record.source_id)?;
            assert_eq!(found.map(|found| found.id), Some(game.id.clone()));
        }
        assert!(
            game.installed() && game.has_launch_profile(),
            "{}",
            game.title
        );
    }
    let old = (games.iter().find(|game| game.title.contains("Battlefield")))
        .and_then(|game| game.profiles.first())
        .context("no Battlefield")?;
    assert!(
        matches!(&old.target, LaunchTarget::Executable { path, .. } if *path == old_program),
        "{:?}",
        old.target
    );

    // Classic has the code of the game that it is a version of, and must not start that one.
    let classic = blizzard(
        "wow_classic",
        "World of Warcraft Classic",
        &wow,
        &wow_program,
    )
    .discover(&AtomicBool::new(false))?;
    let target = LaunchTarget::BattleNet {
        product: "wow_classic".into(),
    };
    assert_eq!(classic.games[0].launch.as_ref(), Some(&target));
    for (product, page) in [
        ("wow_classic", "WoW"),
        ("WoWT", "WoW"),
        ("d3t", "D3"),
        ("D4", "Fen"),
        ("OSI", "OSI"),
        ("Pro", "Pro"),
    ] {
        assert_eq!(battlenet_uri_product(product), page);
    }
    let mut other = Database::open(&root.join("classic.sqlite3"))?;
    apply(&mut other, &classic)?;
    assert!(other.library()?[0].has_launch_profile());

    let backup = root.join("backup.sqlite3");
    db.backup(&backup)?;
    db.restore(&backup, &root.join("recovery.sqlite3"))?;
    assert_eq!(db.library()?.len(), 5);
    Ok(())
}

#[test]
fn steam_lists_games_and_the_copy_that_is_there() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let (first, second) = (temp.path().join("First"), temp.path().join("Second"));
    std::fs::create_dir_all(first.join("steamapps/common"))?;
    std::fs::create_dir_all(second.join("steamapps/common/Moved"))?;
    std::fs::create_dir_all(second.join("steamapps/common/Shared"))?;
    let manifest = |library: &Path, id: u32, name: &str, folder: &str, flags: u32| {
        std::fs::write(
            library.join(format!("steamapps/appmanifest_{id}.acf")),
            format!(
                "\"AppState\" {{ \"appid\" \"{id}\" \"name\" \"{name}\" \"installdir\" \"{folder}\" \"StateFlags\" \"{flags}\" }}"
            ),
        )
    };
    manifest(&first, 10, "Moved", "Moved", 2)?;
    manifest(&second, 10, "Moved", "Moved", 4)?;
    let list = format!(
        "\"libraryfolders\" {{ \"0\" {{ \"path\" \"{}\" }} \"1\" {{ \"path\" \"{}\" }} }}",
        (first.display().to_string().to_uppercase()).replace('\\', "\\\\"),
        second.display().to_string().replace('\\', "\\\\")
    );
    std::fs::write(first.join("steamapps/libraryfolders.vdf"), list)?;
    let slashes = PathBuf::from(first.to_string_lossy().replace('\\', "/"));
    let steam = Steam {
        roots: vec![first.clone(), slashes],
    };
    let scan = || steam.discover(&AtomicBool::new(false));
    let snapshot = scan()?;
    assert!(snapshot.complete, "{:?}", snapshot.warnings);
    assert_eq!(snapshot.games.len(), 1);
    assert_eq!(
        snapshot.games[0].install_path,
        Some(second.join("steamapps/common/Moved"))
    );

    // Libraries of before have them as games.
    let mut db = Database::open(&temp.path().join("library.sqlite3"))?;
    let mut earlier = snapshot.clone();
    let mut shared = earlier.games[0].clone();
    shared.source_id = "228980".into();
    shared.title = "Steamworks Common Redistributables".into();
    shared.install_path = Some(second.join("steamapps/common/Shared"));
    shared.launch = Some(LaunchTarget::Steam { app_id: 228_980 });
    earlier.games.push(shared);
    apply(&mut db, &earlier)?;
    manifest(
        &second,
        228_980,
        "Steamworks Common Redistributables",
        "Shared",
        4,
    )?;
    manifest(&second, 90, "Half-Life Dedicated Server", "Shared", 4)?;
    let snapshot = scan()?;
    assert_eq!(snapshot.games.len(), 1);
    apply(&mut db, &snapshot)?;
    let shown = db.library()?;
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].title, "Moved");
    Ok(())
}

#[test]
fn unreal_engine_is_no_game_of_epic() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let write = |app: &str, categories: &[&str]| -> Result<()> {
        let manifest = serde_json::json!({
            "AppName": app, "DisplayName": app, "InstallLocation": temp.path(),
            "LaunchExecutable": "Game.exe", "AppCategories": categories,
        });
        std::fs::write(
            temp.path().join(format!("{app}.item")),
            serde_json::to_vec(&manifest)?,
        )?;
        Ok(())
    };
    write("Sugar", &["public", "games", "applications"])?;
    write("Older", &[])?;
    write("UE_5.6", &["engines", "engines/ue"])?;
    let mut games: Vec<_> = Epic {
        manifests: temp.path().into(),
        launcher: None,
    }
    .discover(&AtomicBool::new(false))?
    .games
    .into_iter()
    .map(|game| game.source_id)
    .collect();
    games.sort();
    assert_eq!(games, ["Older", "Sugar"]);
    Ok(())
}
