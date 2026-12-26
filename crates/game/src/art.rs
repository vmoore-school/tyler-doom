//! Every picture in the game: generated textures and sprites, and the photos from assets/.

use std::f64::consts::PI;

use crate::entities::{Face, Kind, Role, Variant, FACES, ROLES, VARIANTS};
use crate::font::Font;
use crate::gfx::{rgb, rgba, round, unpack, Mips, Rect, Rgb, Surface};
use crate::projectiles::MissileKind;
use crate::rng::Rng;
use crate::settings::{TEX, VIEW_H, W};
use crate::weapons::{WeaponKind, WEAPONS};

macro_rules! photo {
    ($name:literal) => {
        Surface::from_png(include_bytes!(concat!("../assets/", $name, ".png")))
    };
}

// --- wall textures ---

fn noise(mut s: Surface, amt: i32, seed: u32) -> Surface {
    let mut rng = Rng::new(seed);
    for p in &mut s.px {
        let d = rng.randint(-amt, amt);
        let c = unpack(*p).map(|v| (v + d).clamp(0, 255) as u8);
        *p = rgb((c[0], c[1], c[2]));
    }
    s
}

fn brick() -> Surface {
    let mut s = Surface::filled(TEX, TEX, (55, 50, 45));
    for row in 0..TEX / 8 {
        for col in -1..=TEX / 16 {
            s.fill_rect(rgb((120, 40, 30)), Rect::new(col * 16 + row % 2 * 8 + 1, row * 8 + 1, 14, 6));
        }
    }
    noise(s, 12, 1)
}

fn stone() -> Surface {
    let mut s = Surface::filled(TEX, TEX, (70, 70, 75));
    let mut rng = Rng::new(2);
    for y in (0..TEX).step_by(16) {
        let mut x = -rng.randint(0, 12);
        while x < TEX {
            let w = rng.randint(14, 26);
            let c = rng.randint(95, 125) as u8;
            s.fill_rect(rgb((c, c, c + 5)), Rect::new(x + 1, y + 1, w - 2, 14));
            x += w;
        }
    }
    noise(s, 10, 3)
}

fn metal() -> Surface {
    let mut s = Surface::filled(TEX, TEX, (60, 75, 70));
    for y in [0, 32] {
        s.fill_rect(rgb((85, 105, 95)), Rect::new(2, y + 2, TEX - 4, 28));
        for rx in [6, TEX - 7] {
            for ry in [y + 6, y + 26] {
                s.circle(rgb((150, 160, 150)), (rx, ry), 2);
            }
        }
    }
    noise(s, 6, 4)
}

/// Wall textures for map digits 1, 2, 3.
pub fn walls() -> [Surface; 3] {
    [brick(), stone(), metal()]
}

// --- enemy sprites ---

pub struct Frames {
    pub walk: Vec<Surface>,
    pub attack: Surface,
    pub pain: Surface,
    pub stun: Option<Surface>, // the boss only
    pub dead: Surface,
}

/// Fit a pre-cut face photo to a size, with hard edges.
fn load_face(photo: &Surface, w: i32, h: i32) -> Surface {
    photo.trimmed().smoothscaled(w, h).map(|p| if p >> 24 < 128 { 0 } else { p | 0xff00_0000 })
}

#[derive(Clone, Copy, PartialEq)]
enum HeldArm {
    Sword,
    Bow,
    Staff,
}

