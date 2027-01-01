//! Whether a game runs on this PC, by what its maker asks for. What cannot be compared for sure
//! is called unknown instead of guessed.

/// What this PC has.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pc {
    pub processor: String,
    pub threads: u32,
    pub memory: u64,
    /// The graphics cards with their own memory.
    pub cards: Vec<(String, u64)>,
    /// The build of Windows; from 22000 on it is Windows 11.
    pub build: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Windows,
    Processor,
    Memory,
    Graphics,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fits {
    /// Everything that is recommended is there.
    Well,
    /// What is needed at least is there.
    Yes,
    /// These parts are too weak.
    No(Vec<Part>),
    /// These parts could not be compared, or are too close to call.
    Unknown(Vec<Part>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Is {
    Enough,
    Short,
    Unknown,
}

const MB: u64 = 1024 * 1024;
const GB: u64 = 1024 * MB;

/// Rough figures of how cards compare: only a clear gap between two of them is judged.
const CARDS: &[(&str, u32)] = &[
    ("gtx 460", 2300),
    ("gtx 550 ti", 1700),
    ("gtx 560", 2800),
    ("gtx 560 ti", 3000),
    ("gtx 570", 4000),
    ("gtx 580", 4300),
    ("gtx 650", 1800),
    ("gtx 650 ti", 2600),
    ("gtx 660", 4000),
    ("gtx 660 ti", 4600),
    ("gtx 670", 5300),
    ("gtx 680", 5500),
    ("gtx 750", 3300),
    ("gtx 750 ti", 3900),
    ("gtx 760", 4800),
    ("gtx 770", 6100),
    ("gtx 780", 8000),
    ("gtx 780 ti", 9400),
    ("gtx 950", 5400),
    ("gtx 960", 6100),
    ("gtx 970", 9700),
    ("gtx 980", 11_100),
    ("gtx 980 ti", 13_900),
    ("gtx 1050", 5000),
    ("gtx 1050 ti", 6300),
    ("gtx 1060", 10_000),
    ("gtx 1070", 13_500),
    ("gtx 1070 ti", 14_600),
    ("gtx 1080", 15_500),
    ("gtx 1080 ti", 18_500),
    ("gtx 1650", 7900),
    ("gtx 1650 super", 10_100),
    ("gtx 1660", 11_700),
    ("gtx 1660 super", 12_700),
    ("gtx 1660 ti", 12_800),
    ("gt 8800", 700),
    ("gt 9800", 600),
    ("gt 730", 800),
    ("gt 740", 1500),
    ("gt 1030", 2500),
    ("rtx 2060", 14_000),
    ("rtx 2060 super", 16_400),
    ("rtx 2070", 16_100),
    ("rtx 2070 super", 18_100),
    ("rtx 2080", 18_700),
    ("rtx 2080 super", 19_500),
    ("rtx 2080 ti", 21_700),
    ("rtx 3050", 12_800),
    ("rtx 3060", 17_000),
    ("rtx 3060 ti", 20_300),
    ("rtx 3070", 22_300),
    ("rtx 3070 ti", 23_500),
    ("rtx 3080", 25_100),
    ("rtx 3080 ti", 27_000),
    ("rtx 3090", 26_900),
    ("rtx 3090 ti", 29_500),
    ("rtx 4060", 19_500),
    ("rtx 4060 ti", 22_600),
    ("rtx 4070", 26_900),
    ("rtx 4070 super", 30_000),
    ("rtx 4070 ti", 31_700),
    ("rtx 4070 ti super", 32_000),
    ("rtx 4080", 34_500),
    ("rtx 4080 super", 34_500),
    ("rtx 4090", 38_400),
    ("rtx 5060", 21_000),
    ("rtx 5060 ti", 22_700),
    ("rtx 5070", 28_800),
    ("rtx 5070 ti", 32_500),
    ("rtx 5080", 36_000),
    ("rtx 5090", 39_500),
    ("hd 4850", 800),
    ("hd 4870", 900),
    ("hd 5770", 1600),
    ("hd 5850", 2500),
    ("hd 5870", 2700),
    ("hd 6870", 2800),
    ("hd 6950", 3300),
    ("hd 6970", 3600),
    ("hd 7750", 1600),
    ("hd 7770", 2200),
    ("hd 7790", 2900),
    ("hd 7850", 3800),
    ("hd 7870", 4500),
    ("hd 7950", 4700),
    ("hd 7970", 5300),
    ("r7 240", 900),
    ("r7 250", 1200),
    ("r7 260", 2900),
    ("r7 260 x", 3200),
    ("r7 265", 3800),
    ("r7 360", 3100),
    ("r7 370", 4200),
    ("r9 270", 4300),
    ("r9 270 x", 4700),
    ("r9 280", 5400),
    ("r9 280 x", 6000),
    ("r9 285", 5600),
    ("r9 290", 8200),
    ("r9 290 x", 8800),
    ("r9 380", 5900),
    ("r9 380 x", 6200),
    ("r9 390", 8800),
    ("r9 390 x", 9300),
    ("rx 460", 4100),
    ("rx 470", 8000),
    ("rx 480", 8700),
    ("rx 550", 2800),
    ("rx 560", 3700),
    ("rx 570", 6900),
    ("rx 580", 8900),
    ("rx 590", 9400),
    ("vega 56", 13_500),
    ("vega 64", 14_800),
    ("rx 5500 xt", 9000),
    ("rx 5600 xt", 13_500),
    ("rx 5700", 14_700),
    ("rx 5700 xt", 16_900),
    ("rx 6400", 7700),
    ("rx 6500 xt", 9500),
    ("rx 6600", 15_000),
    ("rx 6600 xt", 16_200),
    ("rx 6650 xt", 17_200),
    ("rx 6700 xt", 19_800),
    ("rx 6800", 22_500),
    ("rx 6800 xt", 25_300),
    ("rx 6900 xt", 27_000),
    ("rx 6950 xt", 28_500),
    ("rx 7600", 16_700),
    ("rx 7600 xt", 17_300),
    ("rx 7700 xt", 21_600),
    ("rx 7800 xt", 24_000),
    ("rx 7900 gre", 26_500),
    ("rx 7900 xt", 28_900),
    ("rx 7900 xtx", 31_200),
    ("rx 9070", 26_000),
    ("rx 9070 xt", 27_000),
    ("hd 4000", 400),
    ("hd 4400", 550),
    ("hd 4600", 700),
    ("hd 520", 850),
    ("hd 530", 1000),
    ("hd 620", 1000),
    ("hd 630", 1200),
    ("iris xe", 2700),
    ("arc 380", 6200),
    ("arc 580", 11_000),
    ("arc 750", 13_000),
    ("arc 770", 14_000),
    ("arc 570", 15_000),
    ("arc 580 b", 16_500),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Maker {
    Nvidia,
    Amd,
    Intel,
}

/// Words and numbers, apart even where they are written together: "RX580", "1060Ti", "6GB".
fn pieces(text: &str) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    let mut before = ' ';
    for letter in text.to_lowercase().chars() {
        let joins = (before.is_ascii_digit() && letter.is_ascii_digit())
            || (before.is_alphabetic() && letter.is_alphabetic());
        if letter.is_alphanumeric() {
            match all.last_mut() {
                Some(last) if joins => last.push(letter),
                _ => all.push(letter.into()),
            }
        }
        before = letter;
    }
    // "R9 280" and "R7 370" came apart above, and "(TM)" says nothing.
    let mut whole: Vec<String> = Vec::new();
    for piece in all {
        match whole.last_mut() {
            Some(last) if last == "r" && (piece == "7" || piece == "9") => last.push_str(&piece),
            _ if piece == "tm" => {}
            _ => whole.push(piece),
        }
    }
    whole
}

/// Every card that is named, with its maker and how strong it is.
fn cards_in(text: &str) -> Vec<(Maker, u32)> {
    let pieces = pieces(text);
    let mut found = Vec::new();
    let mut family = None;
    for (at, piece) in pieces.iter().enumerate() {
        match piece.as_str() {
            word @ ("gtx" | "rtx" | "gt" | "rx" | "hd" | "r7" | "r9" | "vega" | "arc") => {
                family = Some(word);
                continue;
            }
            "uhd" => family = Some("hd"),
            "iris" if pieces.get(at + 1).is_some_and(|next| next == "xe") => {
                found.push((Maker::Intel, 2700));
                continue;
            }
            // The next of several: "GTX 970 / 1060" keeps the family, another name ends it.
            "geforce" | "radeon" | "intel" | "nvidia" | "amd" => family = None,
            _ => {}
        }
        let Some(family) = family else { continue };
        if !piece.starts_with(|c: char| c.is_ascii_digit()) {
            continue;
        }
        let mut name = format!("{family} {piece}");
        let mut weaker = false;
        for next in &pieces[at + 1..] {
            match next.as_str() {
                "ti" | "super" | "xt" | "xtx" | "gre" => {
                    name.push(' ');
                    name.push_str(next);
                }
                "x" if family == "r7" || family == "r9" => name.push_str(" x"),
                "m" | "laptop" | "mobile" | "max" => {
                    weaker = true;
                    break;
                }
                _ => break,
            }
        }
        if family == "arc" && at > 0 && pieces[at - 1] == "b" {
            if piece == "580" {
                name.push_str(" b");
            } else if piece != "570" {
                continue;
            }
        }
        let Some(&(_, strength)) = CARDS.iter().find(|(known, _)| *known == name) else {
            continue;
        };
        let maker = match family {
            "gtx" | "rtx" | "gt" => Maker::Nvidia,
            "arc" => Maker::Intel,
            "hd" if matches!(piece.as_str(), "4000" | "4400" | "4600") || piece.len() == 3 => {
                Maker::Intel
            }
            _ => Maker::Amd,
        };
        found.push((maker, if weaker { strength * 3 / 4 } else { strength }));
    }
    found
}

fn intel(tier: u32, model: &str, ending: &str) -> Option<u32> {
    let number: u32 = model.parse().ok()?;
    let generation = match model.len() {
        3 => 1,
        4 if number >= 2000 => number / 1000,
        // 1035G1, 1135G7 and 1240P are written with two figures for the generation.
        4 => number / 100,
        5 => number / 1000,
        _ => return None,
    };
    let row: [u32; 4] = match generation {
        1 => [2000, 2500, 2900, 2900],
        2 => [1800, 4100, 5300, 5300],
        3 => [2300, 4900, 6400, 6400],
        4 | 5 => [3400, 5300, 7100, 7100],
        6 => [4200, 5800, 8000, 8000],
        7 => [4300, 6000, 8700, 8700],
        8 => [6200, 9300, 13_000, 16_000],
        9 => [6800, 9500, 14_500, 18_500],
        10 => [8800, 12_300, 17_000, 20_500],
        11 => [10_500, 17_000, 21_500, 24_000],
        12 => [14_000, 19_500, 31_000, 41_000],
        13 => [14_800, 25_000, 38_000, 50_000],
        14 => [15_500, 25_500, 40_000, 55_000],
        _ => return None,
    };
    let strength = match tier {
        3 => row[0],
        5 => row[1],
        7 => row[2],
        9 => row[3],
        _ => return None,
    };
    Some(for_laptops(strength, ending))
}

fn ryzen(tier: u32, model: &str, ending: &str) -> Option<u32> {
    let number: u32 = model.parse().ok()?;
    let row: [u32; 4] = match (model.len(), number / 1000) {
        (4, 1) => [6300, 12_000, 14_600, 14_600],
        (4, 2) => [6800, 13_000, 15_500, 15_500],
        (4, 3) => [11_500, 17_700, 22_600, 32_000],
        (4, 4) => [11_000, 15_500, 20_000, 24_000],
        (4, 5) => [13_000, 21_500, 26_500, 39_000],
        (4, 7) => [14_000, 27_000, 35_000, 48_000],
        (4, 8) => [15_000, 25_000, 31_000, 31_000],
        (4, 9) => [15_000, 30_000, 37_000, 54_000],
        _ => return None,
    };
    let strength = match tier {
        3 => row[0],
        5 => row[1],
        7 => row[2],
        9 => row[3],
        _ => return None,
    };
    Some(for_laptops(strength, ending))
}

fn for_laptops(strength: u32, ending: &str) -> u32 {
    match ending {
        "u" | "y" | "g" => strength * 45 / 100,
        "p" => strength * 60 / 100,
        "h" | "hq" | "hs" | "hk" | "hx" | "m" | "mq" => strength * 80 / 100,
        _ => strength,
    }
}

/// Every processor that is named. Old ones are only told apart roughly, as anything of today is
/// far beyond them.
fn processors_in(text: &str) -> Vec<(Maker, u32)> {
    let pieces = pieces(text);
    let at = |n: usize| pieces.get(n).map_or("", String::as_str);
    let number = |n: usize| at(n).parse::<u32>().ok();
    let mut found = Vec::new();
    for (n, piece) in pieces.iter().enumerate() {
        let (maker, strength) = match piece.as_str() {
            "i" => {
                let Some(tier) = number(n + 1) else { continue };
                (Maker::Intel, intel(tier, at(n + 2), at(n + 3)))
            }
            "ultra" => {
                let strength = match at(n + 1) {
                    "5" => Some(20_000),
                    "7" => Some(24_000),
                    "9" => Some(30_000),
                    _ => None,
                };
                (Maker::Intel, strength)
            }
            "ryzen" => {
                let Some(tier) = number(n + 1) else { continue };
                // "Ryzen 5 PRO 4650U" too.
                let model = n + if at(n + 2) == "pro" { 3 } else { 2 };
                (Maker::Amd, ryzen(tier, at(model), at(model + 1)))
            }
            "fx" => {
                let strength = number(n + 1).and_then(|model| match model / 1000 {
                    4 => Some(2900),
                    6 => Some(4100),
                    8 => Some(5900),
                    9 => Some(6800),
                    _ => None,
                });
                (Maker::Amd, strength)
            }
            "phenom" => (Maker::Amd, Some(2400)),
            "athlon" => (Maker::Amd, Some(1300)),
            "duo" => (Maker::Intel, Some(1200)),
            "quad" if at(n + 1) != "core" => (Maker::Intel, Some(2000)),
            "pentium" if at(n + 1) == "4" => (Maker::Intel, Some(300)),
            _ => continue,
        };
        found.extend(strength.map(|strength| (maker, strength)));
    }
    found
}

/// Of several that would do, the one of the same maker is asked for, as makers compare with their
/// own best. Else the strongest of them.
fn asked(named: &[(Maker, u32)], maker: Maker) -> Option<u32> {
    let same = (named.iter())
        .filter(|(m, _)| *m == maker)
        .map(|(_, s)| *s)
        .min();
    same.or_else(|| named.iter().map(|(_, s)| *s).max())
}

/// A little weaker is too close to call, as the figures are rough.
fn compare(has: u32, needs: u32) -> Is {
    if has * 100 >= needs * 95 {
        Is::Enough
    } else if has * 100 < needs * 75 {
        Is::Short
    } else {
        Is::Unknown
    }
}

/// An amount of memory such as "8 GB", "512 MB", "8 Go" or "8 ГБ".
fn amounts(text: &str) -> Vec<u64> {
    let pieces = pieces(text);
    (pieces.windows(2))
        .filter_map(|pair| {
            let many: u64 = pair[0].parse().ok()?;
            match pair[1].as_str() {
                "gb" | "go" | "гб" | "gib" => many.checked_mul(GB),
                "mb" | "mo" | "мб" | "mib" => many.checked_mul(MB),
                _ => None,
            }
        })
        .collect()
}

/// The lines by what stands in them, as their names are in the language of the person.
#[derive(Default)]
struct Asked<'a> {
    windows: Option<&'a str>,
    processor: Option<&'a str>,
    memory: Option<u64>,
    graphics: Option<&'a str>,
}

fn read(text: &str) -> Asked<'_> {
    let mut asked = Asked::default();
    for line in text.lines() {
        let value = (line.split_once([':', '：'])).map_or(line, |(_, value)| value.trim());
        let low = value.to_lowercase();
        let is_first = |before: Option<&str>| before.is_none();
        if is_first(asked.windows) && asked.processor.is_none() && low.contains("windows") {
            asked.windows = Some(value);
        } else if is_first(asked.processor)
            && asked.memory.is_none()
            && (!processors_in(value).is_empty() || low.contains("ghz") || low.contains("core"))
        {
            asked.processor = Some(value);
        } else if asked.memory.is_none() && asked.graphics.is_none() && cards_in(value).is_empty() {
            // The first plain amount; the one for the drive stands after the graphics card.
            asked.memory = (value.starts_with(|c: char| c.is_ascii_digit()))
                .then(|| amounts(value).first().copied())
                .flatten();
        } else if is_first(asked.graphics) && asked.memory.is_some() {
            asked.graphics = Some(value);
        }
    }
    asked
}

