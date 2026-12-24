//! What macOS asks of an application besides drawing windows.
//!
//! The Finder hands over files with a message to the application's delegate, not with
//! arguments. Quitting (Command Q, the Dock, logging out) goes through the delegate as
//! well and would skip the question about unsaved changes. winit registers the delegate
//! and insists on it, but answers neither message, so both answers are added to its class.
#![expect(unsafe_code, reason = "the Objective-C runtime has no safe interface")]

use objc2::ffi::class_addMethod;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{MainThreadMarker, sel};
use objc2_app_kit::{NSApplication, NSApplicationTerminateReply};
use objc2_foundation::{NSArray, NSURL};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

pub enum Ask {
    Open(Vec<PathBuf>),
    Quit,
}

type Listener = Box<dyn Fn(Ask) + Send>;

/// Files can arrive before the window exists. They wait here until someone listens.
static WAITING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static LISTENER: Mutex<Option<Listener>> = Mutex::new(None);
static UNSAVED: AtomicBool = AtomicBool::new(false);

fn tell(ask: Ask) {
    let listener = LISTENER.lock().unwrap_or_else(PoisonError::into_inner);
    match (&*listener, ask) {
        (Some(f), ask) => f(ask),
        (None, Ask::Open(paths)) => {
            let mut waiting = WAITING.lock().unwrap_or_else(PoisonError::into_inner);
            waiting.extend(paths);
        }
        (None, Ask::Quit) => {}
    }
}

/// Calls `f` for everything macOS asks from now on, and for files that already came.
pub fn listen(f: impl Fn(Ask) + Send + 'static) {
    let mut listener = LISTENER.lock().unwrap_or_else(PoisonError::into_inner);
    let mut waiting = WAITING.lock().unwrap_or_else(PoisonError::into_inner);
    if !waiting.is_empty() {
        f(Ask::Open(std::mem::take(&mut *waiting)));
    }
    *listener = Some(Box::new(f));
}

/// Whether quitting has to ask first.
pub fn set_unsaved(unsaved: bool) {
    UNSAVED.store(unsaved, Ordering::Relaxed);
}

extern "C-unwind" fn open_urls(_: &AnyObject, _: Sel, _: &NSApplication, urls: &NSArray<NSURL>) {
    let paths = urls
        .iter()
        .filter(|u| u.isFileURL())
        .filter_map(|u| u.path())
        .filter_map(|p| nsp_core::files::canonical(&PathBuf::from(p.to_string())).ok())
        .collect();
    tell(Ask::Open(paths));
}

extern "C-unwind" fn should_terminate(
    _: &AnyObject,
    _: Sel,
    _: &NSApplication,
) -> NSApplicationTerminateReply {
    if UNSAVED.load(Ordering::Relaxed) {
        // The window asks what to do and closes itself afterwards.
        tell(Ask::Quit);
        NSApplicationTerminateReply::TerminateCancel
    } else {
        NSApplicationTerminateReply::TerminateNow
    }
}

/// Adds the answers. The event loop has to exist, and must not be running yet.
pub fn install() {
    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    let Some(class) = AnyClass::get(c"WinitApplicationDelegate") else {
        tracing::warn!("files from the Finder won't open: the delegate has another name");
        return;
    };
    let class = std::ptr::from_ref(class).cast_mut();
    type Open = extern "C-unwind" fn(&AnyObject, Sel, &NSApplication, &NSArray<NSURL>);
    type Quit =
        extern "C-unwind" fn(&AnyObject, Sel, &NSApplication) -> NSApplicationTerminateReply;
    // SAFETY: the class is registered, both functions have the signature that AppKit
    // documents for their selector, and the type strings describe those signatures.
    // Adding a method fails without harm if the class already has it.
    let added = unsafe {
        let open: Imp = std::mem::transmute::<Open, Imp>(open_urls);
        let quit: Imp = std::mem::transmute::<Quit, Imp>(should_terminate);
        class_addMethod(class, sel!(application:openURLs:), open, c"v@:@@".as_ptr()).as_bool()
            && class_addMethod(
                class,
                sel!(applicationShouldTerminate:),
                quit,
                c"Q@:@".as_ptr(),
            )
            .as_bool()
    };
    if !added {
        tracing::warn!("the application delegate already answers these messages");
    }
    // AppKit looks at what a delegate can do when it is set.
    let app = NSApplication::sharedApplication(main);
    let delegate = app.delegate();
    app.setDelegate(None);
    app.setDelegate(delegate.as_deref());
}
