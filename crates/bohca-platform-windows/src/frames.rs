//! Counts the pictures of a game from the events that Windows writes down when a program shows one.
//! Nothing enters the game. Windows lets only members of a group of its own read them.
#[cfg(not(windows))]
use anyhow::{Result, bail};
use bohca_core::frames::{Counter, GameRate};
#[cfg(not(windows))]
use bohca_core::t;
use std::collections::HashMap;

/// Through what a picture was shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    Dxgi,
    Direct3d9,
    /// Every picture passes here, also those of Vulkan and OpenGL.
    Kernel,
}

#[derive(Default)]
struct Game {
    ways: [Counter; 3],
}

impl Game {
    /// The kernel also counts what others draw into the same window, so it is only believed
    /// where the program itself told of much less.
    fn rate(&self) -> Option<GameRate> {
        let [dxgi, nine, kernel] = &self.ways;
        let own = if nine.pictures() > dxgi.pictures() {
            nine
        } else {
            dxgi
        };
        if own.pictures() >= kernel.pictures() / 2 {
            own.rate()
        } else {
            kernel.rate()
        }
    }
}

#[derive(Default)]
struct State {
    /// The program in front, and the game it belongs to.
    front: Option<(u32, String)>,
    games: HashMap<String, Game>,
}

impl State {
    fn picture(&mut self, program: u32, way: Way, at: i64) {
        if let Some((front, game)) = &self.front
            && *front == program
            && let Some(game) = self.games.get_mut(game)
        {
            game.ways[way as usize].picture(at);
        }
    }

    fn front(&mut self, front: Option<(u32, String)>) {
        if self.front == front {
            return;
        }
        if let Some((_, game)) = &front {
            let game = self.games.entry(game.clone()).or_default();
            game.ways.iter_mut().for_each(Counter::pause);
        }
        self.front = front;
    }
}

#[cfg(windows)]
mod native {
    use super::{State, Way};
    use anyhow::{Context, Result, bail, ensure};
    use bohca_core::{frames::GameRate, t};
    use std::{
        ffi::c_void,
        path::PathBuf,
        sync::{Arc, Mutex, MutexGuard, PoisonError, atomic::AtomicBool},
        thread::JoinHandle,
    };
    use windows::{
        Win32::{
            Foundation::{
                CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_SUCCESS, HANDLE,
            },
            Security::{
                CheckTokenMembership, CreateWellKnownSid, GetTokenInformation, LookupAccountSidW,
                PSID, SECURITY_MAX_SID_SIZE, SID_NAME_USE, TOKEN_QUERY, TOKEN_USER, TokenUser,
                WELL_KNOWN_SID_TYPE, WinBuiltinAdministratorsSid, WinBuiltinPerfLoggingUsersSid,
            },
            System::{
                Diagnostics::Etw::{
                    CONTROLTRACE_HANDLE, CloseTrace, ControlTraceW, ENABLE_TRACE_PARAMETERS,
                    EVENT_CONTROL_CODE_ENABLE_PROVIDER, EVENT_FILTER_DESCRIPTOR,
                    EVENT_FILTER_TYPE_EVENT_ID, EVENT_RECORD, EVENT_TRACE_CONTROL_STOP,
                    EVENT_TRACE_LOGFILEW, EVENT_TRACE_PROPERTIES, EVENT_TRACE_REAL_TIME_MODE,
                    EnableTraceEx2, OpenTraceW, PROCESS_TRACE_MODE_EVENT_RECORD,
                    PROCESS_TRACE_MODE_REAL_TIME, PROCESSTRACE_HANDLE, ProcessTrace, StartTraceW,
                    WNODE_FLAG_TRACED_GUID,
                },
                SystemInformation::GetSystemDirectoryW,
                Threading::{GetCurrentProcess, OpenProcessToken},
            },
        },
        core::{BOOL, GUID, HSTRING, PCWSTR, PWSTR},
    };

    const NAME: &str = "BOHCA frame rate";
    const DXGI: GUID = GUID::from_u128(0xca11c036_0102_4a2d_a6ad_f03cfed5d3c9);
    const DIRECT3D9: GUID = GUID::from_u128(0x783aca0a_790e_4d7f_8451_aa850511c6b9);
    const KERNEL: GUID = GUID::from_u128(0x802ec45a_1e99_4b83_9920_87c98277ba9d);
    /// The start of a Present, the same with several layers, and the kernel's word for both.
    const PRESENT: u16 = 42;
    const PRESENT_LAYERS: u16 = 55;
    const PRESENT_NINE: u16 = 1;
    const PRESENT_KERNEL: u16 = 184;
    const KERNEL_PRESENTS: u64 = 0x800_0000;
    const ONLY_A_TEST: u32 = 1;

