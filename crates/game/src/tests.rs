use crate::entities::{Enemy, Face, Kind, Role, Source, State, Variant, FACES, ROLES, VARIANTS};
use crate::game::{Config, Game, Resolution, Settings};
use crate::gfx::Surface;
use crate::input::{Button, Cmd, Event, Key};
use crate::pickups::{Power, Tree};
use crate::projectiles::{Projectile, ShotKind};
use crate::weapons::{WeaponKind, WEAPONS};

fn game() -> Game {
    Game::new(Config {
        settings: Settings::from_json(""),
        web: false,
        seed: 5,
        username: "tester".into(),
        size: (960, 600),
        leaderboard: Some(("http://localhost:9".into(), "x".into())),
    })
}

fn press(g: &mut Game, key: Key) {
    g.event(Event::Key { key, down: true, repeat: false });
    g.event(Event::Key { key, down: false, repeat: false });
}

fn hold(g: &mut Game, key: Key, down: bool) {
    g.event(Event::Key { key, down, repeat: false });
}

fn run(g: &mut Game, seconds: f64) {
    for _ in 0..(seconds * 60.0) as i32 {
        g.frame(1.0 / 60.0);
    }
}

/// A round with nothing in it, standing in an open spot facing east.
fn arena() -> Game {
    let mut g = game();
    press(&mut g, Key::Enter); // PLAY
    g.enemies.clear();
    g.tree = None;
    (g.player.x, g.player.y, g.player.angle) = (2.5, 12.5, 0.0);
    g.take_cmds();
    g
}

fn enemy(g: &mut Game, kind: Kind, dx: f64, dy: f64) -> &mut Enemy {
    let (x, y) = (g.player.x + dx, g.player.y + dy);
    g.spawn(kind, x, y);
    g.enemies.last_mut().unwrap()
}

const BRAWLER: Kind = Kind::Friend(Face::Tyler, Role::Brawler);

#[test]
fn play_starts_wave_one_and_grabs_the_mouse() {
    let mut g = game();
    assert!(g.menu.title_screen());
    press(&mut g, Key::Enter);
    assert!(!g.menu.active());
    assert!(g.take_cmds().iter().any(|c| matches!(c, Cmd::GrabMouse(true))));
    assert_eq!((g.wave, g.enemies.len()), (1, 3));
}

#[test]
fn clearing_a_wave_heals_and_starts_a_bigger_one() {
    let mut g = arena();
    g.player.health = 20;
    run(&mut g, 0.1);
    assert_eq!(g.player.health, 100);
    run(&mut g, 5.1);
    assert_eq!((g.wave, g.enemies.len()), (2, 4));
}

#[test]
fn verity_comes_on_wave_seven_with_the_shotgun() {
    let mut g = arena();
    g.wave = 6;
    press(&mut g, Key::Digit(3));
    assert_eq!(g.current, WeaponKind::Pistol, "locked before wave 7");
    run(&mut g, 5.2);
    assert_eq!(g.verity().unwrap().boss.level, 1);
    press(&mut g, Key::Digit(3));
    assert_eq!(g.current, WeaponKind::Shotgun);
}

#[test]
fn shooting_hits_kills_counts_and_reloads() {
    let mut g = arena();
    let e = enemy(&mut g, BRAWLER, 5.0, 0.0);
    (e.hp, e.speed) = (16.0, 0.0);
    g.player.pitch = -5.0; // a level shot at someone this tall is a headshot
    g.event(Event::Button { button: Button::Left, down: true });
    run(&mut g, 0.1);
    assert_eq!(g.enemies[0].hp, 1.0, "one body shot");
    run(&mut g, 0.5);
    assert_eq!(g.kills, 1);
    run(&mut g, 12.0 * 0.4);
    assert!(g.weapon().reloading());
    g.event(Event::Button { button: Button::Left, down: false });
    run(&mut g, 1.5);
    assert_eq!(g.weapon().in_clip, 12);
}

