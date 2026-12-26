//! The game itself: settings, input, waves, and the per-frame update. Drawing is in hud.rs.

use std::rc::Rc;

use serde_json::{json, Value};

use crate::art::{stand_in_face, walls, Art, WeaponArt};
use crate::boss::Quiz;
use crate::entities::{wrap, Enemy, Kind, Player, Source, State, FACES, ROLES};
use crate::gfx::{round, Rect, Surface};
use crate::grapple::Grapple;
use crate::hud::Fonts;
use crate::input::{Button, Clock, Cmd, Event, Key};
use crate::leaderboard::{clean_name, Leaderboard, Reply, NAME_MAX, SUPABASE_KEY, SUPABASE_URL};
use crate::menus::{Menu, Screen};
use crate::pickups::{Apple, Power, Powerups, Tree};
use crate::projectiles::{Burst, Projectile};
use crate::render::Renderer;
use crate::rng::Rng;
use crate::settings::*;
use crate::sound::Sound;
use crate::weapons::{Weapon, WeaponKind, SLOTS, WEAPONS};
use crate::world::{World, LEVEL};

/// Size of the 3D view.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Resolution {
    Retro,  // 320x200
    Medium, // half the window's
    Full,   // the window's own
}

impl Resolution {
    pub const ALL: [Resolution; 3] = [Resolution::Retro, Resolution::Medium, Resolution::Full];

    pub fn name(self) -> &'static str {
        match self {
            Resolution::Retro => "retro",
            Resolution::Medium => "medium",
            Resolution::Full => "full",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub fullscreen: bool,
    pub resolution: Resolution,
    pub name: String, // last name used on the leaderboard
}

impl Settings {
    /// From saved JSON; anything missing or broken gets its default.
    pub fn from_json(text: &str) -> Self {
        let v: Value = serde_json::from_str(text).unwrap_or_default();
        let res = v["resolution"].as_str().unwrap_or_default();
        Settings {
            fullscreen: v["fullscreen"].as_bool().unwrap_or(false),
            resolution: Resolution::ALL.into_iter().find(|r| r.name() == res).unwrap_or(Resolution::Retro),
            name: v["name"].as_str().unwrap_or_default().into(),
        }
    }

    fn to_json(&self) -> String {
        let v = json!({"fullscreen": self.fullscreen, "resolution": self.resolution.name(), "name": self.name});
        serde_json::to_string_pretty(&v).unwrap()
    }
}

pub struct Config {
    pub settings: Settings,
    pub web: bool,
    pub seed: u32,
    /// What Verity calls you.
    pub username: String,
    /// Window size in pixels.
    pub size: (i32, i32),
    /// (URL, key) to use instead of the real leaderboard, for testing.
    pub leaderboard: Option<(String, String)>,
}

/// A boxed message in the lower middle of the view.
pub struct Notice {
    pub lines: Vec<String>,
    pub t: f64,
    pub warning: bool,
}

pub struct Game {
    pub(crate) web: bool,
    pub(crate) settings: Settings,
    pub(crate) username: String,
    pub(crate) clock: Clock,
    pub(crate) rng: Rng,
    pub(crate) cmds: Vec<Cmd>,
    next_id: u32, // for enemies, trees and sounds
    pub(crate) now: f64,

    // display
    pub(crate) art: Rc<Art>,
    pub(crate) weapon_art: Rc<WeaponArt>,
    wall_textures: [Surface; 3],
    pub(crate) fonts: Rc<Fonts>,
    pub(crate) renderer: Renderer,
    pub(crate) window: Surface,
    pub(crate) content: Rect, // where the 16:10 picture is in the window
    pub(crate) view: Surface, // the picture at the chosen resolution
    pub(crate) hud: Surface,  // transparent 320x200 layer over it
    pub(crate) backdrop: Option<(i32, Surface)>, // (shade, picture) of the paused game behind a menu
    pub(crate) webcam: Option<Surface>, // the player's face, 120x120

    // input
    held: Vec<Key>,
    fire_held: bool,
    wheel: f64,
    last_tap: Option<(Key, f64)>,

    pub(crate) menu: Menu,
    pub(crate) leaderboard: Leaderboard,
    pub(crate) deaths: i32,

