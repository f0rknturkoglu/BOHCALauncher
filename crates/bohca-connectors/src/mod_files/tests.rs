use super::{shared::Shared, *};

const LOADER: &str = "a-Loader";

fn rules() -> Vec<Rule> {
    let rule = |folder: &str, ending: &str| Rule {
        folder: folder.into(),
        endings: (!ending.is_empty())
            .then(|| ending.into())
            .into_iter()
            .collect(),
        apart: true,
        ..Default::default()
    };
    vec![
        Rule {
            rest: true,
            ..rule("BepInEx/plugins", ".dll")
        },
        rule("BepInEx/core", ""),
        rule("BepInEx/monomod", ".mm.dll"),
        Rule {
            apart: false,
            ..rule("QMods", "")
        },
        Rule {
            apart: false,
            stays: true,
            ..rule("BepInEx/config", "")
        },
    ]
}

fn get(name: &str, version: &str) -> Get {
    Get {
        name: name.into(),
        version: version.into(),
        size: 0,
        about: String::new(),
        needs: Vec::new(),
        chosen: true,
    }
}

struct Trial {
    place: tempfile::TempDir,
    home: Home,
    state: State,
    profile: String,
}

impl Trial {
    fn new() -> Result<Self> {
        let place = tempfile::tempdir()?;
        let home = Home::of(&place.path().join("mods"), "some-game");
        let mut state = home.load()?;
        let profile = home.add_profile(&mut state, " Friends ")?;
        Ok(Self {
            place,
            home,
            state,
            profile,
        })
    }

    fn put(&mut self, name: &str, version: &str, files: &[(&str, &str)]) -> Result<()> {
        let archive = self.place.path().join("a.zip");
        let files: Vec<_> = (files.iter())
            .map(|(name, text)| ((*name).to_owned(), text.as_bytes().to_vec()))
            .collect();
        fs::write(&archive, zipped::pack(&files)?)?;
        let loaders = [(LOADER.to_owned(), "Pack".to_owned())].into();
        let layout = Layout {
            rules: &rules(),
            loaders: &loaders,
        };
        let pace = Pace::default();
        let get = get(name, version);
        (self.home).put(
            &mut self.state,
            &self.profile,
            &get,
            &archive,
            &layout,
            &pace,
        )
    }

    fn put_loader(&mut self) -> Result<()> {
        self.put(
            LOADER,
            "5.4.2",
            &[
                ("manifest.json", "{}"),
                ("Pack/winhttp.dll", "proxy"),
                ("Pack/.doorstop_version", "4.3.0"),
                (
                    "Pack/doorstop_config.ini",
                    "[General]\nenabled = true\n[UnityMono]\ndll_search_path_override = libs\n",
                ),
                ("Pack/libs/a.dll", "lib"),
                ("Pack/BepInEx/core/BepInEx.Preloader.dll", "start"),
                ("Pack/BepInEx/config/BepInEx.cfg", "theirs"),
            ],
        )
    }

    fn files(&self) -> Result<Vec<String>> {
        let found = crate::game_files::walk(&self.home.place(&self.profile))?;
        let mut names: Vec<_> = found.into_iter().map(|file| file.name).collect();
        names.sort();
        Ok(names)
    }

    fn game(&self) -> Result<PathBuf> {
        let game = self.place.path().join("game");
        fs::create_dir_all(game.join("bin").join("Some Game_Data"))?;
        fs::write(game.join("setup.exe"), "")?;
        fs::write(game.join("bin").join("Some Game.exe"), "")?;
        Ok(game)
    }
}

