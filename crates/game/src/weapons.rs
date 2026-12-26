//! Weapons. Ammo is unlimited; the cost is reloading: firing uses up the clip, and an empty clip
//! (or R) starts a reload, during which the gun dips out of view.

use std::f64::consts::PI;

use crate::art::WeaponArt;
use crate::entities::wrap;
use crate::game::Game;
use crate::gfx::{rgb, round, Surface};
use crate::pickups::Power;
use crate::settings::{VIEW_H, W};
use crate::sound::{Sound, PUNCHES};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum WeaponKind {
    Fist,
    Pistol,
    Shotgun,
    Rifle,
    Beam,
}

pub struct Spec {
    pub kind: WeaponKind,
    pub name: &'static str,
    pub short_name: &'static str, // for the status bar when the name doesn't fit
    pub damage: f64,
    pub cooldown: f64,
    pub pellets: i32,
    pub spread: f64, // radians, random per pellet
    pub clip: i32,   // shots per reload
    pub reload_time: f64,
    pub unlock_wave: i32, // first wave you can use it
    pub sound: Sound,
    pub margin: f64, // gap between the weapon and the right edge of the screen
    pub drop: f64,   // pixels hidden below the bottom of the view
}

const GUN: Spec = Spec {
    kind: WeaponKind::Pistol,
    name: "PISTOL",
    short_name: "PISTOL",
    damage: 15.0,
    cooldown: 0.35,
    pellets: 1,
    spread: 0.0,
    clip: 12,
    reload_time: 1.3,
    unlock_wave: 1,
    sound: Sound::Pistol,
    margin: 0.0,
    drop: 8.0,
};

/// In `WeaponKind` order. Number keys 1-4 go to the first four; the beam has its own key (T).
pub const WEAPONS: [Spec; 5] = [
    Spec {
        kind: WeaponKind::Fist,
        name: "FIST",
        short_name: "FIST",
        damage: 45.0,
        cooldown: 0.38,
        clip: 1,
        sound: Sound::Swing,
        margin: 10.0,
        drop: 52.0, // rests low in the right corner
        ..GUN
    },
    GUN,
    Spec {
        kind: WeaponKind::Shotgun,
        name: "SHOTGUN",
        short_name: "SHOTGUN",
        damage: 10.0,
        cooldown: 0.9,
        pellets: 7,
        spread: 0.07,
        clip: 6,
        reload_time: 2.2,
        unlock_wave: 7,
        sound: Sound::Shotgun,
        ..GUN
    },
    Spec {
        kind: WeaponKind::Rifle,
        name: "ASSAULT RIFLE",
        short_name: "ASSAULT RIFLE",
        damage: 12.0,
        cooldown: 0.1,
        spread: 0.02,
        clip: 30,
        reload_time: 2.0,
        unlock_wave: 21,
        sound: Sound::Rifle,
        ..GUN
    },
    // Continuous piercing beam of tiled Tyler faces, fired from an open purple palm.
    Spec {
        kind: WeaponKind::Beam,
        name: "TYLER DEATH BEAM",
        short_name: "TYLER BEAM",
        damage: 60.0,
        cooldown: 0.08,
        sound: Sound::Beam,
        margin: 6.0,
        drop: 4.0,
        ..GUN
    },
];
/// How many weapons are on the number keys.
pub const SLOTS: usize = 4;

const REACH: f64 = 1.5; // punch range, world units
const ARC: f64 = 35.0; // degrees each side of straight ahead that a punch hits
const KNOCKBACK: f64 = 0.3;
const HIT_AT: f64 = 0.30; // how far into the punch it lands

/// Punch keyframes: (time, offset x, offset y, scale, tilt degrees). Offsets are fractions of the
/// way from the rest pose to the target near the crosshair.
const KEYS: [[f64; 5]; 5] = [
    [0.00, 0.00, 0.00, 1.00, 0.0],
    [0.12, -0.06, -0.08, 1.06, -4.0], // pull back (down/right, a touch bigger: nearer you)
    [0.32, 1.00, 1.00, 0.68, 6.0],    // full reach
    [0.42, 0.97, 0.97, 0.70, 5.0],    // hold
    [1.00, 0.00, 0.00, 1.00, 0.0],    // back to rest
];

#[derive(Clone)]
pub struct Weapon {
    pub kind: WeaponKind,
    pub timer: f64, // until it can fire again
    pub flash: f64,
    pub in_clip: i32,
    pub reload_t: f64,    // time left on the current reload (0 = not reloading)
    voice: Option<u32>,   // reload sound, so it can be cut off when the reload ends
    pub swing_len: f64,   // fist: length of the current punch
    hit_pending: bool,    // fist: this punch hasn't landed yet
    t: f64,               // beam: animation time
}

impl Weapon {
    pub fn new(kind: WeaponKind) -> Self {
        Weapon {
            kind,
            timer: 0.0,
            flash: 0.0,
            in_clip: WEAPONS[kind as usize].clip,
            reload_t: 0.0,
            voice: None,
            swing_len: 0.0,
            hit_pending: false,
            t: 0.0,
        }
    }

