//! How things move: short, quiet, and only to show where something came from.
//!
//! What appears starts fast and settles gently. What travels hangs on a spring, so it can change
//! its mind on the way without a jerk. With reduced motion nothing moves at all.

use eframe::egui::{Context, Id, Rect, Ui, Vec2, emath::TSTransform, pos2, vec2};

/// Hovering, pressing and switching.
pub const QUICK: f32 = 0.16;
/// Menus, dialogs and messages.
pub const MENU: f32 = 0.18;
/// Whole panels.
pub const PANEL: f32 = 0.26;
/// The ball of the menu on its way to another place.
pub const HOP: f32 = 0.46;

/// Close to `cubic-bezier(0.22, 1, 0.36, 1)`.
pub fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(4)
}

/// Whether nothing should move. [`crate::style::apply`] sets the time of every built in
/// animation to zero then.
pub fn calm(ctx: &Context) -> bool {
    ctx.global_style().animation_time == 0.0
}

/// Goes from 0 to 1 while `on`, and back when it no longer is.
pub fn toward(ctx: &Context, id: Id, on: bool, secs: f32) -> f32 {
    let secs = if calm(ctx) { 0.0 } else { secs };
    ctx.animate_bool_with_time_and_easing(id, on, secs, ease)
}

/// How stiff a spring is, and how soon it comes to rest: 1 never swings past its goal.
#[derive(Clone, Copy)]
pub struct Spring {
    pub pull: f32,
    pub calm: f32,
}

/// The lens and the marker of a switch: a trace of life, but no wobble.
pub const LENS: Spring = Spring {
    pull: 420.0,
    calm: 0.78,
};
/// The lamp that lights the rims, on its way to the pointer.
pub const LAMP: Spring = Spring {
    pull: 70.0,
    calm: 1.0,
};
/// How long the lamp takes to go round the window once.
pub const TURN: f32 = 2.2;
/// The light behind the row one points at.
pub const ROW: Spring = Spring {
    pull: 1400.0,
    calm: 1.0,
};

#[derive(Clone, Copy)]
struct Swing {
    at: f32,
    speed: f32,
    time: f64,
}

/// Pulls a value towards `to`. Returns where it is and how fast it moves. While it isn't
/// `seen`, it jumps there, so that nothing comes flying in from an old place.
pub fn spring(ctx: &Context, id: Id, to: f32, kind: Spring, seen: bool) -> (f32, f32) {
    let now = ctx.input(|i| i.time);
    let rest = Swing {
        at: to,
        speed: 0.0,
        time: now,
    };
    let mut s = ctx.data(|d| d.get_temp(id)).unwrap_or(rest);
    let gap = (now - s.time) as f32;
    s.time = now;
    if !seen || calm(ctx) {
        s = rest;
    } else {
        // After a rest the clock has run on, but the spring hasn't moved.
        let mut left = if gap > 0.1 { 1.0 / 60.0 } else { gap };
        while left > 0.0 {
            let dt = left.min(1.0 / 240.0);
            let drag = 2.0 * kind.calm * kind.pull.sqrt();
            s.speed += (kind.pull * (to - s.at) - drag * s.speed) * dt;
            s.at += s.speed * dt;
            left -= dt;
        }
        if (to - s.at).abs() < 0.05 && s.speed.abs() < 3.0 {
            s = rest;
        } else {
            ctx.request_repaint();
        }
    }
    ctx.data_mut(|d| d.insert_temp(id, s));
    (s.at, s.speed)
}

/// The same for a rectangle that slides along a list or a row of choices.
pub fn slide(ctx: &Context, id: Id, to: Rect, kind: Spring, seen: bool) -> Rect {
    let part = |name: &str, v: f32| spring(ctx, id.with(name), v, kind, seen).0;
    let min = pos2(part("x", to.left()), part("y", to.top()));
    let size = vec2(part("w", to.width()), part("h", to.height()));
    Rect::from_min_size(min, size.max(Vec2::ZERO))
}

/// A jump from one place to the next.
#[derive(Clone, Copy, Default)]
pub struct Hop {
    pub at: f32,
    /// 0 on the ground and 1 at the top.
    pub up: f32,
    /// Longer than wide on its way (above 0), flat where it lands (below 0).
    pub stretch: f32,
}