/// Draw a role's weapon on a demon sprite. The attack pose doubles as the wind-up telegraph.
fn draw_weapon(s: &mut Surface, weapon: HeldArm, attacking: bool) {
    let (wood, steel, gold) = (rgb((120, 75, 35)), rgb((220, 225, 235)), rgb((200, 170, 60)));
    let (purple, glow) = (rgb((150, 40, 255)), rgb((230, 180, 255)));
    match (weapon, attacking) {
        (HeldArm::Sword, true) => {
            // raised overhead, about to swing
            s.line(steel, (50, 10), (62, 1), 4);
            s.line(rgb((90, 60, 30)), (46, 13), (50, 10), 3);
            s.line(gold, (45, 6), (53, 14), 2);
            s.arc(rgb((255, 255, 255)), Rect::new(6, 4, 56, 50), 0.2, 1.4, 2); // swoosh
        }
        (HeldArm::Sword, false) => {
            s.line(steel, (53, 42), (60, 18), 4);
            s.line(gold, (48, 41), (58, 44), 2);
        }
        (HeldArm::Bow, true) => {
            // drawn and aimed straight at you
            s.arc(wood, Rect::new(20, 22, 24, 34), -1.3, 1.3, 3);
            s.line(rgb((230, 230, 230)), (37, 25), (37, 53), 1);
            s.circle(rgb((255, 255, 255)), (32, 39), 3); // arrowhead glint
            s.circle(rgb((255, 60, 60)), (32, 39), 1);
        }
        (HeldArm::Bow, false) => {
            s.arc(wood, Rect::new(2, 26, 14, 30), 1.9, 4.4, 3);
            s.line(rgb((230, 230, 230)), (8, 28), (8, 54), 1);
        }
        (HeldArm::Staff, true) => {
            s.circle(purple, (32, 5), 6);
            s.circle(glow, (32, 5), 3);
        }
        (HeldArm::Staff, false) => {
            s.line(wood, (54, 60), (54, 16), 3);
            s.circle(purple, (54, 13), 4);
            s.circle(glow, (54, 13), 2);
        }
    }
}

fn demon(skin: Rgb, leg: i32, attacking: bool, face: &Surface, weapon: HeldArm) -> Surface {
    let mut s = Surface::new(64, 64);
    let dim = |c: u8| (c as i32 * 6 / 10) as u8;
    let (dark, skin) = (rgb((dim(skin.0), dim(skin.1), dim(skin.2))), rgb(skin));
    s.fill_rect(dark, Rect::new(22 + leg, 44, 7, 19));
    s.fill_rect(dark, Rect::new(35 - leg, 44, 7, 19));
    s.ellipse(skin, Rect::new(18, 22, 28, 26));
    s.ellipse_outline(dark, Rect::new(24, 28, 16, 12), 2);
    let (left, right) = match (attacking, weapon) {
        (false, _) => ((12 + leg, 45), (52 - leg, 45)),
        (true, HeldArm::Bow) => ((30, 40), (36, 38)), // arms forward, holding the drawn bow
        (true, _) => ((12, 8), (52, 8)),
    };
    s.line(skin, (21, 27), left, 5);
    s.line(skin, (43, 27), right, 5);
    s.blit(face, 32 - face.w / 2, 0);
    draw_weapon(&mut s, weapon, attacking);
    s
}

fn corpse(skin: Rgb) -> Surface {
    let mut s = Surface::new(64, 64);
    s.ellipse(rgb((120, 0, 0)), Rect::new(8, 52, 48, 11));
    s.ellipse(rgb(skin), Rect::new(16, 50, 30, 10));
    s.circle(rgb(skin), (46, 54), 6);
    s.line(rgb((230, 220, 190)), (20, 56), (30, 54), 2);
    s
}

fn friend_frames(face: Face, role: Role, photo: &Surface) -> Frames {
    let skin = face.skin();
    let weapon = match role {
        Role::Brawler => HeldArm::Sword,
        Role::Archer => HeldArm::Bow,
        Role::Mage => HeldArm::Staff,
    };
    let pain_skin = (skin.0.saturating_add(100), skin.1.saturating_add(100), skin.2.saturating_add(100));
    let pain_face = photo.tinted((120, 0, 0), (255, 255, 255));
    Frames {
        walk: vec![demon(skin, 0, false, photo, weapon), demon(skin, 3, false, photo, weapon)],
        attack: demon(skin, 0, true, photo, weapon),
        pain: demon(pain_skin, 0, false, &pain_face, weapon),
        stun: None,
        dead: corpse(skin),
    }
}

/// Verity or one of his variants: a smiley, tinted, squashed flat when dead.
fn smiley_frames(calm: &Surface, grin: &Surface, size: i32, add: Rgb, mult: Rgb, dead: (&Surface, Rgb)) -> Frames {
    let none = (0, 0, 0);
    let walk = calm.smoothscaled(size, size).tinted(add, mult);
    let mut flat = Surface::new(size, size);
    let h = size * 5 / 16;
    flat.blit(&dead.0.smoothscaled(size, size).tinted(add, mult).tinted(none, dead.1).smoothscaled(size, h), 0, size - h);
    Frames {
        attack: harden(grin.smoothscaled(size, size).tinted(add, mult)),
        pain: harden(walk.tinted((120, 120, 120), (255, 255, 255))),
        stun: Some(harden(walk.tinted(none, (150, 150, 255)))),
        dead: harden(flat),
        walk: vec![harden(walk)],
    }
}

