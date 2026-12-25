//! What macOS asks of an application besides drawing windows.
//!
//! The Finder hands over files with a message to the application's delegate, not with
//! arguments. Quitting (Command Q, the Dock, logging out) goes through the delegate as
//! well and would skip the question about unsaved changes. winit registers the delegate
//! and insists on it, but answers neither message, so both answers are added to its class.
#![expect(unsafe_code, reason = "the Objective-C runtime has no safe interface")]

use objc2::ffi::class_addMethod;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{AnyThread as _, MainThreadMarker, sel};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization as _, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSApplication, NSApplicationTerminateReply, NSAutoresizingMaskOptions, NSBitmapImageRep,
    NSColorSpace, NSDeviceRGBColorSpace, NSImage, NSTitlebarSeparatorStyle, NSToolbar, NSView,
    NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView,
    NSWindowOrderingMode, NSWindowToolbarStyle,
};
use objc2_foundation::{NSArray, NSBundle, NSSize, NSURL};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use winit::raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
use winit::window::Window;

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

/// The logo with the margin that icons have in the Dock.
///
/// It is handed over as pixels. Reading a PNG would be shorter, but some versions of macOS
/// then load whichever libpng they find, and crash: <https://github.com/emilk/egui/issues/7155>
fn picture(night: bool) -> Option<Retained<NSImage>> {
    let logo = image::load_from_memory(crate::desktop::logo(night)).ok()?;
    let logo = logo.into_rgba8();
    // The tile is 976 of 1024 wide here, and 824 of 1024 there.
    let side = (logo.width() * 976).div_ceil(824);
    let edge = (side - logo.width()) / 2;
    // SAFETY: without planes the picture brings its own memory, in the layout asked for.
    let rep = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            side as isize,
            side as isize,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            side as isize * 4,
            32,
        )?
    };
    let to = rep.bitmapData();
    if to.is_null() {
        return None;
    }
    // SAFETY: that is the memory from above, `side` rows of `side` times four bytes, and
    // nobody else knows it yet.
    let to = unsafe { std::slice::from_raw_parts_mut(to, (side * side * 4) as usize) };
    to.fill(0);
    for (x, y, p) in logo.enumerate_pixels() {
        let at = (((y + edge) * side + x + edge) * 4) as usize;
        let [r, g, b, a] = p.0;
        // Colours are stored with their transparency worked in.
        let faded = |c: u8| ((u16::from(c) * u16::from(a) + 127) / 255) as u8;
        to[at..at + 4].copy_from_slice(&[faded(r), faded(g), faded(b), a]);
    }
    let rep = rep.bitmapImageRepByRetaggingWithColorSpace(&NSColorSpace::sRGBColorSpace())?;
    let size = f64::from(side);
    let image = NSImage::initWithSize(NSImage::alloc(), NSSize::new(size, size));
    image.addRepresentation(&rep);
    Some(image)
}

/// Shows the light or the dark icon in the Dock for as long as the app runs.
pub fn wear(night: bool) {
    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    // The bundle has the light one in every size. A program that was started without its
    // bundle, as after `cargo run`, has none.
    let bundled = NSBundle::mainBundle().bundleIdentifier().is_some();
    let image = if night || !bundled {
        picture(night)
    } else {
        None
    };
    // SAFETY: nothing at all is allowed here and brings the bundle's own icon back.
    unsafe { NSApplication::sharedApplication(main).setApplicationIconImage(image.as_deref()) };
}

/// The view that winit draws into.
fn content(window: &Window) -> Option<Retained<NSView>> {
    let RawWindowHandle::AppKit(handle) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    // SAFETY: the window keeps this view for as long as it lives, and it is borrowed here.
    unsafe { Retained::retain(handle.ns_view.cast::<NSView>().as_ptr()) }
}

/// Gives the window the large round corners that belong to windows with a toolbar, which fit
/// around the panels. The toolbar itself is empty, and presses go through it.
///
/// In full screen the system would pin it over the top of the page, so it is taken away there.
pub fn round(window: &Window, full: bool) {
    let (Some(main), Some(content)) = (MainThreadMarker::new(), content(window)) else {
        return;
    };
    let Some(window) = content.window() else {
        return;
    };
    if full {
        window.setToolbar(None);
    } else {
        window.setToolbar(Some(&NSToolbar::new(main)));
        window.setToolbarStyle(NSWindowToolbarStyle::Unified);
        window.setTitlebarSeparatorStyle(NSTitlebarSeparatorStyle::None);
    }
}

thread_local! {
    /// The view that blurs the desktop. There is one window, and one thread that may touch it.
    static FROST: RefCell<Option<Retained<NSVisualEffectView>>> = const { RefCell::new(None) };
}

/// Lets the blurred desktop show behind the window, or takes it away.
///
/// The blur is a view of the system below everything the app draws. The window server could blur
/// as well, but it rounds its picture less than the window, and a bright line of it would stick
/// out at the four corners. A view is cut by the window itself.
pub fn frost(window: &Window, on: bool, dark: bool) {
    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    FROST.with_borrow_mut(|frost| {
        if !on {
            if let Some(view) = frost.take() {
                view.removeFromSuperview();
            }
            return;
        }
        if frost.is_none() {
            let Some(content) = content(window) else {
                return;
            };
            // SAFETY: the view is part of a window, so the one that holds it is alive.
            let Some(holder) = (unsafe { content.superview() }) else {
                return;
            };
            let view = NSVisualEffectView::initWithFrame(main.alloc(), holder.bounds());
            view.setAutoresizingMask(
                NSAutoresizingMaskOptions::ViewWidthSizable
                    | NSAutoresizingMaskOptions::ViewHeightSizable,
            );
            view.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
            // It would turn grey in a window that isn't in front.
            view.setState(NSVisualEffectState::Active);
            // The clearest one, so that most of the desktop is left.
            view.setMaterial(NSVisualEffectMaterial::HUDWindow);
            holder.addSubview_positioned_relativeTo(
                &view,
                NSWindowOrderingMode::Below,
                Some(&content),
            );
            *frost = Some(view);
        }
        if let Some(view) = frost {
            // SAFETY: both names are constants of AppKit.
            let name = unsafe {
                if dark {
                    NSAppearanceNameDarkAqua
                } else {
                    NSAppearanceNameAqua
                }
            };
            view.setAppearance(NSAppearance::appearanceNamed(name).as_deref());
        }
    });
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
