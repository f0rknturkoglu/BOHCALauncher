//! Mods of a game: what there is, what a mod needs, and what the person has put together.
use crate::{Game, Source, saves::title_key};
use serde::{Deserialize, Serialize};
use std::{
    cmp::Ordering,
    collections::{BTreeMap, HashMap, HashSet},
};

/// Which mod loader a game uses on Thunderstore.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum LoaderKind {
    #[default]
    BepInEx,
    MelonLoader,
    Shimloader,
    ReturnOfModding,
    GdWeave,
    Lovely,
}

impl LoaderKind {
    pub const ALL: [Self; 6] = [
        Self::BepInEx,
        Self::MelonLoader,
        Self::Shimloader,
        Self::ReturnOfModding,
        Self::GdWeave,
        Self::Lovely,
    ];

    pub fn parse_thunderstore(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "bepinex" => Some(Self::BepInEx),
            "melonloader" => Some(Self::MelonLoader),
            "shimloader" => Some(Self::Shimloader),
            "returnofmodding" => Some(Self::ReturnOfModding),
            "gdweave" => Some(Self::GdWeave),
            "lovely" => Some(Self::Lovely),
            _ => None,
        }
    }

    /// Whether its files beside the game do nothing until the command of the game asks for it.
    /// The others load with every start of the game, also one from the store.
    pub fn waits_for_command(self) -> bool {
        self == Self::BepInEx
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::BepInEx => "BepInEx",
            Self::MelonLoader => "MelonLoader",
            Self::Shimloader => "Shimloader",
            Self::ReturnOfModding => "ReturnOfModding",
            Self::GdWeave => "GDWeave",
            Self::Lovely => "Lovely",
        }
    }
}

/// A game that mods are made for.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModGame {
    /// Its short name at Thunderstore.
    pub key: String,
    pub name: String,
    #[serde(default)]
    pub steam: Vec<String>,
    #[serde(default)]
    pub loader: LoaderKind,
    pub rules: Vec<Rule>,
}

/// Where files of a mod go.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    /// The folder, with `/` between its parts.
    pub folder: String,
    /// Files that belong there whatever folder they are in.
    #[serde(default)]
    pub endings: Vec<String>,
    /// Each mod has a folder of its own in there.
    #[serde(default)]
    pub apart: bool,
    /// Settings: they stay when the mod goes.
    #[serde(default)]
    pub stays: bool,
    /// Whatever fits nowhere else goes here.
    #[serde(default)]
    pub rest: bool,
}

/// All games with mods, and what loads those.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModList {
    pub games: Vec<ModGame>,
    /// The packages that load others, and the folder in them that counts.
    pub loaders: BTreeMap<String, String>,
    /// Which loader ecosystem each package in `loaders` belongs to.
    #[serde(default)]
    pub loader_kinds: BTreeMap<String, LoaderKind>,
}

impl ModList {
    /// Loader packages belonging to the requested ecosystem.
    pub fn loaders_for(&self, kind: LoaderKind) -> BTreeMap<String, String> {
        self.loaders
            .iter()
            .filter(|(name, _)| {
                self.loader_kinds
                    .get(*name)
                    .copied()
                    .unwrap_or(LoaderKind::BepInEx)
                    == kind
            })
            .map(|(name, root)| (name.clone(), root.clone()))
            .collect()
    }

    /// The entry of a game in the library.
    pub fn game(&self, game: &Game) -> Option<&ModGame> {
        let own = |source| game.records.iter().filter(move |r| r.source == source);
        let by_id = self
            .games
            .iter()
            .find(|entry| own(Source::Steam).any(|r| entry.steam.contains(&r.source_id)));
        by_id.or_else(|| {
            // Steam says exactly which game it is. Others only have the title.
            let titled = game.records.iter().any(|r| can_take_mods(r.source));
            let title = title_key(&game.title);
            (titled && !title.is_empty() && own(Source::Steam).next().is_none())
                .then(|| self.games.iter().find(|e| title_key(&e.name) == title))
                .flatten()
        })
    }
}

/// Copies that BOHCA can start with something added to the command.
pub fn can_take_mods(source: Source) -> bool {
    matches!(
        source,
        Source::Steam | Source::Gog | Source::Itch | Source::Manual
    )
}

