//! What the full-screen mode and the in-game panel need from Windows: the volume, the song that
//! plays, putting the PC to sleep or turning it off, short sounds, the clock, the batteries and
//! the Wi-Fi.
//! Everything that may take a moment happens on a thread of its own.
use crate::{
    gamepad::{Charge, charges},
    now_playing::{self, Song, Wish},
};
use anyhow::{Context, Result};
use bohca_core::t;
use std::sync::mpsc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Volume {
    pub percent: u8,
    pub muted: bool,
}

impl Volume {
    /// Steps of five from wherever it was. Turning it up or down also ends the silence.
    pub fn stepped(self, up: bool) -> Self {
        let percent = if up {
            (self.percent / 5 * 5 + 5).min(100)
        } else {
            self.percent.div_ceil(5).saturating_sub(1) * 5
        };
        Self {
            percent,
            muted: false,
        }
    }
}

/// A program that plays sound, as Windows' own volume mixer knows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sounding {
    /// The file it was started from, in lower case. All of its windows share one volume.
    pub path: String,
    pub name: String,
    pub volume: Volume,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
}

/// What a person without a taskbar would like to know.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Around {
    /// Nothing when the PC has no battery.
    pub battery: Option<Battery>,
    /// How strong the Wi-Fi is, from 1 to 3. Nothing when the internet comes another way.
    pub wifi: Option<u8>,
    /// One for each controller that tells it.
    pub pads: Vec<Charge>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    Sleep,
    Restart,
    ShutDown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    Move,
    /// There is nothing further in this direction.
    Edge,
    Select,
    Back,
    Launch,
}

#[derive(Clone, Debug)]
pub enum Request {
    ReadVolume,
    SetVolume(Volume),
    /// The volume of each program.
    ReadPrograms,
    /// The path of a program as it was told.
    SetProgram(String, Volume),
    /// What plays in another program.
    ReadSong,
    Song(Wish),
    ReadAround,
    Power(Power),
    Play(Cue),
}

pub enum Reply {
    /// `None` when the PC has nothing to play sound on.
    Volume(Option<Volume>),
    Programs(Vec<Sounding>),
    Song(Option<Song>),
    Around(Around),
    Failed(String),
}

/// Answers until it is dropped.
pub struct Console(mpsc::Sender<Request>);

impl Console {
    pub fn open(reply: impl Fn(Reply) + Send + 'static) -> Result<Self> {
        let (sender, requests) = mpsc::channel();
        std::thread::Builder::new()
            .name("bohca-couch".into())
            .spawn(move || serve(&requests, &reply))?;
        Ok(Self(sender))
    }

    pub fn ask(&self, request: Request) {
        // The thread only ends together with this.
        let _ = self.0.send(request);
    }
}

fn serve(requests: &mpsc::Receiver<Request>, reply: &dyn Fn(Reply)) {
    let mut sounds = None;
    let mut waiting: Option<Request> = None;
    loop {
        let Some(request) = waiting.take().or_else(|| requests.recv().ok()) else {
            return;
        };
        let result = match request {
            Request::ReadVolume => {
                reply(Reply::Volume(system::volume().ok()));
                Ok(())
            }
            Request::SetVolume(volume) => system::set_volume(volume),
            Request::ReadPrograms => {
                reply(Reply::Programs(system::programs().unwrap_or_default()));
                Ok(())
            }
            Request::SetProgram(path, volume) => system::set_program(&path, volume),
            Request::ReadSong => {
                let song = now_playing::read()
                    .inspect_err(|error| tracing::debug!(%error, "The song is unknown"));
                reply(Reply::Song(song.unwrap_or_default()));
                Ok(())
            }
            Request::Song(wish) => now_playing::ask(wish),
            Request::ReadAround => {
                reply(Reply::Around(Around {
                    battery: system::battery(),
                    wifi: system::wifi(),
                    pads: charges(),
                }));
                Ok(())
            }
            Request::Power(power) => system::power(power),
            Request::Play(cue) => {
                // Someone who moves fast hears the last step, not a queue of old ones.
                let mut last = cue;
                while let Ok(next) = requests.try_recv() {
                    match next {
                        Request::Play(cue) => last = cue,
                        other => {
                            waiting = Some(other);
                            break;
                        }
                    }
                }
                sounds.get_or_insert_with(Sounds::new).play(last);
                Ok(())
            }
        };
        if let Err(error) = result {
            reply(Reply::Failed(format!("{error:#}")));
        }
    }
}

