//! Kana-kanji candidates from Windows (`Windows.Data.Text`), fetched on a
//! worker thread so the keyboard never waits for them. The first query after
//! start-up takes about two seconds, so the worker makes one right away.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use windows::core::HSTRING;
use windows::Data::Text::{TextConversionGenerator, TextPredictionGenerator};
use windows::Foundation::Collections::IVectorView;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

use crate::conversion::merge_candidates;

/// Posted to the keyboard window when candidates are ready.
pub const WM_CANDIDATES: u32 = WM_APP + 0x20;

/// Most conversion candidates asked for.
const MAX_CONVERSIONS: u32 = 20;
/// Most predictions asked for.
const MAX_PREDICTIONS: u32 = 10;

/// Candidates of one reading.
pub type Fetched = (String, Vec<String>);

/// Handle to the worker thread.
pub struct Converter {
    requests: Sender<String>,
    result: Arc<Mutex<Option<Fetched>>>,
}

impl Converter {
    /// Starts the worker. Results are announced to `hwnd` with
    /// [`WM_CANDIDATES`].
    pub fn start(hwnd: HWND) -> Self {
        let (requests, receiver) = mpsc::channel();
        let result = Arc::new(Mutex::new(None));
        let shared = Arc::clone(&result);
        let target = hwnd.0 as isize;
        let _ = thread::Builder::new()
            .name("converter".into())
            .spawn(move || worker(receiver, shared, target));
        Self { requests, result }
    }

    /// Asks for the candidates of `reading`. Older pending requests are
    /// skipped by the worker.
    pub fn request(&self, reading: &str) {
        let _ = self.requests.send(reading.to_string());
    }

    /// Takes the latest result, if one arrived.
    pub fn take(&self) -> Option<Fetched> {
        self.result.lock().ok()?.take()
    }
}

/// The Windows generators; either may be missing on a system without
/// Japanese support.
struct Generators {
    conversion: Option<TextConversionGenerator>,
    prediction: Option<TextPredictionGenerator>,
}

impl Generators {
    fn new() -> Self {
        let language = HSTRING::from("ja");
        Self {
            conversion: TextConversionGenerator::Create(&language).ok(),
            prediction: TextPredictionGenerator::Create(&language).ok(),
        }
    }

    fn candidates(&self, reading: &str) -> Vec<String> {
        let input = HSTRING::from(reading);
        let conversions = self
            .conversion
            .as_ref()
            .and_then(|g| {
                let list = g
                    .GetCandidatesWithMaxCountAsync(&input, MAX_CONVERSIONS)
                    .ok()?
                    .join()
                    .ok()?;
                collect(&list)
            })
            .unwrap_or_default();
        let predictions = self
            .prediction
            .as_ref()
            .and_then(|g| {
                let list = g
                    .GetCandidatesWithMaxCountAsync(&input, MAX_PREDICTIONS)
                    .ok()?
                    .join()
                    .ok()?;
                collect(&list)
            })
            .unwrap_or_default();
        merge_candidates(reading, &conversions, &predictions)
    }
}

fn collect(list: &IVectorView<HSTRING>) -> Option<Vec<String>> {
    let size = list.Size().ok()?;
    let mut items = Vec::with_capacity(size as usize);
    for index in 0..size {
        items.push(String::from_utf16_lossy(&list.GetAt(index).ok()?));
    }
    Some(items)
}

fn worker(receiver: Receiver<String>, result: Arc<Mutex<Option<Fetched>>>, target: isize) {
    // WinRT objects need COM on this thread.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let generators = Generators::new();
    // Warm up: the first query loads the dictionary.
    let _ = generators.candidates("あ");

    while let Ok(mut reading) = receiver.recv() {
        // Only the newest reading matters.
        while let Ok(newer) = receiver.try_recv() {
            reading = newer;
        }
        let candidates = generators.candidates(&reading);
        if let Ok(mut slot) = result.lock() {
            *slot = Some((reading, candidates));
        }
        let _ = unsafe {
            PostMessageW(
                Some(HWND(target as *mut _)),
                WM_CANDIDATES,
                WPARAM(0),
                LPARAM(0),
            )
        };
    }
}
