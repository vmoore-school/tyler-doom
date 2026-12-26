//! VERITY - the omniscient smiley-face AI boss (from the ThatMob Minecraft ARG).
//! Appears every few waves and gets stronger each encounter.

use std::f64::consts::TAU;

use crate::art::Frames;
use crate::entities::{Enemy, Kind, Source, State, Variant, VARIANTS};
use crate::game::Game;
use crate::gfx::Surface;
use crate::projectiles::{Missile, MissileKind, Projectile};
use crate::rng::Rng;

/// Verity's extra state (unused by other enemies).
#[derive(Clone, Default)]
pub struct BossState {
    pub level: i32,
    pub max_hp: f64,
    pub power: f64, // damage scaling
    pub flash: f64,
    pub stun: f64,
    attack_anim: f64,
    unseen: f64, // how long he hasn't seen you
    last_attack: Option<Attack>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Attack {
    Eiffel,
    Baguettes,
    Eras,
    Encyclopedia,
    Quiz,
    Variants,
    Backrooms,
}
const ATTACKS: [Attack; 7] = [
    Attack::Eiffel,
    Attack::Baguettes,
    Attack::Eras,
    Attack::Encyclopedia,
    Attack::Quiz,
    Attack::Variants,
    Attack::Backrooms,
];

/// A question being asked. The answers go on Z, X and C.
pub struct Quiz {
    pub question: &'static str,
    pub answers: Vec<String>,
    pub correct: usize,
    pub t: f64, // seconds left
    pub dmg: i32,
    pub verity: u32, // enemy id
}

impl Enemy {
    pub fn verity(id: u32, x: f64, y: f64, level: i32, rng: &mut Rng) -> Self {
        let mut e = Enemy::new(Kind::Verity, id, x, y, rng);
        let more = (level - 1) as f64;
        e.hp = 1200.0 * (1.0 + 0.75 * more);
        e.attack_cooldown = 2.6 / (1.0 + 0.2 * more);
        e.speed = 1.4 + 0.15 * level as f64;
        e.state = State::Chase;
        e.cooldown = 2.0;
        e.boss = BossState { level, max_hp: e.hp, power: 1.0 + 0.35 * more, ..Default::default() };
        e
    }

