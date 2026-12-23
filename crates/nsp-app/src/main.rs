//! Notepad Super Plus: a native editor for Markdown, notes and code.

// No console window next to the app on Windows, except while developing.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
// The one exception is the bridge to the Mac application object.
#![deny(unsafe_code)]

mod app;
mod chrome;
mod dialogs;
mod doc;
mod editor;
mod filetype;
mod icons;
mod images;
mod instance;
#[cfg(target_os = "macos")]
mod macos;
mod paint;
mod preview;
#[cfg(any(windows, target_os = "macos"))]
mod shaders;
mod sidebar;
mod style;
mod widgets;

#[cfg(test)]
mod tests;

use app::{NAME, NspApp, Options};
use eframe::egui;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

/// TEMPORARY: compares ways to draw on Windows.
pub fn probe(what: &str) -> bool {
    std::env::var("NSP_PROBE").is_ok_and(|v| v.split(',').any(|v| v == what))
}

const ID: &str = "app.notepadsuperplus";
const HELP: &str = "\
Usage: notepad-super-plus [--new-window] [FILE or FOLDER]...

  --new-window   Don't reuse a window that is already open
  --version      Print the version
  --help         Print this help

Set NSP_DATA_DIR to keep settings in another folder, and NSP_LOG=debug for details.";

fn data_dir() -> Option<PathBuf> {
    match std::env::var_os("NSP_DATA_DIR") {
        Some(d) if !d.is_empty() => std::path::absolute(d).ok(),
        // The folder version 1 used, so an upgrade keeps settings and recent files.
        _ => dirs::data_dir().map(|d| d.join(ID)),
    }
}

fn main() -> ExitCode {
    let start = Instant::now();
    let filter = tracing_subscriber::EnvFilter::try_from_env("NSP_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();

    let mut paths = Vec::new();
    let mut own_window = false;
    for arg in std::env::args_os().skip(1) {
        match arg.to_str() {
            Some("--help" | "-h") => {
                println!("{HELP}");
                return ExitCode::SUCCESS;
            }
            Some("--version" | "-V") => {
                println!("{NAME} {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            Some("--new-window") => own_window = true,
            // macOS adds one of these when an app is started from the Finder.
            Some(s) if s.starts_with("-psn_") => {}
            _ => match nsp_core::files::canonical(&PathBuf::from(&arg)) {
                Ok(p) => paths.push(p),
                Err(e) => tracing::warn!("{e}"),
            },
        }
    }
    let Some(data_dir) = data_dir() else {
        eprintln!("There is no folder for settings. Set NSP_DATA_DIR to choose one.");
        return ExitCode::FAILURE;
    };
    if !own_window && instance::hand_over(&data_dir, &paths) {
        return ExitCode::SUCCESS;
    }
    let listener = if own_window {
        None
    } else {
        instance::listen(&data_dir)
            .inspect_err(|e| tracing::warn!("another start will open its own window: {e}"))
            .ok()
    };

    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"));
    let mut window = egui::ViewportBuilder::default()
        .with_app_id(ID)
        .with_title(NAME)
        .with_inner_size([1180.0, 760.0])
        .with_min_inner_size([640.0, 480.0])
        .with_drag_and_drop(true);
    if let Ok(icon) = icon {
        window = window.with_icon(icon);
    }
    window = if cfg!(target_os = "macos") {
        window
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false)
    } else {
        window.with_decorations(false)
    };
    // Later starts put the window back where it was.
    let place = data_dir.join("window.ron");
    let first_start = !place.exists();
    let native = eframe::NativeOptions {
        viewport: window,
        centered: first_start,
        persistence_path: Some(place),
        #[cfg(any(windows, target_os = "macos"))]
        wgpu_options: graphics(),
        #[cfg(windows)]
        dithering: !probe("nodither"),
        ..Default::default()
    };
    let opts = Options {
        data_dir,
        paths,
        listener,
        first_start,
        bench: std::env::var_os("NSP_BENCH_OUT").map(|p| (start, PathBuf::from(p))),
    };
    let start = move |cc: &eframe::CreationContext<'_>| -> Result<Box<dyn eframe::App>, _> {
        #[cfg(any(windows, target_os = "macos"))]
        if let Some(state) = &cc.wgpu_render_state {
            shaders::prepare(state);
        }
        #[cfg(any(windows, target_os = "macos"))]
        if probe("own")
            && let Some(state) = &cc.wgpu_render_state
        {
            use eframe::egui_wgpu::{Renderer, RendererOptions};
            *state.renderer.write() = Renderer::new(
                &state.device,
                state.target_format,
                RendererOptions {
                    dithering: !probe("nodither"),
                    predictable_texture_filtering: true,
                    ..Default::default()
                },
            );
        }
        Ok(Box::new(NspApp::new(&cc.egui_ctx, opts)))
    };
    match run(native, Box::new(start)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!("{e}");
            let text = format!("The window could not be opened.\n\n{e}");
            rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Error)
                .set_title(NAME)
                .set_description(text)
                .show();
            ExitCode::FAILURE
        }
    }
}

/// The defaults suit games: every driver is loaded at the start, and memory is reserved in
/// large blocks. An editor draws little and should open quickly.
#[cfg(any(windows, target_os = "macos"))]
fn graphics() -> eframe::egui_wgpu::WgpuConfiguration {
    use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetupCreateNew};
    use eframe::wgpu;
    use std::sync::Arc;

    let mut setup = WgpuSetupCreateNew::without_display_handle();
    // Both are part of the system, on every version of it that can run the app.
    // WGPU_BACKEND picks another one if a driver has a fault.
    setup.instance_descriptor.backends =
        wgpu::Backends::from_env().unwrap_or(wgpu::Backends::DX12 | wgpu::Backends::METAL);
    setup.power_preference =
        wgpu::PowerPreference::from_env().unwrap_or(wgpu::PowerPreference::LowPower);
    let describe = setup.device_descriptor;
    setup.device_descriptor = Arc::new(move |adapter| wgpu::DeviceDescriptor {
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        ..describe(adapter)
    });
    let mut surface = eframe::egui_wgpu::SurfaceConfig::HIGH_THROUGHPUT;
    if probe("flags0") {
        setup.instance_descriptor.flags = wgpu::InstanceFlags::empty();
    }
    let dx = &mut setup.instance_descriptor.backend_options.dx12;
    if probe("nowaitable") {
        dx.latency_waitable_object = wgpu::Dx12UseFrameLatencyWaitableObject::None;
    }
    if probe("dontwait") {
        dx.latency_waitable_object = wgpu::Dx12UseFrameLatencyWaitableObject::DontWait;
    }
    if probe("novsync") {
        surface.present_mode = wgpu::PresentMode::AutoNoVsync;
    }
    if probe("latency1") {
        surface.desired_maximum_frame_latency = Some(1);
    }
    WgpuConfiguration {
        surface,
        wgpu_setup: setup.into(),
        ..Default::default()
    }
}

#[cfg(not(target_os = "macos"))]
fn run(native: eframe::NativeOptions, start: eframe::AppCreator<'_>) -> eframe::Result {
    eframe::run_native(ID, native, start)
}

#[cfg(target_os = "macos")]
fn run(native: eframe::NativeOptions, start: eframe::AppCreator<'_>) -> eframe::Result {
    let events = winit::event_loop::EventLoop::<eframe::UserEvent>::with_user_event().build()?;
    macos::install();
    let mut app = eframe::create_native(ID, native, start, &events);
    events.run_app(&mut app)?;
    Ok(())
}