    pub fn spec(&self) -> &'static Spec {
        &WEAPONS[self.kind as usize]
    }

    pub fn reloading(&self) -> bool {
        self.reload_t > 0.0
    }

    /// Uses a clip (the fist and the beam don't).
    pub fn has_clip(&self) -> bool {
        !matches!(self.kind, WeaponKind::Fist | WeaponKind::Beam)
    }

    /// 0..1 through the current punch (1 = idle).
    fn punch(&self) -> f64 {
        if self.swing_len <= 0.0 { 1.0 } else { 1.0 - self.timer / self.swing_len }
    }

    /// (offset x, offset y, scale, tilt) at the current point of the punch.
    fn pose(&self) -> [f64; 4] {
        let u = self.punch();
        let pair = KEYS.windows(2).find(|k| u <= k[1][0]).unwrap_or(&KEYS[3..5]);
        let (a, b) = (pair[0], pair[1]);
        let t = ((u - a[0]) / (b[0] - a[0])).min(1.0);
        // snappy out, smooth back
        let t = if b[0] <= 0.32 { 1.0 - (1.0 - t).powi(3) } else { t * t * (3.0 - 2.0 * t) };
        [1, 2, 3, 4].map(|i| a[i] + (b[i] - a[i]) * t)
    }

    // --- drawing ---

    pub fn draw(&self, view: &mut Surface, art: &WeaponArt, bob: (f64, f64)) {
        if self.kind == WeaponKind::Fist {
            return self.draw_fist(view, art, bob);
        }
        if self.kind == WeaponKind::Beam && self.flash > 0.0 {
            self.draw_beam(view, art, bob); // first, so the hand covers its base
        }
        let img = art.frame(self.kind, self.flash > 0.0);
        let (x, y) = art.pos(self.kind, img, bob);
        let recoil = (self.timer / self.spec().cooldown * 10.0 * art.k) as i32;
        // For the reload, the gun dips out of view and comes back up.
        let dip = if self.reloading() {
            (PI * (1.0 - self.reload_t / self.spec().reload_time)).sin().max(0.0).sqrt()
        } else {
            0.0
        };
        view.blit(img, x, y + recoil + (dip * img.h as f64 * 0.7) as i32);
    }

    /// The fist rests low in the bottom right, then: a short pull back, a fast jab up toward the
    /// crosshair (shrinking as it reaches away from you), a brief hold, and an eased return.
    fn draw_fist(&self, view: &mut Surface, art: &WeaponArt, bob: (f64, f64)) {
        let k = art.k;
        let img = art.frame(self.kind, false);
        let (x, y) = art.pos(self.kind, img, bob);
        if self.punch() >= 1.0 {
            return view.blit(img, x, y);
        }
        let (w, h) = (img.w as f64, img.h as f64);
        let rest = (x as f64 + w / 2.0, y as f64 + h / 2.0);
        // Knuckles (top of the sprite) end up just below and right of the crosshair.
        let target = (W as f64 * k / 2.0 + 12.0 * k, VIEW_H as f64 * k / 2.0 + 6.0 * k + h * 0.68 / 2.0);
        let [ox, oy, scale, tilt] = self.pose();
        let (cx, cy) = (rest.0 + (target.0 - rest.0) * ox, rest.1 + (target.1 - rest.1) * oy);
        // Forearm from the wrist to off-screen, so the cut-off wrist never shows.
        let (s, c) = (-tilt).to_radians().sin_cos();
        let (wx, wy) = (0.06 * w, 0.38 * h); // wrist, from the fist's centre
        let wrist = (cx + (wx * c - wy * s) * scale, cy + (wx * s + wy * c) * scale);
        let elbow = ((W as f64 + 5.0 + bob.0) * k, (VIEW_H as f64 + 120.0 + bob.1) * k);
        let v = (wrist.0 - elbow.0, wrist.1 - elbow.1);
        let len = v.0.hypot(v.1);
        if len > 1.0 {
            let width = art.arm_w * scale;
            let over = width / 6.0 / len; // a little overlap under the fist
            let mid = (elbow.0 + v.0 * (0.5 + over), elbow.1 + v.1 * (0.5 + over));
            view.blit_transformed(&art.arm, mid.0, mid.1, width, len + width / 3.0, (-v.0).atan2(-v.1).to_degrees());
        }
        view.blit_transformed(&art.fist, cx, cy, w * scale, h * scale, tilt);
    }

    fn draw_beam(&self, view: &mut Surface, art: &WeaponArt, bob: (f64, f64)) {
        let k = art.k;
        let hand = art.frame(self.kind, true);
        let (hx, hy) = art.pos(self.kind, hand, bob);
        let (x0, y0) = (hx as f64 + hand.w as f64 * 0.5, hy as f64 + hand.h as f64 * 0.6); // the palm
        let (x1, y1) = (W as f64 * k / 2.0, VIEW_H as f64 * k / 2.0);
        view.line(rgb((255, 80, 220)), (x0 as i32, y0 as i32), (x1 as i32, y1 as i32), round(6.0 * k).max(1));
        let n = 6;
        let scroll = (self.t * 4.0).fract();
        for i in (0..n).rev() {
            // far tiles first, near tiles on top
            let f = (i as f64 + scroll) / n as f64;
            let size = ((30.0 - 20.0 * f) * k).max(1.0) as i32;
            let x = x0 + (x1 - x0) * f + (self.t * 30.0 + i as f64).sin() * 2.0 * k;
            let y = y0 + (y1 - y0) * f;
            let half = size as f64 / 2.0;
            view.blit(&art.beam_tile.scaled(size, size), (x - half) as i32, (y - half) as i32);
        }
    }
}