    pub fn boss_image<'a>(&self, f: &'a Frames) -> &'a Surface {
        let b = &self.boss;
        if !self.alive() {
            &f.dead
        } else if b.flash > 0.0 {
            &f.pain
        } else if let (true, Some(stun)) = (b.stun > 0.0, &f.stun) {
            stun
        } else if b.attack_anim > 0.0 || self.hp < b.max_hp / 3.0 {
            &f.attack
        } else {
            &f.walk[0]
        }
    }

    pub fn update_boss(&mut self, dt: f64, game: &mut Game) {
        let b = &mut self.boss;
        b.flash = (b.flash - dt).max(0.0);
        b.stun = (b.stun - dt).max(0.0);
        b.attack_anim = (b.attack_anim - dt).max(0.0);
        let (dx, dy) = (game.player.x - self.x, game.player.y - self.y);
        let dist = dx.hypot(dy).max(1e-6);
        let sees = game.world.line_of_sight(self.x, self.y, game.player.x, game.player.y);
        b.unseen = if sees { 0.0 } else { b.unseen + dt };
        if b.stun > 0.0 {
            return;
        }
        // Hover at a comfortable lecturing distance.
        if !sees || dist > 7.0 {
            self.approach(dt, game, sees);
        } else if dist < 4.0 {
            let k = -self.speed * dt / dist;
            (self.x, self.y) = game.world.slide((self.x, self.y), self.radius, dx * k, dy * k);
        }
        let enraged = self.hp < self.boss.max_hp / 2.0;
        self.cooldown -= dt * if enraged { 1.5 } else { 1.0 };
        if !game.player.alive() {
            return;
        }
        if self.boss.unseen > 5.0 {
            self.boss.unseen = 0.0;
            self.attack(Attack::Backrooms, game);
        } else if self.cooldown <= 0.0 && sees {
            let minions = game.enemies.iter().any(|e| matches!(e.kind, Kind::Variant(_)) && e.alive());
            let choices: Vec<_> = ATTACKS
                .into_iter()
                .filter(|&a| Some(a) != self.boss.last_attack && !(minions && a == Attack::Variants))
                .collect();
            let pick = game.rng.choice(&choices);
            self.attack(pick, game);
            self.cooldown = self.attack_cooldown;
        }
    }

    fn attack(&mut self, attack: Attack, game: &mut Game) {
        self.boss.last_attack = Some(attack);
        self.boss.attack_anim = 0.7;
        let level = self.boss.level;
        let power = |dmg: f64| (dmg * self.boss.power) as i32;
        let me = Source::Enemy(Kind::Verity);
        let (px, py) = (game.player.x, game.player.y);
        let aim = (py - self.y).atan2(px - self.x);
        let dist = (px - self.x).hypot(py - self.y);
        match attack {
            // France: lobs spinning Eiffel Towers at you.
            Attack::Eiffel => {
                let line = game.rng.choice(&[
                    "Bonjour! Have you seen Paris?",
                    "330 metres of French iron, just for you.",
                    "Ooh la la. Catch!",
                ]);
                game.say(line, 2.5);
                let n = 2 + level;
                let (g, speed, z0) = (6.0, 6.0, 1.2);
                let m = Missile { kind: MissileKind::Eiffel, gravity: g, homing: 0.0, life: 6.0, splash: 1.0, spin: true };
                for i in 0..n {
                    let a = aim + (i as f64 - (n - 1) as f64 / 2.0) * 0.12;
                    let t = f64::max(0.3, dist / speed);
                    let v = (a.cos() * speed, a.sin() * speed, (0.5 * g * t * t - z0) / t);
                    game.projectiles.push(Projectile::missile(m, (self.x, self.y, z0), v, 0.9, power(18.0), me));
                }
            }
            // France: baguettes rain from the sky around you. Jump or run!
            Attack::Baguettes => {
                game.say("Une baguette pour vous! Et pour vous! ET POUR VOUS!", 2.5);
                let m =
                    Missile { kind: MissileKind::Baguette, gravity: 4.0, homing: 0.0, life: 6.0, splash: 0.8, spin: true };
                for _ in 0..5 + 2 * level {
                    let (x, y) = (px + game.rng.uniform(-2.5, 2.5), py + game.rng.uniform(-2.5, 2.5));
                    if !game.world.solid(x, y) {
                        let z = game.rng.uniform(1.6, 1.9); // from just under the wall tops
                        game.projectiles.push(Projectile::missile(m, (x, y, z), (0.0, 0.0, 0.0), 0.6, power(14.0), me));
                    }
                }
            }
            // Taylor Swift's age: a ring of exactly that many music notes.
            Attack::Eras => {
                let age = game.clock.taylor_swift_age();
                game.say(&format!("Taylor Swift is {age} years old. I know. Here are {age} notes."), 2.5);
                let m = Missile { kind: MissileKind::Note, gravity: 0.0, homing: 0.0, life: 8.0, splash: 0.0, spin: false };
                for i in 0..age {
                    let a = i as f64 / age as f64 * TAU + self.anim;
                    let v = (a.cos() * 3.5, a.sin() * 3.5, 0.0);
                    game.projectiles.push(Projectile::missile(m, (self.x, self.y, 0.5), v, 0.35, power(6.0), me));
                }
            }
            // Knowledge: homing encyclopedias, while reciting things he shouldn't know.
            Attack::Encyclopedia => {
                let fact = creepy_fact(game);
                game.say(&fact, 2.5);
                let m = Missile { kind: MissileKind::Book, gravity: 0.0, homing: 1.8, life: 7.0, splash: 0.0, spin: false };
                for _ in 0..1 + level {
                    let a = aim + game.rng.uniform(-1.2, 1.2);
                    let v = (a.cos() * 3.2, a.sin() * 3.2, 0.0);
                    game.projectiles.push(Projectile::missile(m, (self.x, self.y, 0.8), v, 0.45, power(12.0), me));
                }
            }
            // Knowledge: pop quiz. Right answer stuns him, wrong answer hurts.
            Attack::Quiz => {
                game.say("POP QUIZ! I know everything. Do you?", 2.5);
                let (question, answers, correct) = make_question(game);
                game.quiz = Some(Quiz { question, answers, correct, t: 6.0, dmg: power(25.0), verity: self.id });
            }
            Attack::Variants => {
                game.say("Meet my friends. Falsity. Cruelty. Lovity.", 2.5);
                for i in 0..(2 + level / 2) as usize {
                    let v: Variant = if i < 3 { VARIANTS[i] } else { game.rng.choice(&VARIANTS) };
                    let a = game.rng.angle();
                    let (mut x, mut y) = (self.x + a.cos(), self.y + a.sin());
                    if game.world.solid(x, y) {
                        (x, y) = (self.x, self.y);
                    }
                    game.spawn(Kind::Variant(v), x, y);
                }
            }
            // "Verity's from Minecraft, he belongs to the Backrooms." Teleports next to you.
            Attack::Backrooms => {
                game.say("Verity's from Minecraft... he belongs to the Backrooms.", 3.0);
                game.backrooms_t = 3.0;
                let mut spots = game.world.free_tiles(px, py, 2.5);
                spots.retain(|s| (s.0 - px).hypot(s.1 - py) < 4.5);
                if !spots.is_empty() {
                    (self.x, self.y) = game.rng.choice(&spots);
                }
            }
        }
    }
}