#[test]
fn headshots_do_more() {
    let mut g = arena();
    let e = enemy(&mut g, BRAWLER, 3.0, 0.0);
    let hp = e.hp;
    g.player.pitch = 0.25 * crate::settings::base_proj() / 3.0; // 0.75 up at 3 away: the face
    g.hitscan(0.0, 10.0, false);
    assert_eq!(g.enemies[0].hp, hp - 25.0);
}

#[test]
fn brawler_reaches_and_kills_an_idle_player() {
    let mut g = arena();
    enemy(&mut g, BRAWLER, 6.0, 0.0);
    run(&mut g, 25.0);
    assert!(!g.player.alive());
    assert_eq!(g.player.killer, Some(Source::Enemy(BRAWLER)));
    assert!(g.name_entry.is_some(), "asks for a leaderboard name");
}

#[test]
fn archers_and_mages_attack_from_range() {
    for role in [Role::Archer, Role::Mage] {
        let mut g = arena();
        enemy(&mut g, Kind::Friend(Face::Starer, role), 6.0, 0.0);
        run(&mut g, 20.0);
        assert!(g.player.health < 100, "{role:?}");
    }
}

#[test]
fn enemies_find_their_way_around_walls() {
    let mut g = arena();
    (g.player.x, g.player.y) = (30.5, 1.5);
    g.player.invulnerable = true;
    g.spawn(BRAWLER, 1.5, 22.5);
    g.powerups.timers.push((Power::Invulnerable, 1e9));
    run(&mut g, 60.0);
    let e = &g.enemies[0];
    assert!((e.x - 30.5).hypot(e.y - 1.5) < 2.0, "got to {} {}", e.x, e.y);
}

#[test]
fn grenade_kills_and_hurts_the_thrower_when_close() {
    let mut g = arena();
    enemy(&mut g, BRAWLER, 2.0, 0.0).speed = 0.0;
    press(&mut g, Key::G);
    run(&mut g, 1.0);
    assert_eq!((g.grenades, g.kills), (3, 1), "wave cleared, so refilled");
    let mut g = arena();
    enemy(&mut g, BRAWLER, 20.0, 0.0).speed = 0.0;
    g.projectiles.push(Projectile::grenade(3.0, 12.5, 0.5, (0.0, 0.0, 0.0)));
    run(&mut g, 2.0);
    assert!(g.player.health < 100 && g.player.alive());
}

#[test]
fn fist_hits_what_is_in_front() {
    let mut g = arena();
    let hp = enemy(&mut g, BRAWLER, 1.2, 0.0).hp;
    enemy(&mut g, BRAWLER, -1.2, 0.0);
    press(&mut g, Key::Digit(1));
    g.event(Event::Button { button: Button::Left, down: true });
    run(&mut g, 0.2);
    assert_eq!((g.enemies[0].hp, g.enemies[1].hp), (hp - 45.0, hp));
}

#[test]
fn grapple_pulls_to_the_wall() {
    let mut g = arena();
    enemy(&mut g, BRAWLER, 0.0, 9.0).speed = 0.0;
    let wall = g.player.x + g.world.wall_dist(2.5, 12.5, 0.0);
    hold(&mut g, Key::E, true);
    run(&mut g, 5.0);
    assert!(wall - g.player.x < 0.6, "{} of {wall}", g.player.x);
    hold(&mut g, Key::E, false);
}

#[test]
fn moving_sprinting_sliding_jumping() {
    let dist = |f: &dyn Fn(&mut Game)| {
        let mut g = arena();
        enemy(&mut g, BRAWLER, 0.0, 9.0).speed = 0.0;
        hold(&mut g, Key::W, true);
        f(&mut g);
        run(&mut g, 0.5);
        g.player.x - 2.5
    };
    let walk = dist(&|_| ());
    let sprint = dist(&|g| hold(g, Key::Shift, true));
    let slide = dist(&|g| press(g, Key::Ctrl));
    assert!((walk - 1.5).abs() < 0.01 && (sprint - 2.4).abs() < 0.01 && slide > sprint, "{walk} {sprint} {slide}");
    let tapped = dist(&|g| {
        hold(g, Key::W, false);
        hold(g, Key::W, true); // the second tap
    });
    assert!((tapped - slide).abs() < 0.01);
    let mut g = arena();
    press(&mut g, Key::Space);
    run(&mut g, 0.3);
    assert!(g.player.z > 0.5);
    run(&mut g, 0.6);
    assert_eq!(g.player.z, 0.0);
}