    /// Measures for as long as it lives.
    pub struct Meter {
        state: Arc<Mutex<State>>,
        session: CONTROLTRACE_HANDLE,
        trace: PROCESSTRACE_HANDLE,
        thread: Option<JoinHandle<()>>,
    }

    /// Room for the description of a session and its name behind it.
    struct About(Vec<u64>);
    impl About {
        fn new() -> Self {
            let size = size_of::<EVENT_TRACE_PROPERTIES>() + 2 * 2 * 128;
            let mut about = Self(vec![0; size.div_ceil(8)]);
            let size = (about.0.len() * 8) as u32;
            // SAFETY: the memory is large enough, aligned for the struct, and all zero.
            let all = unsafe { &mut *about.get() };
            all.Wnode.BufferSize = size;
            all.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
            all.Wnode.ClientContext = 1;
            all.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
            all.BufferSize = 64;
            all.FlushTimer = 1;
            all.LoggerNameOffset = size_of::<EVENT_TRACE_PROPERTIES>() as u32;
            about
        }
        fn get(&mut self) -> *mut EVENT_TRACE_PROPERTIES {
            self.0.as_mut_ptr().cast()
        }
    }

    fn stop(session: CONTROLTRACE_HANDLE) {
        let name = HSTRING::from(NAME);
        // SAFETY: the description has room for what Windows writes back.
        let _ =
            unsafe { ControlTraceW(session, &name, About::new().get(), EVENT_TRACE_CONTROL_STOP) };
    }

    fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
        state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    impl Meter {
        pub fn start() -> Result<Self> {
            let name = HSTRING::from(NAME);
            let mut session = CONTROLTRACE_HANDLE::default();
            // SAFETY: all pointers are to locals with the sizes they say.
            let begin = |session: &mut CONTROLTRACE_HANDLE| unsafe {
                StartTraceW(session, &name, About::new().get())
            };
            let mut begun = begin(&mut session);
            if begun == ERROR_ALREADY_EXISTS {
                // Left behind by a BOHCA that was ended.
                stop(CONTROLTRACE_HANDLE::default());
                begun = begin(&mut session);
            }
            ensure!(begun != ERROR_ACCESS_DENIED, t!("frames.not_allowed"));
            begun.ok().context("StartTrace")?;
            let state = Arc::new(Mutex::new(State::default()));
            let mut meter = Self {
                state,
                session,
                trace: PROCESSTRACE_HANDLE { Value: u64::MAX },
                thread: None,
            };
            for (provider, keyword, events) in [
                (DXGI, 0, &[PRESENT, PRESENT_LAYERS][..]),
                (DIRECT3D9, 0, &[PRESENT_NINE]),
                (KERNEL, KERNEL_PRESENTS, &[PRESENT_KERNEL]),
            ] {
                enable(session, &provider, keyword, events)?;
            }
            let mut name: Vec<u16> = NAME.encode_utf16().chain([0]).collect();
            let mut source = EVENT_TRACE_LOGFILEW {
                LoggerName: PWSTR(name.as_mut_ptr()),
                Context: Arc::as_ptr(&meter.state).cast_mut().cast(),
                ..Default::default()
            };
            source.Anonymous1.ProcessTraceMode =
                PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
            source.Anonymous2.EventRecordCallback = Some(heard);
            // SAFETY: the texts live through the call; the state lives until the thread ended.
            let trace = unsafe { OpenTraceW(&mut source) };
            if trace.Value == u64::MAX {
                return Err(windows::core::Error::from_thread()).context("OpenTrace");
            }
            meter.trace = trace;
            let state = meter.state.clone();
            meter.thread = Some(
                std::thread::Builder::new()
                    .name("bohca-frames".into())
                    .spawn(move || {
                        // SAFETY: the handle is open until this has returned.
                        let ended = unsafe { ProcessTrace(&[trace], None, None) };
                        if ended != ERROR_SUCCESS {
                            tracing::warn!(code = ended.0, "Frame rates are no longer measured");
                        }
                        drop(state);
                    })?,
            );
            Ok(meter)
        }

        /// The program in front, if it belongs to a game.
        pub fn front(&self, front: Option<(u32, String)>) {
            lock(&self.state).front(front);
        }

        pub fn so_far(&self, game: &str) -> Option<GameRate> {
            lock(&self.state).games.get(game)?.rate()
        }

        /// The game is over.
        pub fn finish(&self, game: &str) -> Option<GameRate> {
            let mut state = lock(&self.state);
            state.front.take_if(|(_, front)| front == game);
            state.games.remove(game)?.rate()
        }
    }

