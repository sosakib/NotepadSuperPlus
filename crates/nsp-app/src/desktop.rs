//! What the system offers and asks for: showing the blurred desktop behind the window, the
//! wishes for less transparency and less motion, and the icon it shows for the app.
//!
//! The desktop only shines through where the system blurs it. A sharp picture of other
//! windows behind text would make it hard to read, so everywhere else the window paints a
//! background of its own.

/// What people have set up for the whole computer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wishes {
    pub less_transparency: bool,
    pub less_motion: bool,
}

/// Whether the window should be created so that it can show the desktop. It can't be added
/// later. `NSP_DESKTOP=on` and `off` decide it by hand.
pub fn can_show() -> bool {
    match std::env::var("NSP_DESKTOP").as_deref() {
        Ok("on") => true,
        Ok("off") => false,
        _ => system::can_blur(),
    }
}

pub fn wishes() -> Wishes {
    system::wishes()
}

/// Asks the system to blur what is behind the window, or to stop.
pub fn blur(frame: &eframe::Frame, on: bool, dark: bool) {
    if let Some(window) = frame.winit_window() {
        system::blur(window, on, dark);
    }
}

/// The logo as a picture, by day or by night.
pub fn logo(night: bool) -> &'static [u8] {
    if night {
        include_bytes!("../assets/logo-dark.png")
    } else {
        include_bytes!("../assets/logo.png")
    }
}

/// The logo for the title bar, a simpler drawing.
pub fn mark(night: bool) -> &'static [u8] {
    if night {
        include_bytes!("../assets/mark-dark.png")
    } else {
        include_bytes!("../assets/mark.png")
    }
}

/// Changes the icon that the system shows for the running app: in the taskbar, the Dock and
/// where one switches between windows. What stands for the app while it is closed was put
/// there by the installer and stays.
pub fn wear(frame: &eframe::Frame, night: bool) {
    if let Some(window) = frame.winit_window() {
        system::wear(window, night);
    }
}