    // this round
    pub(crate) world: World,
    pub(crate) player: Player,
    pub(crate) enemies: Vec<Enemy>,
    pub(crate) projectiles: Vec<Projectile>,
    pub(crate) effects: Vec<Burst>,
    pub(crate) apples: Vec<Apple>,
    pub(crate) tree: Option<Tree>,
    pub(crate) weapons: Vec<Weapon>,
    pub(crate) current: WeaponKind,
    prev_weapon: WeaponKind, // where T switches back to from the beam
    pub(crate) grapple: Grapple,
    pub(crate) powerups: Powerups,
    pub(crate) grenades: i32,
    pub(crate) throw_t: f64, // throw animation / cooldown timer
    pub(crate) walk_t: f64,
    pub(crate) headshot_flash: f64,
    pub(crate) wave: i32,
    pub(crate) countdown: Option<f64>, // to the next wave
    pub(crate) kills: i32,
    pub(crate) speech: String,
    pub(crate) speech_t: f64,
    pub(crate) quiz: Option<Quiz>,
    pub(crate) backrooms_t: f64,
    pub(crate) sens_t: f64, // Falsity scrambles your look sensitivity while this is > 0
    pub(crate) sens_mult: f64,
    pub(crate) notice: Option<Notice>,
    beam_enabled: bool,                // the Tyler Death Beam is opt-in per round (press T)
    pub(crate) leaderboard_valid: bool, // turned off by enabling the beam

    // after dying
    pub(crate) death_t: Option<f64>,
    pub(crate) dead_face: Surface,
    next_chomp: f64,
    pub(crate) name_entry: Option<String>, // being typed
    score_handled: bool,                   // name prompt shown (submitted or skipped) for this run
}

const MAX_GRENADES: i32 = 3;

impl Game {
    pub fn new(cfg: Config) -> Self {
        let art = Rc::new(Art::load());
        let (url, key) = cfg.leaderboard.unwrap_or((SUPABASE_URL.into(), SUPABASE_KEY.into()));
        let wall_textures = walls();
        let world = World::new(&LEVEL);
        let mut game = Game {
            web: cfg.web,
            settings: cfg.settings,
            username: cfg.username,
            clock: Clock::default(),
            rng: Rng::new(cfg.seed),
            cmds: Vec::new(),
            next_id: 0,
            now: 0.0,
            weapon_art: Rc::new(WeaponArt::new(&art, 1.0)),
            fonts: Rc::new(Fonts::new()),
            renderer: Renderer::new(&wall_textures, W),
            wall_textures,
            window: Surface::filled(cfg.size.0.max(1), cfg.size.1.max(1), (0, 0, 0)),
            content: Rect::default(),
            view: Surface::default(),
            hud: Surface::new(W, H),
            backdrop: None,
            webcam: None,
            held: Vec::new(),
            fire_held: false,
            wheel: 0.0,
            last_tap: None,
            menu: Menu::new(Rect::new(0, 0, W, H), &art.logo),
            leaderboard: Leaderboard::new(&url, &key),
            deaths: 0,
            player: Player::new(world.start),
            world,
            enemies: Vec::new(),
            projectiles: Vec::new(),
            effects: Vec::new(),
            apples: Vec::new(),
            tree: None,
            weapons: Vec::new(),
            current: WeaponKind::Pistol,
            prev_weapon: WeaponKind::Pistol,
            grapple: Grapple::default(),
            powerups: Powerups::default(),
            grenades: MAX_GRENADES,
            throw_t: 0.0,
            walk_t: 0.0,
            headshot_flash: 0.0,
            wave: 1,
            countdown: None,
            kills: 0,
            speech: String::new(),
            speech_t: 0.0,
            quiz: None,
            backrooms_t: 0.0,
            sens_t: 0.0,
            sens_mult: 1.0,
            notice: None,
            beam_enabled: false,
            leaderboard_valid: true,
            death_t: None,
            dead_face: Surface::default(),
            next_chomp: 0.0,
            name_entry: None,
            score_handled: false,
            art,
        };
        game.apply_display();
        game.reset();
        game.open_menu(Screen::Main);
        game
    }

    // --- for the platform ---

    /// What the game wants done since the last call.
    pub fn take_cmds(&mut self) -> Vec<Cmd> {
        std::mem::take(&mut self.cmds)
    }

