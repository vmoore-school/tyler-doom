//! The player and the enemies. Every normal enemy is a face (who: looks and small stat tweaks) on
//! a role (how it fights). The boss is in boss.rs.

use crate::art::Art;
use crate::game::Game;
use crate::gfx::{Rgb, Surface};
use crate::projectiles::{Burst, BurstKind, Projectile, ShotKind};
use crate::rng::Rng;
use crate::sound::Sound;

/// Wrap an angle to -pi..pi.
pub fn wrap(a: f64) -> f64 {
    use std::f64::consts::{PI, TAU};
    (a + PI).rem_euclid(TAU) - PI
}

/// What dealt some damage (the killing blow picks the death screen).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Source {
    Grenade,
    Enemy(Kind),
}

pub struct Player {
    pub x: f64,
    pub y: f64,
    pub angle: f64,
    pub pitch: f64, // vertical look: horizon offset in 320x200 pixels (+ = looking up)
    pub z: f64,     // jump height above the floor
    pub vz: f64,
    pub crouch: f64, // camera dip while sliding (world units)
    pub slide_t: f64,
    pub slide_cd: f64,
    pub slide_dir: (f64, f64),
    pub dived: bool, // used this jump's mid-air slide
    pub health: i32,
    pub hurt_flash: f64,
    pub invulnerable: bool,
    pub killer: Option<Source>,
}

impl Player {
    pub const RADIUS: f64 = 0.25;

    pub fn new((x, y): (f64, f64)) -> Self {
        Player {
            x,
            y,
            angle: 0.0,
            pitch: 0.0,
            z: 0.0,
            vz: 0.0,
            crouch: 0.0,
            slide_t: 0.0,
            slide_cd: 0.0,
            slide_dir: (0.0, 0.0),
            dived: false,
            health: 100,
            hurt_flash: 0.0,
            invulnerable: false,
            killer: None,
        }
    }

    pub fn alive(&self) -> bool {
        self.health > 0
    }

    /// Camera height offset from standing (eye at 0.5 + this): up when jumping, down when sliding.
    pub fn cam_z(&self) -> f64 {
        self.z - self.crouch
    }

    pub fn hurt(&mut self, dmg: i32, source: Option<Source>) {
        if self.invulnerable || !self.alive() {
            return;
        }
        self.health = (self.health - dmg).max(0);
        self.hurt_flash = 0.3;
        if !self.alive() {
            self.killer = source;
        }
    }
}

// --- who's who ---

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Face {
    Grinner,
    Starer,
    Tyler,
    Kieran,
}
pub const FACES: [Face; 4] = [Face::Grinner, Face::Starer, Face::Tyler, Face::Kieran];

impl Face {
    pub fn skin(self) -> Rgb {
        match self {
            Face::Grinner => (60, 60, 70),
            Face::Starer => (40, 40, 45),
            Face::Tyler => (150, 150, 155),
            Face::Kieran => (70, 75, 90),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Role {
    /// Melee. Fast rusher, but raises its sword before swinging and is left open afterwards.
    /// Back off during the wind-up and the swing whiffs.
    Brawler,
    /// Ranged. Keeps its distance and strafes, draws the bow (glint) then looses an arrow at where
    /// you are. Keep moving sideways, or jump it.
    Archer,
    /// Magic. Slow caster that alternates a homing orb (sidestep it late) with a rune under your
    /// feet (step out before it erupts). Blinks away if you get close.
    Mage,
}
pub const ROLES: [Role; 3] = [Role::Brawler, Role::Archer, Role::Mage];

/// Verity's minions.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Variant {
    /// Blue. Lies to your mouse: your look sensitivity goes randomly way up or way down.
    Falsity,
    /// Red. Fast and violent.
    Cruelty,
    /// Pink. Heals Verity.
    Lovity,
}
pub const VARIANTS: [Variant; 3] = [Variant::Falsity, Variant::Cruelty, Variant::Lovity];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Friend(Face, Role),
    Variant(Variant),
    Verity,
}

impl Kind {
    /// Name on the death screen.
    pub fn title(self) -> String {
        match self {
            Kind::Friend(face, role) => format!("{face:?} the {role:?}"),
            Kind::Variant(v) => format!("{v:?}"),
            Kind::Verity => "Verity".into(),
        }
    }
}

// --- enemies ---

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    Idle,
    Chase,
    /// Winding up, shown with the attack sprite. The attack only lands when the wind-up ends, so
    /// the player always gets a chance to react.
    Attack,
    Recover,
    Pain,
    Dead,
}

