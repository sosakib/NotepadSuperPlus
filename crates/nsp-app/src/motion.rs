//! How things move: short, quiet, and only to show where something came from.
//!
//! Everything starts fast and settles gently. With reduced motion nothing moves at all.

use eframe::egui::{Context, Id, Ui, Vec2, emath::TSTransform};

/// Hovering, pressing and switching.
pub const QUICK: f32 = 0.14;
/// Menus, dialogs and messages.
pub const MENU: f32 = 0.18;
/// Whole panels.
pub const PANEL: f32 = 0.26;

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

/// Follows a value without overshooting it.
pub fn follow(ctx: &Context, id: Id, value: f32, secs: f32) -> f32 {
    let secs = if calm(ctx) { 0.0 } else { secs };
    ctx.animate_value_with_time(id, value, secs)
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

/// Lets a menu that has just opened glide in from `offset`.
pub fn glide_in(ui: &Ui, offset: Vec2) {
    let layer = ui.layer_id();
    let k = arrival(ui.ctx(), layer.id.with("arrival"), MENU);
    let shift = TSTransform::from_translation(offset * (1.0 - k));
    ui.ctx().set_transform_layer(layer, shift);
}