    pub fn set_clock(&mut self, clock: Clock) {
        self.clock = clock;
    }

    /// A new picture of the player: 120x120, mirrored like a selfie.
    pub fn set_webcam(&mut self, face: Surface) {
        self.webcam = Some(face);
    }

    /// The answer to a `Cmd::Http` (status 0 if it couldn't be reached).
    pub fn http_done(&mut self, id: u32, status: u16, text: &str) {
        self.leaderboard.answer(id, status, text);
    }

    /// The window changed size.
    pub fn resize(&mut self, w: i32, h: i32) {
        if (w, h) != (self.window.w, self.window.h) && w > 0 && h > 0 {
            self.window = Surface::filled(w, h, (0, 0, 0));
            self.apply_display();
        }
    }

    /// In the middle of a round (so closing the window would lose something).
    pub fn in_round(&self) -> bool {
        !self.menu.title_screen() && self.player.alive()
    }

    // --- settings / display ---

    pub(crate) fn save_settings(&mut self) {
        self.cmds.push(Cmd::SaveSettings(self.settings.to_json()));
    }

    /// Size of the game picture (3D view + status bar) for a resolution setting.
    pub(crate) fn view_size(&self, res: Resolution) -> (i32, i32) {
        let m = self.content.w as f64 / W as f64; // how much the 320x200 picture is scaled up on screen
        let k = match res {
            Resolution::Retro => 1.0,
            Resolution::Medium => (m / 2.0).max(1.0),
            Resolution::Full => m,
        };
        (round(W as f64 * k).max(1), round(H as f64 * k).max(1))
    }

    /// Set up everything that depends on the window size or resolution setting.
    pub(crate) fn apply_display(&mut self) {
        let (ww, wh) = (self.window.w, self.window.h);
        let m = (ww as f64 / W as f64).min(wh as f64 / H as f64); // black bars if the window isn't 16:10
        let (cw, ch) = (round(W as f64 * m).clamp(1, ww), round(H as f64 * m).clamp(1, wh));
        self.content = Rect::centered(ww / 2, wh / 2, cw, ch);
        self.window.px.fill(0xff00_0000);
        let (vw, vh) = self.view_size(self.settings.resolution);
        self.view = Surface::filled(vw, vh, (0, 0, 0));
        self.renderer = Renderer::new(&self.wall_textures, vw);
        let k = self.renderer.cam.k;
        if self.weapon_art.k != k {
            self.weapon_art = Rc::new(WeaponArt::new(&self.art, k));
        }
        self.backdrop = None;
        self.menu = self.menu.resized(self.content, &self.art.logo);
    }

    // --- rounds and waves ---

    pub(crate) fn reset(&mut self) {
        if !self.weapons.is_empty() {
            self.stop_reload(); // don't leave a reload sound playing into the new round
        }
        self.player = Player::new(self.world.start);
        self.enemies.clear();
        self.projectiles.clear();
        self.effects.clear();
        self.apples.clear();
        self.tree = None;
        self.weapons = WEAPONS.iter().map(|s| Weapon::new(s.kind)).collect();
        self.current = WeaponKind::Pistol;
        self.prev_weapon = WeaponKind::Pistol;
        self.grapple = Grapple::default();
        self.powerups = Powerups::default();
        self.grenades = MAX_GRENADES;
        self.throw_t = 0.0;
        self.walk_t = 0.0;
        self.headshot_flash = 0.0;
        self.wave = 1;
        self.countdown = None;
        self.kills = 0;
        self.speech_t = 0.0;
        self.quiz = None;
        self.backrooms_t = 0.0;
        self.sens_t = 0.0;
        self.sens_mult = 1.0;
        self.notice = None;
        self.beam_enabled = false;
        self.leaderboard_valid = true;
        self.death_t = None;
        self.next_chomp = 0.0;
        self.name_entry = None;
        self.score_handled = false;
        self.leaderboard.submitted = Reply::NotAsked;
        self.start_wave();
    }

    fn new_id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    /// Add an enemy that's already hunting the player.
    pub(crate) fn spawn(&mut self, kind: Kind, x: f64, y: f64) {
        let id = self.new_id();
        let mut e = Enemy::new(kind, id, x, y, &mut self.rng);
        e.state = State::Chase;
        self.enemies.push(e);
    }