    impl Drop for Meter {
        fn drop(&mut self) {
            stop(self.session);
            if self.trace.Value != u64::MAX {
                // SAFETY: opened in `start`, closed once. This also ends the thread.
                let _ = unsafe { CloseTrace(self.trace) };
            }
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    fn enable(
        session: CONTROLTRACE_HANDLE,
        provider: &GUID,
        keyword: u64,
        events: &[u16],
    ) -> Result<()> {
        // Whether to let them in, nothing, how many, and which.
        let mut only: Vec<u16> = vec![1, events.len() as u16];
        only.extend(events);
        let mut filter = EVENT_FILTER_DESCRIPTOR {
            Ptr: only.as_ptr() as u64,
            Size: size_of_val(&only[..]) as u32,
            Type: EVENT_FILTER_TYPE_EVENT_ID,
        };
        let wanted = ENABLE_TRACE_PARAMETERS {
            Version: 2,
            EnableFilterDesc: &mut filter,
            FilterDescCount: 1,
            ..Default::default()
        };
        // SAFETY: the filter and its list live through the call.
        unsafe {
            EnableTraceEx2(
                session,
                provider,
                EVENT_CONTROL_CODE_ENABLE_PROVIDER.0,
                5,
                keyword,
                0,
                0,
                Some(&wanted),
            )
        }
        .ok()
        .context("EnableTraceEx2")
    }

    unsafe extern "system" fn heard(event: *mut EVENT_RECORD) {
        // SAFETY: Windows hands over one whole event, whose `UserContext` is the state that
        // outlives the thread this runs on.
        let (event, state) = unsafe {
            let Some(event) = event.as_ref() else { return };
            let Some(state) = event.UserContext.cast::<Mutex<State>>().as_ref() else {
                return;
            };
            (event, state)
        };
        let about = &event.EventHeader;
        let way = match (about.ProviderId, about.EventDescriptor.Id) {
            (DXGI, PRESENT | PRESENT_LAYERS) => Way::Dxgi,
            (DIRECT3D9, PRESENT_NINE) => Way::Direct3d9,
            (KERNEL, PRESENT_KERNEL) => Way::Kernel,
            _ => return,
        };
        // SAFETY: the data is as long as the event says.
        let data = unsafe {
            if event.UserData.is_null() {
                &[]
            } else {
                std::slice::from_raw_parts(
                    event.UserData.cast::<u8>(),
                    usize::from(event.UserDataLength),
                )
            }
        };
        if way == Way::Dxgi && is_a_test(data, about.Flags) {
            return;
        }
        lock(state).picture(about.ProcessId, way, about.TimeStamp);
    }

    /// Games ask now and then whether they can be seen, which shows no picture.
    pub(super) fn is_a_test(data: &[u8], flags: u16) -> bool {
        const OF_32_BIT: u16 = 0x20;
        let chain = if flags & OF_32_BIT == 0 { 8 } else { 4 };
        (data.get(chain..chain + 4))
            .and_then(|flags| flags.try_into().ok())
            .is_some_and(|flags| u32::from_le_bytes(flags) & ONLY_A_TEST != 0)
    }

    struct Sid([u8; SECURITY_MAX_SID_SIZE as usize]);
    impl Sid {
        fn of(kind: WELL_KNOWN_SID_TYPE) -> Result<Self> {
            let mut sid = Self([0; SECURITY_MAX_SID_SIZE as usize]);
            let mut size = SECURITY_MAX_SID_SIZE;
            // SAFETY: the memory has the largest size there is.
            unsafe { CreateWellKnownSid(kind, None, Some(sid.get()), &mut size)? };
            Ok(sid)
        }
        fn get(&mut self) -> PSID {
            PSID(self.0.as_mut_ptr().cast())
        }
    }

    /// Whether Windows lets this program read the events.
    pub fn allowed() -> bool {
        [WinBuiltinPerfLoggingUsersSid, WinBuiltinAdministratorsSid]
            .into_iter()
            .any(|group| {
                let mut is = BOOL::default();
                Sid::of(group).is_ok_and(|mut sid| {
                    // SAFETY: only asks about this program's own token.
                    unsafe { CheckTokenMembership(None, sid.get(), &mut is) }.is_ok()
                }) && is.as_bool()
            })
    }

    /// The domain and the name of a person or a group, as this Windows calls it.
    fn name_of(sid: PSID) -> Result<(String, String)> {
        let (mut name, mut domain) = ([0u16; 256], [0u16; 256]);
        let (mut long, mut domain_long) = (256, 256);
        let mut kind = SID_NAME_USE::default();
        // SAFETY: both texts have the room that the lengths say.
        unsafe {
            LookupAccountSidW(
                PCWSTR::null(),
                sid,
                Some(PWSTR(name.as_mut_ptr())),
                &mut long,
                Some(PWSTR(domain.as_mut_ptr())),
                &mut domain_long,
                &mut kind,
            )?;
        }
        Ok((
            String::from_utf16_lossy(&domain[..domain_long as usize]),
            String::from_utf16_lossy(&name[..long as usize]),
        ))
    }

    fn me() -> Result<String> {
        struct Token(HANDLE);
        impl Drop for Token {
            fn drop(&mut self) {
                // SAFETY: opened below, closed once.
                unsafe {
                    let _ = CloseHandle(self.0);
                }
            }
        }
        let mut token = Token(HANDLE::default());
        let mut room = [0u64; 32];
        let mut size = 0;
        // SAFETY: `room` is aligned and large enough for the struct and any SID behind it.
        let (domain, name) = unsafe {
            OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token.0)?;
            GetTokenInformation(
                token.0,
                TokenUser,
                Some(room.as_mut_ptr().cast::<c_void>()),
                size_of_val(&room) as u32,
                &mut size,
            )?;
            name_of((*room.as_ptr().cast::<TOKEN_USER>()).User.Sid)?
        };
        Ok(format!("{domain}\\{name}"))
    }

