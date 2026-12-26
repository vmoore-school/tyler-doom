//! Drawing a frame: the 3D view, the held weapon, and the HUD. The HUD is pixel art laid out for
//! 320x200, on a transparent layer of its own that's scaled up (sharply) over the view.

use std::f64::consts::PI;

use crate::art::brain;
use crate::entities::{Kind, Player, Source};
use crate::font::Font;
use crate::game::Game;
use crate::gfx::{rgb, rgba, round, Rect, Rgb, Surface};
use crate::leaderboard::Reply;
use crate::projectiles::{Flight, RUNE_DELAY, RUNE_RADIUS};
use crate::render::{blit_hud, greyscale, Sprite};
use crate::settings::*;
use crate::pickups::{Apple, Tree};
use crate::weapons::WeaponKind;

pub struct Fonts {
    label: Font,
    text: Font,
    mid: Font,
    bar: Font,
    big: Font,
}

impl Fonts {
    pub fn new() -> Self {
        Fonts { label: Font::new(12), text: Font::new(18), mid: Font::new(22), bar: Font::new(26), big: Font::new(32) }
    }
}

const GOLD: Rgb = (255, 215, 0);
const RADAR_R: i32 = 16;
const CX: i32 = W / 2;
const CY: i32 = VIEW_H / 2;
const FULL_VIEW: Rect = Rect { x: 0, y: 0, w: W, h: VIEW_H };

/// Lay translucent colour over part of the 3D view (`r` in 320x200 pixels), under the HUD.
fn tint(view: &mut Surface, c: Rgb, alpha: f64, r: Rect) {
    let k = view.w as f64 / W as f64;
    let at = |v: i32| round(v as f64 * k);
    view.tint(c, alpha as i32, Rect::new(at(r.x), at(r.y), at(r.right()) - at(r.x), at(r.bottom()) - at(r.y)));
}

impl Game {
    /// Draw the current frame and return it: opaque pixels, 0xffRRGGBB, the size of the window.
    pub fn draw(&mut self) -> &Surface {
        let mut win = std::mem::take(&mut self.window);
        if self.menu.active() {
            let shade = self.menu.shade();
            let still = !self.menu.title_screen() || shade > 200;
            match &self.backdrop {
                // Paused (or nearly blacked out): what's behind the menu doesn't change, so it's
                // only drawn (and darkened) once.
                Some((s, picture)) if still && *s == shade => win.px.copy_from_slice(&picture.px),
                _ => {
                    self.draw_game(&mut win);
                    win.tint((0, 0, 0), shade, self.content);
                    self.backdrop = still.then(|| (shade, win.clone()));
                }
            }
            self.draw_menu(&mut win);
        } else {
            self.backdrop = None;
            self.draw_game(&mut win);
        }
        self.window = win;
        &self.window
    }