/// Give a sprite hard edges if it's nearly all opaque or transparent anyway.
fn harden(s: Surface) -> Surface {
    let visible = s.px.iter().filter(|&&p| p >> 24 > 0).count();
    let soft = visible - s.px.iter().filter(|&&p| p >> 24 == 255).count();
    if soft as f64 > visible as f64 * 0.15 {
        return s;
    }
    s.map(|p| if p >> 24 > 127 { p | 0xff00_0000 } else { 0 })
}

// --- projectiles, effects, pickups ---

fn burst(outer: Rgb, mid: Rgb, core: Rgb) -> Vec<Surface> {
    (0..6)
        .map(|i| {
            let mut s = Surface::new(64, 64);
            let (r, fade) = (10 + i * 4, (255 - i * 40) as u8);
            s.circle(rgba(outer, fade), (32, 32), r);
            s.circle(rgba(mid, fade), (32, 32), r * 2 / 3);
            s.circle(rgba(core, fade), (32, 32), (r / 3 - i).max(1));
            s
        })
        .collect()
}

fn grenade_frames() -> Vec<Surface> {
    let img = photo!("grenade");
    let side = img.w.max(img.h);
    let mut square = Surface::new(side, side);
    square.blit(&img, (side - img.w) / 2, (side - img.h) / 2);
    let img = square.smoothscaled(48, 48);
    (0..8)
        .map(|i| {
            let r = img.rotated(i as f64 * 45.0);
            harden(r.crop(Rect::new((r.w - 48) / 2, (r.h - 48) / 2, 48, 48)))
        })
        .collect()
}

fn arrow() -> Surface {
    let mut s = Surface::new(32, 32);
    s.line(rgb((255, 240, 180)), (2, 16), (26, 16), 2);
    s.polygon(rgb((230, 230, 240)), &[(31, 16), (24, 12), (24, 20)]);
    s.polygon(rgb((220, 40, 40)), &[(2, 16), (7, 11), (9, 16)]);
    s.polygon(rgb((220, 40, 40)), &[(2, 16), (7, 21), (9, 16)]);
    s
}

fn orb(r: i32) -> Surface {
    let mut s = Surface::new(32, 32);
    s.circle(rgba((120, 30, 220), 110), (16, 16), r + 3);
    s.circle(rgb((180, 90, 255)), (16, 16), r - 2);
    s.circle(rgb((245, 225, 255)), (16, 16), r / 2);
    s
}

/// Brighter and redder as it charges.
fn rune(i: i32) -> Surface {
    let mut s = Surface::new(64, 64);
    let col = ((150 + i * 20) as u8, (60 - i * 8) as u8, (255 - i * 30) as u8);
    let r = Rect::new(2, 50, 60, 12);
    s.ellipse(rgba(col, (60 + i * 25) as u8), r);
    s.ellipse_outline(rgb(col), r, 2);
    s.ellipse_outline(rgba((255, 230, 255), 200), r.inflate(-30, -6), 1);
    s
}

fn eiffel_tower() -> Surface {
    let mut s = Surface::new(48, 48);
    s.polygon(
        rgb((110, 80, 50)),
        &[(24, 2), (27, 20), (34, 38), (40, 47), (32, 47), (24, 38), (16, 47), (8, 47), (14, 38), (21, 20)],
    );
    s.polygon(0, &[(24, 40), (30, 47), (18, 47)]);
    for y in [20, 30, 38] {
        s.line(rgb((160, 120, 70)), (24 - y / 3, y), (24 + y / 3, y), 2);
    }
    s.line(rgb((60, 40, 25)), (24, 0), (24, 6), 2);
    s
}

fn baguette() -> Surface {
    let mut s = Surface::new(48, 48);
    let crust = rgb((215, 160, 80));
    s.polygon(crust, &[(6, 40), (40, 6), (44, 10), (10, 44)]);
    s.circle(crust, (8, 42), 3);
    s.circle(crust, (42, 8), 3);
    for i in 0..4 {
        let c = 14 + i * 7;
        s.line(rgb((250, 220, 160)), (c - 2, 48 - c - 2), (c + 3, 48 - c + 3), 2);
    }
    s
}