    /// Normal waves grow by one enemy each time; every BOSS_EVERY waves, Verity shows up.
    fn start_wave(&mut self) {
        let (px, py) = (self.player.x, self.player.y);
        let tiles = self.world.free_tiles(px, py, 8.0);
        if self.wave % BOSS_EVERY == 0 {
            let level = self.wave / BOSS_EVERY; // stronger every encounter
            let far = |t: &(f64, f64)| (t.0 - px).hypot(t.1 - py);
            let (x, y) = tiles.into_iter().max_by(|a, b| far(a).total_cmp(&far(b))).expect("a level with room");
            let id = self.new_id();
            let verity = Enemy::verity(id, x, y, level, &mut self.rng);
            self.enemies.push(verity);
            self.say(&format!("IT'S ME. IT'S VERITY. (Level {level})"), 3.0);
        } else {
            for (x, y) in self.rng.sample(&tiles, self.wave as usize + 2) {
                let kind = Kind::Friend(self.rng.choice(&FACES), self.rng.choice(&ROLES));
                self.spawn(kind, x, y);
            }
        }
        // A new Tree of Life somewhere random (apples already on the floor stay).
        let spot = self.rng.choice(&self.world.free_tiles(px, py, 6.0));
        self.tree = Some(Tree::new(self.new_id(), spot));
        for (i, w) in WEAPONS[..SLOTS].iter().enumerate() {
            if w.unlock_wave == self.wave && self.wave > 1 {
                self.show_notice(&[&format!("{} UNLOCKED", w.name), &format!("Press {} to use it", i + 1)], 4.0, false);
            }
        }
    }

    // --- weapons ---

    /// T: switch to the Tyler Death Beam (enabling it the first time, which voids the leaderboard
    /// for this round), or back to the previous weapon.
    fn toggle_beam(&mut self) {
        if self.current == WeaponKind::Beam {
            return self.switch_to(self.prev_weapon);
        }
        if !self.beam_enabled {
            self.beam_enabled = true;
            self.leaderboard_valid = false;
            let lines = [
                "TYLER DEATH BEAM ENABLED",
                "Leaderboard entries for this round will not be valid",
                "Press T again to switch back",
            ];
            self.show_notice(&lines, 4.0, true);
        }
        self.switch_to(WeaponKind::Beam);
    }

    /// Number keys: a gun, if it's unlocked by this wave.
    fn select_weapon(&mut self, slot: usize) {
        let Some(w) = WEAPONS[..SLOTS].get(slot) else { return };
        if self.wave < w.unlock_wave {
            let lines = [format!("{} IS LOCKED", w.name), format!("Unlocks at wave {}", w.unlock_wave)];
            return self.show_notice(&[&lines[0], &lines[1]], 2.0, false);
        }
        self.switch_to(w.kind);
    }

    /// Scroll wheel: next/previous unlocked gun, wrapping around. Locked ones are skipped silently.
    fn cycle_weapon(&mut self, step: i32) {
        let slots: Vec<_> = WEAPONS[..SLOTS].iter().filter(|w| self.wave >= w.unlock_wave).map(|w| w.kind).collect();
        let cur = if self.current == WeaponKind::Beam { self.prev_weapon } else { self.current };
        let i = slots.iter().position(|&k| k == cur).unwrap_or(0) as i32;
        self.switch_to(slots[(i + step).rem_euclid(slots.len() as i32) as usize]);
    }

    fn switch_to(&mut self, kind: WeaponKind) {
        if kind == self.current {
            return;
        }
        self.stop_reload(); // a cancelled reload keeps the clip as it was
        if self.current != WeaponKind::Beam {
            self.prev_weapon = self.current;
        }
        self.current = kind;
    }