const RATE: u32 = 44_100;

/// The sounds, computed once. They are BOHCA's own: a few fading sine tones.
struct Sounds([Vec<u8>; 5]);

impl Sounds {
    fn new() -> Self {
        // Pitch in Hz, start and length in ms, and loudness.
        Self([
            wave(&[(880.0, 0, 38, 0.10)]),
            wave(&[(196.0, 0, 60, 0.10)]),
            wave(&[(660.0, 0, 70, 0.12), (990.0, 45, 110, 0.12)]),
            wave(&[(660.0, 0, 60, 0.10), (440.0, 45, 100, 0.10)]),
            wave(&[
                (392.0, 0, 240, 0.12),
                (587.3, 90, 260, 0.12),
                (784.0, 180, 420, 0.13),
            ]),
        ])
    }

    fn of(&self, cue: Cue) -> &[u8] {
        let [moved, edge, select, back, launch] = &self.0;
        match cue {
            Cue::Move => moved,
            Cue::Edge => edge,
            Cue::Select => select,
            Cue::Back => back,
            Cue::Launch => launch,
        }
    }

    fn play(&self, cue: Cue) {
        system::play(self.of(cue));
    }
}

impl Drop for Sounds {
    fn drop(&mut self) {
        // Windows reads the sound from this memory until it has ended.
        system::silence();
    }
}