fn music_note() -> Surface {
    let mut s = Surface::new(48, 48);
    let col = rgb((230, 120, 220));
    s.ellipse(col, Rect::new(10, 32, 14, 10));
    s.ellipse(col, Rect::new(28, 28, 14, 10));
    s.line(col, (23, 36), (23, 10), 3);
    s.line(col, (41, 32), (41, 6), 3);
    s.line(col, (23, 10), (41, 6), 5);
    s.circle(rgb((255, 255, 255)), (8, 8), 2); // sparkle
    s
}

fn encyclopedia() -> Surface {
    let mut s = Surface::new(48, 48);
    let r = Rect::new(8, 10, 32, 28);
    s.fill_rect(rgb((40, 60, 140)), r);
    s.fill_rect(rgb((240, 235, 210)), Rect::new(10, 34, 28, 4));
    let gold = rgb((220, 190, 60));
    s.rect_outline(gold, r);
    s.rect_outline(gold, r.inflate(-2, -2));
    for (x, y) in [(8, 10), (39, 10), (8, 37), (39, 37)] {
        s.set(x, y, 0); // rounded corners
    }
    Font::new(28).draw(&mut s, "?", (255, 215, 0), 19, 14);
    s
}

pub fn brain(size: i32) -> Surface {
    let mut s = Surface::new(size, size);
    s.ellipse(rgb((240, 150, 170)), Rect::new(0, size / 6, size, size * 2 / 3));
    let fold = rgb((190, 90, 120));
    for i in 0..5 {
        let x = size * (i + 1) / 6 - size / 8;
        s.arc(fold, Rect::new(x, size / 4, size / 4, size / 3), 0.0, PI, 2);
        s.arc(fold, Rect::new(x, size / 2, size / 4, size / 4), PI, 2.0 * PI, 2);
    }
    s.line(rgb((170, 70, 100)), (size / 2, size / 6), (size / 2, size * 5 / 6), 2);
    s
}

/// The Tree of Life, with Al Gore cut out of his dark backdrop and nestled in the canopy.
fn tree() -> Surface {
    let mut s = Surface::new(64, 64);
    let wood = rgb((90, 55, 25));
    s.polygon(wood, &[(27, 63), (37, 63), (35, 30), (29, 30)]);
    s.line(wood, (31, 40), (20, 30), 3);
    s.line(wood, (33, 38), (45, 28), 3);
    for (x, y, r) in [(32, 22, 20), (16, 26, 12), (48, 26, 12), (22, 12, 11), (42, 12, 11)] {
        s.circle(rgb((30, 110, 40)), (x, y), r);
    }
    for c in [(12, 30), (52, 22), (20, 6), (46, 34), (8, 20)] {
        s.circle(rgb((240, 200, 60)), c, 2);
    }
    let gore = photo!("al_gore");
    let (w, h) = (gore.w as f64, gore.h as f64);
    let part = Rect::new((w * 0.27) as i32, (h * 0.08) as i32, (w * 0.48) as i32, (h * 0.87) as i32);
    let gore = gore.crop(part).smoothscaled(26, 26);
    let bg = unpack(gore.get(0, 0));
    let gore = gore.map(|p| {
        let c = unpack(p);
        if (0..3).map(|i| (c[i] - bg[i]).abs()).sum::<i32>() < 24 { 0 } else { p }
    });
    s.blit(&gore, 19, 8);
    harden(s)
}

// --- everything ---

/// All the art that doesn't depend on the resolution.
pub struct Art {
    friends: Vec<Frames>,  // by face, then role
    variants: Vec<Frames>, // by variant
    verity: Frames,
    pub grenade: Vec<Surface>,
    pub grenade_mips: Mips,
    pub grenade_icon: Surface,
    pub explosion: Vec<Surface>,
    pub puff: Vec<Surface>,
    pub arrow: Vec<Surface>,
    pub orb: Vec<Surface>,
    pub rune: Vec<Surface>,
    missiles: [Vec<Surface>; 4],
    pub apple: Surface,
    pub tree: Surface,
    pub verity_calm: Mips,
    pub verity_grin: Mips,
    pub grapple_arm: Mips, // wrist at the top
    pub grapple_open: Mips,
    pub grapple_closed: Mips,
    pub logo: Surface,
    held: HeldPhotos,
}

struct HeldPhotos {
    pistol: Surface,
    shotgun: Surface,
    rifle: Surface,
    flash: Surface,
    fist: Surface,
    arm: Surface,
    purple: [Surface; 2], // closed, open
    tyler: Surface,
}