#[derive(Clone)]
pub struct Enemy {
    pub kind: Kind,
    pub id: u32,
    pub x: f64,
    pub y: f64,
    pub hp: f64,
    pub speed: f64,
    pub radius: f64,
    pub scale: f64, // sprite height in world units
    pub damage: i32,
    pub attack_range: f64, // how close the player must be to start (and, for melee, to take) the hit
    pub attack_cooldown: f64,
    pub windup: f64,    // telegraph time before the attack lands
    pub recovery: f64,  // stands still this long after attacking
    pub head_frac: f64, // top fraction of the sprite that counts as a headshot
    pub state: State,
    pub timer: f64,
    pub cooldown: f64,
    pub anim: f64,
    pub dead_time: f64,
    pub counted: bool, // already added to the kill count
    strafe_dir: f64,
    strafe_t: f64,
    orb_next: bool, // mages alternate orbs and runes
    blink_t: f64,
    pub boss: crate::boss::BossState,
}

const SIGHT_RANGE: f64 = 14.0;
const BLINK_COOLDOWN: f64 = 6.0;

impl Enemy {
    pub fn new(kind: Kind, id: u32, x: f64, y: f64, rng: &mut Rng) -> Self {
        let mut e = Enemy {
            kind,
            id,
            x,
            y,
            hp: 60.0,
            speed: 1.5,
            radius: 0.35,
            scale: 0.9,
            damage: 8,
            attack_range: 1.5,
            attack_cooldown: 1.6,
            windup: 0.5,
            recovery: 0.0,
            head_frac: 0.38,
            state: State::Idle,
            timer: 0.0,
            cooldown: 0.0,
            anim: 0.0,
            dead_time: 0.0,
            counted: false,
            strafe_dir: rng.sign(),
            strafe_t: 0.0,
            orb_next: rng.random() < 0.5,
            blink_t: 0.0,
            boss: Default::default(),
        };
        match kind {
            Kind::Friend(face, role) => {
                e.head_frac = 0.47;
                match role {
                    Role::Brawler => {
                        // a bit slower than you, so you can kite it
                        (e.hp, e.speed, e.damage) = (70.0, 2.3, 15);
                        (e.attack_range, e.windup, e.recovery, e.attack_cooldown) = (1.5, 0.5, 0.6, 0.8);
                    }
                    Role::Archer => {
                        (e.hp, e.speed, e.damage) = (45.0, 1.8, 10);
                        (e.attack_range, e.windup, e.attack_cooldown) = (11.0, 0.75, 2.2);
                    }
                    Role::Mage => {
                        (e.hp, e.speed, e.damage) = (55.0, 1.3, 14);
                        (e.attack_range, e.windup, e.recovery, e.attack_cooldown) = (12.0, 0.8, 0.3, 3.0);
                    }
                }
                match face {
                    Face::Grinner => e.speed *= 1.15,
                    Face::Starer => e.attack_cooldown *= 0.85,
                    Face::Tyler => e.hp *= 1.4,
                    Face::Kieran => {
                        (e.radius, e.scale) = (0.45, 1.25);
                        e.hp *= 1.8;
                        e.speed *= 0.85;
                    }
                }
            }
            Kind::Variant(v) => {
                (e.scale, e.hp, e.speed, e.head_frac) = (0.8, 80.0, 2.2, 0.6);
                match v {
                    Variant::Falsity => e.attack_range = 8.0,
                    Variant::Cruelty => {
                        (e.speed, e.damage, e.attack_range, e.attack_cooldown) = (3.4, 18, 1.6, 0.9)
                    }
                    Variant::Lovity => (e.attack_range, e.attack_cooldown) = (30.0, 3.0),
                }
            }
            Kind::Verity => (e.scale, e.radius, e.head_frac) = (1.45, 0.6, 0.5),
        }
        e
    }

