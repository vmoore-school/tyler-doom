//! The grapple: hold to fire. A hand flies out from your shoulder in 3D towards the crosshair,
//! trailing a chain of forearms. It grabs whatever it hits (wall or floor, no range limit), closes,
//! and reels you in, up the wall if you grabbed it high. Release (or arrive) to let go.

use crate::art::Art;
use crate::entities::Player;
use crate::game::Game;
use crate::gfx::Surface;
use crate::render::Camera;
use crate::settings::{base_proj, WALL_H};

type Vec3 = [f64; 3];

#[derive(Clone, Copy, PartialEq, Default)]
pub enum GrappleState {
    #[default]
    Idle,
    Extend,
    Pull,
    Retract,
}

#[derive(Clone, Default)]
pub struct Grapple {
    pub state: GrappleState,
    hand: Vec3,
    target: Vec3,
    grabbed: bool,
}

const EXTEND_SPEED: f64 = 40.0; // world units/sec the hand travels out
const RETRACT_SPEED: f64 = 60.0;
const PULL_SPEED: f64 = 10.0;
const MAX_LIFT: f64 = 1.3; // highest the pull can lift you (eye stays under the wall tops)
const SHOULDER: Vec3 = [0.35, -0.3, -0.45]; // forward, right, up from the eye: where the chain starts
const LINK_LEN: f64 = 0.7; // world length of one forearm link
const LINK_W: f64 = 0.16; // world width of the chain
const HAND_SIZE: f64 = 0.4; // world size of the hand

fn shoulder(p: &Player) -> Vec3 {
    let (s, c) = p.angle.sin_cos();
    let [f, r, u] = SHOULDER;
    [p.x + c * f - s * r, p.y + s * f + c * r, p.cam_z() + 0.5 + u]
}

fn lerp(a: Vec3, b: Vec3, t: f64) -> Vec3 {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

fn dist(a: Vec3, b: Vec3) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
}

impl Grapple {
    pub fn fire(&mut self, game: &Game) {
        if self.state != GrappleState::Idle {
            return;
        }
        let p = &game.player;
        let eye = 0.5 + p.cam_z();
        let slope = p.pitch / base_proj(); // height gained per unit travelled along the aim
        let mut d = game.world.wall_dist(p.x, p.y, p.angle);
        self.grabbed = true;
        if slope < 0.0 && eye / -slope < d {
            d = eye / -slope; // aiming at the floor before the wall
        } else if eye + slope * d > WALL_H {
            self.grabbed = false; // aiming over the top of the wall: nothing to grab
        }
        let d = (d - 0.05).max(0.1); // sit just in front of the surface
        let (s, c) = p.angle.sin_cos();
        self.target = [p.x + c * d, p.y + s * d, (eye + slope * d).max(0.0)];
        self.hand = shoulder(p);
        self.state = GrappleState::Extend;
    }

    pub fn release(&mut self) {
        if matches!(self.state, GrappleState::Extend | GrappleState::Pull) {
            self.state = GrappleState::Retract;
        }
    }

    /// Move the hand towards `goal`; true once it's there.
    fn move_hand(&mut self, goal: Vec3, step: f64) -> bool {
        let d = dist(goal, self.hand);
        self.hand = if d <= step { goal } else { lerp(self.hand, goal, step / d) };
        d <= step
    }

    pub fn update(&mut self, dt: f64, game: &mut Game) {
        match self.state {
            GrappleState::Idle => {}
            GrappleState::Extend => {
                if self.move_hand(self.target, EXTEND_SPEED * dt) {
                    self.state = if self.grabbed { GrappleState::Pull } else { GrappleState::Retract };
                }
            }
            GrappleState::Pull => {
                let p = &mut game.player;
                let [tx, ty, tz] = self.target;
                let (dx, dy) = (tx - p.x, ty - p.y);
                let flat = dx.hypot(dy);
                let k = (1.0 - (Player::RADIUS + 0.2) / flat.max(1e-9)).max(0.0); // stop just short of the wall
                let (hx, hy) = (dx * k, dy * k);
                let dz = (tz - 0.5).clamp(0.0, MAX_LIFT) - p.z; // bring your eye level with the grab point
                let d = (hx * hx + hy * hy + dz * dz).sqrt();
                if d < 0.05 {
                    return self.release();
                }
                let step = d.min(PULL_SPEED * dt);
                let old = [p.x, p.y, p.z];
                (p.x, p.y) = game.world.slide((p.x, p.y), Player::RADIUS, hx / d * step, hy / d * step);
                p.z = (p.z + dz / d * step).max(0.0);
                p.vz = 0.0; // the hand holds you up; gravity takes over when you let go
                if dist([p.x, p.y, p.z], old) < step * 0.1 {
                    self.release(); // snagged
                }
            }
            GrappleState::Retract => {
                if self.move_hand(shoulder(&game.player), RETRACT_SPEED * dt) {
                    self.state = GrappleState::Idle;
                }
            }
        }
    }

    /// Draw the chain and hand into the view with perspective.
    pub fn draw(&self, view: &mut Surface, art: &Art, cam: &Camera, p: &Player, bob: (f64, f64)) {
        if self.state == GrappleState::Idle {
            return;
        }
        const NEAR: f64 = 0.15; // don't project anything closer than this
        let (a, b) = (shoulder(p), self.hand);
        let length = dist(a, b);
        let links = (length / LINK_LEN).ceil().max(1.0) as i32;
        let at = |i: i32| lerp(a, b, if length > 0.0 { (i as f64 * LINK_LEN / length).min(1.0) } else { 1.0 });
        let (bx, by) = (bob.0 * cam.k, bob.1 * cam.k);
        let mut angle = 0.0;
        for i in (0..links).rev() {
            // far links first
            let (far, mut close) = (at(i + 1), at(i));
            let (fx, fy, fd) = cam.project(p, far);
            let (mut cx, mut cy, mut cd) = cam.project(p, close);
            if fd < NEAR {
                continue;
            }
            if cd < NEAR {
                close = lerp(far, close, (NEAR - fd) / (cd - fd));
                (cx, cy, cd) = cam.project(p, close);
            }
            let (vx, vy) = (fx - cx, fy - cy);
            let seg = vx.hypot(vy);
            let width = cam.proj / ((fd + cd) / 2.0) * LINK_W;
            if seg < 1.0 || width < 1.0 {
                continue;
            }
            angle = (-vx).atan2(-vy).to_degrees(); // wrist end of the picture points at the hand
            view.blit_transformed(&art.grapple_arm, (fx + cx) / 2.0 + bx, (fy + cy) / 2.0 + by, width, seg + 2.0, angle);
        }
        let (hx, hy, hd) = cam.project(p, b);
        if hd >= NEAR {
            let hand = if self.state == GrappleState::Pull { &art.grapple_closed } else { &art.grapple_open };
            let (w, h) = hand.size();
            let k = cam.proj / hd * HAND_SIZE / w.max(h);
            view.blit_transformed(hand, hx + bx, hy + by, w * k, h * k, angle);
        }
    }
}