    /// Fire a ray from the player; damage the nearest enemy in front of the wall (or every enemy
    /// along the ray if `pierce`). Hits in the head zone deal bonus damage.
    pub(crate) fn hitscan(&mut self, angle_offset: f64, damage: f64, pierce: bool) {
        let p = &self.player;
        let (s, c) = (p.angle + angle_offset).sin_cos();
        let wall = self.world.cast(p.x, p.y, c, s).dist;
        let mut hits: Vec<(f64, usize, bool)> = Vec::new();
        for (i, e) in self.enemies.iter().enumerate().filter(|(_, e)| e.alive()) {
            let (dx, dy) = (e.x - p.x, e.y - p.y);
            let along = dx * c + dy * s;
            if along <= 0.0 || along >= wall || (dy * c - dx * s).abs() >= e.radius {
                continue;
            }
            // Height (world units) the crosshair points at at this distance.
            let z = 0.5 + p.cam_z() + p.pitch * along / base_proj();
            if e.z() <= z && z <= e.z() + e.scale {
                hits.push((along, i, z >= e.z() + e.scale * (1.0 - e.head_frac)));
            }
        }
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        if !pierce {
            hits.truncate(1);
        }
        for (_, i, head) in hits {
            if head {
                self.headshot_flash = 0.4;
            }
            self.enemies[i].hurt(if head { damage * HEADSHOT_MULT } else { damage });
        }
    }

    fn throw_grenade(&mut self) {
        let p = &self.player;
        if !p.alive() || self.grenades <= 0 || self.throw_t > 0.0 {
            return;
        }
        self.grenades -= 1;
        self.throw_t = 0.4;
        let (s, c) = p.angle.sin_cos();
        let up = p.pitch / base_proj(); // look up to throw higher/further
        let speed = 7.0;
        let v = (c * speed, s * speed, 2.5 + up * speed);
        self.projectiles.push(Projectile::grenade(p.x + c * 0.3, p.y + s * 0.3, 0.45, v));
    }

    // --- sounds and messages ---

    pub(crate) fn play(&mut self, sound: Sound) -> u32 {
        let voice = self.new_id();
        self.cmds.push(Cmd::Play { sound, voice });
        voice
    }

    pub(crate) fn fade_out(&mut self, voice: u32) {
        self.cmds.push(Cmd::FadeOut { voice });
    }

    pub(crate) fn say(&mut self, text: &str, dur: f64) {
        self.speech = text.into();
        self.speech_t = dur;
    }

    fn show_notice(&mut self, lines: &[&str], t: f64, warning: bool) {
        self.notice = Some(Notice { lines: lines.iter().map(|s| s.to_string()).collect(), t, warning });
    }

    pub(crate) fn verity(&self) -> Option<&Enemy> {
        self.enemies.iter().find(|e| e.kind == Kind::Verity)
    }

    fn answer_quiz(&mut self, answer: Option<usize>) {
        let Some(q) = self.quiz.take() else { return };
        if answer == Some(q.correct) {
            if let Some(v) = self.enemies.iter_mut().find(|e| e.id == q.verity) {
                v.boss.stun = 3.0;
            }
            self.say("Correct?! Impossible... (Verity is stunned: double damage!)", 2.5);
        } else {
            self.player.hurt(q.dmg, Some(Source::Enemy(Kind::Verity)));
            self.play(Sound::Hurt);
            self.say(&format!("WRONG. It's {}. I know everything.", q.answers[q.correct]), 2.5);
        }
    }

    // --- leaderboard: name prompt after a valid run ---

    pub(crate) fn killed_by_verity(&self) -> bool {
        self.player.killer == Some(Source::Enemy(Kind::Verity))
    }

    pub(crate) fn death_scene_done(&self) -> bool {
        self.death_t.unwrap_or(0.0) > if self.killed_by_verity() { 3.2 } else { 1.5 }
    }

    fn name_entry_event(&mut self, ev: &Event) {
        let Some(name) = &mut self.name_entry else { return };
        match ev {
            Event::Text(text) => {
                let typed = text.to_uppercase();
                name.extend(typed.chars().filter(|c| !c.is_control()));
                *name = name.chars().take(NAME_MAX).collect();
            }
            Event::Key { key: Key::Backspace, down: true, .. } => {
                name.pop();
            }
            Event::Key { key: Key::Enter, down: true, repeat: false } => {
                let name = clean_name(name);
                if !name.is_empty() {
                    self.settings.name = name.clone();
                    self.save_settings();
                    let req = self.leaderboard.submit(&name, self.wave, self.kills);
                    self.cmds.push(Cmd::Http(req));
                    self.name_entry = None;
                }
            }
            Event::Key { key: Key::Escape, down: true, .. } => self.name_entry = None,
            _ => {}
        }
    }

    // --- input ---

