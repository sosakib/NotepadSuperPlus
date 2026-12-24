//! The engine for OpenGL.
#![expect(unsafe_code, reason = "OpenGL has no safe interface")]

use crate::{Area, MAX_LEVELS, Pane, Placement, areas, blur_steps, room_for, uniforms};
use egui::Shape;
use egui_glow::glow::{self, HasContext as _};
use egui_glow::{CallbackFn, ShaderVersion};
use std::sync::{Arc, Mutex, PoisonError};

/// Draws panes. Clones share one engine.
#[derive(Clone, Default)]
pub struct Glass {
    state: Arc<Mutex<State>>,
}

#[derive(Default)]
enum State {
    #[default]
    New,
    Ready(Engine),
    Failed,
}

impl Glass {
    /// Whether this computer can draw glass, and has a graphics card to do it with.
    /// Without one, each pane takes longer than the whole rest of the window.
    pub fn supported(gl: &glow::Context) -> Result<(), String> {
        // SAFETY: only reads two texts from the current context.
        let name = unsafe { gl.get_parameter_string(glow::RENDERER) };
        let modern = matches!(
            ShaderVersion::get(gl),
            ShaderVersion::Gl140 | ShaderVersion::Es300
        );
        let lower = name.to_ascii_lowercase();
        let software = ["llvmpipe", "softpipe", "swrast", "swiftshader", "software"];
        if !modern {
            Err(format!("{name} is too old"))
        } else if software.iter().any(|s| lower.contains(s)) {
            Err(format!("{name} draws without a graphics card"))
        } else {
            Ok(())
        }
    }

    /// The panes as one shape. They look through each other's backs: what is behind them is
    /// read once, before the first one is drawn.
    pub fn shape(&self, panes: Vec<Pane>) -> Shape {
        let Some(rect) = panes.iter().map(|p| p.rect).reduce(egui::Rect::union) else {
            return Shape::Noop;
        };
        let state = Arc::clone(&self.state);
        let paint = move |info: egui::PaintCallbackInfo, painter: &egui_glow::Painter| {
            let gl = painter.gl();
            let mut state = state.lock().unwrap_or_else(PoisonError::into_inner);
            if matches!(*state, State::New) {
                *state = match Engine::new(gl) {
                    Ok(e) => State::Ready(e),
                    Err(e) => {
                        tracing::warn!("no glass: {e}");
                        State::Failed
                    }
                };
            }
            if let State::Ready(engine) = &mut *state {
                let at = Placement {
                    from: rect,
                    to: info.viewport,
                    pixels_per_point: info.pixels_per_point,
                };
                // SAFETY: egui calls this with its context current, and sets everything the
                // engine changes again afterwards, except for the frame buffers. The engine
                // puts those back itself.
                unsafe { engine.paint(gl, &panes, &at, info.screen_size_px) };
            }
        };
        Shape::Callback(egui::PaintCallback {
            rect,
            callback: Arc::new(CallbackFn::new(paint)),
        })
    }

    /// Frees what the engine keeps on the graphics card.
    pub fn destroy(&self, gl: &glow::Context) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let State::Ready(e) = std::mem::take(&mut *state) {
            // SAFETY: the context is current, and nothing uses the objects any more.
            unsafe { e.destroy(gl) };
        }
    }
}

/// A picture that can be drawn into.
#[derive(Clone, Copy)]
struct Layer {
    texture: glow::Texture,
    buffer: glow::Framebuffer,
}

struct Engine {
    blur: glow::Program,
    pane: glow::Program,
    vertices: glow::VertexArray,
    /// The sharp copy, then each smaller picture.
    layers: Vec<Layer>,
    room: [u32; 2],
}