/// Lets something jump to `to`, and quiver a little where it lands.
pub fn hop(ctx: &Context, id: Id, to: f32, seen: bool) -> Hop {
    const LAND: f32 = 0.40;
    let now = ctx.input(|i| i.time);
    let still = Hop {
        at: to,
        ..Hop::default()
    };
    let (from, goal, start): (f32, f32, f64) =
        ctx.data_mut(|d| *d.get_temp_mut_or(id, (to, to, f64::MIN)));
    if calm(ctx) || !seen {
        ctx.data_mut(|d| d.insert_temp(id, (to, to, f64::MIN)));
        return still;
    }
    let place = |since: f64| {
        let t = (since as f32 / HOP).clamp(0.0, 1.0);
        let way = t * t * (3.0 - 2.0 * t);
        let up = 4.0 * t * (1.0 - t);
        let after = ((since as f32 - HOP) / LAND).clamp(0.0, 1.0);
        let stretch = if after > 0.0 {
            -0.26 * (-5.0 * after).exp() * (14.0 * after).cos() * (1.0 - after)
        } else {
            0.30 * (std::f32::consts::TAU * t).cos().abs() * up.sqrt()
        };
        Hop {
            at: from + (goal - from) * way,
            up,
            stretch,
        }
    };
    let since = now - start;
    let here = place(since);
    if goal != to {
        ctx.data_mut(|d| d.insert_temp(id, (here.at, to, now)));
        ctx.request_repaint();
        return here;
    }
    if since as f32 >= HOP + LAND {
        return still;
    }
    ctx.request_repaint();
    here
}

/// How far something has arrived since it was first shown, from 0 to 1. Starts over when it
/// was gone for a frame.
pub fn arrival(ctx: &Context, id: Id, secs: f32) -> f32 {
    if calm(ctx) {
        return 1.0;
    }
    let (now, frame) = (ctx.input(|i| i.time), ctx.cumulative_frame_nr());
    let since = ctx.data_mut(|d| {
        let seen = d.get_temp_mut_or(id, (now, frame));
        if seen.1 + 1 < frame {
            seen.0 = now;
        }
        seen.1 = frame;
        now - seen.0
    });
    let t = since as f32 / secs;
    if t < 1.0 {
        ctx.request_repaint();
    }
    ease(t)
}

/// Whether something is shown for the first time, or again after it was gone.
pub fn first_frame(ctx: &Context, id: Id) -> bool {
    let frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| {
        let seen = d.get_temp_mut_or(id.with("first frame"), (frame, frame));
        if seen.1 + 1 < frame {
            seen.0 = frame;
        }
        seen.1 = frame;
        seen.0 == frame
    })
}

/// Lets a menu that has just opened glide in from `offset`.
pub fn glide_in(ui: &Ui, offset: Vec2) {
    let layer = ui.layer_id();
    let k = arrival(ui.ctx(), layer.id.with("arrival"), MENU);
    let shift = TSTransform::from_translation(offset * (1.0 - k));
    ui.ctx().set_transform_layer(layer, shift);
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{RawInput, Style};

    /// Runs `f` once in each frame of so many at 60 a second.
    fn frames<R>(ctx: &Context, from: usize, n: usize, mut f: impl FnMut(&Context) -> R) -> Vec<R> {
        (from..from + n)
            .map(|i| {
                let mut out = None;
                let input = RawInput {
                    time: Some(i as f64 / 60.0),
                    ..RawInput::default()
                };
                let mut done = ctx.run_ui(input, |ui| out = Some(f(ui.ctx())));
                done.textures_delta.clear();
                out.unwrap()
            })
            .collect()
    }

    #[test]
    fn a_spring_arrives_and_then_rests() {
        let (ctx, id) = (Context::default(), Id::unique("s"));
        frames(&ctx, 0, 1, |c| spring(c, id, 0.0, LENS, true));
        let way = frames(&ctx, 1, 60, |c| spring(c, id, 100.0, LENS, true).0);
        assert!(way[0] < 20.0 && way[30] > 95.0, "{way:?}");
        assert_eq!(way[59], 100.0);
        assert!(way.iter().all(|v| (-0.1..106.0).contains(v)), "{way:?}");
        // One that can't be seen doesn't travel.
        assert_eq!(
            frames(&ctx, 61, 1, |c| spring(c, id, 5.0, LENS, false))[0],
            (5.0, 0.0)
        );
    }

    #[test]
    fn a_hop_goes_up_and_comes_down_where_it_should() {
        let (ctx, id) = (Context::default(), Id::unique("h"));
        frames(&ctx, 0, 1, |c| hop(c, id, 0.0, true));
        let way = frames(&ctx, 1, 80, |c| hop(c, id, 60.0, true));
        assert!(way.iter().any(|h| h.up > 0.95));
        assert!(
            way.iter()
                .all(|h| h.stretch.abs() < 0.4 && (0.0..=60.0).contains(&h.at))
        );
        let end = way.last().unwrap();
        assert_eq!((end.at, end.up, end.stretch), (60.0, 0.0, 0.0));
    }

    #[test]
    fn nothing_moves_when_nothing_should() {
        let ctx = Context::default();
        ctx.set_global_style(Style {
            animation_time: 0.0,
            ..Style::default()
        });
        let (a, b) = (Id::unique("a"), Id::unique("b"));
        frames(&ctx, 0, 1, |c| {
            (spring(c, a, 0.0, LENS, true), hop(c, b, 0.0, true).at)
        });
        let now = frames(&ctx, 1, 1, |c| {
            (spring(c, a, 9.0, LENS, true), hop(c, b, 9.0, true).at)
        });
        assert_eq!(now[0], ((9.0, 0.0), 9.0));
    }
}