/// A mod as Thunderstore lists it, in its newest version.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Package {
    /// Of its maker and itself: `Maker-Name`.
    pub name: String,
    pub version: String,
    pub about: String,
    pub needs: Vec<String>,
    pub size: u64,
    /// When it last changed, in seconds since 1970.
    pub at: i64,
    pub likes: i64,
    pub downloads: u64,
    /// Such as `Mods` or `Modpacks`.
    pub kinds: Vec<String>,
    /// Its maker gave it up.
    pub given_up: bool,
    pub adult: bool,
}

impl Package {
    pub fn is_pack(&self) -> bool {
        self.kinds.iter().any(|kind| kind == "Modpacks")
    }
}

/// The maker, and the name with spaces.
pub fn names(name: &str) -> (&str, String) {
    let (maker, own) = name.rsplit_once('-').unwrap_or(("", name));
    (maker, own.replace('_', " "))
}

/// Takes `Maker-Name-1.2.3` apart.
pub fn versioned(text: &str) -> Option<(&str, &str)> {
    let (name, version) = text.rsplit_once('-')?;
    (is_name(name) && is_version(version)).then_some((name, version))
}

/// Both become part of paths and addresses, so nothing else is let through.
pub fn is_name(name: &str) -> bool {
    let plain = |part: &str| {
        !part.is_empty() && (part.bytes()).all(|c| c.is_ascii_alphanumeric() || c == b'_')
    };
    // The names of makers from long ago may have a dash.
    name.len() <= 200
        && (name.rsplit_once('-'))
            .is_some_and(|(maker, own)| plain(own) && maker.split('-').all(plain))
}

pub fn is_version(version: &str) -> bool {
    version.split('.').count() == 3 && version.split('.').all(|part| part.parse::<u32>().is_ok())
}

pub fn compare_versions(one: &str, other: &str) -> Ordering {
    let numbers = |version: &str| -> Vec<u32> {
        version
            .split('.')
            .map(|part| part.parse().unwrap_or(0))
            .collect()
    };
    numbers(one).cmp(&numbers(other))
}

/// A mod in a profile.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mod {
    pub name: String,
    pub version: String,
    pub about: String,
    pub needs: Vec<String>,
    pub on: bool,
    /// The person chose it. Others are only there because these need them.
    pub chosen: bool,
    /// It loads the others.
    pub loader: bool,
    /// Its files are all in place. Not so after an interruption.
    pub whole: bool,
    /// The files that go with it, below the profile and with `/`.
    pub files: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    /// The name of its folder.
    pub id: String,
    pub name: String,
    pub mods: Vec<Mod>,
}

impl Profile {
    pub fn get(&self, name: &str) -> Option<&Mod> {
        self.mods.iter().find(|m| m.name == name)
    }
}

/// Something to fetch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Get {
    pub name: String,
    pub version: String,
    /// Zero if that is not known.
    pub size: u64,
    pub about: String,
    pub needs: Vec<String>,
    pub chosen: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// What is needed comes before what needs it.
    pub get: Vec<Get>,
    /// Needed, but no longer to be had.
    pub missing: Vec<String>,
}

impl Plan {
    pub fn size(&self) -> u64 {
        self.get.iter().map(|get| get.size).sum()
    }
}

/// All packages of a game by name.
pub type Shelf = HashMap<String, Package>;

/// Adds what loads the mods of a game, for mods that do not name it themselves.
pub fn with_loader(
    shelf: &Shelf,
    loaders: &BTreeMap<String, String>,
    have: &[Mod],
    plan: Plan,
) -> Plan {
    let is_there = have.iter().any(|m| m.loader && m.whole)
        || plan.get.iter().any(|get| loaders.contains_key(&get.name));
    let best = (loaders.keys())
        .filter_map(|name| shelf.get(name).filter(|package| !package.given_up))
        .max_by_key(|package| package.downloads);
    let Some(best) = best.filter(|_| !is_there) else {
        return plan;
    };
    let wanted = std::iter::once((best.name.clone(), None));
    let mut all = Planner::new(shelf, have).run(wanted, false);
    let known: HashSet<String> = all.get.iter().map(|get| get.name.clone()).collect();
    (all.get).extend(
        plan.get
            .into_iter()
            .filter(|get| !known.contains(&get.name)),
    );
    all.missing.extend(plan.missing);
    all
}

/// What has to be fetched so that these are there in the newest version, with all they need.
pub fn plan(shelf: &Shelf, have: &[Mod], wanted: &[String]) -> Plan {
    let wanted = wanted.iter().map(|name| (name.clone(), None));
    Planner::new(shelf, have).run(wanted, true)
}