    pub fn event(&mut self, ev: Event) {
        match ev {
            Event::Key { key, down, .. } => {
                let was_held = self.held.contains(&key);
                self.held.retain(|&k| k != key);
                if down {
                    self.held.push(key);
                    if !was_held && !self.menu.active() && self.name_entry.is_none() {
                        self.direction_tap(key);
                    }
                }
            }
            Event::Button { button: Button::Left, down } => self.fire_held = down,
            Event::FocusLost => {
                self.held.clear();
                self.fire_held = false;
                self.grapple.release();
                if !self.menu.active() && self.player.alive() {
                    self.open_menu(Screen::Pause);
                }
                return;
            }
            Event::Fullscreen(on) => {
                self.settings.fullscreen = on;
                return;
            }
            _ => {}
        }
        if self.menu.active() {
            return self.menu_event(&ev);
        }
        if self.web && matches!(ev, Event::Button { down: true, .. }) {
            self.cmds.push(Cmd::GrabMouse(true)); // browsers can refuse until there's a click
        }
        if self.name_entry.is_some() {
            return self.name_entry_event(&ev);
        }
        let alive = self.player.alive();
        match ev {
            Event::Key { key, down: true, repeat: false } => match key {
                Key::Tab | Key::Escape => {
                    self.grapple.release();
                    self.open_menu(Screen::Pause);
                }
                Key::R if alive => self.reload(),
                Key::R => self.reset(),
                Key::G | Key::Q => self.throw_grenade(),
                _ if !alive => {}
                Key::T => self.toggle_beam(),
                Key::Z => self.answer_quiz(Some(0)),
                Key::X => self.answer_quiz(Some(1)),
                Key::C => self.answer_quiz(Some(2)),
                Key::Space if self.player.z == 0.0 => {
                    self.player.vz = 4.2; // jump (cancels a slide)
                    self.player.slide_t = 0.0;
                }
                Key::Ctrl => self.start_slide(None),
                Key::Digit(n) => self.select_weapon(n as usize - 1),
                Key::E => self.fire_grapple(),
                _ => {}
            },
            Event::Key { key: Key::E, down: false, .. } | Event::Button { button: Button::Right, down: false } => {
                self.grapple.release()
            }
            Event::Button { button: Button::Right, down: true } if alive => self.fire_grapple(),
            Event::Button { button: Button::Middle, down: true } => self.throw_grenade(),
            Event::Wheel(notches) if alive => {
                self.wheel += notches;
                while self.wheel.abs() >= 1.0 {
                    let up = self.wheel.signum();
                    self.wheel -= up;
                    self.cycle_weapon(-up as i32); // wheel down = next weapon
                }
            }
            Event::MouseDelta(dx, dy) => {
                let sens = self.look_sens(); // Falsity lies to your mouse
                let p = &mut self.player;
                p.angle += dx * MOUSE_SENS * sens;
                p.pitch = (p.pitch - dy * PITCH_SENS * sens).clamp(-MAX_PITCH, MAX_PITCH);
            }
            _ => {}
        }
    }

    fn fire_grapple(&mut self) {
        let mut g = self.grapple.clone();
        g.fire(self);
        self.grapple = g;
    }

    fn down(&self, key: Key) -> f64 {
        self.held.contains(&key) as i32 as f64
    }

    fn look_sens(&self) -> f64 {
        if self.sens_t > 0.0 { self.sens_mult } else { 1.0 }
    }

    /// Forward (1), back (-1) or neither, from the held keys.
    fn forward_input(&self) -> f64 {
        self.down(Key::W).max(self.down(Key::Up)) - self.down(Key::S).max(self.down(Key::Down))
    }

    /// (forward, right) relative to where the player is facing -> a world direction.
    fn facing(&self, fwd: f64, right: f64) -> (f64, f64) {
        let (s, c) = self.player.angle.sin_cos();
        let n = fwd.hypot(right);
        ((fwd * c - right * s) / n, (fwd * s + right * c) / n)
    }

    /// Direction of the held movement keys in the world.
    fn move_input(&self) -> Option<(f64, f64)> {
        let (fwd, right) = (self.forward_input(), self.down(Key::D) - self.down(Key::A));
        (fwd != 0.0 || right != 0.0).then(|| self.facing(fwd, right))
    }