/// A WAV file with one channel of 16 bits.
fn wave(tones: &[(f32, u32, u32, f32)]) -> Vec<u8> {
    let samples = |ms: u32| (RATE * ms / 1000) as usize;
    let length = (tones.iter())
        .map(|(_, start, length, _)| samples(start + length))
        .max()
        .unwrap_or(0);
    let mut mixed = vec![0.0f32; length];
    for &(pitch, start, length, loudness) in tones {
        let count = samples(length);
        let place = mixed.iter_mut().skip(samples(start)).take(count);
        for (n, sample) in place.enumerate() {
            let along = n as f32 / count as f32;
            // Without the short rise and the end at zero it would click.
            let shape = (n as f32 / 90.0).min(1.0) * (1.0 - along).powi(2);
            let angle = std::f32::consts::TAU * pitch * n as f32 / RATE as f32;
            *sample += (angle.sin() + 0.25 * (2.0 * angle).sin()) * shape * loudness;
        }
    }
    let size = (length * 2) as u32;
    let mut file = Vec::with_capacity(44 + length * 2);
    file.extend_from_slice(b"RIFF");
    file.extend_from_slice(&(36 + size).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    file.extend_from_slice(&16u32.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&RATE.to_le_bytes());
    file.extend_from_slice(&(RATE * 2).to_le_bytes());
    file.extend_from_slice(&2u16.to_le_bytes());
    file.extend_from_slice(&16u16.to_le_bytes());
    file.extend_from_slice(b"data");
    file.extend_from_slice(&size.to_le_bytes());
    for sample in mixed {
        let value = (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16;
        file.extend_from_slice(&value.to_le_bytes());
    }
    file
}

/// Hours and minutes of the clock on the wall.
pub fn local_time() -> (u16, u16) {
    system::local_time()
}

/// Sleeps, restarts or shuts down. Never forced: a program with unsaved work may ask to wait.
pub fn power(power: Power) -> Result<()> {
    system::power(power)
}

/// Whether the PC runs on its battery, or saves power for another reason.
pub fn saves_power() -> bool {
    system::saves_power()
}

/// What Windows tells about the battery: 128 says that there is none, and 255 that it does not
/// know. 8 is for charging.
fn battery(flags: u8, percent: u8) -> Option<Battery> {
    (flags != 255 && flags & 128 == 0 && percent <= 100).then_some(Battery {
        percent,
        charging: flags & 8 != 0,
    })
}

/// Windows tells up to five bars; the sign has three.
fn strength(bars: u8) -> u8 {
    match bars {
        0..=1 => 1,
        2..=3 => 2,
        _ => 3,
    }
}

#[cfg(windows)]
mod system {
    use super::{Battery, Context, Power, Result, Sounding, Volume, battery as told, strength, t};
    use anyhow::ensure;
    use windows::{
        Networking::Connectivity::NetworkInformation,
        Win32::{
            Foundation::{CloseHandle, HANDLE, LUID},
            Media::Audio::{
                AudioSessionStateExpired, Endpoints::IAudioEndpointVolume, IAudioSessionControl2,
                IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
                PlaySoundW, SND_ASYNC, SND_FLAGS, SND_MEMORY, SND_NODEFAULT, eConsole, eRender,
            },
            Security::{
                AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW,
                SE_PRIVILEGE_ENABLED, SE_SHUTDOWN_NAME, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES,
                TOKEN_QUERY,
            },
            System::{
                Com::{
                    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
                    CoUninitialize,
                },
                Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS, SetSuspendState},
                Shutdown::{EWX_REBOOT, EWX_SHUTDOWN, ExitWindowsEx, SHTDN_REASON_FLAG_PLANNED},
                SystemInformation::GetLocalTime,
                Threading::{GetCurrentProcess, OpenProcessToken},
            },
        },
        core::{Interface, PCWSTR},
    };

    struct Apartment;
    impl Apartment {
        fn new() -> Result<Self> {
            // SAFETY: balanced by the drop on this same thread.
            unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
            Ok(Self)
        }
    }
    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: only exists after a successful `CoInitializeEx` on this thread.
            unsafe { CoUninitialize() }
        }
    }

    /// Runs with the device that plays sound now; it may change at any time.
    fn with_device<T>(work: impl FnOnce(&IAudioEndpointVolume) -> Result<T>) -> Result<T> {
        let _apartment = Apartment::new()?;
        // SAFETY: plain COM calls; every object is released before the apartment ends.
        let device: IAudioEndpointVolume = unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            all.GetDefaultAudioEndpoint(eRender, eConsole)?
                .Activate(CLSCTX_ALL, None)?
        };
        work(&device)
    }

    pub(super) fn volume() -> Result<Volume> {
        with_device(|device| {
            // SAFETY: queries of a live object.
            let (level, muted) =
                unsafe { (device.GetMasterVolumeLevelScalar()?, device.GetMute()?) };
            Ok(Volume {
                percent: (level * 100.0).round().clamp(0.0, 100.0) as u8,
                muted: muted.as_bool(),
            })
        })
    }

    pub(super) fn set_volume(volume: Volume) -> Result<()> {
        with_device(|device| {
            // SAFETY: a live object, a value between 0 and 1, and no event context.
            unsafe {
                device.SetMasterVolumeLevelScalar(
                    f32::from(volume.percent.min(100)) / 100.0,
                    std::ptr::null(),
                )?;
                device.SetMute(volume.muted, std::ptr::null())?;
            }
            Ok(())
        })
        .context(t!("couch.the_volume_cannot_be_changed"))
    }

    /// Goes through everything that plays sound, with the file it belongs to.
    fn for_each_program(
        mut look: impl FnMut(&str, &ISimpleAudioVolume) -> windows::core::Result<()>,
    ) -> Result<()> {
        let _apartment = Apartment::new()?;
        // SAFETY: plain COM calls; every object is released before the apartment ends.
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let manager: IAudioSessionManager2 = all
                .GetDefaultAudioEndpoint(eRender, eConsole)?
                .Activate(CLSCTX_ALL, None)?;
            let sessions = manager.GetSessionEnumerator()?;
            for index in 0..sessions.GetCount()? {
                let Ok(session) = sessions.GetSession(index) else {
                    continue;
                };
                let session: IAudioSessionControl2 = session.cast()?;
                // Windows' own sounds belong to no program.
                if session.IsSystemSoundsSession() == windows::Win32::Foundation::S_OK
                    || session.GetState()? == AudioSessionStateExpired
                {
                    continue;
                }
                let Ok(pid) = session.GetProcessId() else {
                    continue;
                };
                if let Some(path) = crate::process_monitor::process_path(pid) {
                    look(&path, &session.cast()?)?;
                }
            }
        }
        Ok(())
    }

    pub(super) fn programs() -> Result<Vec<Sounding>> {
        let mut found: Vec<Sounding> = Vec::new();
        for_each_program(|path, volume| {
            let key = path.to_lowercase();
            if found.iter().any(|program| program.path == key) {
                return Ok(());
            }
            // SAFETY: queries of a live object.
            let (level, muted) = unsafe { (volume.GetMasterVolume()?, volume.GetMute()?) };
            let file = path.rsplit('\\').next().unwrap_or(path);
            found.push(Sounding {
                name: file.strip_suffix(".exe").unwrap_or(file).to_owned(),
                path: key,
                volume: Volume {
                    percent: (level * 100.0).round().clamp(0.0, 100.0) as u8,
                    muted: muted.as_bool(),
                },
            });
            Ok(())
        })?;
        found.sort_by_key(|program| program.name.to_lowercase());
        Ok(found)
    }

    pub(super) fn set_program(wanted: &str, to: Volume) -> Result<()> {
        for_each_program(|path, volume| {
            if path.to_lowercase() != wanted {
                return Ok(());
            }
            // SAFETY: a live object, a value between 0 and 1, and no event context.
            unsafe {
                let level = f32::from(to.percent.min(100)) / 100.0;
                volume.SetMasterVolume(level, std::ptr::null())?;
                volume.SetMute(to.muted, std::ptr::null())
            }
        })
        .context(t!("couch.the_volume_cannot_be_changed"))
    }

    pub(super) fn power(power: Power) -> Result<()> {
        allow_power().context(t!("couch.windows_refused"))?;
        // Never forced: a program with unsaved work may still ask to wait.
        // SAFETY: neither call takes pointers.
        unsafe {
            match power {
                Power::Sleep => ensure!(
                    SetSuspendState(false, false, false),
                    t!("couch.windows_refused")
                ),
                Power::Restart => ExitWindowsEx(EWX_REBOOT, SHTDN_REASON_FLAG_PLANNED)
                    .context(t!("couch.windows_refused"))?,
                Power::ShutDown => ExitWindowsEx(EWX_SHUTDOWN, SHTDN_REASON_FLAG_PLANNED)
                    .context(t!("couch.windows_refused"))?,
            }
        }
        Ok(())
    }

    struct Token(HANDLE);
    impl Drop for Token {
        fn drop(&mut self) {
            // SAFETY: opened by `allow_power` and closed only here.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }

    /// Everyone at the PC may turn it off, but a program has to say that it wants to.
    fn allow_power() -> Result<()> {
        let mut token = HANDLE::default();
        let mut right = LUID::default();
        // SAFETY: all pointers are to live local values for the duration of each call.
        unsafe {
            OpenProcessToken(
                GetCurrentProcess(),
                TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
                &mut token,
            )?;
            let token = Token(token);
            LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut right)?;
            let wanted = TOKEN_PRIVILEGES {
                PrivilegeCount: 1,
                Privileges: [LUID_AND_ATTRIBUTES {
                    Luid: right,
                    Attributes: SE_PRIVILEGE_ENABLED,
                }],
            };
            AdjustTokenPrivileges(token.0, false, Some(&wanted), 0, None, None)?;
        }
        Ok(())
    }

    pub(super) fn play(wave: &[u8]) {
        // SAFETY: with SND_MEMORY the pointer is a WAV file in memory. It belongs to `Sounds`,
        // which stops the sound before it frees it.
        unsafe {
            let _ = PlaySoundW(
                PCWSTR(wave.as_ptr().cast()),
                None,
                SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
            );
        }
    }

    pub(super) fn silence() {
        // SAFETY: a null sound stops the one that is playing.
        unsafe {
            let _ = PlaySoundW(PCWSTR::null(), None, SND_FLAGS(0));
        }
    }

    pub(super) fn local_time() -> (u16, u16) {
        // SAFETY: takes no arguments.
        let now = unsafe { GetLocalTime() };
        (now.wHour, now.wMinute)
    }

    pub(super) fn saves_power() -> bool {
        let mut status = SYSTEM_POWER_STATUS::default();
        // SAFETY: `status` is live and writable.
        let known = unsafe { GetSystemPowerStatus(&mut status) }.is_ok();
        // 0 means no mains; the flag is Windows' battery saver.
        known && (status.ACLineStatus == 0 || status.SystemStatusFlag == 1)
    }

    pub(super) fn battery() -> Option<Battery> {
        let mut status = SYSTEM_POWER_STATUS::default();
        // SAFETY: `status` is live and writable.
        unsafe { GetSystemPowerStatus(&mut status) }.ok()?;
        told(status.BatteryFlag, status.BatteryLifePercent)
    }

    pub(super) fn wifi() -> Option<u8> {
        // An error when there is no internet.
        let way = NetworkInformation::GetInternetConnectionProfile().ok()?;
        if !way.IsWlanConnectionProfile().ok()? {
            return None;
        }
        Some(strength(way.GetSignalBars().ok()?.Value().ok()?))
    }
}