impl Pc {
    fn windows(&self, asked: &str) -> Is {
        let only_eleven = asked.contains("11")
            && !["10", "8", "7", "Vista", "XP"]
                .iter()
                .any(|older| asked.replace("64", "").contains(older));
        match only_eleven {
            true if self.build < 22_000 => Is::Short,
            _ => Is::Enough,
        }
    }

    fn processor(&self, asked_for: &str) -> Is {
        let named = processors_in(asked_for);
        let own = processors_in(&self.processor).first().copied();
        // "Dual Core 2.4 GHz" names none, and every processor with four threads is beyond it.
        if named.is_empty() {
            let low = asked_for.to_lowercase();
            let old = low.contains("dual") || (low.contains("ghz") && !low.contains("core"));
            return if old && self.threads >= 4 {
                Is::Enough
            } else {
                Is::Unknown
            };
        }
        let Some((maker, has)) = own else {
            let most = named.iter().map(|(_, s)| *s).max().unwrap_or_default();
            return if most <= 2500 && self.threads >= 4 {
                Is::Enough
            } else {
                Is::Unknown
            };
        };
        asked(&named, maker).map_or(Is::Unknown, |needs| compare(has, needs))
    }

    fn graphics(&self, asked_for: &str) -> Is {
        let own = (self.cards.iter())
            .flat_map(|(name, _)| cards_in(name))
            .max_by_key(|(_, strength)| *strength);
        let named = cards_in(asked_for);
        if named.is_empty() {
            // Old games only ask for some memory on the card.
            let most = self.cards.iter().map(|(_, own)| *own).max().unwrap_or(0);
            return match amounts(asked_for).first() {
                Some(&needs) if needs <= 2 * GB && most >= needs && own.is_some() => Is::Enough,
                _ => Is::Unknown,
            };
        }
        let Some((maker, has)) = own else {
            return Is::Unknown;
        };
        asked(&named, maker).map_or(Is::Unknown, |needs| compare(has, needs))
    }