impl Art {
    pub fn load() -> Self {
        let photos = [photo!("tyler_1"), photo!("tyler_2"), photo!("tyler_3"), photo!("kieran")];
        let mut friends = Vec::new();
        for (face, photo) in FACES.into_iter().zip(&photos) {
            let cut = load_face(photo, 26, 30);
            friends.extend(ROLES.map(|role| friend_frames(face, role, &cut)));
        }
        let (calm, grin) = (photo!("verity"), photo!("verity_attack"));
        let variants = VARIANTS
            .iter()
            .map(|v| {
                let (add, mult) = v.tint();
                smiley_frames(&calm, &grin, 64, add, mult, (&calm, (90, 90, 90)))
            })
            .collect();
        let missiles = [eiffel_tower(), baguette(), music_note(), encyclopedia()].map(|base| {
            let turned: Vec<_> = (1..8).map(|i| harden(base.rotated(i as f64 * 45.0))).collect();
            std::iter::once(harden(base)).chain(turned).collect()
        });
        let grenade = grenade_frames();
        let (open, closed) = (photo!("grapple_hand_open").trimmed(), photo!("grapple_hand_closed").trimmed());
        let arm = photo!("grapple_arm").trimmed();
        Art {
            friends,
            variants,
            verity: smiley_frames(&calm, &grin, 96, (0, 0, 0), (255, 255, 255), (&grin, (120, 60, 60))),
            grenade_icon: grenade[0].smoothscaled(14, 14),
            grenade_mips: Mips::new(grenade[0].clone()),
            grenade,
            explosion: burst((255, 90, 0), (255, 200, 40), (255, 255, 200)),
            puff: burst((120, 30, 220), (190, 110, 255), (245, 225, 255)),
            arrow: vec![arrow()],
            orb: vec![orb(11), orb(13)],
            rune: (0..6).map(rune).collect(),
            missiles,
            apple: harden(photo!("apple").smoothscaled(32, 32)),
            tree: tree(),
            logo: photo!("logo").trimmed(),
            held: HeldPhotos {
                pistol: photo!("pistol").trimmed(),
                shotgun: photo!("shotgun").trimmed(),
                rifle: photo!("assaultrifle").trimmed(),
                flash: photo!("flash").trimmed(),
                fist: closed.flipped(), // a left hand, mirrored into a right one
                arm: arm.flipped(),
                purple: [&closed, &open].map(|h| hue_shift(&h.flipped(), 255.0, 1.6)),
                tyler: photos[2].clone(),
            },
            verity_calm: Mips::new(calm),
            verity_grin: Mips::new(grin),
            grapple_arm: Mips::new(arm),
            grapple_open: Mips::new(open),
            grapple_closed: Mips::new(closed),
        }
    }

    pub fn frames(&self, kind: Kind) -> &Frames {
        match kind {
            Kind::Friend(face, role) => &self.friends[face as usize * ROLES.len() + role as usize],
            Kind::Variant(v) => &self.variants[v as usize],
            Kind::Verity => &self.verity,
        }
    }

    pub fn missile(&self, kind: MissileKind) -> &[Surface] {
        &self.missiles[kind as usize]
    }
}

impl Variant {
    /// (add, multiply) colours that turn Verity into this variant.
    fn tint(self) -> (Rgb, Rgb) {
        match self {
            Variant::Falsity => ((0, 0, 200), (80, 110, 255)),
            Variant::Cruelty => ((0, 0, 0), (255, 50, 40)),
            Variant::Lovity => ((0, 0, 180), (255, 130, 230)),
        }
    }
}

// --- held weapons ---

/// Rotate every pixel's hue (and scale its saturation), keeping alpha.
fn hue_shift(img: &Surface, degrees: f64, sat: f64) -> Surface {
    img.clone().map(|p| {
        let c = unpack(p);
        let (r, g, b) = (c[0] as f64, c[1] as f64, c[2] as f64);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let d = max - min;
        if c[3] == 0 || d == 0.0 {
            return p;
        }
        let h = 60.0
            * if max == r {
                ((g - b) / d).rem_euclid(6.0)
            } else if max == g {
                (b - r) / d + 2.0
            } else {
                (r - g) / d + 4.0
            };
        let s = (d / max * sat).min(1.0);
        let channel = |n: f64| {
            let k = (n + (h + degrees) / 60.0).rem_euclid(6.0);
            (max * (1.0 - s * k.min(4.0 - k).clamp(0.0, 1.0))) as u8
        };
        rgba((channel(5.0), channel(3.0), channel(1.0)), c[3] as u8)
    })
}

