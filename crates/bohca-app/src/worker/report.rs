//! One text that says what BOHCA and the PC are like, for somebody who looks for a fault.
//! Names and keys are taken out, and the person reads it before it goes anywhere.
use super::{Path, PathBuf};
use bohca_core::report::Cleaner;
use std::fmt::Write as _;

const LAST_LINES: usize = 300;
const LAST_OF_CRASHES: usize = 120;
/// The end of a log is enough, however long it is.
const MOST_READ: u64 = 2 * 1024 * 1024;

fn last_lines(file: &Path, count: usize) -> Vec<String> {
    use std::io::{Read, Seek, SeekFrom};
    let read = || -> std::io::Result<Vec<u8>> {
        let mut file = std::fs::File::open(file)?;
        let size = file.metadata()?.len();
        file.seek(SeekFrom::Start(size.saturating_sub(MOST_READ)))?;
        let mut text = Vec::new();
        file.take(MOST_READ).read_to_end(&mut text)?;
        Ok(text)
    };
    let text = read().unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    let lines: Vec<_> = text.lines().collect();
    (lines.iter().skip(lines.len().saturating_sub(count)))
        .map(|line| (*line).to_owned())
        .collect()
}

/// The newest log of a day; they have the day in their names.
fn newest_log(folder: &Path) -> Option<PathBuf> {
    (std::fs::read_dir(folder).ok()?.flatten())
        .filter(|file| file.file_name().to_string_lossy().starts_with("bohca.log"))
        .map(|file| file.path())
        .max()
}

/// `facts` are lines that the window knows, `names` those of accounts.
pub(super) fn write(logs: &Path, facts: &[String], names: Vec<String>) -> String {
    let of = |name: &str| std::env::var(name).unwrap_or_default();
    let home = of("USERPROFILE");
    let folder = Path::new(&home).file_name();
    let folder = folder.map(|name| name.to_string_lossy().into_owned());
    let own = [of("USERNAME"), of("COMPUTERNAME")];
    let cleaner = Cleaner::new(&home, names.into_iter().chain(own).chain(folder));

    let pc = bohca_platform_windows::pc::this_pc();
    let gib = |bytes: u64| bytes as f64 / (1 << 30) as f64;
    let mut text = format!("BOHCA {}\n", env!("CARGO_PKG_VERSION"));
    let _ = writeln!(text, "Windows build {}", pc.build);
    let _ = writeln!(text, "{} ({} threads)", pc.processor, pc.threads);
    let _ = writeln!(text, "{:.0} GB of memory", gib(pc.memory));
    for (card, memory) in &pc.cards {
        let _ = writeln!(text, "{card} ({:.0} GB)", gib(*memory));
    }
    for fact in facts {
        let _ = writeln!(text, "{fact}");
    }
    for (title, file, count) in [
        (
            "Crashes",
            Some(logs.join("crash.log")).filter(|file| file.exists()),
            LAST_OF_CRASHES,
        ),
        ("Log", newest_log(logs), LAST_LINES),
    ] {
        let _ = writeln!(text, "\n{title}");
        let lines = file
            .map(|file| last_lines(&file, count))
            .unwrap_or_default();
        if lines.is_empty() {
            text.push_str("(nothing)\n");
        }
        for line in lines {
            let _ = writeln!(text, "{line}");
        }
    }
    let lines: Vec<_> = text.lines().map(|line| cleaner.clean(line)).collect();
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_has_the_end_of_the_newest_log_without_names() -> std::io::Result<()> {
        let logs = tempfile::tempdir()?;
        std::fs::write(logs.path().join("bohca.log.2026-12-31"), "yesterday")?;
        let many: String = (0..LAST_LINES + 50)
            .map(|n| format!("line {n} of ada_games\n"))
            .collect();
        std::fs::write(logs.path().join("bohca.log.2027-01-01"), many)?;
        let text = write(
            logs.path(),
            &["Steam: 3 games".into()],
            vec!["ada_games".into()],
        );
        assert!(text.starts_with("BOHCA "));
        assert!(text.contains("Steam: 3 games"));
        assert!(text.contains("line 349 of <name>"));
        assert!(!text.contains("line 49 of") && !text.contains("yesterday"));
        assert!(!text.contains("ada_games"));
        Ok(())
    }
}
