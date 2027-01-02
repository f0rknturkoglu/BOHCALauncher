//! Battle.net local installation discovery via `product.db` (Protobuf) and
//! Windows registry Uninstall entries.
//!
//! Architecture & roadmap correction:
//! `%ProgramData%\Battle.net\Agent\product.db` is a Protocol Buffers (`protobuf`)
//! binary file written by the Battle.net Update Agent — NOT a SQLite database.
//! BOHCA parses the Protobuf wire format directly with strict bounds checking
//! and combines it with Windows registry Uninstall entries (`Battle.net` /
//! `Blizzard Entertainment`) without modifying any Battle.net state. Battle.net has no list of what
//! somebody owns for other programs; that comes from GOG Galaxy, see `galaxy_library`.
use super::*;
use bohca_core::t;
use bohca_platform_windows::BattleNetUninstallEntry;
use std::collections::{BTreeMap, HashMap};

const MAX_PRODUCT_DB_BYTES: u64 = 16 * 1024 * 1024;

pub struct BattleNet {
    pub product_db: Option<PathBuf>,
    pub uninstall_entries: Option<Vec<BattleNetUninstallEntry>>,
}

impl BattleNet {
    pub fn system() -> Self {
        Self {
            product_db: Some(bohca_platform_windows::battlenet_product_db_path()),
            uninstall_entries: None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProductInstallRecord {
    pub uid: String,
    pub product_code: String,
    pub install_path: String,
    pub play_region: String,
    pub version_branch: String,
    pub installed: bool,
    pub playable: bool,
}

struct KnownProduct {
    uid_prefix: &'static str,
    uri_code: &'static str,
    title: &'static str,
    executables: &'static [&'static str],
}

const KNOWN_PRODUCTS: &[KnownProduct] = &[
    KnownProduct {
        uid_prefix: "wow_classic_era_ptr",
        uri_code: "WoW",
        title: "World of Warcraft Classic Era PTR",
        executables: &[
            "_classic_era_ptr_/WowClassicT.exe",
            "World of Warcraft Launcher.exe",
        ],
    },
    KnownProduct {
        uid_prefix: "wow_classic_era",
        uri_code: "WoW",
        title: "World of Warcraft Classic Era",
        executables: &[
            "_classic_era_/WowClassic.exe",
            "World of Warcraft Launcher.exe",
        ],
    },
    KnownProduct {
        uid_prefix: "wow_classic_ptr",
        uri_code: "WoW",
        title: "World of Warcraft Classic PTR",
        executables: &[
            "_classic_ptr_/WowClassicT.exe",
            "World of Warcraft Launcher.exe",
        ],
    },
    KnownProduct {
        uid_prefix: "wow_classic",
        uri_code: "WoW",
        title: "World of Warcraft Classic",
        executables: &["_classic_/WowClassic.exe", "World of Warcraft Launcher.exe"],
    },
    KnownProduct {
        uid_prefix: "wow_anniversary",
        uri_code: "WoW",
        title: "World of Warcraft Classic Anniversary",
        executables: &[
            "_anniversary_/WowClassic.exe",
            "World of Warcraft Launcher.exe",
        ],
    },
    KnownProduct {
        uid_prefix: "wowt",
        uri_code: "WoW",
        title: "World of Warcraft PTR",
        executables: &["_ptr_/WowT.exe", "World of Warcraft Launcher.exe"],
    },
    KnownProduct {
        uid_prefix: "wow_beta",
        uri_code: "WoW",
        title: "World of Warcraft Beta",
        executables: &["_beta_/WowB.exe", "World of Warcraft Launcher.exe"],
    },
    KnownProduct {
        uid_prefix: "wow",
        uri_code: "WoW",
        title: "World of Warcraft",
        executables: &[
            "_retail_/Wow.exe",
            "Wow.exe",
            "World of Warcraft Launcher.exe",
        ],
    },
    KnownProduct {
        uid_prefix: "fenris",
        uri_code: "Fen",
        title: "Diablo IV",
        executables: &["Diablo IV.exe", "Diablo IV Launcher.exe"],
    },
    KnownProduct {
        uid_prefix: "osi",
        uri_code: "OSI",
        title: "Diablo II: Resurrected",
        executables: &["D2R.exe", "Diablo II Resurrected Launcher.exe"],
    },
    KnownProduct {
        uid_prefix: "d3cn",
        uri_code: "D3",
        title: "Diablo III",
        executables: &["x64/Diablo III64.exe", "Diablo III.exe"],
    },
    KnownProduct {
        uid_prefix: "d3t",
        uri_code: "D3",
        title: "Diablo III PTR",
        executables: &["x64/Diablo III64.exe", "Diablo III.exe"],
    },
    KnownProduct {
        uid_prefix: "d3",
        uri_code: "D3",
        title: "Diablo III",
        executables: &[
            "x64/Diablo III64.exe",
            "Diablo III.exe",
            "Diablo III Launcher.exe",
        ],
    },
    KnownProduct {
        uid_prefix: "anbs",
        uri_code: "ANBS",
        title: "Diablo Immortal",
        executables: &[
            "Engine/Binaries/Win64/DiabloImmortal.exe",
            "DiabloImmortal.exe",
        ],
    },
    KnownProduct {
        uid_prefix: "pro",
        uri_code: "Pro",
        title: "Overwatch 2",
        executables: &[
            "_retail_/Overwatch.exe",
            "Overwatch.exe",
            "Overwatch Launcher.exe",
        ],
    },
    KnownProduct {
        uid_prefix: "hs_beta",
        uri_code: "WTCG",
        title: "Hearthstone",
        executables: &["Hearthstone.exe", "Hearthstone Beta Launcher.exe"],
    },
    KnownProduct {
        uid_prefix: "wtcg",
        uri_code: "WTCG",
        title: "Hearthstone",
        executables: &["Hearthstone.exe", "Hearthstone Beta Launcher.exe"],
    },
    KnownProduct {
        uid_prefix: "hero",
        uri_code: "Hero",
        title: "Heroes of the Storm",
        executables: &[
            "Support64/HeroesSwitcher_x64.exe",
            "Heroes of the Storm.exe",
        ],
    },
    KnownProduct {
        uid_prefix: "s2",
        uri_code: "S2",
        title: "StarCraft II",
        executables: &["Support64/SC2Switcher_x64.exe", "StarCraft II.exe"],
    },
    KnownProduct {
        uid_prefix: "s1",
        uri_code: "S1",
        title: "StarCraft: Remastered",
        executables: &["x86_64/StarCraft.exe", "x86/StarCraft.exe", "StarCraft.exe"],
    },
    KnownProduct {
        uid_prefix: "w3",
        uri_code: "W3",
        title: "Warcraft III: Reforged",
        executables: &["_retail_/x86_64/Warcraft III.exe", "Warcraft III.exe"],
    },
    KnownProduct {
        uid_prefix: "w1r",
        uri_code: "W1R",
        title: "Warcraft I: Remastered",
        executables: &["x86_64/Warcraft.exe", "Warcraft.exe"],
    },
    KnownProduct {
        uid_prefix: "w2r",
        uri_code: "W2R",
        title: "Warcraft II: Remastered",
        executables: &["x86_64/Warcraft II.exe", "Warcraft II.exe"],
    },
    KnownProduct {
        uid_prefix: "gryphon",
        uri_code: "GRY",
        title: "Warcraft Rumble",
        executables: &["Warcraft Rumble.exe"],
    },
    KnownProduct {
        uid_prefix: "rtro",
        uri_code: "RTRO",
        title: "Blizzard Arcade Collection",
        executables: &["x64/client.exe", "Blizzard Arcade Collection Launcher.exe"],
    },
    KnownProduct {
        uid_prefix: "wlby",
        uri_code: "WLBY",
        title: "Crash Bandicoot 4: It's About Time",
        executables: &["CrashBandicoot4.exe"],
    },
    KnownProduct {
        uid_prefix: "viper",
        uri_code: "VIPR",
        title: "Call of Duty: Black Ops 4",
        executables: &["BlackOps4.exe"],
    },
    KnownProduct {
        uid_prefix: "odin",
        uri_code: "ODIN",
        title: "Call of Duty: Modern Warfare",
        executables: &["ModernWarfare.exe"],
    },
    KnownProduct {
        uid_prefix: "lazr",
        uri_code: "LAZR",
        title: "Call of Duty: Modern Warfare 2 Campaign Remastered",
        executables: &["MW2CR.exe"],
    },
    KnownProduct {
        uid_prefix: "zeus",
        uri_code: "ZEUS",
        title: "Call of Duty: Black Ops Cold War",
        executables: &["BlackOpsColdWar.exe"],
    },
    KnownProduct {
        uid_prefix: "fore",
        uri_code: "FORE",
        title: "Call of Duty: Vanguard",
        executables: &["Vanguard.exe"],
    },
    KnownProduct {
        uid_prefix: "auks",
        uri_code: "AUKS",
        title: "Call of Duty",
        executables: &["cod.exe", "Call of Duty Launcher.exe"],
    },
    KnownProduct {
        uid_prefix: "aqua",
        uri_code: "AQUA",
        title: "Avowed",
        executables: &["Avowed.exe"],
    },
];

fn is_infrastructure_uid(uid: &str) -> bool {
    let lower = uid.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "agent" | "bnet" | "battle.net" | "bna" | "bts"
    )
}

fn match_known_product(uid: &str, code: &str) -> Option<&'static KnownProduct> {
    let u = uid.to_ascii_lowercase();
    let c = code.to_ascii_lowercase();
    for entry in KNOWN_PRODUCTS {
        if u == entry.uid_prefix
            || u.starts_with(&format!("{}_", entry.uid_prefix))
            || c == entry.uid_prefix
        {
            return Some(entry);
        }
    }
    None
}