    fn draw_game(&mut self, win: &mut Surface) {
        let mut view = std::mem::take(&mut self.view);
        let title = self.menu.title_screen();
        let art = self.art.clone();
        let sprite = |x, y, z, scale, image| Sprite { x, y, z, scale, image };
        let mut sprites: Vec<Sprite> = Vec::new();
        sprites.extend(self.enemies.iter().map(|e| sprite(e.x, e.y, e.z(), e.scale, e.image(&art))));
        sprites.extend(self.tree.iter().map(|t| sprite(t.x, t.y, 0.0, Tree::SCALE, &art.tree)));
        sprites.extend(self.apples.iter().map(|a| sprite(a.x, a.y, a.z, Apple::SCALE, &art.apple)));
        sprites.extend(self.projectiles.iter().map(|p| sprite(p.x, p.y, p.z, p.scale, p.image(&art))));
        sprites.extend(self.effects.iter().map(|b| sprite(b.x, b.y, b.z, b.scale(), b.image(&art))));
        let rows = if title { view.h } else { self.renderer.cam.view_h };
        self.renderer.render(&mut view, rows, &self.world, &self.player, sprites);

        if !title {
            let k = self.renderer.cam.k;
            if self.player.alive() {
                let bob = ((self.walk_t * 8.0).sin() * 4.0, (self.walk_t * 8.0).cos().abs() * 4.0);
                self.weapon().draw(&mut view, &self.weapon_art, bob);
                self.grapple.draw(&mut view, &art, &self.renderer.cam, &self.player, bob);
                if self.throw_t > 0.2 {
                    // grenade leaving the hand
                    let t = (0.4 - self.throw_t) / 0.2;
                    let size = (50.0 - 30.0 * t) * k;
                    let x = (CX as f64 + 40.0 - 30.0 * t) * k + size / 2.0;
                    let y = (VIEW_H as f64 - 40.0 - 50.0 * t) * k + size / 2.0;
                    view.blit_transformed(&art.grenade_mips, x, y, size, size, 0.0);
                }
            }
            let mut hud = std::mem::take(&mut self.hud);
            hud.px.fill(0);
            self.draw_hud(&mut view, &mut hud);
            blit_hud(&hud, &mut view);
            self.hud = hud;
        }
        self.present(&view, win);
        self.view = view;
    }

    /// Scale the finished picture into its place in the window.
    fn present(&self, view: &Surface, win: &mut Surface) {
        let r = self.content;
        let columns: Vec<usize> = (0..r.w).map(|x| (x as i64 * view.w as i64 / r.w as i64) as usize).collect();
        let row_start = |y: i32| (y * win.w + r.x) as usize;
        let mut last = -1;
        for y in 0..r.h {
            let sy = (y as i64 * view.h as i64 / r.h as i64) as i32;
            let start = row_start(r.y + y);
            if sy == last {
                let above = row_start(r.y + y - 1); // same as the row before
                win.px.copy_within(above..above + r.w as usize, start);
                continue;
            }
            last = sy;
            let from = &view.px[(sy * view.w) as usize..][..view.w as usize];
            let to = &mut win.px[start..start + r.w as usize];
            if from.len() == to.len() {
                to.copy_from_slice(from);
            } else {
                to.iter_mut().zip(&columns).for_each(|(d, &x)| *d = from[x]);
            }
        }
    }

    // --- HUD ---

