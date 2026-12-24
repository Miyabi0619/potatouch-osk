//! Checks on Windows that `potatouch_tip.dll` inserts text handed to it the
//! way the keyboard does, end to end:
//!
//! 1. adds potatouch to this user's input methods (as the installer does),
//! 2. opens an edit box and makes potatouch its input method,
//! 3. finds the text service's sink window on this thread,
//! 4. sends it the text the way `potatouch.exe` does (`WM_COPYDATA` from a
//!    window of the keyboard's class), and
//! 5. checks that the sink accepted the text and that the edit box holds it,
//! 6. does the same through the keyboard's own code (`potatouch_link::client`,
//!    which finds the sink from the foreground window), and
//! 7. switches to Microsoft IME and checks that the keyboard's code then
//!    reports the text as not taken, which is when the keyboard falls back to
//!    `SendInput`.
//!
//! The DLL must be registered first (`regsvr32`). Prints each step and exits
//! with 1 on failure. CI runs it for the 64-bit and the 32-bit DLL.

#![cfg_attr(not(windows), allow(dead_code))]

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    match harness::run() {
        Ok(()) => {
            println!("PASS");
            std::process::ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("FAIL: {message}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("potatouch-tip-harness only runs on Windows");
}

#[cfg(windows)]
mod harness {
    use std::ffi::c_void;
    use std::time::{Duration, Instant};

    use potatouch_link::{
        COMMIT_ACCEPTED, COPYDATA_COMMIT_TEXT, KEYBOARD_WINDOW_CLASS, PROFILE_GUID, PROFILE_LANGID,
        SINK_WINDOW_CLASS, TEXT_SERVICE_CLSID,
    };
    use windows::core::{s, w, GUID, HSTRING, PCWSTR};
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::System::DataExchange::COPYDATASTRUCT;
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::Ime::ImmDisableIME;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        LoadKeyboardLayoutW, SetFocus, HKL, KLF_ACTIVATE,
    };
    use windows::Win32::UI::TextServices::{
        CLSID_TF_InputProcessorProfiles, CLSID_TF_ThreadMgr, ITfInputProcessorProfileMgr,
        ITfInputProcessorProfiles, ITfThreadMgr, GUID_TFCAT_TIP_KEYBOARD, TF_INPUTPROCESSORPROFILE,
        TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE, TF_IPPMF_FORPROCESS, TF_PROFILETYPE_INPUTPROCESSOR,
        TF_PROFILETYPE_KEYBOARDLAYOUT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowExW,
        GetForegroundWindow, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
        PeekMessageW, RegisterClassW, SendMessageW, SetForegroundWindow, SetWindowTextW,
        ShowWindow, TranslateMessage, HWND_MESSAGE, MSG, PM_REMOVE, SW_SHOW, WINDOW_EX_STYLE,
        WM_COPYDATA, WNDCLASSW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
    };

    /// Text typed through the text service.
    const TEXT: &str = "ぽてとテスト";

    /// Text typed through the keyboard's own code path.
    const CLIENT_TEXT: &str = "けんしょう";

    pub fn run() -> Result<(), String> {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
            .ok()
            .map_err(|error| format!("CoInitializeEx: {error}"))?;

        // CI machines have only English; the Japanese profile needs Japanese
        // among this user's input languages.
        install_layout_or_tip("0x0411:00000411;");
        let japanese_layout = match unsafe { LoadKeyboardLayoutW(w!("00000411"), KLF_ACTIVATE) } {
            Ok(layout) => {
                println!("Japanese keyboard layout loaded: {:?}", layout.0);
                layout
            }
            Err(error) => {
                println!("LoadKeyboardLayoutW: {error}");
                HKL::default()
            }
        };
        install_layout_or_tip(&format!(
            "0x{PROFILE_LANGID:04X}:{{{:?}}}{{{:?}}};",
            GUID::from_u128(TEXT_SERVICE_CLSID),
            GUID::from_u128(PROFILE_GUID)
        ));

        // A plain EDIT box, like most Win32 apps: it knows nothing of TSF,
        // and Windows bridges it to TSF (CUAS). Activating TSF ourselves
        // would turn that bridge off and leave TSF an empty context.
        let edit = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("EDIT"),
                w!(""),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                100,
                100,
                400,
                200,
                None,
                None,
                None,
                None,
            )
        }
        .map_err(|error| format!("edit box: {error}"))?;
        unsafe {
            let _ = ShowWindow(edit, SW_SHOW);
            let foreground = SetForegroundWindow(edit).as_bool();
            let _ = SetFocus(Some(edit));
            println!("edit box created, foreground={foreground}");
        }
        pump(Duration::from_millis(300));

        let profiles: ITfInputProcessorProfileMgr = unsafe {
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)
        }
        .map_err(|error| format!("profile manager: {error}"))?;
        // Only to look at TSF's focus; it is not activated here.
        let thread_mgr: ITfThreadMgr =
            unsafe { CoCreateInstance(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER) }
                .map_err(|error| format!("thread manager: {error}"))?;
        print_active_profile(&profiles);
        print_profiles(&profiles);
        if let Err(error) = activate_potatouch(&profiles) {
            // Tells a broken registration apart from a machine where TSF
            // cannot switch input methods at all.
            try_microsoft_ime(&profiles);
            return Err(error);
        }
        println!("profile activated");
        pump(Duration::from_millis(300));
        print_active_profile(&profiles);

        unsafe {
            let _ = SetFocus(None);
        }
        pump(Duration::from_millis(100));
        unsafe {
            let _ = SetFocus(Some(edit));
        }
        pump(Duration::from_millis(300));
        report_focus(&thread_mgr);

        let sink = wait_for_sink(Duration::from_secs(5))
            .ok_or("no sink window on this thread: the text service did not start")?;
        println!("sink window found");

        let sender = keyboard_window()?;
        let units: Vec<u16> = TEXT.encode_utf16().collect();
        let data = COPYDATASTRUCT {
            dwData: COPYDATA_COMMIT_TEXT,
            cbData: (units.len() * 2) as u32,
            lpData: units.as_ptr() as *mut c_void,
        };
        let answer = unsafe {
            SendMessageW(
                sink,
                WM_COPYDATA,
                Some(WPARAM(sender.0 as usize)),
                Some(LPARAM(&data as *const COPYDATASTRUCT as isize)),
            )
        };
        println!("sink answered {}", answer.0);
        pump(Duration::from_millis(300));

        let typed = window_text(edit);
        println!("edit box holds {typed:?}");
        if answer.0 != COMMIT_ACCEPTED {
            return Err(format!(
                "the sink did not accept the text (answer {})",
                answer.0
            ));
        }
        if typed != TEXT {
            return Err(format!(
                "expected {TEXT:?} in the edit box, found {typed:?}"
            ));
        }

        // The keyboard's own code path, from the foreground window.
        unsafe {
            let _ = SetWindowTextW(edit, w!(""));
        }
        let foreground = unsafe { GetForegroundWindow() };
        if foreground != edit {
            return Err(
                "the edit box is not the foreground window, so the keyboard's path cannot be checked"
                    .to_owned(),
            );
        }
        let log = |line: &str| println!("  {line}");
        let taken = potatouch_link::client::commit(CLIENT_TEXT, sender, &log);
        pump(Duration::from_millis(300));
        let typed = window_text(edit);
        println!("keyboard path: taken={taken}, edit box holds {typed:?}");
        if !taken || typed != CLIENT_TEXT {
            return Err(format!(
                "keyboard path: expected {CLIENT_TEXT:?} taken, found taken={taken} and {typed:?}"
            ));
        }

        // Where potatouch is not the input method there is no sink, so the
        // keyboard must hear "not taken" and type the text itself. Switch
        // this thread away from potatouch if TSF allows it; CI machines may
        // refuse, and then a window on a thread without any input method
        // stands in for such an app.
        let taken = match switch_away_from_potatouch(&profiles, japanese_layout) {
            Ok(()) => {
                pump(Duration::from_millis(500));
                print_active_profile(&profiles);
                potatouch_link::client::commit(CLIENT_TEXT, sender, &log)
            }
            Err(error) => {
                println!("{error}; using a window on a thread without an input method");
                commit_to_plain_window(sender, &log)?
            }
        };
        println!("without potatouch: taken={taken}");
        if taken {
            return Err("the text was reported taken where potatouch is not active".to_owned());
        }
        Ok(())
    }

    /// Opens a window on a new thread that has no input method at all, makes
    /// it the foreground window, and hands it text with the keyboard's code.
    fn commit_to_plain_window(sender: HWND, log: &dyn Fn(&str)) -> Result<bool, String> {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::{mpsc, Arc};

        let stop = Arc::new(AtomicBool::new(false));
        let (ready, window) = mpsc::channel::<isize>();
        let worker = {
            let stop = stop.clone();
            std::thread::spawn(move || unsafe {
                let _ = ImmDisableIME(GetCurrentThreadId());
                let hwnd = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("STATIC"),
                    w!("no input method"),
                    WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                    150,
                    150,
                    300,
                    150,
                    None,
                    None,
                    None,
                    None,
                )
                .map(|hwnd| hwnd.0 as isize)
                .unwrap_or(0);
                let _ = ready.send(hwnd);
                let mut message = MSG::default();
                while !stop.load(Ordering::SeqCst) {
                    while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                        let _ = TranslateMessage(&message);
                        DispatchMessageW(&message);
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                if hwnd != 0 {
                    let _ = DestroyWindow(HWND(hwnd as *mut c_void));
                }
            })
        };
        let hwnd = window
            .recv()
            .map_err(|_| "the plain window thread stopped".to_owned())?;
        let result = if hwnd == 0 {
            Err("could not open the plain window".to_owned())
        } else {
            let hwnd = HWND(hwnd as *mut c_void);
            unsafe {
                let _ = SetForegroundWindow(hwnd);
            }
            pump(Duration::from_millis(300));
            if unsafe { GetForegroundWindow() } != hwnd {
                Err("the plain window did not become the foreground window".to_owned())
            } else {
                Ok(potatouch_link::client::commit(CLIENT_TEXT, sender, log))
            }
        };
        stop.store(true, Ordering::SeqCst);
        let _ = worker.join();
        result
    }

    /// Says whether TSF has a focused document on this thread, for the log.
    fn report_focus(thread_mgr: &ITfThreadMgr) {
        match unsafe { thread_mgr.GetFocus() } {
            Ok(document) => match unsafe { document.GetTop() } {
                Ok(_) => println!("TSF focus: a document with a context"),
                Err(error) => println!("TSF focus: a document without a context: {error}"),
            },
            Err(error) => println!("TSF focus: none ({error})"),
        }
    }

    /// Makes potatouch the input method of this process. Tries the newer
    /// profile manager first, then the older language profile call.
    fn activate_potatouch(profiles: &ITfInputProcessorProfileMgr) -> Result<(), String> {
        let clsid = GUID::from_u128(TEXT_SERVICE_CLSID);
        let profile = GUID::from_u128(PROFILE_GUID);
        let newer = unsafe {
            profiles.ActivateProfile(
                TF_PROFILETYPE_INPUTPROCESSOR,
                PROFILE_LANGID,
                &clsid,
                &profile,
                HKL::default(),
                TF_IPPMF_FORPROCESS | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE,
            )
        };
        let Err(newer) = newer else {
            return Ok(());
        };
        println!("ActivateProfile: {newer}");
        let older: ITfInputProcessorProfiles = unsafe {
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)
        }
        .map_err(|error| format!("profiles: {error}"))?;
        unsafe {
            if let Err(error) = older.ChangeCurrentLanguage(PROFILE_LANGID) {
                println!("ChangeCurrentLanguage: {error}");
            }
            older.ActivateLanguageProfile(&clsid, PROFILE_LANGID, &profile)
        }
        .map_err(|error| format!("ActivateProfile: {newer}; ActivateLanguageProfile: {error}"))
    }

    /// Lists the Japanese profiles TSF knows, with whether each is enabled.
    fn print_profiles(profiles: &ITfInputProcessorProfileMgr) {
        let list = match unsafe { profiles.EnumProfiles(PROFILE_LANGID) } {
            Ok(list) => list,
            Err(error) => {
                println!("EnumProfiles: {error}");
                return;
            }
        };
        loop {
            let mut entry = [TF_INPUTPROCESSORPROFILE::default()];
            let mut fetched = 0u32;
            if unsafe { list.Next(&mut entry, &mut fetched) }.is_err() || fetched == 0 {
                break;
            }
            let entry = &entry[0];
            println!(
                "profile: type={} clsid={:?} profile={:?} flags={:#x}",
                entry.dwProfileType, entry.clsid, entry.guidProfile, entry.dwFlags
            );
        }
    }

    /// Tries to switch to Microsoft IME, for the log only.
    fn try_microsoft_ime(profiles: &ITfInputProcessorProfileMgr) {
        let result = switch_to_microsoft_ime(profiles);
        println!("switching to Microsoft IME instead: {result:?}");
    }

    /// Switches this process to Microsoft IME.
    fn switch_to_microsoft_ime(profiles: &ITfInputProcessorProfileMgr) -> Result<(), String> {
        let clsid = GUID::from_u128(0x03b5835f_f03c_411b_9ce2_aa23e1171e36);
        let profile = GUID::from_u128(0xa76c93d9_5523_4e90_aafa_4db112f9ac76);
        let result = unsafe {
            profiles.ActivateProfile(
                TF_PROFILETYPE_INPUTPROCESSOR,
                PROFILE_LANGID,
                &clsid,
                &profile,
                HKL::default(),
                TF_IPPMF_FORPROCESS | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE,
            )
        };
        result.map_err(|error| format!("switching to Microsoft IME: {error}"))
    }

    /// Makes something other than potatouch the input method: Microsoft IME
    /// if it can, else the plain Japanese keyboard layout.
    fn switch_away_from_potatouch(
        profiles: &ITfInputProcessorProfileMgr,
        japanese_layout: HKL,
    ) -> Result<(), String> {
        let Err(ime) = switch_to_microsoft_ime(profiles) else {
            println!("switched to Microsoft IME");
            return Ok(());
        };
        println!("{ime}");
        // A keyboard layout profile has no CLSID or profile GUID: both are
        // GUID_NULL, passed by pointer like any other.
        let none = GUID::zeroed();
        unsafe {
            profiles.ActivateProfile(
                TF_PROFILETYPE_KEYBOARDLAYOUT,
                PROFILE_LANGID,
                &none,
                &none,
                japanese_layout,
                TF_IPPMF_FORPROCESS | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE,
            )
        }
        .map(|()| println!("switched to the Japanese keyboard layout"))
        .map_err(|error| format!("switching to the Japanese keyboard layout: {error}"))
    }

    /// Adds a keyboard layout or text service to this user's input methods,
    /// as the installer does for potatouch.
    fn install_layout_or_tip(entry: &str) {
        type InstallLayoutOrTip = unsafe extern "system" fn(PCWSTR, u32) -> i32;
        let profile = HSTRING::from(entry);
        unsafe {
            let Ok(input) = LoadLibraryW(w!("input.dll")) else {
                println!("input.dll not found");
                return;
            };
            let Some(function) = GetProcAddress(input, s!("InstallLayoutOrTip")) else {
                println!("InstallLayoutOrTip not found");
                return;
            };
            let function: InstallLayoutOrTip = std::mem::transmute(function);
            let ok = function(PCWSTR(profile.as_ptr()), 0);
            println!("InstallLayoutOrTip({profile:?}) -> {ok}");
        }
    }

    fn print_active_profile(profiles: &ITfInputProcessorProfileMgr) {
        let mut active = TF_INPUTPROCESSORPROFILE::default();
        match unsafe { profiles.GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut active) } {
            Ok(()) => println!(
                "active keyboard profile: langid={:#06x} clsid={:?}",
                active.langid, active.clsid
            ),
            Err(error) => println!("GetActiveProfile: {error}"),
        }
    }

    /// Runs this thread's messages for `duration`.
    fn pump(duration: Duration) {
        let end = Instant::now() + duration;
        let mut message = MSG::default();
        while Instant::now() < end {
            unsafe {
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// The text service's sink window on this thread, waiting up to `limit`.
    fn wait_for_sink(limit: Duration) -> Option<HWND> {
        let end = Instant::now() + limit;
        let thread = unsafe { GetCurrentThreadId() };
        let class = HSTRING::from(SINK_WINDOW_CLASS);
        while Instant::now() < end {
            let mut after: Option<HWND> = None;
            while let Ok(sink) = unsafe {
                FindWindowExW(
                    Some(HWND_MESSAGE),
                    after,
                    PCWSTR(class.as_ptr()),
                    PCWSTR::null(),
                )
            } {
                if unsafe { GetWindowThreadProcessId(sink, None) } == thread {
                    return Some(sink);
                }
                after = Some(sink);
            }
            pump(Duration::from_millis(100));
        }
        None
    }

    /// A window of the keyboard's class, which the sink requires as sender.
    fn keyboard_window() -> Result<HWND, String> {
        unsafe extern "system" fn window_proc(
            hwnd: HWND,
            message: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> windows::Win32::Foundation::LRESULT {
            unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
        }
        let class = HSTRING::from(KEYBOARD_WINDOW_CLASS);
        unsafe {
            let window_class = WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                lpszClassName: PCWSTR(class.as_ptr()),
                ..Default::default()
            };
            RegisterClassW(&window_class);
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                &class,
                &class,
                Default::default(),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
        }
        .map_err(|error| format!("keyboard window: {error}"))
    }

    fn window_text(hwnd: HWND) -> String {
        unsafe {
            let length = GetWindowTextLengthW(hwnd).max(0) as usize;
            let mut buffer = vec![0u16; length + 1];
            let copied = GetWindowTextW(hwnd, &mut buffer).max(0) as usize;
            String::from_utf16_lossy(&buffer[..copied])
        }
    }
}