    /// What the person is asked to allow: the program and its words.
    pub(super) fn request() -> Result<(PathBuf, String)> {
        let (_, group) = name_of(Sid::of(WinBuiltinPerfLoggingUsersSid)?.get())?;
        let me = me()?;
        ensure!(
            !group.contains('"') && !me.contains('"'),
            t!("frames.not_changed")
        );
        let mut folder = [0u16; 260];
        // SAFETY: writes into a local of that size.
        let long = unsafe { GetSystemDirectoryW(Some(&mut folder)) } as usize;
        ensure!(long > 0 && long < folder.len(), t!("frames.not_changed"));
        let program = PathBuf::from(String::from_utf16_lossy(&folder[..long])).join("net.exe");
        Ok((program, format!("localgroup \"{group}\" \"{me}\" /add")))
    }

    /// Asks Windows, which asks the person, to let this account read the events.
    pub fn ask() -> Result<()> {
        // It answers 2 if the account is in the group already.
        let (program, words) = request()?;
        match crate::game_setup::run(&program, &words, &AtomicBool::new(false))? {
            0 | 2 => Ok(()),
            _ => bail!(t!("frames.not_changed")),
        }
    }
}
#[cfg(windows)]
pub use native::{Meter, allowed, ask};

#[cfg(not(windows))]
pub struct Meter;
#[cfg(not(windows))]
impl Meter {
    pub fn start() -> Result<Self> {
        bail!(t!("frames.not_allowed"))
    }
    pub fn front(&self, _: Option<(u32, String)>) {}
    pub fn so_far(&self, _: &str) -> Option<GameRate> {
        None
    }
    pub fn finish(&self, _: &str) -> Option<GameRate> {
        None
    }
}
#[cfg(not(windows))]
pub fn allowed() -> bool {
    false
}
#[cfg(not(windows))]
pub fn ask() -> Result<()> {
    bail!(t!("frames.not_changed"))
}

/// The warmest graphics card in degrees, as its driver tells Windows.
#[cfg(windows)]
pub fn heat() -> Option<f32> {
    use windows::Wdk::Graphics::Direct3D::{
        D3DKMT_ADAPTER_PERFDATA, D3DKMT_ADAPTERINFO, D3DKMT_CLOSEADAPTER, D3DKMT_ENUMADAPTERS2,
        D3DKMT_QUERYADAPTERINFO, D3DKMTCloseAdapter, D3DKMTEnumAdapters2, D3DKMTQueryAdapterInfo,
        KMTQAITYPE_ADAPTERPERFDATA,
    };
    let mut cards = [D3DKMT_ADAPTERINFO::default(); 64];
    let mut list = D3DKMT_ENUMADAPTERS2 {
        NumAdapters: cards.len() as u32,
        pAdapters: cards.as_mut_ptr(),
    };
    // SAFETY: the list has the room it says, and every card that was opened is closed.
    unsafe {
        if D3DKMTEnumAdapters2(&mut list).is_err() {
            return None;
        }
        let known = (list.NumAdapters as usize).min(cards.len());
        (cards[..known].iter())
            .filter_map(|card| {
                let mut facts = D3DKMT_ADAPTER_PERFDATA::default();
                let mut question = D3DKMT_QUERYADAPTERINFO {
                    hAdapter: card.hAdapter,
                    Type: KMTQAITYPE_ADAPTERPERFDATA,
                    pPrivateDriverData: (&raw mut facts).cast(),
                    PrivateDriverDataSize: size_of::<D3DKMT_ADAPTER_PERFDATA>() as u32,
                };
                let answer = D3DKMTQueryAdapterInfo(&mut question);
                let _ = D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER {
                    hAdapter: card.hAdapter,
                });
                // Tenths of a degree. Nothing, or nonsense, comes from drivers that do not know.
                (answer.is_ok() && (100..=1300).contains(&facts.Temperature))
                    .then_some(facts.Temperature as f32 / 10.0)
            })
            .reduce(f32::max)
    }
}
#[cfg(not(windows))]
pub fn heat() -> Option<f32> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Result;

    #[test]
    fn only_the_game_in_front_is_counted_and_by_its_own_way() {
        let mut state = State::default();
        state.picture(7, Way::Dxgi, 1);
        assert!(state.games.is_empty());
        state.front(Some((7, "a".into())));
        for n in 1..=600 {
            state.picture(7, Way::Dxgi, n * 166_667);
            // Another program draws into the same window.
            state.picture(7, Way::Kernel, n * 166_667);
            state.picture(7, Way::Kernel, n * 166_667 + 80_000);
            state.picture(8, Way::Dxgi, n * 166_667 + 9);
        }
        let rate = |state: &State, game: &str| state.games[game].rate().map(|r| r.average.round());
        assert_eq!(rate(&state, "a"), Some(60.0));
        // A game with Vulkan, which only the kernel tells of.
        state.front(Some((9, "b".into())));
        for n in 1..=600 {
            state.picture(9, Way::Kernel, n * 100_000);
        }
        assert_eq!(rate(&state, "b"), Some(100.0));
        state.front(None);
        state.picture(9, Way::Kernel, 700 * 100_000);
        assert_eq!(state.games["b"].ways[2].pictures(), 599);
    }

    #[cfg(windows)]
    #[test]
    fn a_question_is_not_a_picture() {
        let of = |chain: usize, flags: u32| {
            let mut data = vec![0xff; chain];
            data.extend(flags.to_le_bytes());
            data.extend([0; 4]);
            data
        };
        assert!(native::is_a_test(&of(8, 1), 0));
        assert!(!native::is_a_test(&of(8, 0x200), 0));
        assert!(native::is_a_test(&of(4, 1), 0x20));
        assert!(!native::is_a_test(&of(4, 0), 0x20));
        assert!(!native::is_a_test(&[1, 0], 0));
    }

    /// Only looks at what would be asked; nothing is started.
    #[cfg(windows)]
    #[test]
    fn what_is_asked_names_the_group_of_this_windows() -> Result<()> {
        let (program, words) = native::request()?;
        assert!(program.is_file());
        assert!(words.starts_with("localgroup \"") && words.ends_with("\" /add"));
        assert_eq!(words.matches('"').count(), 4);
        Ok(())
    }

    /// Needs an account that may read the events, and something that moves in front.
    #[cfg(windows)]
    #[test]
    #[ignore = "needs rights that are given in the settings"]
    fn the_window_in_front_has_a_frame_rate() -> Result<()> {
        let meter = Meter::start()?;
        let front = crate::overlay::inspect_foreground();
        meter.front(Some((front.pid, "front".into())));
        std::thread::sleep(std::time::Duration::from_secs(10));
        println!("{:?}", meter.finish("front"));
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "asks the graphics cards of this PC"]
    fn a_card_tells_how_warm_it_is() {
        println!("{:?}", heat());
    }
}