    /// Double-tapping a direction key slides that way (relative to where you're facing).
    fn direction_tap(&mut self, key: Key) {
        let Some(dir) = key.direction() else { return };
        let double = self.last_tap.is_some_and(|(k, t)| k.direction() == Some(dir) && self.now - t <= DOUBLE_TAP);
        if double && self.player.alive() {
            self.start_slide(Some(self.facing(dir.0, dir.1)));
            self.last_tap = None; // a third tap starts a new double-tap
        } else {
            self.last_tap = Some((key, self.now));
        }
    }

    /// A burst along the way you're moving (or `dir`), camera dipped. In mid-air it's a dive (once
    /// per jump): a small upward pop so you carry further, and any slide left when you land carries on.
    fn start_slide(&mut self, dir: Option<(f64, f64)>) {
        let p = &self.player;
        if p.slide_t > 0.0 || p.slide_cd > 0.0 || (p.z > 0.0 && p.dived) {
            return;
        }
        let Some(dir) = dir.or_else(|| self.move_input()) else { return };
        let p = &mut self.player;
        if p.z > 0.0 {
            p.dived = true;
            p.vz = p.vz.max(DIVE_LIFT);
        }
        p.slide_dir = dir;
        p.slide_t = SLIDE_TIME;
        self.play(Sound::Slide);
    }

    /// Turning, walking, sliding and firing with whatever is held down.
    fn move_player(&mut self, dt: f64) {
        if !self.player.alive() {
            return;
        }
        self.player.angle += (self.down(Key::Right) - self.down(Key::Left)) * 2.5 * self.look_sens() * dt;
        let speed = MOVE_SPEED * self.powerups.speed_mult();
        let want = self.move_input();
        let sprinting = self.down(Key::Shift) > 0.0 && self.forward_input() > 0.0;
        let p = &mut self.player;
        if p.slide_t > 0.0 {
            // Easing from a burst down to sprint speed, steerable with WASD.
            if let Some(want) = want {
                let cur = p.slide_dir.1.atan2(p.slide_dir.0);
                let turn = wrap(want.1.atan2(want.0) - cur).clamp(-SLIDE_STEER * dt, SLIDE_STEER * dt);
                let (s, c) = (cur + turn).sin_cos();
                p.slide_dir = (c, s);
            }
            let k = p.slide_t / SLIDE_TIME;
            let step = speed * (SPRINT_MULT + (SLIDE_SPEED - SPRINT_MULT) * k * k) * dt;
            (p.x, p.y) =
                self.world.slide((p.x, p.y), Player::RADIUS, p.slide_dir.0 * step, p.slide_dir.1 * step);
        } else if let Some((mx, my)) = want {
            let mult = if sprinting { SPRINT_MULT } else { 1.0 };
            let step = speed * mult * dt;
            (p.x, p.y) = self.world.slide((p.x, p.y), Player::RADIUS, mx * step, my * step);
            self.walk_t += dt * mult; // faster head bob when sprinting
        }
        if self.fire_held {
            self.fire();
        }
    }

    // --- every frame ---

    /// Advance the game by `elapsed` seconds.
    pub fn frame(&mut self, elapsed: f64) {
        self.now += elapsed;
        let dt = elapsed.min(0.05);
        if self.menu.title_screen() {
            if self.backdrop.is_none() {
                self.player.angle += 0.15 * dt; // slowly look around the level behind the title
            }
        } else if !self.menu.active() {
            self.move_player(dt);
            self.update(dt);
        }
    }

    pub(crate) fn update(&mut self, dt: f64) {
        let tick = |t: &mut f64| *t = (*t - dt).max(0.0);
        self.update_weapon(dt);
        let mut grapple = std::mem::take(&mut self.grapple);
        grapple.update(dt, self);
        self.grapple = grapple;
        for t in [
            &mut self.player.hurt_flash,
            &mut self.headshot_flash,
            &mut self.throw_t,
            &mut self.speech_t,
            &mut self.backrooms_t,
            &mut self.sens_t,
        ] {
            tick(t);
        }
        if let Some(n) = &mut self.notice {
            tick(&mut n.t);
        }
        self.notice.take_if(|n| n.t <= 0.0);

        self.update_body(dt);
        self.update_quiz(dt);
        self.powerups.update(dt);
        self.player.invulnerable = self.powerups.active(Power::Invulnerable);
        self.update_objects(dt);

        self.world.update_flow(self.player.x, self.player.y);
        let mut i = 0;
        while i < self.enemies.len() {
            // (Verity can add minions while this runs)
            let mut e = self.enemies[i].clone();
            e.update(dt, self);
            self.enemies[i] = e;
            i += 1;
        }
        for e in &mut self.enemies {
            if !e.alive() && !e.counted {
                e.counted = true;
                self.kills += 1;
            }
        }
        self.enemies.retain(|e| e.alive() || e.dead_time < 2.0);

        if self.player.alive() {
            self.update_wave(dt);
        } else {
            self.update_death(dt);
        }
    }