#[cfg(not(windows))]
mod system {
    use super::{Battery, Power, Result, Sounding, Volume};
    pub(super) fn battery() -> Option<Battery> {
        None
    }
    pub(super) fn wifi() -> Option<u8> {
        None
    }
    pub(super) fn programs() -> Result<Vec<Sounding>> {
        Ok(Vec::new())
    }
    pub(super) fn set_program(_: &str, _: Volume) -> Result<()> {
        anyhow::bail!("not on this system")
    }
    pub(super) fn volume() -> Result<Volume> {
        anyhow::bail!("not on this system")
    }
    pub(super) fn set_volume(_: Volume) -> Result<()> {
        anyhow::bail!("not on this system")
    }
    pub(super) fn power(_: Power) -> Result<()> {
        anyhow::bail!("not on this system")
    }
    pub(super) fn play(_: &[u8]) {}
    pub(super) fn silence() {}
    pub(super) fn local_time() -> (u16, u16) {
        (0, 0)
    }
    pub(super) fn saves_power() -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_volume_moves_in_steps_of_five_and_ends_the_silence() {
        let at = |percent| Volume {
            percent,
            muted: true,
        };
        assert_eq!(at(42).stepped(true).percent, 45);
        assert_eq!(at(42).stepped(false).percent, 40);
        assert_eq!(at(45).stepped(false).percent, 40);
        assert_eq!(at(98).stepped(true).percent, 100);
        assert_eq!(at(3).stepped(false).percent, 0);
        assert_eq!(at(0).stepped(false).percent, 0);
        assert!(!at(50).stepped(true).muted);
    }