impl Engine {
    fn new(gl: &glow::Context) -> Result<Self, String> {
        let head = match ShaderVersion::get(gl) {
            ShaderVersion::Gl140 => "#version 140\n",
            ShaderVersion::Es300 => {
                "#version 300 es\nprecision highp float;\nprecision highp int;\n"
            }
            _ => return Err("OpenGL is too old".into()),
        };
        // SAFETY: the context is current. Objects are only used with the context they came from.
        unsafe {
            Ok(Self {
                blur: program(gl, head, include_str!("blur.frag"))?,
                pane: program(gl, head, include_str!("pane.frag"))?,
                vertices: gl.create_vertex_array()?,
                layers: Vec::new(),
                room: [0, 0],
            })
        }
    }

    unsafe fn make_room(&mut self, gl: &glow::Context, room: [u32; 2]) -> Result<(), String> {
        unsafe {
            for l in self.layers.drain(..) {
                gl.delete_framebuffer(l.buffer);
                gl.delete_texture(l.texture);
            }
            self.room = room;
            for level in 0..=MAX_LEVELS {
                let texture = gl.create_texture()?;
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    glow::RGBA8 as i32,
                    (room[0] >> level) as i32,
                    (room[1] >> level) as i32,
                    0,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(None),
                );
                for (key, value) in [
                    (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                    (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                    (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                    (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
                ] {
                    gl.tex_parameter_i32(glow::TEXTURE_2D, key, value as i32);
                }
                let buffer = gl.create_framebuffer()?;
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(buffer));
                gl.framebuffer_texture_2d(
                    glow::FRAMEBUFFER,
                    glow::COLOR_ATTACHMENT0,
                    glow::TEXTURE_2D,
                    Some(texture),
                    0,
                );
                self.layers.push(Layer { texture, buffer });
                let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
                if status != glow::FRAMEBUFFER_COMPLETE {
                    return Err(format!("frame buffer status {status:#x}"));
                }
            }
        }
        Ok(())
    }

    unsafe fn paint(
        &mut self,
        gl: &glow::Context,
        panes: &[Pane],
        at: &Placement,
        window: [u32; 2],
    ) {
        let (inner, outer, blur) = areas(panes, at, window);
        if inner.is_empty() {
            return;
        }
        unsafe {
            let frame = gl.get_parameter_framebuffer(glow::DRAW_FRAMEBUFFER_BINDING);
            let mut clip = [0; 4];
            gl.get_parameter_i32_slice(glow::SCISSOR_BOX, &mut clip);
            let [x, y, w, h] = clip.map(|v| v.max(0) as u32);
            let allowed = Area { x, y, w, h };

            let room = room_for(window);
            if self.room != room
                && let Err(e) = self.make_room(gl, room)
            {
                tracing::warn!("no glass: {e}");
                gl.bind_framebuffer(glow::FRAMEBUFFER, frame);
                return;
            }
            // Rows count from the bottom here.
            let flip = |a: Area| Area {
                y: window[1] - a.y - a.h,
                ..a
            };
            let source = flip(outer);
            gl.disable(glow::BLEND);
            gl.bind_vertex_array(Some(self.vertices));

            // A copy between frame buffers obeys the scissor as well.
            gl.disable(glow::SCISSOR_TEST);
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, frame);
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(self.layers[0].buffer));
            let [x0, y0, x1, y1] =
                [source.x, source.y, source.x + source.w, source.y + source.h].map(|v| v as i32);
            gl.blit_framebuffer(
                x0,
                y0,
                x1,
                y1,
                x0,
                y0,
                x1,
                y1,
                glow::COLOR_BUFFER_BIT,
                glow::NEAREST,
            );
            gl.enable(glow::SCISSOR_TEST);

            let (levels, spacing) = blur_steps(blur);
            gl.use_program(Some(self.blur));
            gl.active_texture(glow::TEXTURE0);
            for i in 1..=levels {
                self.smooth(gl, i - 1, i, source, spacing);
            }
            for i in (1..levels).rev() {
                self.smooth(gl, i + 1, i, source, spacing);
            }

            gl.bind_framebuffer(glow::FRAMEBUFFER, frame);
            gl.viewport(0, 0, window[0] as i32, window[1] as i32);
            gl.scissor(clip[0], clip[1], clip[2], clip[3]);
            gl.use_program(Some(self.pane));
            gl.active_texture(glow::TEXTURE1);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.layers[1].texture));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.layers[0].texture));
            let place = |name| gl.get_uniform_location(self.pane, name);
            gl.uniform_1_i32(place("u_sharp").as_ref(), 0);
            gl.uniform_1_i32(place("u_soft").as_ref(), 1);
            let u = place("u[0]");
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            let shadows = panes.iter().map(|p| (p, true));
            for (p, shadow) in shadows.chain(panes.iter().map(|p| (p, false))) {
                // Only what this pane changes, inside of what egui allows.
                let part = areas(std::slice::from_ref(p), at, window).0;
                let part = flip(part).within(allowed);
                if part.is_empty() {
                    continue;
                }
                gl.scissor(part.x as i32, part.y as i32, part.w as i32, part.h as i32);
                if shadow {
                    gl.enable(glow::BLEND);
                } else {
                    gl.disable(glow::BLEND);
                }
                let mut values = uniforms(p, at, window, room);
                values[7][2] = f32::from(u8::from(shadow));
                gl.uniform_4_f32_slice(u.as_ref(), values.as_flattened());
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
            }
            gl.bind_vertex_array(None);
        }
    }

    /// Draws one picture into the next smaller or larger one.
    unsafe fn smooth(&self, gl: &glow::Context, from: usize, to: usize, area: Area, spacing: f32) {
        let up = from > to;
        let size = |level: usize| self.room.map(|v| (v >> level) as f32);
        let (source, target) = (size(from), size(to));
        let read = area.halved(from);
        let part = area.halved(to);
        // Between the middles of the outermost pixels, so nothing old gets in from outside.
        let bounds = [
            (read.x as f32 + 0.5) / source[0],
            (read.y as f32 + 0.5) / source[1],
            ((read.x + read.w) as f32 - 0.5) / source[0],
            ((read.y + read.h) as f32 - 0.5) / source[1],
        ];
        let step = if up { 0.5 } else { 1.0 } * spacing;
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.layers[to].buffer));
            gl.viewport(0, 0, target[0] as i32, target[1] as i32);
            gl.scissor(part.x as i32, part.y as i32, part.w as i32, part.h as i32);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.layers[from].texture));
            let place = |name| gl.get_uniform_location(self.blur, name);
            gl.uniform_1_i32(place("u_from").as_ref(), 0);
            gl.uniform_1_f32(place("u_up").as_ref(), f32::from(u8::from(up)));
            gl.uniform_4_f32(
                place("u_pixel").as_ref(),
                1.0 / target[0],
                1.0 / target[1],
                step / source[0],
                step / source[1],
            );
            gl.uniform_4_f32_slice(place("u_bounds").as_ref(), &bounds);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
    }

    unsafe fn destroy(self, gl: &glow::Context) {
        unsafe {
            for l in self.layers {
                gl.delete_framebuffer(l.buffer);
                gl.delete_texture(l.texture);
            }
            gl.delete_program(self.blur);
            gl.delete_program(self.pane);
            gl.delete_vertex_array(self.vertices);
        }
    }
}

unsafe fn program(gl: &glow::Context, head: &str, fragment: &str) -> Result<glow::Program, String> {
    unsafe {
        let program = gl.create_program()?;
        let mut shaders = Vec::new();
        for (kind, text) in [
            (glow::VERTEX_SHADER, include_str!("screen.vert")),
            (glow::FRAGMENT_SHADER, fragment),
        ] {
            let s = gl.create_shader(kind)?;
            gl.shader_source(s, &format!("{head}{text}"));
            gl.compile_shader(s);
            if !gl.get_shader_compile_status(s) {
                return Err(gl.get_shader_info_log(s));
            }
            gl.attach_shader(program, s);
            shaders.push(s);
        }
        gl.link_program(program);
        for s in shaders {
            gl.detach_shader(program, s);
            gl.delete_shader(s);
        }
        if gl.get_program_link_status(program) {
            Ok(program)
        } else {
            Err(gl.get_program_info_log(program))
        }
    }
}