#[test]
fn files_go_where_the_game_looks_for_them() -> Result<()> {
    let mut trial = Trial::new()?;
    trial.put(
        "b-Mod",
        "1.0.0",
        &[
            ("manifest.json", "{}"),
            ("Mod.dll", "code"),
            ("Any Folder/deep/Other.DLL", "code"),
            ("Any Folder/patch.mm.dll", "code"),
            ("BepInEx/plugins/Sounds/one.ogg", "sound"),
            ("Core\\Early.dll", "code"),
            ("qmods/Thing/mod.json", "{}"),
            ("config/b.cfg", "theirs"),
        ],
    )?;
    let expected = [
        "BepInEx/config/b.cfg",
        "BepInEx/core/b-Mod/Early.dll",
        "BepInEx/monomod/b-Mod/patch.mm.dll",
        "BepInEx/plugins/b-Mod/Mod.dll",
        "BepInEx/plugins/b-Mod/Other.DLL",
        "BepInEx/plugins/b-Mod/Sounds/one.ogg",
        "BepInEx/plugins/b-Mod/manifest.json",
        "QMods/Thing/mod.json",
    ];
    assert_eq!(trial.files()?, expected);

    // A new version replaces the files of the old one, but not the settings.
    let settings = trial
        .home
        .place(&trial.profile)
        .join("BepInEx/config/b.cfg");
    fs::write(&settings, "mine")?;
    trial.put(
        "b-Mod",
        "1.1.0",
        &[("New.dll", "code"), ("config/b.cfg", "theirs")],
    )?;
    let expected = ["BepInEx/config/b.cfg", "BepInEx/plugins/b-Mod/New.dll"];
    assert_eq!(trial.files()?, expected);
    assert_eq!(fs::read_to_string(&settings)?, "mine");
    assert_eq!(trial.home.load()?, trial.state);
    let m = &trial.state.profiles[0].mods[0];
    assert!(m.whole && m.on && m.version == "1.1.0" && m.files.len() == 1);

    let profile = trial.profile.clone();
    (trial.home).remove(&mut trial.state, &profile, &["b-Mod".into()])?;
    assert_eq!(trial.files()?, ["BepInEx/config/b.cfg"]);
    assert!(!trial.home.place(&profile).join("BepInEx/plugins").exists());
    assert!(trial.state.profiles[0].mods.is_empty());
    Ok(())
}

#[test]
fn archives_may_not_reach_out_of_the_profile() -> Result<()> {
    let mut trial = Trial::new()?;
    for name in [
        "../out.dll",
        "plugins/../../../out.dll",
        "C:/out.dll",
        "a.dll:b",
    ] {
        assert!(
            trial.put("b-Mod", "1.0.0", &[(name, "out")]).is_err(),
            "{name}"
        );
    }
    assert!(trial.put("b-Mod", "1.0.0", &[]).is_err());
    assert!(trial.files()?.is_empty() && trial.state.profiles[0].mods.is_empty());
    Ok(())
}

#[test]
fn switched_off_mods_are_out_of_the_way() -> Result<()> {
    let mut trial = Trial::new()?;
    trial.put("b-Mod", "1.0.0", &[("Mod.dll", "one")])?;
    let (profile, names) = (trial.profile.clone(), ["b-Mod".to_owned()]);
    (trial.home).switch(&mut trial.state, &profile, &names, false)?;
    let off = ["off/b-Mod/BepInEx/plugins/b-Mod/Mod.dll"];
    assert_eq!(trial.files()?, off);
    assert!(!trial.state.is_modded());
    // An update does not switch it on.
    trial.put("b-Mod", "1.1.0", &[("Mod.dll", "two")])?;
    assert_eq!(trial.files()?, off);

    // The PC went off before the files were moved.
    trial.state.profiles[0].mods[0].on = true;
    trial.state.moving = true;
    trial.home.save(&trial.state)?;
    trial.state = trial.home.load()?;
    assert_eq!(trial.files()?, ["BepInEx/plugins/b-Mod/Mod.dll"]);
    (trial.home).remove(&mut trial.state, &profile, &names)?;
    assert!(trial.files()?.is_empty());
    Ok(())
}