fn creepy_fact(game: &mut Game) -> String {
    let c = &game.clock;
    match game.rng.below(6) {
        0 => format!("Hello, {}. I am your personal helper friend.", game.username),
        1 => format!("It is {:02}:{:02}. Shouldn't you be doing your homework?", c.hour, c.minute),
        2 => format!("You have {} health. I counted.", game.player.health),
        3 => format!("You have died {} times. I remember every one.", game.deaths),
        4 => format!("Today is {}. I know everything.", c.weekday_name()),
        _ => "I've read every book ever written. Have some.".into(),
    }
}

/// -> (question, three answers, which one is right)
fn make_question(game: &mut Game) -> (&'static str, Vec<String>, usize) {
    let s = |v: [&str; 3]| v.map(String::from).to_vec();
    let n = |v: [i32; 3]| v.map(|n| n.to_string()).to_vec();
    let (age, wave) = (game.clock.taylor_swift_age(), game.wave);
    let (question, right, wrong) = match game.rng.below(6) {
        0 => ("How old is Taylor Swift?", age.to_string(), n([age - 3, age + 2, age + 5])),
        1 => ("What is the capital of France?", "Paris".into(), s(["Lyon", "Minecraft", "The Backrooms"])),
        2 => ("How tall is the Eiffel Tower?", "330 m".into(), s(["33 m", "3 km", "64 blocks"])),
        3 => ("What wave is it?", wave.to_string(), n([wave - 1, wave + 1, wave * 2])),
        4 => ("What year is Taylor Swift's album '1989' from?", "2014".into(), n([1989, 2006, 2019])),
        _ => (
            "What are Verity's variants called?",
            "Falsity, Cruelty, Lovity".into(),
            s(["Honesty, Kindness, Hate", "Steve, Alex, Herobrine", "Clark, Pirate, Skunk"]),
        ),
    };
    let mut answers = game.rng.sample(&wrong, 2);
    answers.push(right.clone());
    game.rng.shuffle(&mut answers);
    let correct = answers.iter().position(|a| *a == right).unwrap();
    (question, answers, correct)
}