    /// Windows keeps a little for itself, so the whole gigabyte above counts.
    fn memory(&self, needs: u64) -> Is {
        if self.memory.div_ceil(GB) * GB >= needs {
            Is::Enough
        } else {
            Is::Short
        }
    }

    fn judge(&self, text: &str) -> Option<Fits> {
        let asked = read(text);
        // Nothing could be made out of it.
        if asked.memory.is_none() && asked.processor.is_none() {
            return None;
        }
        let parts = [
            (
                Part::Windows,
                asked.windows.map_or(Is::Enough, |a| self.windows(a)),
            ),
            (
                Part::Processor,
                asked.processor.map_or(Is::Unknown, |a| self.processor(a)),
            ),
            (
                Part::Memory,
                asked.memory.map_or(Is::Unknown, |a| self.memory(a)),
            ),
            (
                Part::Graphics,
                asked.graphics.map_or(Is::Unknown, |a| self.graphics(a)),
            ),
        ];
        let those = |is: Is| -> Vec<Part> {
            (parts.iter())
                .filter(|(_, found)| *found == is)
                .map(|(part, _)| *part)
                .collect()
        };
        let (short, unknown) = (those(Is::Short), those(Is::Unknown));
        Some(if !short.is_empty() {
            Fits::No(short)
        } else if [Part::Processor, Part::Graphics]
            .iter()
            .all(|p| unknown.contains(p))
        {
            // Too little of it was understood to say anything.
            return None;
        } else if !unknown.is_empty() {
            Fits::Unknown(unknown)
        } else {
            Fits::Yes
        })
    }