/// A gun with a flash behind the muzzle at `pos` (fractions of its size). The canvas grows up and
/// left to fit the flash, so drawn anchored bottom-right, the gun stays where the idle frame is.
fn muzzle_flash(img: &Surface, flash: &Surface, pos: (f64, f64), size: i32) -> Surface {
    let flash = flash.smoothscaled(size, round(size as f64 * flash.h as f64 / flash.w as f64));
    let (fw, fh) = (flash.w as f64, flash.h as f64);
    let (cx, cy) = (pos.0 * img.w as f64, pos.1 * img.h as f64 - fh * 0.22); // just past the barrel tip
    let (pad_l, pad_t) = (round(fw / 2.0 - cx).max(0), round(fh / 2.0 - cy).max(0));
    let mut out = Surface::new(img.w + pad_l, img.h + pad_t);
    out.blit(&flash, round(cx + pad_l as f64 - fw / 2.0), round(cy + pad_t as f64 - fh / 2.0));
    out.blit(img, pad_l, pad_t);
    out
}

/// The held weapons' sprites, sized for one render scale (1 = the 320x200 view).
pub struct WeaponArt {
    pub k: f64,
    frames: Vec<[Surface; 2]>, // (idle, firing) by WeaponKind
    pub fist: Mips,
    pub arm: Mips,
    pub arm_w: f64,       // forearm width when the fist is at full size
    pub beam_tile: Surface,
}

impl WeaponArt {
    pub fn new(art: &Art, k: f64) -> Self {
        let held = &art.held;
        let gun = |img: &Surface, scale: f64, muzzle: (f64, f64), flash: f64| {
            let img = img.smoothscaled_by(scale * k);
            let fire = muzzle_flash(&img, &held.flash, muzzle, round(flash * k));
            [img, fire]
        };
        let frames = WEAPONS.iter().map(|spec| {
            let pair = match spec.kind {
                WeaponKind::Fist => {
                    let img = held.fist.smoothscaled_by(100.0 * k / held.fist.h as f64);
                    [img.clone(), img]
                }
                WeaponKind::Pistol => gun(&held.pistol, 0.33, (0.36, 0.02), 30.0),
                WeaponKind::Shotgun => gun(&held.shotgun, 0.6, (0.27, 0.03), 44.0),
                WeaponKind::Rifle => gun(&held.rifle, 0.3, (0.06, 0.18), 34.0),
                WeaponKind::Beam => held.purple.each_ref().map(|h| h.smoothscaled_by(0.4 * k)),
            };
            // The photos are almost but not quite opaque: make the solid parts fully so.
            pair.map(|f| f.map(|p| if p >> 24 > 199 { p | 0xff00_0000 } else { p }))
        });
        let frames: Vec<_> = frames.collect();
        let fist_w = frames[0][0].w;
        WeaponArt {
            k,
            fist: Mips::new(frames[0][0].clone()),
            arm: Mips::new(held.arm.clone()),
            arm_w: fist_w as f64 * 0.85,
            beam_tile: load_face(&held.tyler, round(30.0 * k), round(30.0 * k)),
            frames,
        }
    }

    pub fn frame(&self, kind: WeaponKind, firing: bool) -> &Surface {
        &self.frames[kind as usize][firing as usize]
    }

    /// Top-left of a held weapon: anchored to the bottom-right corner of the view.
    pub fn pos(&self, kind: WeaponKind, img: &Surface, bob: (f64, f64)) -> (i32, i32) {
        let (k, spec) = (self.k, &WEAPONS[kind as usize]);
        (
            (W as f64 * k - spec.margin * k - img.w as f64 + bob.0 * k) as i32,
            (VIEW_H as f64 * k - img.h as f64 + spec.drop * k + bob.1 * k) as i32,
        )
    }
}

/// The player's face when there's no webcam: a stand-in head, 120x120.
pub fn stand_in_face() -> Surface {
    let mut s = Surface::filled(120, 120, (40, 30, 30));
    s.circle(rgb((200, 150, 120)), (60, 64), 46);
    for x in [44, 76] {
        s.circle(rgb((255, 255, 255)), (x, 58), 8);
        s.circle(rgb((0, 0, 0)), (x, 58), 4);
    }
    s.arc(rgb((120, 40, 40)), Rect::new(40, 70, 40, 22), PI, 2.0 * PI, 3);
    s
}