    #[test]
    fn sounds_are_quiet_short_wave_files_that_end_in_silence() {
        for sound in Sounds::new().0.iter() {
            assert_eq!(&sound[..4], b"RIFF");
            let size = u32::from_le_bytes([sound[40], sound[41], sound[42], sound[43]]);
            assert_eq!(sound.len(), 44 + size as usize);
            assert!(size > 1000 && size < RATE * 2, "{size}");
            let (samples, _) = sound[44..].as_chunks::<2>();
            let loudest = (samples.iter())
                .map(|s| i16::from_le_bytes(*s).unsigned_abs())
                .max();
            assert!(
                loudest.is_some_and(|l| (1000..12_000).contains(&l)),
                "{loudest:?}"
            );
            assert!((samples.last()).is_some_and(|s| i16::from_le_bytes(*s).abs() < 20));
        }
    }

    #[test]
    fn a_pc_without_a_battery_shows_none() {
        let at = |percent, charging| Some(Battery { percent, charging });
        assert_eq!(battery(128, 255), None);
        assert_eq!(battery(255, 50), None);
        assert_eq!(battery(0, 255), None);
        // High, low and being charged, critical.
        assert_eq!(battery(1, 90), at(90, false));
        assert_eq!(battery(2 | 8, 20), at(20, true));
        assert_eq!(battery(4, 3), at(3, false));
    }

    #[test]
    fn a_wifi_that_works_shows_at_least_one_bar() {
        assert_eq!([0, 1, 2, 3, 4, 5].map(strength), [1, 1, 2, 2, 3, 3]);
    }

    /// Only reads. `cargo test -p bohca-platform-windows -- --ignored --nocapture what_is_around`
    #[test]
    #[ignore = "depends on this PC"]
    fn what_is_around() {
        let _ = charges();
        std::thread::sleep(std::time::Duration::from_secs(1));
        println!(
            "{:?} {:?} {:?}",
            system::battery(),
            system::wifi(),
            charges()
        );
    }

    #[test]
    fn the_clock_is_a_time_of_day() {
        let (hour, minute) = local_time();
        assert!(hour < 24 && minute < 60);
    }
}