// --- firing and reloading (the current weapon) ---

impl Game {
    pub fn weapon(&self) -> &Weapon {
        &self.weapons[self.current as usize]
    }

    fn weapon_mut(&mut self) -> &mut Weapon {
        &mut self.weapons[self.current as usize]
    }

    pub fn update_weapon(&mut self, dt: f64) {
        let w = self.weapon_mut();
        w.timer = (w.timer - dt).max(0.0);
        w.flash = (w.flash - dt).max(0.0);
        w.t += dt;
        if w.reloading() {
            w.reload_t -= dt;
            if w.reload_t <= 0.0 {
                w.in_clip = w.spec().clip;
                self.stop_reload(); // the sound is longer than most reloads: cut it off
            }
        }
        let w = self.weapon_mut();
        if w.hit_pending && w.punch() >= HIT_AT {
            w.hit_pending = false;
            self.punch_lands();
        }
    }

    pub fn reload(&mut self) {
        let w = self.weapon();
        if !w.has_clip() || w.reloading() || w.in_clip >= w.spec().clip {
            return;
        }
        let voice = self.play(Sound::Reload);
        let w = self.weapon_mut();
        w.reload_t = w.spec().reload_time;
        w.flash = 0.0;
        w.voice = Some(voice);
    }

    /// Cancel a reload (switching weapons). The clip stays as it was.
    pub fn stop_reload(&mut self) {
        let w = self.weapon_mut();
        w.reload_t = 0.0;
        if let Some(voice) = w.voice.take() {
            self.fade_out(voice);
        }
    }

    /// Instantly full clips (between waves).
    pub fn refill_weapons(&mut self) {
        self.stop_reload();
        for w in &mut self.weapons {
            w.in_clip = w.spec().clip;
        }
    }

    pub fn fire(&mut self) {
        let rate = self.powerups.fire_rate();
        let free = self.powerups.active(Power::InfiniteAmmo);
        let w = self.weapon_mut();
        let spec = w.spec();
        if w.timer > 0.0 || w.reloading() {
            return;
        }
        if w.kind == WeaponKind::Fist {
            w.timer = spec.cooldown / rate;
            w.swing_len = w.timer;
            w.hit_pending = true; // the sound plays when the punch lands
            return;
        }
        if w.in_clip <= 0 {
            return self.reload();
        }
        if w.has_clip() && !free {
            w.in_clip -= 1;
        }
        w.timer = spec.cooldown / rate;
        w.flash = if w.kind == WeaponKind::Beam { spec.cooldown + 0.02 } else { 0.08 }; // the beam stays lit while held
        let damage = spec.damage * self.powerups.damage_mult();
        for _ in 0..spec.pellets {
            let off = self.rng.uniform(-spec.spread, spec.spread);
            self.hitscan(off, damage, spec.kind == WeaponKind::Beam);
        }
        self.play(spec.sound);
        if self.weapon().in_clip <= 0 {
            self.reload();
        }
    }

    /// Hit every enemy in a short arc in front of you (that isn't behind a wall).
    fn punch_lands(&mut self) {
        let (px, py, angle) = (self.player.x, self.player.y, self.player.angle);
        if !self.player.alive() {
            return;
        }
        let damage = WEAPONS[WeaponKind::Fist as usize].damage * self.powerups.damage_mult();
        let mut hit = false;
        for e in self.enemies.iter_mut().filter(|e| e.alive()) {
            let (dx, dy) = (e.x - px, e.y - py);
            let d = dx.hypot(dy);
            if d - e.radius > REACH
                || wrap(dy.atan2(dx) - angle).abs() > ARC.to_radians()
                || !self.world.line_of_sight(px, py, e.x, e.y)
            {
                continue;
            }
            e.hurt(damage);
            if d > 1e-6 {
                let k = KNOCKBACK / d;
                (e.x, e.y) = self.world.slide((e.x, e.y), e.radius, dx * k, dy * k);
            }
            hit = true;
        }
        let sound = if hit { self.rng.choice(&PUNCHES) } else { Sound::Swing };
        self.play(sound);
    }
}