#[test]
fn the_game_stays_plain_unless_the_command_says_otherwise() -> Result<()> {
    let mut trial = Trial::new()?;
    let game = trial.game()?;
    assert!(
        trial
            .home
            .ready(&mut trial.state, LoaderKind::BepInEx, &game)
            .is_err()
    );
    trial.put_loader()?;
    let place = trial.home.place(&trial.profile);
    let settings = place.join("BepInEx/config/BepInEx.cfg");
    assert_eq!(fs::read_to_string(settings)?, "theirs");
    let command = trial
        .home
        .ready(&mut trial.state, LoaderKind::BepInEx, &game)?;
    assert_eq!(
        command[..3],
        ["--doorstop-enabled", "true", "--doorstop-target-assembly"]
    );
    assert!(Path::new(&command[3]).is_file());

    let beside = game.join("bin");
    let config = beside.join(CONFIG);
    let text = fs::read(&config)?;
    let text = if text.starts_with(&[0xff, 0xfe]) {
        let wide: Vec<_> = (text.as_chunks::<2>().0.iter())
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        String::from_utf16_lossy(&wide)
    } else {
        String::from_utf8_lossy(&text).into_owned()
    };
    assert!(text.contains("enabled=false") && !text.contains("true"));
    assert!(text.contains(&place.join("libs").display().to_string()));
    // Nothing else came into the game, and all of it goes again.
    assert_eq!(fs::read_dir(&beside)?.count(), 4);
    assert!(trial.state.is_in_game() && !game.join("winhttp.dll").exists());
    trial
        .home
        .ready(&mut trial.state, LoaderKind::BepInEx, &game)?;
    trial.home.turn(&mut trial.state, true)?;
    // It is switched off there, so it may stay.
    assert_eq!(trial.home.take_back_active(&mut trial.state)?, 0);
    assert!(trial.state.is_in_game() && beside.join("winhttp.dll").exists());
    assert_eq!(trial.home.take_back(&mut trial.state)?, 0);
    assert_eq!(fs::read_dir(&beside)?.count(), 2);
    assert!(!trial.home.load()?.is_in_game() && trial.state.on);

    // Older loaders are told in another way.
    fs::remove_file(place.join(".doorstop_version"))?;
    let command = trial
        .home
        .ready(&mut trial.state, LoaderKind::BepInEx, &game)?;
    assert_eq!(command[0], "--doorstop-enable");
    // What was changed meanwhile is no longer BOHCA's to delete.
    fs::write(&config, "changed")?;
    assert_eq!(trial.home.take_back(&mut trial.state)?, 1);
    fs::write(beside.join("winhttp.dll"), "of another tool")?;
    assert!(
        trial
            .home
            .ready(&mut trial.state, LoaderKind::BepInEx, &game)
            .is_err()
    );
    assert_eq!(fs::read(beside.join("winhttp.dll"))?, b"of another tool");
    assert!(!trial.state.is_in_game());
    Ok(())
}

#[test]
fn profiles_can_be_handed_on() -> Result<()> {
    let mut trial = Trial::new()?;
    trial.put_loader()?;
    trial.put("b-Mod", "1.10.0", &[("Mod.dll", "one")])?;
    let profile = trial.profile.clone();
    (trial.home).switch(&mut trial.state, &profile, &["b-Mod".into()], false)?;
    let settings = trial.home.place(&profile).join(SETTINGS);
    fs::create_dir_all(settings.join("deep"))?;
    fs::write(settings.join("deep").join("c.json"), "{}")?;
    fs::write(settings.join("tool.exe"), "never")?;
    trial.state.profiles[0].name = "Arkadaşlar: \"iki\"".into();
    let text = trial.home.pack_profile(&trial.state.profiles[0])?;
    let read = shared::read(&text)?;
    let expected = Shared {
        name: "Arkadaşlar: \"iki\"".into(),
        mods: vec![
            (LOADER.into(), "5.4.2".into(), true),
            ("b-Mod".into(), "1.10.0".into(), false),
        ],
        settings: vec![
            ("BepInEx.cfg".into(), b"theirs".to_vec()),
            ("deep/c.json".into(), b"{}".to_vec()),
        ],
    };
    assert_eq!(read, expected);
    let id = trial.home.add_profile(&mut trial.state, &read.name)?;
    trial.home.put_settings(&id, &read.settings)?;
    let there = trial.home.place(&id).join(SETTINGS).join("deep/c.json");
    assert_eq!(fs::read_to_string(there)?, "{}");
    for bad in ["../out.cfg", "a.dll"] {
        assert!(
            trial
                .home
                .put_settings(&id, &[(bad.into(), Vec::new())])
                .is_err()
        );
    }
    for bad in ["", "#r2modman", "#r2modman\nabcd", "something"] {
        assert!(shared::read(bad).is_err());
    }
    trial.home.delete_profile(&mut trial.state, &id)?;
    assert_eq!(trial.state.active, profile);
    assert!(!trial.home.place(&id).exists());
    Ok(())
}