/// The same for exact versions, as someone else put them together.
pub fn plan_exactly(shelf: &Shelf, have: &[Mod], wanted: &[(String, String)]) -> Plan {
    let wanted = (wanted.iter()).map(|(name, version)| (name.clone(), Some(version.clone())));
    Planner::new(shelf, have).run(wanted, true)
}

/// Mods from someone else do not tell why they are there. Those that others need are only there
/// for them.
pub fn choose_by_need(plan: &mut Plan) {
    let needed: HashSet<String> = (plan.get.iter())
        .flat_map(|get| get.needs.iter().filter_map(|need| versioned(need)))
        .map(|(name, _)| name.to_owned())
        .collect();
    for get in &mut plan.get {
        get.chosen = !needed.contains(&get.name);
    }
}

struct Planner<'a> {
    shelf: &'a Shelf,
    have: HashMap<&'a str, &'a Mod>,
    /// Versions that are settled, by those who asked first.
    exact: HashMap<String, String>,
    seen: HashSet<String>,
    plan: Plan,
}

impl<'a> Planner<'a> {
    fn new(shelf: &'a Shelf, have: &'a [Mod]) -> Self {
        Self {
            shelf,
            have: have.iter().map(|m| (m.name.as_str(), m)).collect(),
            exact: HashMap::new(),
            seen: HashSet::new(),
            plan: Plan::default(),
        }
    }

    fn run(mut self, wanted: impl Iterator<Item = (String, Option<String>)>, chosen: bool) -> Plan {
        let wanted: Vec<_> = wanted.collect();
        for (name, version) in &wanted {
            let pack = self.shelf.get(name).filter(|package| package.is_pack());
            // A pack was tried out with exactly the versions that it names.
            for need in pack.map_or(&[][..], |package| &package.needs) {
                if let Some((name, version)) = versioned(need) {
                    self.exact.insert(name.to_owned(), version.to_owned());
                }
            }
            if let Some(version) = version {
                self.exact.insert(name.clone(), version.clone());
            }
        }
        for (name, _) in wanted {
            self.add(&name, "0.0.0", chosen);
        }
        self.plan
    }

    /// `least` is the oldest version that will do.
    fn add(&mut self, name: &str, least: &str, chosen: bool) {
        if !self.seen.insert(name.to_owned()) {
            return;
        }
        let package = self.shelf.get(name);
        let have = self.have.get(name).copied();
        let version = match (self.exact.get(name), package) {
            (Some(version), _) => version.clone(),
            // Something that is needed and new enough is left alone.
            (None, _)
                if !chosen
                    && have.is_some_and(|m| {
                        m.whole && compare_versions(&m.version, least).is_ge()
                    }) =>
            {
                have.map(|m| m.version.clone()).unwrap_or_default()
            }
            (None, Some(package)) => package.version.clone(),
            (None, None) if compare_versions(least, "0.0.0").is_gt() => least.to_owned(),
            (None, None) => {
                self.plan.missing.push(name.to_owned());
                return;
            }
        };
        let is_there = have.filter(|m| m.whole && m.version == version);
        let newest = package.filter(|package| package.version == version);
        let needs = match (is_there, newest, package) {
            (Some(m), ..) => m.needs.clone(),
            (None, Some(package), _) | (None, None, Some(package)) => package.needs.clone(),
            (None, None, None) => Vec::new(),
        };
        for need in &needs {
            match versioned(need) {
                Some((name, version)) => self.add(name, version, false),
                None => self.plan.missing.push(need.clone()),
            }
        }
        if is_there.is_some() {
            return;
        }
        self.plan.get.push(Get {
            name: name.to_owned(),
            version,
            size: newest.map_or(0, |package| package.size),
            about: package.map(|p| p.about.clone()).unwrap_or_default(),
            needs,
            // An update or a repair does not change why it is there.
            chosen: have.map_or(chosen, |m| m.chosen),
        });
    }
}

/// Mods of which there is a newer version.
pub fn outdated<'a>(shelf: &'a Shelf, mods: &[Mod]) -> Vec<&'a Package> {
    mods.iter()
        .filter_map(|m| {
            let package = shelf.get(&m.name)?;
            compare_versions(&package.version, &m.version)
                .is_gt()
                .then_some(package)
        })
        .collect()
}

/// Those that cannot do without this one, itself first.
pub fn with_dependents(mods: &[Mod], name: &str) -> Vec<String> {
    let mut found = vec![name.to_owned()];
    let mut at = 0;
    while at < found.len() {
        for m in mods {
            let needs_it =
                (m.needs.iter()).any(|need| versioned(need).is_some_and(|(n, _)| n == found[at]));
            if needs_it && !found.contains(&m.name) {
                found.push(m.name.clone());
            }
        }
        at += 1;
    }
    found
}