/// Gives the window the corners the system has for it. On Windows it rounds them by itself, and
/// on Linux that is up to the desktop.
pub fn round(frame: &eframe::Frame, full: bool) {
    #[cfg(target_os = "macos")]
    if let Some(window) = frame.winit_window() {
        crate::macos::round(window, full);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (frame, full);
}

type Window = std::sync::Arc<winit::window::Window>;

#[cfg(windows)]
mod system {
    use super::{Window, Wishes};
    use windows_registry::{CURRENT_USER, LOCAL_MACHINE};
    use winit::dpi::PhysicalSize;
    use winit::platform::windows::{BackdropType, IconExtWindows as _, WindowExtWindows as _};
    use winit::window::{Icon, Theme};

    /// The first version whose blurred background covers the whole window: 11, 22H2.
    pub fn can_blur() -> bool {
        LOCAL_MACHINE
            .open(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
            .and_then(|k| k.get_string("CurrentBuildNumber"))
            .ok()
            .and_then(|b| b.parse::<u32>().ok())
            .is_some_and(|b| b >= 22621)
    }

    pub fn wishes() -> Wishes {
        let clear = CURRENT_USER
            .open(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
            .and_then(|k| k.get_u32("EnableTransparency"));
        // "Animation effects" in the settings is the second bit of the fifth byte.
        let moves = CURRENT_USER
            .open(r"Control Panel\Desktop")
            .and_then(|k| k.get_value("UserPreferencesMask"));
        Wishes {
            less_transparency: clear.is_ok_and(|v| v == 0),
            less_motion: moves.is_ok_and(|v| v.get(4).is_some_and(|b| b & 0x02 == 0)),
        }
    }

    /// Both icons are part of the program, `build.rs` puts them there. Each has a drawing for
    /// every size, so none is scaled.
    pub fn wear(w: &Window, night: bool) {
        let number = if night { 2 } else { 1 };
        let icon = |size: f64| {
            let size = (size * w.scale_factor()).round() as u32;
            Icon::from_resource(number, Some(PhysicalSize::new(size, size)))
                .inspect_err(|e| tracing::warn!("the window keeps its icon: {e}"))
                .ok()
        };
        // The title bar and the taskbar.
        if let (Some(small), Some(large)) = (icon(16.0), icon(32.0)) {
            w.set_window_icon(Some(small));
            w.set_taskbar_icon(Some(large));
        }
    }

    pub fn blur(w: &Window, on: bool, dark: bool) {
        // The blur has a light and a dark tone of its own.
        let tone = if dark { Theme::Dark } else { Theme::Light };
        w.set_theme(on.then_some(tone));
        w.set_system_backdrop(if on {
            BackdropType::TransientWindow
        } else {
            BackdropType::None
        });
    }
}

#[cfg(target_os = "macos")]
mod system {
    use super::{Window, Wishes};

    pub fn can_blur() -> bool {
        true
    }

    pub fn wishes() -> Wishes {
        let w = objc2_app_kit::NSWorkspace::sharedWorkspace();
        Wishes {
            less_transparency: w.accessibilityDisplayShouldReduceTransparency(),
            less_motion: w.accessibilityDisplayShouldReduceMotion(),
        }
    }

    pub fn wear(_: &Window, night: bool) {
        crate::macos::wear(night);
    }

    pub fn blur(w: &Window, on: bool, dark: bool) {
        w.set_transparent(on);
        crate::macos::frost(w, on, dark);
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod system {
    use super::{Window, Wishes};
    use x11rb::connection::Connection as _;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, PropMode};
    use x11rb::wrapper::ConnectionExt as _;

    /// Plasma puts this name on the desktop while its blur is on, and looks for it on
    /// windows that want some.
    const BLUR: &[u8] = b"_KDE_NET_WM_BLUR_BEHIND_REGION";

    /// Of the usual desktops, only Plasma blurs behind windows that ask for it.
    pub fn can_blur() -> bool {
        let plasma = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.contains("KDE"));
        plasma && (std::env::var_os("WAYLAND_DISPLAY").is_some() || x11_blurs().unwrap_or(false))
    }

    fn x11_blurs() -> Result<bool, Box<dyn std::error::Error>> {
        let (c, screen) = x11rb::connect(None)?;
        let root = c.setup().roots[screen].root;
        let name = c.intern_atom(true, BLUR)?.reply()?.atom;
        let marks = c.list_properties(root)?.reply()?.atoms;
        Ok(name != 0 && marks.contains(&name))
    }

    /// Plasma, GNOME and others all keep "animations" in the same place for applications.
    pub fn wishes() -> Wishes {
        let moves = std::process::Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", "enable-animations"])
            .output();
        Wishes {
            less_transparency: false,
            less_motion: moves.is_ok_and(|o| o.stdout.trim_ascii() == b"false"),
        }
    }

    /// On X11. Under Wayland the desktop finds the icon by the name of the app, and a window
    /// has no say in it.
    pub fn wear(w: &Window, night: bool) {
        let png: &[u8] = if night {
            include_bytes!("../assets/icon-dark.png")
        } else {
            include_bytes!("../assets/icon.png")
        };
        let icon = image::load_from_memory(png).ok().and_then(|img| {
            let (img, side) = (img.to_rgba8(), img.width());
            winit::window::Icon::from_rgba(img.into_raw(), side, side).ok()
        });
        w.set_window_icon(icon);
    }

    pub fn blur(w: &Window, on: bool, _: bool) {
        // Does it on Wayland, and nothing on X11.
        w.set_blur(on);
        if let Err(e) = x11_blur(w, on) {
            tracing::debug!("no blur behind the window: {e}");
        }
    }

    fn x11_blur(w: &Window, on: bool) -> Result<(), Box<dyn std::error::Error>> {
        use winit::raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
        let id = match w.window_handle()?.as_raw() {
            RawWindowHandle::Xlib(h) => h.window as u32,
            RawWindowHandle::Xcb(h) => h.window.get(),
            _ => return Ok(()),
        };
        let (c, _) = x11rb::connect(None)?;
        let name = c.intern_atom(false, BLUR)?.reply()?.atom;
        if on {
            // An empty list of rectangles means the whole window.
            c.change_property32(PropMode::REPLACE, id, name, AtomEnum::CARDINAL, &[])?;
        } else {
            c.delete_property(id, name)?;
        }
        c.flush()?;
        Ok(())
    }
}
