//! Tuning constants.

pub const W: i32 = 320; // the picture is laid out for 320x200
pub const H: i32 = 200;
pub const SCALE: i32 = 3; // window scale factor
pub const TEX: i32 = 64; // texture size
pub const WALL_H: f64 = 2.0; // wall height in world units (eye is at 0.5)
pub const MOUSE_SENS: f64 = 0.0025;
pub const MOVE_SPEED: f64 = 3.0;
pub const SPRINT_MULT: f64 = 1.6; // hold Shift (moving forward)
pub const SLIDE_SPEED: f64 = 2.6; // a slide starts at MOVE_SPEED * this and eases off
pub const SLIDE_TIME: f64 = 0.75; // seconds
pub const SLIDE_DROP: f64 = 0.25; // how far the camera dips while sliding (world units)
pub const DIVE_LIFT: f64 = 1.8; // upward speed a mid-air slide (dive) gives you, if you were rising slower
pub const SLIDE_STEER: f64 = 5.0; // radians/sec a slide can turn toward the held direction
pub const DOUBLE_TAP: f64 = 0.25; // max seconds between taps of a direction key to slide that way
pub const FPS: u32 = 60;
pub const BAR_H: i32 = 34; // status bar height
pub const VIEW_H: i32 = H - BAR_H; // 3D view height
pub const PITCH_SENS: f64 = 0.5; // vertical look, 320x200 pixels per mouse pixel
pub const MAX_PITCH: f64 = 150.0; // how far the horizon can shift up/down (320x200 pixels)
pub const HEADSHOT_MULT: f64 = 2.5;
pub const BOSS_EVERY: i32 = 7;

/// Horizontal field of view, radians.
pub fn fov() -> f64 {
    100f64.to_radians()
}

/// Distance to the projection plane in 320x200 pixels, for aiming maths.
pub fn base_proj() -> f64 {
    W as f64 / 2.0 / (fov() / 2.0).tan()
}