#[test]
fn non_bepinex_loaders_prepare_command_args_and_clean_up() -> Result<()> {
    let cases = [
        (
            LoaderKind::MelonLoader,
            "version.dll",
            "--melonloader.basedir",
        ),
        (LoaderKind::Shimloader, "dwmapi.dll", "--mod-dir"),
        (
            LoaderKind::ReturnOfModding,
            "version.dll",
            "--rom_modding_root_folder",
        ),
        (
            LoaderKind::GdWeave,
            "winmm.dll",
            "--gdweave-folder-override=",
        ),
        (LoaderKind::Lovely, "version.dll", "--mod-dir"),
    ];
    for (kind, proxy, expected_flag) in cases {
        let mut trial = Trial::new()?;
        let game = trial.place.path().join("non-unity");
        fs::create_dir_all(&game)?;
        fs::write(game.join("Game.exe"), "")?;
        let archive = trial.place.path().join("loader.zip");
        let files = vec![
            ("manifest.json".to_owned(), b"{}".to_vec()),
            (format!("Pack/{proxy}"), b"proxy".to_vec()),
        ];
        fs::write(&archive, zipped::pack(&files)?)?;
        let loaders = [(LOADER.to_owned(), "Pack".to_owned())].into();
        let layout = Layout {
            rules: &rules(),
            loaders: &loaders,
        };
        let get = get(LOADER, "1.0.0");
        trial.home.put(
            &mut trial.state,
            &trial.profile,
            &get,
            &archive,
            &layout,
            &Pace::default(),
        )?;
        let args = trial.home.ready(&mut trial.state, kind, &game)?;
        assert!(
            args.iter().any(|a| a.starts_with(expected_flag)),
            "{kind:?}: {args:?}"
        );
        let profile_dir = trial
            .home
            .place(&trial.profile)
            .to_string_lossy()
            .into_owned();
        assert!(
            args.iter().filter(|a| a.contains(&profile_dir)).count() >= 1,
            "{kind:?}: args should point into profile dir: {args:?}"
        );
        assert!(game.join(proxy).is_file());
        // It would load with every start, so it does not stay there between them.
        assert_eq!(trial.home.take_back_active(&mut trial.state)?, 0);
        assert!(!game.join(proxy).exists());
        assert!(!trial.home.load()?.is_in_game());
        trial.home.ready(&mut trial.state, kind, &game)?;
        assert!(game.join(proxy).is_file());
        assert_eq!(trial.home.take_back(&mut trial.state)?, 0);
        assert!(!game.join(proxy).exists());
        // Foreign file must not be overwritten.
        fs::write(game.join(proxy), b"foreign")?;
        assert!(trial.home.ready(&mut trial.state, kind, &game).is_err());
        assert_eq!(fs::read(game.join(proxy))?, b"foreign");
    }
    Ok(())
}

#[test]
fn local_zip_installs_with_and_without_manifest() -> Result<()> {
    let mut trial = Trial::new()?;
    let loaders = BTreeMap::new();
    let layout = Layout {
        rules: &rules(),
        loaders: &loaders,
    };
    let with_manifest = trial.place.path().join("cool-mod.zip");
    fs::write(
        &with_manifest,
        zipped::pack(&[
            (
                "manifest.json".to_owned(),
                br#"{"name":"Cool Mod!","version_number":"2.3.4","description":"Handy"}"#.to_vec(),
            ),
            ("CoolMod.dll".to_owned(), b"code".to_vec()),
        ])?,
    )?;
    let installed = trial.home.put_local_zip(
        &mut trial.state,
        &trial.profile,
        &with_manifest,
        &layout,
        &Pace::default(),
    )?;
    assert_eq!(installed, "Local-Cool_Mod");
    let m = trial.state.profiles[0]
        .get(&installed)
        .context("missing installed local mod")?;
    assert_eq!(m.version, "2.3.4");
    assert_eq!(m.about, "Handy");
    assert!(m.whole && m.chosen && !m.loader);

    let without_manifest = trial.place.path().join("My Custom (Pack).zip");
    fs::write(
        &without_manifest,
        zipped::pack(&[("Thing.dll".to_owned(), b"code".to_vec())])?,
    )?;
    let fallback = trial.home.put_local_zip(
        &mut trial.state,
        &trial.profile,
        &without_manifest,
        &layout,
        &Pace::default(),
    )?;
    assert_eq!(fallback, "Local-My_Custom_Pack");
    let m = trial.state.profiles[0]
        .get(&fallback)
        .context("missing fallback local mod")?;
    assert_eq!(m.version, "1.0.0");
    assert!(m.whole && m.chosen);
    Ok(())
}