    fn draw_hud(&self, view: &mut Surface, hud: &mut Surface) {
        let (p, f) = (&self.player, &self.fonts);
        let green = rgb((0, 255, 0));
        hud.line(green, (CX - 4, CY), (CX + 4, CY), 1);
        hud.line(green, (CX, CY - 4), (CX, CY + 4), 1);
        if self.headshot_flash > 0.0 {
            let red = (255, 60, 60);
            for (sx, sy) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
                hud.line(rgb(red), (CX + 4 * sx, CY + 4 * sy), (CX + 8 * sx, CY + 8 * sy), 2);
            }
            f.text.center(hud, "HEADSHOT", red, CX, CY + 18);
        }
        self.draw_rune_warning(view, hud);
        if p.hurt_flash > 0.0 {
            tint(view, (255, 0, 0), p.hurt_flash * 300.0, FULL_VIEW);
        }
        for i in 0..self.grenades {
            // under the radar, out of the way of the held weapon
            hud.blit(&self.art.grenade_icon, W - 18 - i * 16, RADAR_R * 2 + 10);
        }
        let mut y = 3;
        for (power, t) in self.powerups.timers.iter().filter(|t| t.1 > 0.0) {
            f.text.draw(hud, &format!("{} {}", power.name(), t.ceil()), GOLD, 3, y);
            y += 12;
        }
        if self.powerups.message_t > 0.0 {
            f.big.center(hud, &self.powerups.message, GOLD, CX, CY + 34);
        }
        self.draw_status_bar(hud);
        if !p.alive() {
            let t = self.death_t.unwrap_or(0.0);
            if self.killed_by_verity() {
                self.draw_brain_eating(view, hud, t);
            } else {
                self.draw_death(view, hud, t);
            }
            if self.death_scene_done() {
                self.draw_score_status(hud);
            }
            return;
        }
        self.draw_radar(hud);
        self.draw_boss_ui(view, hud);
        if let Some(t) = self.countdown {
            let red = (255, 40, 40);
            f.big.center(hud, &format!("WAVE {} CLEARED", self.wave), red, CX, CY - 40);
            f.big.center(hud, &format!("next wave in {}", t.ceil()), red, CX, CY - 16);
        }
        if !self.menu.active() {
            self.draw_notice(hud);
        }
    }

    /// Top-right compass: a blip on the ring for each enemy, in its direction relative to where
    /// you're facing (up = ahead). Closer enemies are bigger and brighter.
    fn draw_radar(&self, hud: &mut Surface) {
        let (r, p) = (RADAR_R, &self.player);
        let (cx, cy) = (W - r - 4, r + 4);
        hud.circle(rgba((0, 0, 0), 140), (cx, cy), r + 1);
        hud.circle_outline(rgb((90, 90, 90)), (cx, cy), r);
        let on_ring = |a: f64, d: f64| ((cx as f64 + a.sin() * d) as i32, (cy as f64 - a.cos() * d) as i32);
        for a in [-fov() / 2.0, fov() / 2.0] {
            hud.line(rgb((60, 90, 60)), (cx, cy), on_ring(a, (r - 1) as f64), 1); // view cone
        }
        for e in self.enemies.iter().filter(|e| e.alive()) {
            let near = (1.0 - (e.x - p.x).hypot(e.y - p.y) / 25.0).max(0.0); // 1 = on top of you
            let boss = e.kind == Kind::Verity;
            let pale = (40.0 + 60.0 * (1.0 - near)).floor();
            let c = if boss { [255.0, 220.0, 0.0] } else { [255.0, pale, pale] };
            let c = c.map(|v| (v * (0.45 + 0.55 * near)) as u8);
            let size = if boss { 4 } else { 1 + round(2.0 * near) };
            let a = (e.y - p.y).atan2(e.x - p.x) - p.angle;
            hud.circle(rgb((c[0], c[1], c[2])), on_ring(a, (r - 2) as f64), size);
        }
        hud.fill_rect(rgb((0, 255, 0)), Rect::new(cx - 1, cy - 1, 3, 3));
    }

    /// Runes land under your feet, out of view: glow purple from the bottom of the screen (faster
    /// as it's about to erupt) while you're standing in one.
    fn draw_rune_warning(&self, view: &mut Surface, hud: &mut Surface) {
        let p = &self.player;
        let charge = self
            .projectiles
            .iter()
            .filter(|r| matches!(r.flight, Flight::Rune))
            .filter(|r| (r.x - p.x).hypot(r.y - p.y) < RUNE_RADIUS + Player::RADIUS)
            .map(|r| r.t / RUNE_DELAY)
            .reduce(f64::max);
        let Some(k) = charge.filter(|_| p.alive()) else { return };
        let pulse = 0.6 + 0.4 * (k * k * 40.0).sin();
        for y in (0..50).step_by(5) {
            // stronger towards the bottom
            let alpha = pulse * 150.0 * (y as f64 + 2.5) / 50.0;
            tint(view, (170, 60, 255), alpha, Rect::new(0, VIEW_H - 50 + y, W, 5));
        }
        self.fonts.text.center(hud, "RUNE! MOVE!", (235, 200, 255), CX, VIEW_H - 30);
    }

    /// Boxed message in the lower middle of the view (beam warning, locked weapon).
    fn draw_notice(&self, hud: &mut Surface) {
        let (Some(n), f) = (&self.notice, &self.fonts) else { return };
        let lines: Vec<(&Font, Rgb, &String)> = n
            .lines
            .iter()
            .enumerate()
            .map(|(i, line)| match (i, n.warning) {
                (0, true) => (&f.mid, (255, 60, 60), line),
                (0, false) => (&f.mid, GOLD, line),
                _ => (&f.text, (255, 255, 255), line),
            })
            .collect();
        let w = lines.iter().map(|l| l.0.width(l.2)).max().unwrap_or(0) + 16;
        let h = lines.iter().map(|l| l.0.height + 2).sum::<i32>() + 10;
        let r = Rect::centered(CX, VIEW_H - 50, w, h);
        hud.tint((0, 0, 0), 190, r);
        if n.warning {
            hud.rect_outline(rgb((255, 60, 60)), r);
        }
        let mut y = r.y + 6;
        for (font, color, line) in lines {
            font.draw(hud, line, color, CX - font.width(line) / 2, y);
            y += font.height + 2;
        }
    }

    fn draw_boss_ui(&self, view: &mut Surface, hud: &mut Surface) {
        let f = &self.fonts.text;
        if self.backrooms_t > 0.0 {
            // the Backrooms: buzzing yellow haze
            tint(view, (210, 190, 70), 70.0 + 30.0 * (self.backrooms_t * 40.0).sin(), FULL_VIEW);
        }
        if self.sens_t > 0.0 {
            let way = if self.sens_mult > 1.0 { "WAY UP" } else { "WAY DOWN" };
            f.center(hud, &format!("SENSITIVITY {way}"), (90, 140, 255), CX, VIEW_H - 30);
        }
        if let Some(v) = self.verity().filter(|v| v.alive()) {
            let r = Rect::new(CX - 80, 4, 160, 7);
            hud.fill_rect(rgb((40, 0, 0)), r);
            hud.fill_rect(rgb((255, 210, 0)), Rect { w: (r.w as f64 * v.hp.max(0.0) / v.boss.max_hp) as i32, ..r });
            hud.rect_outline(rgb((0, 0, 0)), r);
            let stunned = if v.boss.stun > 0.0 { "  STUNNED" } else { "" };
            f.center(hud, &format!("VERITY  Lv {}{stunned}", v.boss.level), (255, 220, 0), CX, 18);
        }
        if self.speech_t > 0.0 {
            hud.tint((0, 0, 0), 170, Rect::centered(CX, 32, f.width(&self.speech), f.height).inflate(8, 4));
            f.center(hud, &self.speech, (255, 240, 120), CX, 32);
        }
        if let Some(q) = &self.quiz {
            let r = Rect::new(30, 44, W - 60, 62);
            hud.tint((20, 20, 60), 220, r);
            hud.rect_outline(rgb((255, 210, 0)), r);
            f.draw(hud, &format!("{}  ({})", q.question, q.t.ceil()), (255, 255, 255), r.x + 6, r.y + 5);
            for (i, (key, answer)) in ["Z", "X", "C"].iter().zip(&q.answers).enumerate() {
                f.draw(hud, &format!("[{key}] {answer}"), (255, 220, 0), r.x + 10, r.y + 20 + i as i32 * 13);
            }
        }
    }

    /// Classic Doom layout: ammo | health | face | wave | enemies left.
    fn draw_status_bar(&self, hud: &mut Surface) {
        let (p, f, top) = (&self.player, &self.fonts, VIEW_H);
        hud.fill_rect(rgb((70, 70, 70)), Rect::new(0, top, W, BAR_H));
        hud.line(rgb((120, 120, 120)), (0, top), (W, top), 1);
        let w = self.weapon();
        let spec = w.spec();
        let ammo = match w.kind {
            WeaponKind::Fist => "MELEE".into(),
            WeaponKind::Beam => "INF".into(),
            _ if w.reloading() => "RELOAD".into(),
            _ => format!("{}/{}", w.in_clip, spec.clip),
        };
        let name = if f.label.width(spec.name) <= 62 { spec.name } else { spec.short_name };
        let left = self.enemies.iter().filter(|e| e.alive()).count();
        let face_w = BAR_H - 4;
        let face_x = CX - face_w / 2;
        let boxes = [
            (2, 66, ammo, name),
            (70, 66, format!("{}%", p.health), "HEALTH"),
            (face_x + face_w + 4, 70, self.wave.to_string(), "WAVE"),
            (face_x + face_w + 76, 70, left.to_string(), "LEFT"),
        ];
        for (x, w, value, label) in boxes {
            let r = Rect::new(x, top + 2, w, BAR_H - 4);
            hud.fill_rect(rgb((45, 45, 45)), r);
            hud.rect_outline(rgb((100, 100, 100)), r);
            // in the biggest font it fits in
            let font = [&f.bar, &f.mid].into_iter().find(|f| f.width(&value) <= w - 4).unwrap_or(&f.text);
            font.center(hud, &value, (200, 30, 30), x + w / 2, top + 13);
            f.label.center(hud, &label.chars().take(14).collect::<String>(), (200, 200, 200), x + w / 2, top + BAR_H - 7);
        }
        hud.fill_rect(rgb((20, 20, 20)), Rect::new(face_x - 2, top + 1, face_w + 4, BAR_H - 2));
        hud.blit(&self.portrait(face_w), face_x, top + 2);
    }

    /// The status bar face, bloodier as health drops.
    fn portrait(&self, size: i32) -> Surface {
        let Some(cam) = &self.webcam else {
            let mut s = Surface::filled(size, size, (40, 30, 30));
            s.circle(rgb((150, 110, 90)), (size / 2, size / 2), size / 3);
            return s;
        };
        let face = cam.smoothscaled(size, size);
        if !self.player.alive() {
            return face.tinted((0, 0, 0), (140, 30, 30));
        }
        let red = ((1.0 - self.player.health as f64 / 100.0) * 140.0 + self.player.hurt_flash * 300.0) as i32;
        if red <= 0 {
            return face;
        }
        let rest = (255 - red).max(80) as u8;
        face.tinted((red.min(255) as u8, 0, 0), (255, rest, rest))
    }

    // --- death screens ---

    /// Fade to red, your greyed-out face next to whoever got you.
    fn draw_death(&self, view: &mut Surface, hud: &mut Surface, t: f64) {
        tint(view, (60, 0, 0), (t * 260.0).min(210.0), FULL_VIEW);
        if t < 0.5 {
            return;
        }
        let f = &self.fonts;
        let a = ((t - 0.5) * 400.0).min(255.0) as i32; // everything below fades in
        f.big.center_alpha(hud, "YOU DIED", (220, 30, 30), CX, 22, a);
        let face = greyscale(&self.dead_face.smoothscaled(72, 72)).tinted((0, 0, 0), (255, 150, 150));
        hud.blit_alpha(&face, CX - 92, CY - 40, a);
        let (name, sprite) = match self.player.killer {
            Some(Source::Grenade) => ("YOUR OWN GRENADE".into(), Some(&self.art.grenade[0])),
            Some(Source::Enemy(kind)) => (kind.title().to_uppercase(), Some(&self.art.frames(kind).attack)),
            None => ("SOMETHING".to_string(), None),
        };
        if let Some(s) = sprite {
            hud.blit_alpha(&s.smoothscaled(72, 72), CX + 20, CY - 40, a);
        }
        f.text.center_alpha(hud, &format!("KILLED BY {name}"), (255, 200, 200), CX, CY + 42, a);
    }

    /// Verity eats your brain.
    fn draw_brain_eating(&self, view: &mut Surface, hud: &mut Surface, t: f64) {
        tint(view, (20, 0, 0), (t * 300.0).min(230.0), FULL_VIEW);
        let (hs, hx, hy) = (80, CX - 85, CY - 25);
        let mut head = self.dead_face.smoothscaled(hs, hs);
        let bites = (((t - 1.6).max(0.0) / 0.22) as i32).min(7);
        for i in 0..bites {
            // bite marks out of the top of your head
            let x = 12 + (i * 37) % (hs - 24);
            head.circle(rgb((90, 0, 0)), (x, 6 + (i % 3) * 6), 9);
            head.line(rgb((150, 0, 0)), (x, 14), (x, 24 + i * 3), 2);
        }
        hud.blit(&head, hx, hy);
        let vs = 96.0;
        let off = (W + 10) as f64;
        let (vx, vy) = ((off + ((CX - 15) as f64 - off) * t.min(1.0)).trunc(), (CY - 60) as f64); // slides in
        let eating = 1.6 < t && t < 3.2;
        let chomp = if eating { 1.0 + 0.08 * (t * 25.0).sin() } else { 1.0 };
        let img = if t > 1.0 { &self.art.verity_grin } else { &self.art.verity_calm };
        let (w, h) = (vs * chomp, vs / chomp);
        hud.blit_transformed(img, vx + w / 2.0, vy + h / 2.0, w, h, 0.0);
        if 1.0 < t && t < 3.2 {
            // brain floats from head to mouth and gets eaten
            let k = ((t - 1.0) / 0.6).min(1.0);
            let (sx, sy) = ((hx + hs / 2) as f64, hy as f64);
            let (mx, my) = (vx + vs / 2.0, vy + vs * 0.66);
            let (bx, by) = (sx + (mx - sx) * k, sy - 25.0 * (k * PI).sin() + (my - sy) * k);
            let size = (36.0 * (1.0 - (t - 1.6).max(0.0) / 1.6)) as i32;
            if size > 2 {
                hud.blit_center(&brain(size), bx as i32, by as i32, 255);
            }
        }
        if t > 3.2 {
            self.fonts.big.center(hud, "VERITY ATE YOUR BRAIN", (255, 220, 0), CX, 18);
        }
    }

    /// Death screen footer: name prompt / submission status, then the restart hint.
    fn draw_score_status(&self, hud: &mut Surface) {
        let f = &self.fonts;
        if let Some(name) = &self.name_entry {
            let r = Rect::new(CX - 85, VIEW_H - 33, 170, 31);
            hud.tint((0, 0, 0), 200, r);
            hud.rect_outline(rgb(GOLD), r);
            let cursor = if (self.now / 0.4) as i64 % 2 == 1 { "_" } else { " " };
            let mut y = r.y + 2;
            for (font, line, color) in [
                (&f.label, "NAME FOR THE LEADERBOARD", GOLD),
                (&f.text, &format!("{name}{cursor}"), (255, 255, 255)),
                (&f.label, "Enter: submit    Esc: skip", (200, 200, 200)),
            ] {
                font.draw(hud, line, color, CX - font.width(line) / 2, y);
                y += font.height;
            }
            return;
        }
        let (bad, good) = ((255, 120, 120), (120, 255, 120));
        let status = match &self.leaderboard.submitted {
            _ if !self.leaderboard_valid && self.leaderboard.enabled() => {
                Some(("Tyler Death Beam used - score not submitted".to_string(), bad))
            }
            Reply::NotAsked => None,
            Reply::Pending(_) => Some(("Submitting score...".into(), GOLD)),
            Reply::Done(()) => Some(("Score submitted to the leaderboard!".into(), good)),
            Reply::Failed(e) => Some((format!("Couldn't submit: {e}"), bad)),
        };
        if let Some((text, color)) = status {
            f.text.center(hud, &text, color, CX, VIEW_H - 24);
        }
        let hint = format!("DIED ON WAVE {}  -  {} KILLS  -  press R", self.wave, self.kills);
        f.text.center(hud, &hint, (255, 60, 60), CX, VIEW_H - 10);
    }
}