    /// Slide timers, camera dip and jumping.
    fn update_body(&mut self, dt: f64) {
        let p = &mut self.player;
        if p.slide_t > 0.0 {
            p.slide_t = (p.slide_t - dt).max(0.0);
            if p.slide_t == 0.0 {
                p.slide_cd = 0.35;
            }
        } else {
            p.slide_cd = (p.slide_cd - dt).max(0.0);
        }
        let dip = if p.slide_t > 0.1 { SLIDE_DROP } else { 0.0 }; // dips fast, comes back up as the slide ends
        p.crouch += (dip - p.crouch) * (dt * 14.0).min(1.0);
        p.vz -= 12.0 * dt;
        p.z = (p.z + p.vz * dt).max(0.0);
        if p.z == 0.0 {
            p.vz = 0.0;
            p.dived = false;
        }
    }

    fn update_quiz(&mut self, dt: f64) {
        let Some(q) = &mut self.quiz else { return };
        q.t -= dt;
        if !self.enemies.iter().any(|e| e.id == q.verity && e.alive()) {
            self.quiz = None;
        } else if q.t <= 0.0 {
            self.answer_quiz(None);
        }
    }

    fn update_objects(&mut self, dt: f64) {
        // Each list is taken out while its members update, as they can add to it (or to the others).
        self.effects.retain_mut(|b| b.update(dt));
        let mut list = std::mem::take(&mut self.projectiles);
        list.retain_mut(|p| p.update(dt, self));
        list.append(&mut self.projectiles);
        self.projectiles = list;
        let mut list = std::mem::take(&mut self.apples);
        list.retain_mut(|a| a.update(dt, self));
        self.apples = list;
        if let Some(mut tree) = self.tree.take() {
            tree.update(dt, self);
            self.tree = Some(tree);
        }
    }

    fn update_death(&mut self, dt: f64) {
        if self.death_t.is_none() {
            self.death_t = Some(0.0);
            self.dead_face = self.webcam.clone().unwrap_or_else(stand_in_face);
            self.deaths += 1;
            self.quiz = None;
            self.sens_t = 0.0;
            self.backrooms_t = 0.0;
        }
        let t = self.death_t.unwrap_or(0.0) + dt;
        self.death_t = Some(t);
        if self.killed_by_verity() && 1.6 < t && t < 3.2 && t >= self.next_chomp {
            self.play(Sound::Chomp);
            self.next_chomp = t + 0.22;
        }
        if self.death_scene_done() && !self.score_handled && self.leaderboard.enabled() && self.leaderboard_valid {
            self.score_handled = true;
            self.name_entry = Some(clean_name(&self.settings.name));
        }
    }

    fn update_wave(&mut self, dt: f64) {
        if self.verity().is_some_and(|v| !v.alive()) {
            // Verity's minions vanish with him (and don't count as kills)
            for e in self.enemies.iter_mut().filter(|e| matches!(e.kind, Kind::Variant(_)) && e.alive()) {
                e.state = State::Dead;
                e.counted = true;
            }
        }
        match &mut self.countdown {
            None => {
                if !self.enemies.iter().any(|e| e.alive()) {
                    self.countdown = Some(5.0);
                    self.player.health = 100;
                    self.grenades = MAX_GRENADES;
                    self.refill_weapons();
                }
            }
            Some(t) => {
                *t -= dt;
                if *t <= 0.0 {
                    self.countdown = None;
                    self.wave += 1;
                    self.enemies.clear();
                    self.projectiles.clear();
                    self.start_wave();
                }
            }
        }
    }
}
