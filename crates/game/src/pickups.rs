//! Al Gore's Tree of Life, the enchanted golden apples it drops, and power-ups.

use crate::game::Game;
use crate::sound::Sound;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Power {
    QuadDamage,
    Haste,
    Invulnerable,
    InfiniteAmmo,
    MegaHealth,
    GrenadeBag,
}
pub const POWERS: [Power; 6] = [
    Power::QuadDamage,
    Power::Haste,
    Power::Invulnerable,
    Power::InfiniteAmmo,
    Power::MegaHealth,
    Power::GrenadeBag,
];

impl Power {
    pub fn name(self) -> &'static str {
        match self {
            Power::QuadDamage => "QUAD DAMAGE",
            Power::Haste => "HASTE",
            Power::Invulnerable => "INVULNERABLE",
            Power::InfiniteAmmo => "INFINITE AMMO",
            Power::MegaHealth => "MEGA HEALTH",
            Power::GrenadeBag => "GRENADE BAG",
        }
    }
    /// Seconds it lasts (0 = instant).
    fn duration(self) -> f64 {
        match self {
            Power::QuadDamage | Power::Haste | Power::InfiniteAmmo => 12.0,
            Power::Invulnerable => 8.0,
            Power::MegaHealth | Power::GrenadeBag => 0.0,
        }
    }
}

#[derive(Default)]
pub struct Powerups {
    pub timers: Vec<(Power, f64)>, // time left, in the order they were first picked up
    pub message: String,
    pub message_t: f64,
}

impl Powerups {
    pub fn active(&self, power: Power) -> bool {
        self.timers.iter().any(|t| t.0 == power && t.1 > 0.0)
    }
    pub fn damage_mult(&self) -> f64 {
        if self.active(Power::QuadDamage) { 3.0 } else { 1.0 }
    }
    pub fn speed_mult(&self) -> f64 {
        if self.active(Power::Haste) { 1.7 } else { 1.0 }
    }
    pub fn fire_rate(&self) -> f64 {
        if self.active(Power::Haste) { 2.0 } else { 1.0 }
    }
    pub fn update(&mut self, dt: f64) {
        self.timers.iter_mut().for_each(|t| t.1 = (t.1 - dt).max(0.0));
        self.message_t = (self.message_t - dt).max(0.0);
    }
}

impl Game {
    pub fn grant(&mut self, power: Power) {
        match power {
            Power::MegaHealth => self.player.health = (self.player.health + 100).min(200),
            Power::GrenadeBag => self.grenades += 3,
            _ => match self.powerups.timers.iter_mut().find(|t| t.0 == power) {
                Some(t) => t.1 = power.duration(),
                None => self.powerups.timers.push((power, power.duration())),
            },
        }
        self.powerups.message = format!("{}!", power.name());
        self.powerups.message_t = 2.0;
        self.play(Sound::Powerup);
    }
}

pub struct Apple {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    vz: Option<f64>, // while falling from the tree
    t: f64,
    tree: u32, // which tree dropped it
}

impl Apple {
    pub const SCALE: f64 = 0.3;

    /// Returns false once it's been picked up.
    pub fn update(&mut self, dt: f64, game: &mut Game) -> bool {
        self.t += dt;
        match &mut self.vz {
            Some(vz) => {
                *vz -= 9.0 * dt;
                self.z += *vz * dt;
                if self.z <= 0.1 {
                    self.vz = None;
                }
            }
            None => self.z = 0.1 + 0.05 * (self.t * 3.0).sin(), // hover
        }
        let p = &game.player;
        if p.alive() && (p.x - self.x).hypot(p.y - self.y) < 0.6 {
            let power = game.rng.choice(&POWERS);
            game.grant(power);
            return false;
        }
        true
    }
}

pub struct Tree {
    pub x: f64,
    pub y: f64,
    id: u32,
    timer: f64,
}

impl Tree {
    pub const SCALE: f64 = 1.8;
    const DROP_EVERY: f64 = 5.0;
    const MAX_APPLES: usize = 3;

    pub fn new(id: u32, (x, y): (f64, f64)) -> Self {
        Tree { x, y, id, timer: 1.0 }
    }

    /// Now and then, drop an apple somewhere next to the tree.
    pub fn update(&mut self, dt: f64, game: &mut Game) {
        self.timer -= dt;
        if self.timer > 0.0 || game.apples.iter().filter(|a| a.tree == self.id).count() >= Self::MAX_APPLES {
            return;
        }
        self.timer = Self::DROP_EVERY;
        for _ in 0..10 {
            let (a, r) = (game.rng.angle(), game.rng.uniform(0.6, 1.4));
            let (x, y) = (self.x + a.cos() * r, self.y + a.sin() * r);
            if !game.world.solid(x, y) {
                let t = game.rng.random() * 6.0;
                game.apples.push(Apple { x, y, z: 1.2, vz: Some(0.0), t, tree: self.id });
                return;
            }
        }
    }
}