#[test]
fn quiz_right_stuns_wrong_hurts() {
    for right in [true, false] {
        let mut g = arena();
        g.enemies.push(Enemy::verity(99, 6.5, 12.5, 1, &mut crate::rng::Rng::new(1)));
        g.quiz = Some(crate::boss::Quiz {
            question: "?",
            answers: ["a", "b", "c"].map(String::from).to_vec(),
            correct: 1,
            t: 6.0,
            dmg: 25,
            verity: 99,
        });
        press(&mut g, if right { Key::X } else { Key::C });
        assert!(g.quiz.is_none());
        assert_eq!(g.enemies[0].boss.stun > 0.0, right);
        assert_eq!(g.player.health, if right { 100 } else { 75 });
    }
}

#[test]
fn verity_fights_and_wins_against_an_idle_player() {
    let mut g = arena();
    g.enemies.push(Enemy::verity(99, 8.5, 12.5, 3, &mut crate::rng::Rng::new(1)));
    run(&mut g, 90.0);
    assert!(!g.player.alive());
}

#[test]
fn beam_voids_the_leaderboard() {
    let mut g = arena();
    enemy(&mut g, BRAWLER, 9.0, 0.0).speed = 0.0;
    press(&mut g, Key::T);
    assert_eq!(g.current, WeaponKind::Beam);
    press(&mut g, Key::T);
    assert_eq!(g.current, WeaponKind::Pistol);
    g.player.hurt(500, Some(Source::Grenade));
    run(&mut g, 4.0);
    assert!(g.name_entry.is_none());
}