    /// Nothing if the maker said nothing that can be read.
    pub fn fits(&self, least: Option<&str>, recommended: Option<&str>) -> Option<Fits> {
        let best = recommended.and_then(|text| self.judge(text));
        let least = least.and_then(|text| self.judge(text));
        match (least, best) {
            // What is enough for the better is enough for the least.
            (Some(Fits::Yes | Fits::Unknown(_)) | None, Some(Fits::Yes)) => Some(Fits::Well),
            (None, _) => None,
            (least, _) => least,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn laptop() -> Pc {
        Pc {
            processor: "Intel(R) Core(TM) i7-7700HQ CPU @ 2.80GHz".into(),
            threads: 8,
            memory: 32 * GB - 100 * MB,
            cards: vec![
                ("NVIDIA GeForce GTX 1050 Ti".into(), 4 * GB),
                ("Intel(R) HD Graphics 630".into(), 128 * MB),
            ],
            build: 26_300,
        }
    }

    #[test]
    fn names_are_read_however_they_are_written() {
        let strengths = |text| -> Vec<u32> { cards_in(text).into_iter().map(|(_, s)| s).collect() };
        assert_eq!(
            strengths("GeForce GTX 1060 6GB or Radeon RX 580 8GB or Arc A380"),
            [10_000, 8900, 6200]
        );
        assert_eq!(strengths("NVIDIA GTX1060Ti, AMD RX5500XT"), [9000]);
        assert_eq!(strengths("AMD Radeon R9 280X 3GB"), [6000]);
        assert_eq!(strengths("NVIDIA GeForce RTX 3060 Laptop GPU"), [12_750]);
        assert_eq!(strengths("Intel Arc B580"), [16_500]);
        assert!(strengths("1GB VRAM / DirectX 10+ support").is_empty());

        let processors =
            |text| -> Vec<u32> { processors_in(text).into_iter().map(|(_, s)| s).collect() };
        assert_eq!(
            processors("Intel® Core™ i5-2500K / AMD FX-6300"),
            [4100, 4100]
        );
        assert_eq!(
            processors("INTEL CORE I5-8400 or AMD RYZEN 3 3300X"),
            [9300, 11_500]
        );
        assert_eq!(processors("11th Gen Intel(R) Core(TM) i5-1135G7"), [7650]);
        assert_eq!(processors("13th Gen Intel(R) Core(TM) i7-13700K"), [38_000]);
    }

    #[test]
    fn a_game_fits_falls_short_or_is_not_judged() {
        let pc = laptop();
        let say = |text| pc.fits(Some(text), None);
        // An old game.
        assert_eq!(
            say(
                "OS *: Windows 7 SP1\nProcessor: Dual Core 2.4 GHz\nMemory: 4 GB RAM\n\
                 Graphics: 1GB VRAM / DirectX 10+ support\nStorage: 15 GB available space"
            ),
            Some(Fits::Yes)
        );
        // A heavy one, in another language.
        assert_eq!(
            say(
                "ОС: 64-bit Windows 11\nПроцессор: Core i5-8400 / Ryzen 5 2600\n\
                 Оперативная память: 12 GB ОЗУ\n\
                 Видеокарта: GeForce GTX 1660 / Radeon RX 5500 XT 8GB / Arc A580\n\
                 Место на диске: 60 SSD GB\nДополнительно: VRAM 6 GB"
            ),
            Some(Fits::No(vec![Part::Processor, Part::Graphics]))
        );
        // Nobody can say what this card is.
        assert_eq!(
            say(
                "OS: Windows 10\nProcessor: Core i5-4460\nMemory: 8 GB RAM\n\
                 Graphics: Something With Pixels 9000"
            ),
            Some(Fits::Unknown(vec![Part::Graphics]))
        );
        assert_eq!(say("500 mhz processor, 96mb ram, 16mb video card"), None);

        let little = Pc {
            memory: 8 * GB,
            build: 19_045,
            ..laptop()
        };
        let asked = "OS: Windows 11\nProcessor: Core i3-3240\nMemory: 16 GB RAM\n\
                     Graphics: GTX 660";
        assert_eq!(
            little.fits(Some(asked), None),
            Some(Fits::No(vec![Part::Windows, Part::Memory]))
        );
    }

    #[test]
    fn the_recommended_parts_make_it_run_well() {
        let least = "OS: Windows 7\nProcessor: Core 2 Duo\nMemory: 2 GB RAM\n\
                     Graphics: GeForce GTX 460";
        let best = "OS: Windows 10\nProcessor: Core i5-2400\nMemory: 8 GB RAM\n\
                    Graphics: GeForce GTX 760";
        assert_eq!(laptop().fits(Some(least), Some(best)), Some(Fits::Well));
        let much = "OS: Windows 10\nProcessor: Core i9-9900K\nMemory: 8 GB RAM\n\
                    Graphics: GeForce RTX 3080";
        assert_eq!(laptop().fits(Some(least), Some(much)), Some(Fits::Yes));
    }
}