/// The code and the name that BOHCA has for a game of GOG Galaxy's.
pub(crate) fn galaxy_product(id: &str) -> Option<(&'static str, &'static str)> {
    let uid = match id {
        "prometheus" => "pro",
        "diablo3" => "d3",
        "heroes" => "hero",
        "lazarus" => "lazr",
        id => id,
    };
    let known = KNOWN_PRODUCTS.iter().find(|k| k.uid_prefix == uid)?;
    Some((known.uri_code, known.title))
}

impl Connector for BattleNet {
    fn source(&self) -> Source {
        Source::BattleNet
    }

    fn capabilities(&self) -> Capabilities {
        capabilities(self.source())
    }

    fn discover(&self, cancel: &AtomicBool) -> Result<Snapshot> {
        check_cancel(cancel)?;
        let mut snapshot = Snapshot {
            source: Source::BattleNet,
            scope: SnapshotScope::Local,
            games: vec![],
            complete: true,
            warnings: vec![],
        };

        let uninstall_list = match &self.uninstall_entries {
            Some(list) => list.clone(),
            None => bohca_platform_windows::battlenet_uninstall_entries().unwrap_or_default(),
        };
        let mut uninstall_by_path: HashMap<String, &BattleNetUninstallEntry> = HashMap::new();
        for u in &uninstall_list {
            if let Some(loc) = &u.install_location {
                uninstall_by_path.insert(norm_path(loc), u);
            }
        }

        let mut seen_ids = HashSet::new();
        let mut seen_paths = HashSet::new();

        if let Some(db_path) = &self.product_db {
            match std::fs::symlink_metadata(db_path) {
                Ok(meta) => {
                    if !meta.is_file()
                        || meta.file_type().is_symlink()
                        || meta.len() > MAX_PRODUCT_DB_BYTES
                    {
                        snapshot.complete = false;
                        snapshot.warnings.push(t!(
                            "connectors.battle_net_product_db_is_not",
                            db_path = db_path.display()
                        ));
                    } else {
                        match std::fs::read(db_path)
                            .context(t!("connectors.read_battle_net_product_db"))
                            .and_then(|bytes| parse_product_db(&bytes))
                        {
                            Ok(records) => {
                                for rec in records {
                                    check_cancel(cancel)?;
                                    if is_infrastructure_uid(&rec.uid)
                                        || is_infrastructure_uid(&rec.product_code)
                                    {
                                        continue;
                                    }
                                    if rec.install_path.trim().is_empty() {
                                        continue;
                                    }
                                    if !rec.installed && !rec.playable {
                                        continue;
                                    }
                                    let raw_id = if !rec.uid.trim().is_empty() {
                                        rec.uid.trim()
                                    } else {
                                        rec.product_code.trim()
                                    };
                                    if raw_id.is_empty() {
                                        continue;
                                    }
                                    let source_id = sanitize_id(raw_id);
                                    if source_id.is_empty() || seen_ids.contains(&source_id) {
                                        continue;
                                    }

                                    let install_dir =
                                        PathBuf::from(rec.install_path.replace('/', "\\"));
                                    let path_key = norm_path(&install_dir);
                                    let matched_uninstall =
                                        uninstall_by_path.get(&path_key).copied();

                                    let known = match_known_product(&rec.uid, &rec.product_code);
                                    let title = matched_uninstall
                                        .map(|u| u.title.clone())
                                        .filter(|t| !t.trim().is_empty())
                                        .or_else(|| known.map(|k| k.title.to_owned()))
                                        .or_else(|| folder_title(&install_dir))
                                        .unwrap_or_else(|| format!("Battle.net ({source_id})"));

                                    if !install_dir.is_dir() {
                                        snapshot.complete = false;
                                        snapshot.warnings.push(t!(
                                            "connectors.battle_net_installation_directory",
                                            source_id = source_id,
                                            install_dir = install_dir.display()
                                        ));
                                        continue;
                                    }

                                    let executable = known
                                        .and_then(|k| {
                                            k.executables.iter().find_map(|rel| {
                                                let candidate =
                                                    install_dir.join(rel.replace('/', "\\"));
                                                candidate.is_file().then_some(candidate)
                                            })
                                        })
                                        .or_else(|| {
                                            matched_uninstall
                                                .and_then(|u| u.executable.clone())
                                                .filter(|p| p.is_file())
                                        });

                                    if executable.is_none() && matched_uninstall.is_none() {
                                        snapshot.complete = false;
                                        snapshot.warnings.push(t!(
                                            "connectors.battle_net_installation_for_has_no",
                                            source_id = source_id,
                                            install_dir = install_dir.display()
                                        ));
                                        continue;
                                    }

                                    let uri_product = known
                                        .map(|k| k.uri_code.to_owned())
                                        .or_else(|| {
                                            let code = rec.product_code.trim();
                                            (!code.is_empty()
                                                && code.len() <= 32
                                                && code.chars().all(|c| {
                                                    c.is_ascii_alphanumeric() || "_-".contains(c)
                                                }))
                                            .then(|| code.to_owned())
                                        })
                                        .unwrap_or_else(|| source_id.clone());

                                    let launch = Some(LaunchTarget::BattleNet {
                                        product: launch_product(&source_id, &uri_product),
                                    });
                                    if let Some(target) = &launch
                                        && let Err(e) = target.validate()
                                    {
                                        snapshot.complete = false;
                                        snapshot
                                            .warnings
                                            .push(format!("Battle.net {source_id}: {e}"));
                                        continue;
                                    }

                                    seen_ids.insert(source_id.clone());
                                    seen_paths.insert(path_key);

                                    let mut identities = BTreeMap::new();
                                    identities.insert("product_id".into(), uri_product);
                                    if !rec.play_region.trim().is_empty()
                                        && !rec.play_region.chars().any(char::is_control)
                                    {
                                        identities.insert(
                                            "battlenet_region".into(),
                                            rec.play_region.trim().to_owned(),
                                        );
                                    }
                                    if !rec.version_branch.trim().is_empty()
                                        && !rec.version_branch.chars().any(char::is_control)
                                    {
                                        identities.insert(
                                            "battlenet_branch".into(),
                                            rec.version_branch.trim().to_owned(),
                                        );
                                    }

                                    snapshot.games.push(DiscoveredGame {
                                        identities,
                                        source_id,
                                        title,
                                        install_path: Some(install_dir),
                                        executable,
                                        launch,
                                        owned: false,
                                        subscription: false,
                                        imported_playtime_seconds: None,
                                    });
                                }
                            }
                            Err(e) => {
                                snapshot.complete = false;
                                snapshot.warnings.push(t!(
                                    "connectors.failed_to_parse_battle_net_product",
                                    e = e
                                ));
                            }
                        }
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    snapshot.complete = false;
                    snapshot
                        .warnings
                        .push(t!("connectors.cannot_inspect_battle_net_product_db", e = e));
                }
            }
        }

        for u in uninstall_list {
            check_cancel(cancel)?;
            let Some(install_path) = u.install_location else {
                continue;
            };
            let path_key = norm_path(&install_path);
            if seen_paths.contains(&path_key) {
                continue;
            }
            let raw_uid = u
                .product_uid
                .as_deref()
                .unwrap_or_else(|| {
                    u.key_name
                        .strip_prefix("Battle.net.")
                        .unwrap_or(&u.key_name)
                })
                .trim();
            if is_infrastructure_uid(raw_uid) || u.title.eq_ignore_ascii_case("Battle.net") {
                continue;
            }
            let known = match_known_product(raw_uid, raw_uid);
            let source_id = sanitize_id(raw_uid);
            if source_id.is_empty() || seen_ids.contains(&source_id) {
                continue;
            }
            if !install_path.is_dir() {
                snapshot.complete = false;
                snapshot.warnings.push(t!(
                    "connectors.battle_net_uninstall_directory_missing",
                    install_path = install_path.display()
                ));
                continue;
            }
            let executable = u.executable.filter(|p| p.is_file()).or_else(|| {
                known.and_then(|k| {
                    k.executables.iter().find_map(|rel| {
                        let candidate = install_path.join(rel.replace('/', "\\"));
                        candidate.is_file().then_some(candidate)
                    })
                })
            });
            if executable.is_none() {
                snapshot.complete = false;
                snapshot.warnings.push(t!(
                    "connectors.battle_net_uninstall_entry_for_has",
                    source_id = source_id,
                    install_path = install_path.display()
                ));
                continue;
            }
            let launch = known
                .map(|k| LaunchTarget::BattleNet {
                    product: launch_product(&source_id, k.uri_code),
                })
                .or_else(|| {
                    executable.as_ref().map(|exe| LaunchTarget::Executable {
                        path: exe.clone(),
                        args: vec![],
                        working_dir: Some(install_path.clone()),
                        env: vec![],
                    })
                });
            if let Some(target) = &launch
                && let Err(e) = target.validate()
            {
                snapshot.complete = false;
                snapshot
                    .warnings
                    .push(format!("Battle.net {source_id}: {e}"));
                continue;
            }
            seen_ids.insert(source_id.clone());
            seen_paths.insert(path_key);
            let mut identities = BTreeMap::new();
            identities.insert(
                "product_id".into(),
                known
                    .map(|k| k.uri_code.to_owned())
                    .unwrap_or_else(|| source_id.clone()),
            );
            snapshot.games.push(DiscoveredGame {
                identities,
                source_id,
                title: u.title,
                install_path: Some(install_path),
                executable,
                launch,
                owned: false,
                subscription: false,
                imported_playtime_seconds: None,
            });
        }

        snapshot.games.sort_by(|a, b| a.source_id.cmp(&b.source_id));
        Ok(snapshot)
    }
}

/// Classic and test versions share the code of their game, so they are told apart by their name.
fn launch_product(source_id: &str, code: &str) -> String {
    if battlenet_is_branch(source_id) {
        source_id.to_ascii_lowercase()
    } else {
        code.to_owned()
    }
}

fn norm_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase()
}