#[test]
fn submitting_a_score() {
    let mut g = arena();
    enemy(&mut g, BRAWLER, 9.0, 0.0).speed = 0.0;
    g.player.hurt(500, None);
    run(&mut g, 2.0);
    g.event(Event::Text("harry and more letters".into()));
    press(&mut g, Key::Enter);
    let cmds = g.take_cmds();
    assert!(cmds.iter().any(|c| matches!(c, Cmd::SaveSettings(s) if s.contains("HARRY AND MO"))));
    let req = cmds.iter().find_map(|c| if let Cmd::Http(r) = c { Some(r.clone()) } else { None }).unwrap();
    assert_eq!(req.method, "POST");
    assert_eq!(req.body.unwrap(), r#"{"kills":0,"name":"HARRY AND MO","wave":1}"#);
    g.http_done(req.id, 201, "");
    assert_eq!(g.leaderboard.submitted, crate::leaderboard::Reply::Done(()));
    press(&mut g, Key::R);
    assert!(g.player.alive());
}

#[test]
fn settings_survive_a_round_trip() {
    let mut g = game();
    g.settings.name = "É\"X".into();
    g.settings.resolution = Resolution::Medium;
    g.save_settings();
    let Some(Cmd::SaveSettings(json)) = g.take_cmds().pop() else { panic!() };
    let s = Settings::from_json(&json);
    assert_eq!((s.name.as_str(), s.resolution, s.fullscreen), ("É\"X", Resolution::Medium, false));
}

/// Mash everything for a few minutes of game time at odd window sizes: nothing should panic.
#[test]
fn monkey() {
    use Key::*;
    let keys = [W, A, S, D, Shift, Ctrl, Space, E, G, R, T, Z, X, C, Digit(1), Digit(2), Digit(3), Digit(4), Tab, Enter];
    let mut rng = crate::rng::Rng::new(7);
    for start_wave in [1, 6, 13, 20, 27, 69] {
        let mut g = game();
        press(&mut g, Key::Enter);
        g.wave = start_wave;
        g.enemies.clear();
        for i in 0..60 * 60 {
            let key = rng.choice(&keys);
            if key != Tab || rng.random() < 0.05 {
                hold(&mut g, key, rng.random() < 0.6);
            }
            g.event(Event::MouseDelta(rng.uniform(-60.0, 60.0), rng.uniform(-60.0, 60.0)));
            g.event(Event::Button { button: Button::Left, down: rng.random() < 0.7 });
            if rng.random() < 0.02 {
                g.event(Event::Wheel(rng.sign()));
            }
            g.frame(rng.uniform(0.001, 0.06));
            if i % 97 == 0 {
                g.resize(rng.randint(1, 900), rng.randint(1, 700));
                g.settings.resolution = rng.choice(&Resolution::ALL);
                g.apply_display();
                g.draw();
            }
            if i % 400 == 0 {
                g.player.health = 200;
            }
            g.take_cmds();
        }
    }
}

// --- frames to look at ---

fn save(s: &Surface, name: &str) {
    let dir = std::env::var("FRAMES_DIR").unwrap_or(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/frames").into());
    std::fs::create_dir_all(&dir).unwrap();
    let file = std::fs::File::create(format!("{dir}/{name}.png")).unwrap();
    let mut enc = png::Encoder::new(file, s.w as u32, s.h as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_compression(png::Compression::Fast);
    let bytes: Vec<u8> = s.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, (p >> 24) as u8]).collect();
    enc.write_header().unwrap().write_image_data(&bytes).unwrap();
}

fn shot(g: &mut Game, name: &str) {
    g.backdrop = None;
    save(g.draw(), name);
}

/// Not a test: renders sprites and scenes to PNGs, to check by eye or against the original game.
/// `cargo test -p tylerdoom -- --ignored render_frames`
#[test]
#[ignore]
fn render_frames() {
    let mut g = game();
    let art = g.art.clone();
    let sheet = |cell: i32, rows: Vec<Vec<&Surface>>, name: &str| {
        let cols = rows.iter().map(|r| r.len()).max().unwrap() as i32;
        let mut s = Surface::new(cell * cols, cell * rows.len() as i32);
        for (y, row) in rows.iter().enumerate() {
            for (x, img) in row.iter().enumerate() {
                s.blit(img, x as i32 * cell, y as i32 * cell);
            }
        }
        save(&s, name);
    };
    let mut rows = Vec::new();
    for face in FACES {
        for role in ROLES {
            let f = art.frames(Kind::Friend(face, role));
            rows.push(vec![&f.walk[0], &f.walk[1], &f.attack, &f.pain, &f.dead, &art.logo]);
            rows.last_mut().unwrap().pop();
        }
    }
    sheet(64, rows, "enemies");
    let kinds = [Kind::Verity].into_iter().chain(VARIANTS.map(Kind::Variant));
    let boss = kinds.map(|k| art.frames(k)).map(|f| vec![&f.walk[0], &f.attack, &f.pain, &f.dead, f.stun.as_ref().unwrap()]);
    sheet(96, boss.collect(), "boss");
    let (walls, brain) = (crate::art::walls(), crate::art::brain(40));
    use crate::projectiles::MissileKind::*;
    let missiles = [Eiffel, Baguette, Note, Book].map(|m| art.missile(m));
    sheet(
        64,
        vec![
            walls.iter().chain([&art.tree, &art.apple, &brain]).collect(),
            art.grenade.iter().collect(),
            art.explosion.iter().collect(),
            art.puff.iter().collect(),
            art.rune.iter().collect(),
            art.arrow.iter().chain(&art.orb).collect(),
            missiles.iter().map(|m| &m[0]).collect(),
            missiles.iter().map(|m| &m[1]).collect(),
        ],
        "items",
    );

    shot(&mut g, "menu_main");
    let down = |g: &mut Game, n| (0..n).for_each(|_| press(g, Key::S));
    down(&mut g, 2);
    press(&mut g, Key::Enter);
    shot(&mut g, "menu_help");
    press(&mut g, Key::D);
    shot(&mut g, "menu_help2");
    press(&mut g, Key::Escape);
    down(&mut g, 3);
    press(&mut g, Key::Enter);
    shot(&mut g, "menu_settings");

    for res in [Resolution::Retro, Resolution::Full] {
        let r = res.name();
        let mut g = arena();
        g.settings.resolution = res;
        g.apply_display();
        let cast = [
            (Face::Grinner, Role::Brawler, 3.0, -1.2),
            (Face::Starer, Role::Archer, 5.0, 1.5),
            (Face::Tyler, Role::Mage, 4.0, 0.3),
            (Face::Kieran, Role::Brawler, 6.0, -0.8),
        ];
        for (i, (face, role, dx, dy)) in cast.into_iter().enumerate() {
            enemy(&mut g, Kind::Friend(face, role), dx, dy).state = if i % 2 == 1 { State::Attack } else { State::Chase };
        }
        g.tree = Some(Tree::new(0, (9.5, 13.8)));
        let src = Source::Grenade;
        g.projectiles.push(Projectile::rune(4.7, 13.4, 0, src));
        g.projectiles.push(Projectile::shot(ShotKind::Arrow, 4.5, 12.1, 0.0, 0, src));
        shot(&mut g, &format!("scene_{r}"));
        (g.player.pitch, g.player.angle) = (40.0, 0.7);
        shot(&mut g, &format!("scene_{r}_up"));
        (g.player.pitch, g.player.angle) = (-60.0, 2.4);
        shot(&mut g, &format!("scene_{r}_down"));
        (g.player.pitch, g.player.angle) = (0.0, 0.0);
        for (i, spec) in WEAPONS.iter().enumerate() {
            g.current = spec.kind;
            shot(&mut g, &format!("weapon{i}_{r}"));
            let w = &mut g.weapons[i];
            (w.timer, w.flash) = (spec.cooldown * 0.5, 0.05);
            w.swing_len = spec.cooldown;
            shot(&mut g, &format!("weapon{i}_{r}_fire"));
        }
        g.current = WeaponKind::Pistol;
        hold(&mut g, Key::E, true);
        g.update(0.05);
        shot(&mut g, &format!("grapple_{r}"));
        (0..4).for_each(|_| g.update(0.05));
        shot(&mut g, &format!("grapple2_{r}"));
    }

    let mut g = arena();
    g.settings.resolution = Resolution::Full;
    g.apply_display();
    g.wave = 7;
    g.enemies.push(Enemy::verity(99, 6.5, 12.5, 1, &mut crate::rng::Rng::new(1)));
    g.say("IT'S ME. IT'S VERITY. (Level 1)", 3.0);
    for (i, v) in VARIANTS.into_iter().enumerate() {
        enemy(&mut g, Kind::Variant(v), 3.0, -1.5 + i as f64 * 1.4);
    }
    g.quiz = Some(crate::boss::Quiz {
        question: "What is the capital of France?",
        answers: ["Lyon", "Paris", "The Backrooms"].map(String::from).to_vec(),
        correct: 1,
        t: 6.0,
        dmg: 25,
        verity: 99,
    });
    g.powerups.timers.push((Power::Haste, 7.0));
    shot(&mut g, "boss_quiz");
    g.quiz = None;
    let lines = vec!["SHOTGUN UNLOCKED".into(), "Press 3 to use it".into()];
    g.notice = Some(crate::game::Notice { lines, t: 1.0, warning: false });
    (g.headshot_flash, g.player.hurt_flash) = (0.2, 0.2);
    shot(&mut g, "boss_notice");
    g.player.health = 0;
    g.dead_face = crate::art::stand_in_face();
    g.player.killer = Some(Source::Enemy(Kind::Verity));
    for t in [0.5, 1.3, 2.4, 3.5] {
        g.death_t = Some(t);
        shot(&mut g, &format!("brain_{t}"));
    }
    g.player.killer = Some(Source::Enemy(Kind::Variant(Variant::Falsity)));
    g.death_t = Some(2.0);
    shot(&mut g, "death");
    g.death_t = Some(3.0);
    g.name_entry = Some("HARRY".into());
    shot(&mut g, "death_name");
}
