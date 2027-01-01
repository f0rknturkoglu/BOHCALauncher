//! What this PC is made of: its processor, memory and graphics cards.
use bohca_core::fits::Pc;
use std::sync::OnceLock;

static PC: OnceLock<Pc> = OnceLock::new();

/// Looked up once; asks Windows, so not for the thread that draws.
pub fn this_pc() -> &'static Pc {
    PC.get_or_init(look)
}

/// What was looked up already.
pub fn known() -> Option<&'static Pc> {
    PC.get()
}

#[cfg(not(windows))]
fn look() -> Pc {
    Pc::default()
}

#[cfg(windows)]
fn look() -> Pc {
    use windows::Win32::{
        Graphics::Dxgi::{CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1},
        System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
    };
    use winreg::{RegKey, enums::HKEY_LOCAL_MACHINE};

    let machine = RegKey::predef(HKEY_LOCAL_MACHINE);
    let text = |key: &str, name: &str| -> String {
        (machine.open_subkey(key))
            .and_then(|key| key.get_value(name))
            .unwrap_or_default()
    };
    let mut memory = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: `memory` is live, writable and says its own size.
    let known = unsafe { GlobalMemoryStatusEx(&mut memory) }.is_ok();
    let mut cards = Vec::new();
    // SAFETY: plain questions to Windows about its graphics cards.
    unsafe {
        if let Ok(all) = CreateDXGIFactory1::<IDXGIFactory1>() {
            for card in (0..16).map_while(|n| all.EnumAdapters1(n).ok()) {
                let Ok(about) = card.GetDesc1() else { continue };
                if about.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                    continue;
                }
                let end = (about.Description.iter())
                    .position(|&letter| letter == 0)
                    .unwrap_or(about.Description.len());
                let name = String::from_utf16_lossy(&about.Description[..end]);
                cards.push((name.trim().to_owned(), about.DedicatedVideoMemory as u64));
            }
        }
    }
    Pc {
        processor: text(
            r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
            "ProcessorNameString",
        )
        .trim()
        .to_owned(),
        threads: std::thread::available_parallelism().map_or(0, |n| n.get() as u32),
        memory: if known { memory.ullTotalPhys } else { 0 },
        cards,
        build: text(
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
            "CurrentBuildNumber",
        )
        .parse()
        .unwrap_or_default(),
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn this_pc_is_known() {
        let pc = this_pc();
        assert!(!pc.processor.is_empty() && pc.threads > 0);
        assert!(pc.memory > 1 << 30 && pc.build > 10_000);
    }
}
