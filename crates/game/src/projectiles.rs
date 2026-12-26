//! Things that fly, fall, erupt or explode.

use crate::art::Art;
use crate::entities::{wrap, Player, Source};
use crate::game::Game;
use crate::gfx::Surface;
use crate::sound::Sound;

// --- short-lived visual effects ---

#[derive(Clone, Copy, PartialEq)]
pub enum BurstKind {
    Explosion,
    /// Purple magic burst (mage teleports, rune eruptions).
    Puff,
}

pub struct Burst {
    kind: BurstKind,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    t: f64,
}

impl Burst {
    pub fn new(kind: BurstKind, x: f64, y: f64, z: f64) -> Self {
        let mut b = Burst { kind, x, y, z, t: 0.0 };
        b.z -= b.scale() / 2.0;
        b
    }
    pub fn scale(&self) -> f64 {
        if self.kind == BurstKind::Explosion { 1.4 } else { 1.0 }
    }
    fn duration(&self) -> f64 {
        if self.kind == BurstKind::Explosion { 0.45 } else { 0.35 }
    }
    pub fn image<'a>(&self, art: &'a Art) -> &'a Surface {
        let f = if self.kind == BurstKind::Explosion { &art.explosion } else { &art.puff };
        &f[((self.t / self.duration() * f.len() as f64) as usize).min(f.len() - 1)]
    }
    /// Returns false once it's over.
    pub fn update(&mut self, dt: f64) -> bool {
        self.t += dt;
        self.t < self.duration()
    }
}

// --- projectiles ---

#[derive(Clone, Copy, PartialEq)]
pub enum ShotKind {
    /// Fast and straight: strafe out of its line, or jump over it.
    Arrow,
    /// Slow seeker. It turns gently, so sidestep it at the last moment.
    Orb,
}

#[derive(Clone, Copy, PartialEq)]
pub enum MissileKind {
    Eiffel,
    Baguette,
    Note,
    Book,
}

/// The boss's missiles hit in flight, or splash on landing if `splash` > 0.
#[derive(Clone, Copy)]
pub struct Missile {
    pub kind: MissileKind,
    pub gravity: f64,
    pub homing: f64,
    pub life: f64,
    pub splash: f64,
    pub spin: bool,
}

#[derive(Clone, Copy)]
pub enum Flight {
    /// Bounces, and goes off on hitting an enemy or when its fuse runs out.
    Grenade,
    Shot { kind: ShotKind, angle: f64 },
    /// Glowing circle on the floor that erupts after a delay: get out of it.
    Rune,
    Missile(Missile),
}

#[derive(Clone, Copy)]
pub struct Projectile {
    pub flight: Flight,
    pub x: f64,
    pub y: f64,
    pub z: f64, // of the sprite's bottom
    pub vx: f64,
    pub vy: f64,
    pub vz: f64,
    pub scale: f64,
    pub damage: i32,
    pub source: Option<Source>,
    pub t: f64,
}

const FUSE: f64 = 1.8;
const BOUNCE: f64 = 0.45;
const BLAST_RADIUS: f64 = 3.0;
const BLAST_DAMAGE: f64 = 160.0;
const SELF_DAMAGE: f64 = 0.3; // fraction of blast damage the player takes
pub const RUNE_DELAY: f64 = 1.2;
pub const RUNE_RADIUS: f64 = 1.0; // a little inside the drawn ring

impl Projectile {
    fn new(flight: Flight, x: f64, y: f64, z: f64, scale: f64, damage: i32, source: Option<Source>) -> Self {
        Projectile { flight, x, y, z, vx: 0.0, vy: 0.0, vz: 0.0, scale, damage, source, t: 0.0 }
    }

    pub fn grenade(x: f64, y: f64, z: f64, (vx, vy, vz): (f64, f64, f64)) -> Self {
        Projectile { vx, vy, vz, ..Self::new(Flight::Grenade, x, y, z, 0.35, 0, None) }
    }