fn folder_title(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

fn sanitize_id(input: &str) -> String {
    input
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        .take(64)
        .collect()
}

/// Bounds-checked Protocol Buffers wire parser for Battle.net `product.db`.
pub fn parse_product_db(bytes: &[u8]) -> Result<Vec<ProductInstallRecord>> {
    let mut pos = 0usize;
    let mut records = Vec::new();
    while pos < bytes.len() {
        let (tag, next) = read_varint(bytes, pos)?;
        pos = next;
        let field_number = tag >> 3;
        let wire_type = (tag & 0x07) as u8;
        if field_number == 1 && wire_type == 2 {
            let (slice, next_pos) = read_len_delimited(bytes, pos)?;
            pos = next_pos;
            if let Ok(rec) = parse_product_install(slice)
                && (!rec.uid.is_empty() || !rec.product_code.is_empty())
            {
                records.push(rec);
            }
        } else {
            pos = skip_field(bytes, pos, wire_type)?;
        }
        ensure!(
            records.len() <= 2_000,
            t!("connectors.battle_net_product_db_record_limit")
        );
    }
    Ok(records)
}

fn parse_product_install(bytes: &[u8]) -> Result<ProductInstallRecord> {
    let mut pos = 0usize;
    let mut rec = ProductInstallRecord::default();
    while pos < bytes.len() {
        let (tag, next) = read_varint(bytes, pos)?;
        pos = next;
        let field_number = tag >> 3;
        let wire_type = (tag & 0x07) as u8;
        match (field_number, wire_type) {
            (1, 2) => {
                let (s, next_pos) = read_len_delimited(bytes, pos)?;
                pos = next_pos;
                if let Ok(text) = std::str::from_utf8(s) {
                    rec.uid = text.trim().to_owned();
                }
            }
            (2, 2) => {
                let (s, next_pos) = read_len_delimited(bytes, pos)?;
                pos = next_pos;
                if let Ok(text) = std::str::from_utf8(s) {
                    rec.product_code = text.trim().to_owned();
                }
            }
            (3, 2) => {
                let (s, next_pos) = read_len_delimited(bytes, pos)?;
                pos = next_pos;
                parse_user_settings(s, &mut rec)?;
            }
            (4, 2) => {
                let (s, next_pos) = read_len_delimited(bytes, pos)?;
                pos = next_pos;
                parse_cached_product_state(s, &mut rec)?;
            }
            _ => {
                pos = skip_field(bytes, pos, wire_type)?;
            }
        }
    }
    Ok(rec)
}

fn parse_user_settings(bytes: &[u8], rec: &mut ProductInstallRecord) -> Result<()> {
    let mut pos = 0usize;
    while pos < bytes.len() {
        let (tag, next) = read_varint(bytes, pos)?;
        pos = next;
        let field_number = tag >> 3;
        let wire_type = (tag & 0x07) as u8;
        match (field_number, wire_type) {
            (1, 2) => {
                let (s, next_pos) = read_len_delimited(bytes, pos)?;
                pos = next_pos;
                if let Ok(text) = std::str::from_utf8(s) {
                    rec.install_path = text.trim().to_owned();
                }
            }
            (2, 2) => {
                let (s, next_pos) = read_len_delimited(bytes, pos)?;
                pos = next_pos;
                if let Ok(text) = std::str::from_utf8(s) {
                    rec.play_region = text.trim().to_owned();
                }
            }
            (10, 2) => {
                let (s, next_pos) = read_len_delimited(bytes, pos)?;
                pos = next_pos;
                if let Ok(text) = std::str::from_utf8(s) {
                    rec.version_branch = text.trim().to_owned();
                }
            }
            _ => {
                pos = skip_field(bytes, pos, wire_type)?;
            }
        }
    }
    Ok(())
}

fn parse_cached_product_state(bytes: &[u8], rec: &mut ProductInstallRecord) -> Result<()> {
    let mut pos = 0usize;
    while pos < bytes.len() {
        let (tag, next) = read_varint(bytes, pos)?;
        pos = next;
        let field_number = tag >> 3;
        let wire_type = (tag & 0x07) as u8;
        if field_number == 1 && wire_type == 2 {
            let (base, next_pos) = read_len_delimited(bytes, pos)?;
            pos = next_pos;
            let mut bpos = 0usize;
            while bpos < base.len() {
                let (btag, bnext) = read_varint(base, bpos)?;
                bpos = bnext;
                let bfield = btag >> 3;
                let bwire = (btag & 0x07) as u8;
                match (bfield, bwire) {
                    (1, 0) => {
                        let (val, bn) = read_varint(base, bpos)?;
                        bpos = bn;
                        rec.installed = val != 0;
                    }
                    (2, 0) => {
                        let (val, bn) = read_varint(base, bpos)?;
                        bpos = bn;
                        rec.playable = val != 0;
                    }
                    _ => {
                        bpos = skip_field(base, bpos, bwire)?;
                    }
                }
            }
        } else {
            pos = skip_field(bytes, pos, wire_type)?;
        }
    }
    Ok(())
}

fn read_varint(bytes: &[u8], mut pos: usize) -> Result<(u64, usize)> {
    let mut result = 0u64;
    let mut shift = 0u32;
    loop {
        ensure!(
            pos < bytes.len(),
            t!("connectors.unexpected_eof_in_battle_net_protobuf")
        );
        let byte = bytes[pos];
        pos += 1;
        result |= u64::from(byte & 0x7F) << shift;
        if byte & 0x80 == 0 {
            return Ok((result, pos));
        }
        shift += 7;
        ensure!(shift < 64, t!("connectors.malformed_varint_in_battle_net"));
    }
}

fn read_len_delimited(bytes: &[u8], pos: usize) -> Result<(&[u8], usize)> {
    let (len, start) = read_varint(bytes, pos)?;
    let len = usize::try_from(len).context(t!("connectors.protobuf_length_overflow"))?;
    let end = start
        .checked_add(len)
        .context(t!("connectors.protobuf_slice_end_overflow"))?;
    ensure!(
        end <= bytes.len(),
        t!("connectors.battle_net_protobuf_length_delimited")
    );
    Ok((&bytes[start..end], end))
}

fn skip_field(bytes: &[u8], pos: usize, wire_type: u8) -> Result<usize> {
    match wire_type {
        0 => {
            let (_, next) = read_varint(bytes, pos)?;
            Ok(next)
        }
        1 => {
            let end = pos
                .checked_add(8)
                .context(t!("connectors.protobuf_fixed64_overflow"))?;
            ensure!(
                end <= bytes.len(),
                t!("connectors.battle_net_protobuf_fixed64_eof")
            );
            Ok(end)
        }
        2 => {
            let (_, next) = read_len_delimited(bytes, pos)?;
            Ok(next)
        }
        5 => {
            let end = pos
                .checked_add(4)
                .context(t!("connectors.protobuf_fixed32_overflow"))?;
            ensure!(
                end <= bytes.len(),
                t!("connectors.battle_net_protobuf_fixed32_eof")
            );
            Ok(end)
        }
        other => bail!(t!(
            "connectors.unsupported_battle_net_protobuf_wire",
            other = other
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_varint(mut v: u64, out: &mut Vec<u8>) {
        loop {
            if v < 0x80 {
                out.push(v as u8);
                break;
            }
            out.push(((v & 0x7F) as u8) | 0x80);
            v >>= 7;
        }
    }

    fn encode_bytes_field(field: u64, data: &[u8], out: &mut Vec<u8>) {
        encode_varint((field << 3) | 2, out);
        encode_varint(data.len() as u64, out);
        out.extend_from_slice(data);
    }

    fn encode_varint_field(field: u64, val: u64, out: &mut Vec<u8>) {
        encode_varint(field << 3, out);
        encode_varint(val, out);
    }

    fn build_product_install(
        uid: &str,
        code: &str,
        install_path: &str,
        region: &str,
        installed: bool,
    ) -> Vec<u8> {
        let mut settings = Vec::new();
        encode_bytes_field(1, install_path.as_bytes(), &mut settings);
        encode_bytes_field(2, region.as_bytes(), &mut settings);

        let mut base_state = Vec::new();
        encode_varint_field(1, u64::from(installed), &mut base_state);
        encode_varint_field(2, u64::from(installed), &mut base_state);

        let mut cached_state = Vec::new();
        encode_bytes_field(1, &base_state, &mut cached_state);

        let mut product = Vec::new();
        encode_bytes_field(1, uid.as_bytes(), &mut product);
        encode_bytes_field(2, code.as_bytes(), &mut product);
        encode_bytes_field(3, &settings, &mut product);
        encode_bytes_field(4, &cached_state, &mut product);

        let mut root = Vec::new();
        encode_bytes_field(1, &product, &mut root);
        root
    }

    #[test]
    fn battlenet_parses_protobuf_product_db_and_ignores_agent() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let d4_dir = temp.path().join("Diablo IV");
        std::fs::create_dir_all(&d4_dir)?;
        let d4_exe = d4_dir.join("Diablo IV.exe");
        std::fs::write(&d4_exe, b"MZ")?;

        let wow_classic_dir = temp.path().join("World of Warcraft");
        std::fs::create_dir_all(wow_classic_dir.join("_classic_"))?;
        let wow_exe = wow_classic_dir.join("_classic_\\WowClassic.exe");
        std::fs::write(&wow_exe, b"MZ")?;

        let mut db_bytes = Vec::new();
        db_bytes.extend(build_product_install(
            "agent",
            "agent",
            "C:\\ProgramData\\Battle.net\\Agent",
            "eu",
            true,
        ));
        db_bytes.extend(build_product_install(
            "fenris",
            "fenris",
            &d4_dir.to_string_lossy(),
            "eu",
            true,
        ));
        db_bytes.extend(build_product_install(
            "wow_classic",
            "wow",
            &wow_classic_dir.to_string_lossy(),
            "eu",
            true,
        ));

        let db_path = temp.path().join("product.db");
        std::fs::write(&db_path, &db_bytes)?;

        let connector = BattleNet {
            product_db: Some(db_path),
            uninstall_entries: Some(vec![]),
        };
        let snapshot = connector.discover(&AtomicBool::new(false))?;
        assert!(snapshot.complete);
        assert_eq!(snapshot.games.len(), 2);

        let d4 = snapshot
            .games
            .iter()
            .find(|g| g.source_id == "fenris")
            .context("Missing Diablo IV")?;
        assert_eq!(d4.title, "Diablo IV");
        assert_eq!(d4.executable.as_deref(), Some(d4_exe.as_path()));
        assert_eq!(
            d4.launch,
            Some(LaunchTarget::BattleNet {
                product: "Fen".into()
            })
        );
        assert_eq!(
            d4.identities.get("battlenet_region").map(String::as_str),
            Some("eu")
        );

        let wow = snapshot
            .games
            .iter()
            .find(|g| g.source_id == "wow_classic")
            .context("Missing WoW Classic")?;
        assert_eq!(wow.title, "World of Warcraft Classic");
        assert_eq!(wow.executable.as_deref(), Some(wow_exe.as_path()));
        assert_eq!(
            wow.launch,
            Some(LaunchTarget::BattleNet {
                product: "wow_classic".into()
            })
        );
        Ok(())
    }

    #[test]
    fn battlenet_rejects_uninstalled_and_missing_directory_records() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let empty_dir = temp.path().join("EmptyHearthstone");
        std::fs::create_dir_all(&empty_dir)?;
        let missing_dir = temp.path().join("MissingOverwatch");

        // Record without CachedProductState field at all (must default to installed=false)
        let mut settings = Vec::new();
        encode_bytes_field(1, empty_dir.to_string_lossy().as_bytes(), &mut settings);
        let mut product_no_state = Vec::new();
        encode_bytes_field(1, b"hs_beta", &mut product_no_state);
        encode_bytes_field(2, b"wtcg", &mut product_no_state);
        encode_bytes_field(3, &settings, &mut product_no_state);
        let mut db_bytes = Vec::new();
        encode_bytes_field(1, &product_no_state, &mut db_bytes);

        // Record with installed=false
        db_bytes.extend(build_product_install(
            "d3",
            "d3",
            &empty_dir.to_string_lossy(),
            "eu",
            false,
        ));

        // Record with installed=true but directory is missing
        db_bytes.extend(build_product_install(
            "pro",
            "pro",
            &missing_dir.to_string_lossy(),
            "eu",
            true,
        ));

        let db_path = temp.path().join("product.db");
        std::fs::write(&db_path, &db_bytes)?;

        let connector = BattleNet {
            product_db: Some(db_path),
            uninstall_entries: Some(vec![]),
        };
        let snapshot = connector.discover(&AtomicBool::new(false))?;
        assert!(snapshot.games.is_empty());
        assert!(!snapshot.complete);
        Ok(())
    }
}
