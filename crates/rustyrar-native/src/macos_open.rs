//! macOS Finder "open document" handling.
//!
//! winit 0.30 does not register an `NSApplicationDelegate` and does not pass
//! `application:openURLs:` to the app. So a double-click in Finder would start
//! RustyRAR with no file. We install our own delegate and keep the opened paths
//! in a queue. `update()` drains the queue and opens the archive.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSApplicationDelegate};
use objc2_foundation::{NSArray, NSURL};

/// Paths that Finder asked us to open, newest last.
static OPENED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Returns the opened paths and clears the queue.
pub fn take_opened_paths() -> Vec<PathBuf> {
    let mut guard = OPENED.lock().unwrap_or_else(|e| e.into_inner());
    std::mem::take(&mut *guard)
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "RustyRarOpenDelegate"]
    #[ivars = ()]
    struct OpenDelegate;

    unsafe impl NSObjectProtocol for OpenDelegate {}

    unsafe impl NSApplicationDelegate for OpenDelegate {
        #[unsafe(method(application:openURLs:))]
        fn application_open_urls(&self, _application: &NSApplication, urls: &NSArray<NSURL>) {
            let mut collected: Vec<PathBuf> = Vec::new();
            for url in urls.iter() {
                if let Some(path) = url.path() {
                    collected.push(PathBuf::from(path.to_string()));
                }
            }
            if collected.is_empty() {
                return;
            }
            let mut guard = OPENED.lock().unwrap_or_else(|e| e.into_inner());
            guard.extend(collected);
        }
    }
);

impl OpenDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

/// Installs the delegate once. Call on the main thread after the event loop
/// exists (inside the eframe app creator).
pub fn install() {
    static INSTALLED: OnceLock<()> = OnceLock::new();
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    INSTALLED.get_or_init(|| {
        let app = NSApplication::sharedApplication(mtm);
        let delegate = OpenDelegate::new(mtm);
        app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        // The application keeps a weak reference to its delegate, so we must
        // hold it for the life of the process.
        std::mem::forget(delegate);
    });
}