    pub fn shot(kind: ShotKind, x: f64, y: f64, angle: f64, damage: i32, source: Source) -> Self {
        let scale = if kind == ShotKind::Arrow { 0.35 } else { 0.4 };
        let z = kind.height() - scale / 2.0;
        Self::new(Flight::Shot { kind, angle }, x, y, z, scale, damage, Some(source))
    }

    pub fn rune(x: f64, y: f64, damage: i32, source: Source) -> Self {
        Self::new(Flight::Rune, x, y, 0.0, 2.4, damage, Some(source))
    }

    pub fn missile(
        m: Missile,
        (x, y, z): (f64, f64, f64),
        (vx, vy, vz): (f64, f64, f64),
        scale: f64,
        damage: i32,
        source: Source,
    ) -> Self {
        Projectile { vx, vy, vz, ..Self::new(Flight::Missile(m), x, y, z, scale, damage, Some(source)) }
    }

    pub fn image<'a>(&self, art: &'a Art) -> &'a Surface {
        let cycle = |f: &'a [Surface], fps: f64| &f[(self.t * fps) as usize % f.len()];
        match self.flight {
            Flight::Grenade => cycle(&art.grenade, 20.0),
            Flight::Shot { kind: ShotKind::Arrow, .. } => cycle(&art.arrow, 12.0),
            Flight::Shot { kind: ShotKind::Orb, .. } => cycle(&art.orb, 12.0),
            Flight::Rune => {
                let k = self.t / RUNE_DELAY;
                let i = ((k * art.rune.len() as f64) as usize).min(art.rune.len() - 1);
                let lit = (self.t * (6.0 + 14.0 * k)) as i32 % 2 == 1; // flickers faster and faster
                &art.rune[if lit { i } else { i.saturating_sub(2) }]
            }
            Flight::Missile(m) => {
                let f = art.missile(m.kind);
                if m.spin { cycle(f, 12.0) } else { &f[0] }
            }
        }
    }

    /// Returns false once it's gone.
    pub fn update(&mut self, dt: f64, game: &mut Game) -> bool {
        self.t += dt;
        match self.flight {
            Flight::Grenade => self.update_grenade(dt, game),
            Flight::Shot { kind, angle } => self.update_shot(dt, game, kind, angle),
            Flight::Rune => self.update_rune(game),
            Flight::Missile(m) => self.update_missile(dt, game, m),
        }
    }

    fn hit_player(&self, game: &mut Game) {
        game.player.hurt(self.damage, self.source);
        game.play(Sound::Hurt);
    }

    fn update_grenade(&mut self, dt: f64, game: &mut Game) -> bool {
        let nx = self.x + self.vx * dt;
        if game.world.solid(nx, self.y) {
            self.vx *= -BOUNCE;
        } else {
            self.x = nx;
        }
        let ny = self.y + self.vy * dt;
        if game.world.solid(self.x, ny) {
            self.vy *= -BOUNCE;
        } else {
            self.y = ny;
        }
        self.vz -= 12.0 * dt;
        self.z += self.vz * dt;
        if self.z < 0.0 {
            (self.z, self.vz) = (0.0, -self.vz * BOUNCE);
            self.vx *= 0.7;
            self.vy *= 0.7;
        }
        let direct_hit = game
            .enemies
            .iter()
            .any(|e| e.alive() && self.z < e.scale && (e.x - self.x).hypot(e.y - self.y) < e.radius + 0.1);
        if direct_hit || self.t >= FUSE {
            self.explode(game);
            return false;
        }
        true
    }

    fn explode(&self, game: &mut Game) {
        game.effects.push(Burst::new(BurstKind::Explosion, self.x, self.y, self.z + 0.3));
        game.play(Sound::Explosion);
        let mult = game.powerups.damage_mult();
        let damage_at = |x: f64, y: f64| {
            let d = (x - self.x).hypot(y - self.y);
            (d < BLAST_RADIUS && game.world.line_of_sight(self.x, self.y, x, y))
                .then_some(BLAST_DAMAGE * (1.0 - d / BLAST_RADIUS))
        };
        for e in &mut game.enemies {
            if let Some(dmg) = damage_at(e.x, e.y) {
                e.hurt(dmg * mult);
            }
        }
        if let Some(dmg) = damage_at(game.player.x, game.player.y) {
            game.player.hurt((dmg * SELF_DAMAGE) as i32, Some(Source::Grenade));
        }
    }

    fn update_shot(&mut self, dt: f64, game: &mut Game, kind: ShotKind, mut angle: f64) -> bool {
        // Turning only so many radians/sec means a sharp sidestep still shakes a homing shot.
        let (speed, life, turn_rate, radius) = match kind {
            ShotKind::Arrow => (8.5, 4.0, 0.0, 0.12),
            ShotKind::Orb => (3.2, 5.0, 1.4, 0.15),
        };
        if self.t > life {
            return false;
        }
        if turn_rate > 0.0 {
            let want = (game.player.y - self.y).atan2(game.player.x - self.x);
            angle += wrap(want - angle).clamp(-turn_rate * dt, turn_rate * dt);
            self.flight = Flight::Shot { kind, angle };
        }
        let (nx, ny) = (self.x + angle.cos() * speed * dt, self.y + angle.sin() * speed * dt);
        if game.world.solid(nx, ny) {
            return false;
        }
        (self.x, self.y) = (nx, ny);
        // The player is a cylinder from the feet to just over eye height (jumping lifts it).
        let (p, z) = (&game.player, kind.height());
        if p.alive()
            && (p.x - nx).hypot(p.y - ny) < radius + Player::RADIUS
            && p.z - 0.05 < z
            && z < p.z + 0.75
        {
            self.hit_player(game);
            return false;
        }
        true
    }

    fn update_rune(&mut self, game: &mut Game) -> bool {
        if self.t < RUNE_DELAY {
            return true;
        }
        game.effects.push(Burst::new(BurstKind::Puff, self.x, self.y, 0.5));
        game.play(Sound::Explosion);
        let p = &game.player;
        if p.alive() && (p.x - self.x).hypot(p.y - self.y) < RUNE_RADIUS && p.z < 0.3 {
            self.hit_player(game);
        }
        false
    }

    fn update_missile(&mut self, dt: f64, game: &mut Game, m: Missile) -> bool {
        if self.t > m.life {
            return false;
        }
        let (px, py, pz) = (game.player.x, game.player.y, game.player.z);
        if m.homing > 0.0 {
            let (dx, dy) = (px - self.x, py - self.y);
            let d = dx.hypot(dy).max(1e-6);
            let speed = self.vx.hypot(self.vy);
            let k = (m.homing * dt).min(1.0);
            self.vx += (dx / d * speed - self.vx) * k;
            self.vy += (dy / d * speed - self.vy) * k;
        }
        self.vz -= m.gravity * dt;
        let (nx, ny) = (self.x + self.vx * dt, self.y + self.vy * dt);
        if game.world.solid(nx, ny) {
            return false;
        }
        (self.x, self.y) = (nx, ny);
        self.z += self.vz * dt;
        let d = (px - nx).hypot(py - ny);
        if self.z <= 0.0 {
            if m.splash > 0.0 && d < m.splash && pz < 0.3 {
                self.hit_player(game); // jump to dodge!
            }
            return false;
        }
        if game.player.alive() && d < 0.45 && pz - 0.1 < self.z && self.z < pz + 1.0 {
            self.hit_player(game);
            return false;
        }
        true
    }
}

impl ShotKind {
    /// Flight height of the shot's centre.
    fn height(self) -> f64 {
        if self == ShotKind::Arrow { 0.4 } else { 0.5 }
    }
}
