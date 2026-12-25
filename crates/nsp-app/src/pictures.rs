//! Takes pictures of the window for the documentation, and for looking at a change.
//!
//! ```sh
//! NSP_SCENES=assets/screenshots/scenes/screens.txt NSP_PICTURES=/tmp/pictures \
//!     cargo test --release -p notepad-super-plus pictures -- --ignored
//! ```
//!
//! It drives the real window without showing it. The words of a scene are explained in
//! `assets/screenshots/README.md`.

use crate::app::{NspApp, Options};
use eframe::egui::{self, Event, Key, Modifiers, PointerButton, Pos2, pos2, vec2};
use eframe::egui_wgpu::{RenderState, RendererOptions, ScreenDescriptor, WgpuConfiguration};
use eframe::wgpu;
use egui_kittest::kittest::Queryable;
use egui_kittest::{Harness, TestRenderer};
use nsp_core::session::ViewMode;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Paints like the window does: one pass up to each sheet of glass, which then reads what is
/// below it. The painter of the test kit leaves the glass out.
struct Painter(RenderState);

impl Painter {
    fn new() -> Self {
        let setup = eframe::egui_wgpu::WgpuSetupCreateNew::without_display_handle();
        let setup = eframe::egui_wgpu::WgpuSetup::CreateNew(setup);
        let instance = pollster::block_on(setup.new_instance());
        let config = WgpuConfiguration {
            wgpu_setup: setup,
            ..Default::default()
        };
        let options = RendererOptions {
            dithering: true,
            ..Default::default()
        };
        let state = RenderState::create(&config, &instance, None, options);
        Self(pollster::block_on(state).expect("a graphics card"))
    }
}

impl TestRenderer for Painter {
    fn setup_eframe(&self, cc: &mut eframe::CreationContext<'_>, frame: &mut eframe::Frame) {
        cc.wgpu_render_state = Some(self.0.clone());
        frame.wgpu_render_state = Some(self.0.clone());
    }

    fn handle_delta(&mut self, delta: &mut egui::TexturesDelta) {
        let mut r = self.0.renderer.write();
        for (id, images) in delta.set.drain() {
            for image in images {
                r.update_texture(&self.0.device, &self.0.queue, id, &image);
            }
        }
        for id in delta.free.drain() {
            r.free_texture(&id);
        }
    }

    fn render(
        &mut self,
        ctx: &egui::Context,
        output: &egui::FullOutput,
    ) -> Result<image::RgbaImage, String> {
        let RenderState {
            device,
            queue,
            renderer,
            target_format,
            ..
        } = &self.0;
        let ppp = ctx.pixels_per_point();
        let size = ctx.content_rect().size() * ppp;
        let (w, h) = (size.x.round() as u32, size.y.round() as u32);
        let row = (w * 4).next_multiple_of(256);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: *target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let view = texture.create_view(&Default::default());
        let screen = ScreenDescriptor {
            pixels_per_point: ppp,
            size_in_pixels: [w, h],
        };
        let jobs = ctx.tessellate(output.shapes.clone(), ppp);
        let mut encoder = device.create_command_encoder(&Default::default());
        let mut renderer = renderer.write();
        let user = renderer.update_buffers(device, queue, &mut encoder, &jobs, &screen);
        let mut progress = eframe::egui_wgpu::Progress::default();
        let mut load = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
        loop {
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load,
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                ..Default::default()
            });
            let mut pass = pass.forget_lifetime();
            if !renderer.render_some(&mut pass, &jobs, &screen, &mut progress) {
                break;
            }
            drop(pass);
            load = wgpu::LoadOp::Load;
            renderer.paint_backdrop(
                device,
                queue,
                &mut encoder,
                &texture,
                &jobs,
                &screen,
                &progress,
            );
        }
        let layout = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(row),
            rows_per_image: None,
        };
        let to = wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout,
        };
        encoder.copy_texture_to_buffer(texture.as_image_copy(), to, texture.size());
        queue.submit(user.into_iter().chain([encoder.finish()]));
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |r| r.expect("a picture"));
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| e.to_string())?;
        let data = slice.get_mapped_range().map_err(|e| e.to_string())?;
        let mut out: Vec<u8> = data
            .chunks_exact(row as usize)
            .flat_map(|line| &line[..(w * 4) as usize])
            .copied()
            .collect();
        let blue_first = [
            wgpu::TextureFormat::Bgra8Unorm,
            wgpu::TextureFormat::Bgra8UnormSrgb,
        ];
        if blue_first.contains(target_format) {
            for p in out.as_chunks_mut::<4>().0 {
                p.swap(0, 2);
            }
        }
        image::RgbaImage::from_raw(w, h, out).ok_or_else(|| "an odd size".into())
    }
}

/// The three buttons of a window on a Mac. The system draws them, at the place `header` asks for.
fn lights(picture: &mut image::RgbaImage, scale: f32, liquid: bool) {
    let (left, y) = if liquid { (18.0, 27.0) } else { (14.0, 23.0) };
    let r = 7.0 * scale;
    for (i, c) in [[255, 95, 87], [254, 188, 46], [40, 200, 64]]
        .iter()
        .enumerate()
    {
        let (cx, cy) = ((left + 7.0 + 23.0 * i as f32) * scale, y * scale);
        for py in (cy - r) as u32..=(cy + r) as u32 {
            for px in (cx - r) as u32..=(cx + r) as u32 {
                let away = vec2(px as f32 + 0.5 - cx, py as f32 + 0.5 - cy).length();
                let k = (r - away + 0.5).clamp(0.0, 1.0);
                for (p, c) in picture.get_pixel_mut(px, py).0.iter_mut().zip(c) {
                    *p = egui::lerp(f32::from(*p)..=*c as f32, k) as u8;
                }
            }
        }
    }
}