    pub fn alive(&self) -> bool {
        self.state != State::Dead
    }

    /// Height of the sprite's bottom above the floor: Verity and his variants float.
    pub fn z(&self) -> f64 {
        match self.kind {
            _ if !self.alive() => 0.0,
            Kind::Friend(..) => 0.0,
            Kind::Variant(_) => 0.25 + 0.1 * (self.anim * 3.0).sin(),
            Kind::Verity => 0.25 + 0.1 * (self.anim * 2.0).sin(),
        }
    }

    pub fn image<'a>(&self, art: &'a Art) -> &'a Surface {
        let f = art.frames(self.kind);
        if self.kind == Kind::Verity {
            return self.boss_image(f);
        }
        match self.state {
            State::Dead => &f.dead,
            State::Pain => &f.pain,
            State::Attack => &f.attack,
            State::Idle | State::Recover => &f.walk[0],
            State::Chase => &f.walk[(self.anim * 6.0) as usize % f.walk.len()],
        }
    }

    pub fn hurt(&mut self, dmg: f64) {
        if !self.alive() {
            return;
        }
        if self.kind == Kind::Verity {
            self.hp -= if self.boss.stun > 0.0 { dmg * 2.0 } else { dmg };
            self.boss.flash = 0.08;
        } else {
            self.hp -= dmg;
            (self.state, self.timer) = (State::Pain, 0.2); // flinching cancels a wind-up
        }
        if self.hp <= 0.0 {
            self.state = State::Dead;
        }
    }

    fn step(&mut self, game: &Game, dx: f64, dy: f64) {
        (self.x, self.y) = game.world.slide((self.x, self.y), self.radius, dx, dy);
    }

    /// Head for the player, pathing around walls when they're out of sight.
    pub fn approach(&mut self, dt: f64, game: &Game, sees: bool) {
        let (mut dx, mut dy) = (game.player.x - self.x, game.player.y - self.y);
        if !sees {
            if let Some((nx, ny)) = game.world.next_step(self.x, self.y) {
                (dx, dy) = (nx - self.x, ny - self.y);
            }
        }
        let k = self.speed * dt / dx.hypot(dy).max(1e-6);
        self.step(game, dx * k, dy * k);
    }

    /// Circle-strafe around the player (and back off if back > 0). Flips direction now and then,
    /// or when it bumps into a wall.
    fn kite(&mut self, dt: f64, game: &mut Game, back: f64, mult: f64) {
        self.strafe_t -= dt;
        if self.strafe_t <= 0.0 {
            self.strafe_dir = game.rng.sign();
            self.strafe_t = game.rng.uniform(1.0, 2.5);
        }
        let (dx, dy) = (game.player.x - self.x, game.player.y - self.y);
        let dist = dx.hypot(dy).max(1e-6);
        let (ux, uy) = (dx / dist, dy / dist);
        let (mx, my) = (-uy * self.strafe_dir - ux * back, ux * self.strafe_dir - uy * back);
        let step = self.speed * mult * dt;
        let k = step / mx.hypot(my).max(1e-6);
        let (ox, oy) = (self.x, self.y);
        self.step(game, mx * k, my * k);
        if (self.x - ox).hypot(self.y - oy) < step * 0.3 {
            self.strafe_dir = -self.strafe_dir;
        }
    }

    /// Mage: teleport to somewhere farther from the player but still in sight of them.
    fn blink(&mut self, game: &mut Game) -> bool {
        let (px, py) = (game.player.x, game.player.y);
        let spots: Vec<_> = game
            .world
            .free_tiles(px, py, 5.0)
            .into_iter()
            .filter(|&(x, y)| (x - self.x).hypot(y - self.y) < 7.0 && game.world.line_of_sight(x, y, px, py))
            .collect();
        if spots.is_empty() {
            return false;
        }
        game.effects.push(Burst::new(BurstKind::Puff, self.x, self.y, 0.5));
        (self.x, self.y) = game.rng.choice(&spots);
        game.effects.push(Burst::new(BurstKind::Puff, self.x, self.y, 0.5));
        self.blink_t = BLINK_COOLDOWN;
        self.cooldown = self.cooldown.max(1.0); // no instant cast after teleporting
        true
    }

    pub fn update(&mut self, dt: f64, game: &mut Game) {
        if !self.alive() {
            self.dead_time += dt;
            return;
        }
        self.anim += dt;
        if self.kind == Kind::Verity {
            return self.update_boss(dt, game);
        }
        self.timer -= dt;
        self.cooldown -= dt;
        let (px, py) = (game.player.x, game.player.y);
        let dist = (px - self.x).hypot(py - self.y);
        let sees = dist < SIGHT_RANGE && game.world.line_of_sight(self.x, self.y, px, py);
        match self.state {
            State::Idle if sees => self.state = State::Chase,
            State::Pain | State::Recover if self.timer <= 0.0 => self.state = State::Chase,
            State::Attack if self.timer <= 0.0 => {
                if game.player.alive() {
                    self.perform_attack(game, sees, dist);
                }
                self.cooldown = self.attack_cooldown;
                (self.state, self.timer) = (State::Recover, self.recovery);
            }
            State::Chase => self.think(dt, game, sees, dist),
            _ => {}
        }
    }

    /// What it does while chasing.
    fn think(&mut self, dt: f64, game: &mut Game, sees: bool, dist: f64) {
        let ready = sees && game.player.alive() && dist < self.attack_range;
        match self.kind {
            Kind::Friend(_, Role::Archer) => {
                if !sees || dist > 8.0 {
                    self.approach(dt, game, sees);
                } else {
                    self.kite(dt, game, if dist < 4.0 { 1.0 } else { 0.0 }, 0.6);
                }
            }
            Kind::Friend(_, Role::Mage) => {
                self.blink_t -= dt;
                if sees && dist < 2.5 && self.blink_t <= 0.0 && self.blink(game) {
                    return;
                }
                if !sees || dist > 9.0 {
                    self.approach(dt, game, sees);
                } else {
                    self.kite(dt, game, if dist < 5.0 { 0.6 } else { 0.0 }, 0.5);
                }
            }
            _ => {
                let stop = if matches!(self.kind, Kind::Friend(..)) { 0.9 } else { 1.0 };
                if !(ready && self.cooldown <= 0.0) && dist > stop {
                    self.approach(dt, game, sees);
                }
            }
        }
        if ready && self.cooldown <= 0.0 {
            (self.state, self.timer) = (State::Attack, self.windup);
        }
    }

    /// Resolve an attack once the wind-up finishes.
    fn perform_attack(&mut self, game: &mut Game, sees: bool, dist: f64) {
        let me = Source::Enemy(self.kind);
        let (px, py) = (game.player.x, game.player.y);
        let aim = (py - self.y).atan2(px - self.x);
        match self.kind {
            _ if !sees && self.kind != Kind::Variant(Variant::Lovity) => {}
            Kind::Friend(_, Role::Archer) => {
                game.projectiles.push(Projectile::shot(ShotKind::Arrow, self.x, self.y, aim, self.damage, me));
            }
            Kind::Friend(_, Role::Mage) => {
                game.projectiles.push(if self.orb_next {
                    Projectile::shot(ShotKind::Orb, self.x, self.y, aim, self.damage, me)
                } else {
                    Projectile::rune(px, py, (self.damage as f64 * 1.4) as i32, me)
                });
                self.orb_next = !self.orb_next;
            }
            Kind::Variant(Variant::Falsity) => {
                game.sens_t = 3.0;
                game.sens_mult =
                    if game.rng.random() < 0.5 { game.rng.uniform(0.25, 0.45) } else { game.rng.uniform(2.2, 3.5) };
                game.say("Falsity: everything you know is a lie.", 2.0);
            }
            Kind::Variant(Variant::Lovity) => {
                if let Some(v) = game.enemies.iter_mut().find(|e| e.kind == Kind::Verity && e.alive()) {
                    v.hp = (v.hp + 40.0 * v.boss.level as f64).min(v.boss.max_hp);
                    game.say("Lovity: <3 <3 <3 (Verity healed)", 1.5);
                }
            }
            // Melee: only lands if the player is still in reach.
            _ => {
                if dist < self.attack_range {
                    game.player.hurt(self.damage, Some(me));
                    game.play(Sound::Hurt);
                }
            }
        }
    }
}