/// What goes when this one is removed: those that need it, and then what nobody needs any more.
pub fn leaving(mods: &[Mod], name: &str) -> Vec<String> {
    let mut gone = with_dependents(mods, name);
    loop {
        let stay = |m: &&Mod| !gone.contains(&m.name);
        let needed: HashSet<&str> = (mods.iter().filter(stay))
            .flat_map(|m| m.needs.iter().filter_map(|need| versioned(need)))
            .map(|(name, _)| name)
            .collect();
        // Only what came with those that go. Others that nobody needs are not touched.
        let came_with: HashSet<&str> = (mods.iter().filter(|m| gone.contains(&m.name)))
            .flat_map(|m| m.needs.iter().filter_map(|need| versioned(need)))
            .map(|(name, _)| name)
            .collect();
        let next = mods.iter().find(|m| {
            stay(m)
                && !m.chosen
                && came_with.contains(m.name.as_str())
                && !needed.contains(m.name.as_str())
        });
        match next {
            Some(m) => gone.push(m.name.clone()),
            None => return gone,
        }
    }
}

/// This one with all that it needs of what is there.
pub fn with_needed(mods: &[Mod], name: &str) -> Vec<String> {
    let mut found = vec![name.to_owned()];
    let mut at = 0;
    while at < found.len() {
        let needs = mods.iter().find(|m| m.name == found[at]).map(|m| &m.needs);
        for (need, _) in needs.into_iter().flatten().filter_map(|n| versioned(n)) {
            if !found.iter().any(|f| f == need) && mods.iter().any(|m| m.name == need) {
                found.push(need.to_owned());
            }
        }
        at += 1;
    }
    found
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Order {
    #[default]
    Downloads,
    Likes,
    Newest,
}

/// The packages with these words. Those that were given up or are for adults are left out, and so
/// are managers and loaders: the latter come by themselves.
pub fn search<'a>(
    shelf: &'a Shelf,
    loaders: &BTreeMap<String, String>,
    text: &str,
    order: Order,
) -> Vec<&'a Package> {
    let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
    let joined = title_key(text);
    let mut found: Vec<(bool, &Package)> = shelf
        .values()
        .filter(|package| {
            !package.given_up
                && !package.adult
                && !loaders.contains_key(&package.name)
                && package.name != "ebkr-r2modman"
        })
        .filter_map(|package| {
            let (_, own) = names(&package.name);
            let own = own.to_lowercase();
            let all = format!("{} {} {}", own, package.name, package.about).to_lowercase();
            let named = !joined.is_empty() && title_key(&own).contains(&joined);
            (named || words.iter().all(|word| all.contains(word))).then_some((named, package))
        })
        .collect();
    found.sort_by(|(a_named, a), (b_named, b)| {
        let by = match order {
            Order::Downloads => b.downloads.cmp(&a.downloads),
            Order::Likes => b.likes.cmp(&a.likes),
            Order::Newest => b.at.cmp(&a.at),
        };
        b_named.cmp(a_named).then(by).then(a.name.cmp(&b.name))
    });
    found.into_iter().map(|(_, package)| package).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(name: &str, version: &str, needs: &[&str]) -> (String, Package) {
        let package = Package {
            name: name.into(),
            version: version.into(),
            needs: needs.iter().map(|need| (*need).into()).collect(),
            size: 10,
            ..Default::default()
        };
        (name.into(), package)
    }

    fn there(name: &str, version: &str, needs: &[&str], chosen: bool) -> Mod {
        Mod {
            name: name.into(),
            version: version.into(),
            needs: needs.iter().map(|need| (*need).into()).collect(),
            on: true,
            chosen,
            whole: true,
            ..Default::default()
        }
    }

    fn list(plan: &Plan) -> Vec<String> {
        (plan.get.iter())
            .map(|get| format!("{}-{}", get.name, get.version))
            .collect()
    }

    #[test]
    fn what_is_needed_comes_first_and_only_once() {
        let shelf: Shelf = [
            package("a-Loader", "5.4.2", &[]),
            package("a-Lib", "2.0.0", &["a-Loader-5.4.0", "b-Mod-1.0.0"]),
            package("b-Mod", "1.1.0", &["a-Loader-5.4.0", "a-Lib-1.0.0"]),
            package("c-Old", "1.0.0", &["x-Gone-1.0.0", "strange"]),
        ]
        .into();
        // They need each other, which must not go on for ever.
        let plan_b = plan(&shelf, &[], &["b-Mod".into()]);
        assert_eq!(
            list(&plan_b),
            ["a-Loader-5.4.2", "a-Lib-2.0.0", "b-Mod-1.1.0"]
        );
        assert_eq!(plan_b.size(), 30);
        let chosen: Vec<_> = plan_b.get.iter().map(|get| get.chosen).collect();
        assert_eq!(chosen, [false, false, true]);

        // What is there and new enough stays; an old one is replaced.
        let have = [there("a-Loader", "5.4.1", &[], false)];
        let found = plan(&shelf, &have, &["b-Mod".into()]);
        assert_eq!(list(&found), ["a-Lib-2.0.0", "b-Mod-1.1.0"]);
        let have = [there("a-Loader", "5.0.0", &[], true)];
        let found = plan(&shelf, &have, &["b-Mod".into()]);
        assert_eq!(found.get[0].version, "5.4.2");
        assert!(found.get[0].chosen);

        // Mods that do not say what loads them get it anyway.
        let loaders = [("a-Loader".to_owned(), String::new())].into();
        let alone = || {
            plan(
                &[package("d-Alone", "1.0.0", &[])].into(),
                &[],
                &["d-Alone".into()],
            )
        };
        let found = with_loader(&shelf, &loaders, &[], alone());
        assert_eq!(list(&found), ["a-Loader-5.4.2", "d-Alone-1.0.0"]);
        assert!(!found.get[0].chosen);
        let mut have = [there("a-Loader", "5.0.0", &[], false)];
        have[0].loader = true;
        let found = with_loader(&shelf, &loaders, &have, alone());
        assert_eq!(list(&found), ["d-Alone-1.0.0"]);

        // No longer listed, but the version that is named can still be fetched.
        let found = plan(&shelf, &[], &["c-Old".into(), "x-Never".into()]);
        assert_eq!(list(&found), ["x-Gone-1.0.0", "c-Old-1.0.0"]);
        assert_eq!(found.missing, ["strange", "x-Never"]);
    }

    #[test]
    fn packs_and_shared_profiles_keep_their_versions() {
        let mut shelf: Shelf = [
            package("a-Loader", "5.4.2", &[]),
            package("b-Mod", "1.1.0", &["a-Loader-5.4.0"]),
            package("p-Pack", "3.0.0", &["b-Mod-1.0.5", "a-Loader-5.4.1"]),
        ]
        .into();
        if let Some(pack) = shelf.get_mut("p-Pack") {
            pack.kinds = vec!["Modpacks".into()];
        }
        let found = plan(&shelf, &[], &["p-Pack".into()]);
        assert_eq!(
            list(&found),
            ["a-Loader-5.4.1", "b-Mod-1.0.5", "p-Pack-3.0.0"]
        );
        assert_eq!(found.get[1].size, 0);
        let wanted = [("b-Mod".to_owned(), "1.0.0".to_owned())];
        let found = plan_exactly(&shelf, &[], &wanted);
        assert_eq!(list(&found), ["a-Loader-5.4.2", "b-Mod-1.0.0"]);
        let wanted_all = [&wanted[..], &[("a-Loader".to_owned(), "5.4.1".to_owned())]].concat();
        let mut found = plan_exactly(&shelf, &[], &wanted_all);
        choose_by_need(&mut found);
        assert_eq!(list(&found), ["a-Loader-5.4.1", "b-Mod-1.0.0"]);
        assert!(!found.get[0].chosen && found.get[1].chosen);
        // Bringing a mod that others need up to date does not make it one that was chosen.
        let have = [there("b-Mod", "1.0.0", &[], false)];
        assert!(!plan(&shelf, &have, &["b-Mod".into()]).get[1].chosen);
        let have = [there("b-Mod", "1.0.0", &[], true)];
        assert!(plan_exactly(&shelf, &have, &wanted).get.is_empty());
        assert_eq!(outdated(&shelf, &have)[0].version, "1.1.0");
    }

    #[test]
    fn removing_takes_what_needs_it_and_what_nobody_needs() {
        let mods = [
            there("a-Loader", "5.4.2", &[], false),
            there("a-Lib", "1.0.0", &["a-Loader-5.4.0"], false),
            there("b-One", "1.0.0", &["a-Lib-1.0.0"], true),
            there("b-Two", "1.0.0", &["a-Loader-5.4.0"], true),
            there("z-Alone", "1.0.0", &[], false),
        ];
        assert_eq!(leaving(&mods, "b-One"), ["b-One", "a-Lib"]);
        assert_eq!(leaving(&mods, "a-Lib"), ["a-Lib", "b-One"]);
        assert_eq!(leaving(&mods, "b-Two"), ["b-Two"]);
        assert_eq!(leaving(&mods, "a-Loader").len(), 4);
        assert_eq!(with_needed(&mods, "b-One"), ["b-One", "a-Lib", "a-Loader"]);
    }

    #[test]
    fn names_and_versions_are_strict() {
        assert_eq!(versioned("Ab_c-De_f-1.20.3"), Some(("Ab_c-De_f", "1.20.3")));
        assert_eq!(
            versioned("Old-Team-Mod-1.0.0"),
            Some(("Old-Team-Mod", "1.0.0"))
        );
        for bad in [
            "a-b-1.0",
            "a-1.0.0",
            "a/../b-c-1.0.0",
            "a-b-1.0.x",
            "a--b-1.0.0",
            "",
        ] {
            assert_eq!(versioned(bad), None, "{bad}");
        }
        assert!(compare_versions("1.10.0", "1.9.9").is_gt());
        assert_eq!(names("Team-Some_Mod"), ("Team", "Some Mod".into()));
    }

    #[test]
    fn searching_puts_names_first() {
        let mut shelf: Shelf = [
            package("a-Big_Lobby", "1.0.0", &[]),
            package("b-Other", "1.0.0", &[]),
            package("c-Gone_Lobby", "1.0.0", &[]),
            package("l-Loader_Lobby", "1.0.0", &[]),
        ]
        .into();
        for (name, downloads, about) in [
            ("b-Other", 900, "Makes the lobby big"),
            ("a-Big_Lobby", 5, ""),
        ] {
            if let Some(package) = shelf.get_mut(name) {
                package.downloads = downloads;
                package.about = about.into();
            }
        }
        if let Some(gone) = shelf.get_mut("c-Gone_Lobby") {
            gone.given_up = true;
        }
        let loaders = [("l-Loader_Lobby".to_owned(), String::new())].into();
        let find = |text| -> Vec<&str> {
            let found = search(&shelf, &loaders, text, Order::Downloads);
            found.iter().map(|package| package.name.as_str()).collect()
        };
        assert_eq!(find("lobby"), ["a-Big_Lobby", "b-Other"]);
        assert_eq!(find("biglobby"), ["a-Big_Lobby"]);
        assert_eq!(find(""), ["b-Other", "a-Big_Lobby"]);
        assert!(find("nothing").is_empty());
    }

    #[test]
    fn loader_kinds_parse_and_filter_properly() {
        assert_eq!(
            LoaderKind::parse_thunderstore("bepinex"),
            Some(LoaderKind::BepInEx)
        );
        assert_eq!(
            LoaderKind::parse_thunderstore("MelonLoader"),
            Some(LoaderKind::MelonLoader)
        );
        assert_eq!(
            LoaderKind::parse_thunderstore("shimloader"),
            Some(LoaderKind::Shimloader)
        );
        assert_eq!(
            LoaderKind::parse_thunderstore("returnofmodding"),
            Some(LoaderKind::ReturnOfModding)
        );
        assert_eq!(
            LoaderKind::parse_thunderstore("gdweave"),
            Some(LoaderKind::GdWeave)
        );
        assert_eq!(
            LoaderKind::parse_thunderstore("lovely"),
            Some(LoaderKind::Lovely)
        );
        assert_eq!(LoaderKind::parse_thunderstore("unknown"), None);

        let list = ModList {
            games: Vec::new(),
            loaders: [
                ("a-Bep".to_owned(), "Bep".to_owned()),
                ("b-Melon".to_owned(), String::new()),
                ("c-Legacy".to_owned(), String::new()),
            ]
            .into(),
            loader_kinds: [
                ("a-Bep".to_owned(), LoaderKind::BepInEx),
                ("b-Melon".to_owned(), LoaderKind::MelonLoader),
            ]
            .into(),
        };
        let bep = list.loaders_for(LoaderKind::BepInEx);
        assert_eq!(bep.len(), 2);
        assert!(bep.contains_key("a-Bep") && bep.contains_key("c-Legacy"));
        let melon = list.loaders_for(LoaderKind::MelonLoader);
        assert_eq!(melon.len(), 1);
        assert!(melon.contains_key("b-Melon"));
        assert!(list.loaders_for(LoaderKind::Lovely).is_empty());
    }
}