struct Scene {
    h: Harness<'static, NspApp>,
    out: PathBuf,
    at: Pos2,
}

impl Scene {
    fn start(project: &Path, data: &Path, out: PathBuf) -> Self {
        let _ = std::fs::remove_dir_all(data);
        std::fs::create_dir_all(data).unwrap();
        let opts = Options {
            data_dir: data.to_owned(),
            paths: vec![nsp_core::files::canonical(project).unwrap()],
            listener: None,
            first_start: false,
            // The window is then as clear as it would be over a desktop.
            sees_desktop: std::env::var("NSP_DESKTOP").is_ok_and(|v| v == "on"),
            bench: None,
        };
        let h = Harness::builder()
            .with_size(vec2(1240.0, 800.0))
            .with_pixels_per_point(2.0)
            .with_step_dt(1.0 / 60.0)
            .with_max_steps(2)
            .with_render_cursor(false)
            .renderer(Painter::new())
            .build_eframe(move |cc| NspApp::new(cc, opts));
        Self {
            h,
            out,
            at: Pos2::ZERO,
        }
    }

    /// Real time passes as well, because files are read and coloured by other threads.
    fn wait(&mut self, frames: usize) {
        for _ in 0..frames {
            self.h.step();
            std::thread::sleep(Duration::from_millis(3));
        }
    }

    fn point(&mut self, to: Pos2) {
        self.at = to;
        self.h.event(Event::PointerMoved(to));
        self.h.step();
    }

    /// "name#1" is the second one with this name.
    fn find(&self, label: &str) -> Pos2 {
        let (name, n) = label
            .rsplit_once('#')
            .map_or((label, 0), |(a, b)| (a, b.parse().unwrap()));
        let mut all = self.h.query_all_by_label(name);
        let found = all.nth(n);
        let found = found.unwrap_or_else(|| panic!("nothing is called {label:?}"));
        found.rect().center()
    }

    fn press(&mut self) {
        for pressed in [true, false] {
            self.h.event(Event::PointerButton {
                pos: self.at,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            self.wait(2);
        }
    }

    fn run(&mut self, line: &str, project: &Path) {
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        let numbers = || rest.split(' ').map(|n| n.parse::<f32>().unwrap());
        let pair = || {
            let mut n = numbers();
            pos2(n.next().unwrap(), n.next().unwrap())
        };
        match word {
            "theme" => self.h.state_mut().config.theme = rest.into(),
            "menu" => self.h.state_mut().config.menu_style = rest.into(),
            "icon" => self.h.state_mut().config.icon = rest.into(),
            "open" => self.h.state_mut().open(project.join(rest), None),
            "size" => {
                self.h.set_size(pair().to_vec2());
            }
            "scale" => {
                self.h.set_pixels_per_point(rest.parse().unwrap());
            }
            "view" => self.h.state_mut().set_mode(match rest {
                "source" => ViewMode::Source,
                "preview" => ViewMode::Preview,
                _ => ViewMode::Split,
            }),
            "key" => {
                let mut m = Modifiers::NONE;
                for part in rest.split('+') {
                    match part {
                        "cmd" => m = m.plus(Modifiers::COMMAND),
                        "shift" => m = m.plus(Modifiers::SHIFT),
                        k => self.h.key_press_modifiers(m, Key::from_name(k).unwrap()),
                    }
                }
            }
            "say" => self.h.state_mut().status = rest.into(),
            "type" => self.h.event(Event::Text(rest.into())),
            "point" => self.point(pair()),
            "over" => self.point(self.find(rest)),
            "click" => {
                self.point(self.find(rest));
                self.press();
            }
            "away" => self.h.event(Event::PointerGone),
            "wait" => self.wait(rest.parse().unwrap()),
            "take" => {
                let mut picture = self.h.render().expect("a picture");
                if crate::widgets::MAC {
                    let liquid = self.h.state().theme.liquid;
                    lights(&mut picture, self.h.ctx.pixels_per_point(), liquid);
                }
                picture.save(self.out.join(format!("{rest}.png"))).unwrap();
            }
            other => panic!("no scene has the word {other:?}"),
        }
        self.wait(1);
    }
}

#[test]
#[ignore = "takes pictures"]
fn pictures() {
    let path = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let scenes =
        path("NSP_SCENES").unwrap_or_else(|| root.join("assets/screenshots/scenes/screens.txt"));
    let out = path("NSP_PICTURES").expect("NSP_PICTURES names the folder for them");
    let project =
        path("NSP_PROJECT").unwrap_or_else(|| root.join("assets/screenshots/Night train"));
    std::fs::create_dir_all(&out).unwrap();
    let data = tempfile::tempdir().unwrap();
    let mut s = Scene::start(&project, data.path(), out);
    s.wait(60);
    for line in std::fs::read_to_string(scenes).unwrap().lines() {
        let line = line.trim();
        if !line.is_empty() && !line.starts_with("//") {
            s.run(line, &project);
        }
    }
}
