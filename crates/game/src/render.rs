//! The 3D view: a raycaster for the walls, and sprites scaled by distance.

use crate::entities::Player;
use crate::gfx::{blend, rgb, unpack, Surface};
use crate::settings::{fov, TEX, VIEW_H, W, WALL_H};
use crate::world::World;

pub struct Camera {
    pub w: i32,
    pub view_h: i32,
    pub k: f64,    // scale relative to the 320x200 picture (pitch is stored in its pixels)
    pub proj: f64, // distance to the projection plane, pixels
    pub horizon: i32,
}

impl Camera {
    fn new(w: i32) -> Self {
        let k = w as f64 / W as f64;
        let view_h = (VIEW_H as f64 * k).round_ties_even() as i32;
        Camera { w, view_h, k, proj: w as f64 / 2.0 / (fov() / 2.0).tan(), horizon: view_h / 2 }
    }

    /// World point -> (screen x, screen y, depth).
    pub fn project(&self, p: &Player, pt: [f64; 3]) -> (f64, f64, f64) {
        let (dx, dy) = (pt[0] - p.x, pt[1] - p.y);
        let (s, c) = p.angle.sin_cos();
        let (depth, side) = (dx * c + dy * s, dy * c - dx * s);
        (
            self.w as f64 / 2.0 + side / depth * self.proj,
            self.horizon as f64 + self.proj / depth * (0.5 + p.cam_z() - pt[2]),
            depth,
        )
    }
}

pub struct Sprite<'a> {
    pub x: f64,
    pub y: f64,
    pub z: f64, // height of its bottom above the floor
    pub scale: f64,
    pub image: &'a Surface,
}

/// One pixel column of wall.
#[derive(Clone, Copy, Default)]
struct Column {
    top: i32,
    height: u32,
    step: u32, // texture rows per pixel, 16.16 fixed point
    tex: u32,  // where its texture column starts in `Renderer::textures`
}

pub struct Renderer {
    pub cam: Camera,
    textures: Vec<u32>, // [tile][side], TEX x TEX each; side 1 is darker
    columns: Vec<Column>,
    inv_depth: Vec<f64>, // 1 / distance to the wall in each column
}

impl Renderer {
    pub fn new(walls: &[Surface], w: i32) -> Self {
        let mut textures = Vec::new();
        for t in walls {
            textures.extend(&t.px);
            textures.extend(t.tinted((0, 0, 0), (160, 160, 160)).px);
        }
        Renderer {
            cam: Camera::new(w),
            textures,
            columns: vec![Column::default(); w as usize],
            inv_depth: vec![0.0; w as usize],
        }
    }

    /// Draw the top `rows` rows of the view.
    pub fn render(&mut self, view: &mut Surface, rows: i32, world: &World, p: &Player, mut sprites: Vec<Sprite>) {
        self.cam.horizon = self.cam.view_h / 2 + (p.pitch * self.cam.k) as i32;
        self.cast_walls(world, p);
        self.draw_background_and_walls(view, rows);

        let (s, c) = p.angle.sin_cos();
        let depth = |s1: &Sprite| (s1.x - p.x) * c + (s1.y - p.y) * s;
        sprites.retain(|s| depth(s) > 0.2);
        sprites.sort_by(|a, b| depth(b).total_cmp(&depth(a)));
        for s in &sprites {
            self.draw_sprite(view, rows, p, s);
        }
    }

    fn cast_walls(&mut self, world: &World, p: &Player) {
        let cam = &self.cam;
        let (s, c) = p.angle.sin_cos();
        let eye = (WALL_H - 0.5 - p.cam_z()) / WALL_H; // fraction of the wall above the eye
        let tex_rows = TEX as f64 * WALL_H; // the texture repeats up the wall
        for x in 0..cam.w as usize {
            // Ray = forward + t * right, so distances along it are perpendicular (no fisheye).
            let t = (x as f64 + 0.5 - cam.w as f64 / 2.0) / cam.proj;
            let hit = world.cast(p.x, p.y, c - t * s, s + t * c);
            let height = (cam.proj * WALL_H / hit.dist.max(1e-4)).max(1.0);
            let tile = (hit.tile as u32 - 1).min(2);
            self.inv_depth[x] = 1.0 / hit.dist.max(1e-4);
            self.columns[x] = Column {
                top: (cam.horizon as f64 - height * eye).floor() as i32,
                height: height as u32,
                step: (tex_rows * 65536.0 / height) as u32,
                tex: (tile * 2 + hit.side as u32) * (TEX * TEX) as u32 + (hit.u * TEX as f64) as u32,
            };
        }
    }

    /// Row by row (much kinder to the cache than column by column).
    fn draw_background_and_walls(&self, view: &mut Surface, rows: i32) {
        let half = self.cam.view_h as f64 / 2.0;
        let w = self.cam.w as usize;
        for y in 0..rows.min(view.h) {
            let below = y - self.cam.horizon;
            let bg = if below < 0 {
                let t = (1.0 - (-below - 1) as f64 / half).max(0.0); // 1 at the horizon, 0 from half a screen away
                let g = (40.0 - 25.0 * (1.0 - t)) as u8;
                rgb((g, g, g))
            } else {
                let t = (1.0 - below as f64 / half).max(0.0);
                rgb(((75.0 - 50.0 * t) as u8, (55.0 - 35.0 * t) as u8, (35.0 - 20.0 * t) as u8))
            };
            let row = &mut view.px[y as usize * w..][..w];
            for (out, col) in row.iter_mut().zip(&self.columns) {
                let d = (y - col.top) as u32; // huge when above the wall
                *out = if d < col.height {
                    let v = (d * col.step >> 16) % TEX as u32;
                    self.textures[(col.tex + v * TEX as u32) as usize]
                } else {
                    bg
                };
            }
        }
    }

    fn draw_sprite(&self, view: &mut Surface, rows: i32, p: &Player, s: &Sprite) {
        let cam = &self.cam;
        let (cx, floor_y, depth) = cam.project(p, [s.x, s.y, s.z]);
        let size = cam.proj / depth * s.scale;
        if size < 1.0 {
            return;
        }
        let (left, top) = (cx - size / 2.0, floor_y - size);
        let (x0, x1) = (left.ceil().max(0.0) as i32, (left + size).ceil().min(cam.w as f64) as i32);
        let (y0, y1) = (top.ceil().max(0.0) as i32, (top + size).ceil().min(rows as f64) as i32);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let img = s.image;
        let src = |v: f64, start: f64, n: i32| (((v - start) * n as f64 / size) as i32).clamp(0, n - 1) as usize;
        // (screen column, picture column) of the parts not behind a wall
        let columns: Vec<(usize, usize)> = (x0..x1)
            .filter(|&x| self.inv_depth[x as usize] < 1.0 / depth)
            .map(|x| (x as usize, src(x as f64, left, img.w)))
            .collect();
        for y in y0..y1 {
            let from = &img.px[src(y as f64, top, img.h) * img.w as usize..][..img.w as usize];
            let to = &mut view.px[(y * view.w) as usize..][..view.w as usize];
            for &(x, u) in &columns {
                to[x] = blend(to[x], from[u]);
            }
        }
    }
}

/// Scale the 320x200 HUD layer up over the view. Works in runs of equal pixels, as most of it is
/// transparent or flat colour.
pub fn blit_hud(hud: &Surface, view: &mut Surface) {
    let edge = |v: i32, from: i32, to: i32| (v as f64 * to as f64 / from as f64).round_ties_even() as i32;
    let mut runs: Vec<(usize, usize, u32)> = Vec::new();
    for hy in 0..hud.h {
        let row = &hud.px[(hy * hud.w) as usize..][..hud.w as usize];
        runs.clear();
        let mut x = 0;
        while x < row.len() {
            let start = x;
            while x < row.len() && row[x] == row[start] {
                x += 1;
            }
            if row[start] >> 24 != 0 {
                runs.push((edge(start as i32, hud.w, view.w) as usize, edge(x as i32, hud.w, view.w) as usize, row[start]));
            }
        }
        if runs.is_empty() {
            continue;
        }
        for y in edge(hy, hud.h, view.h)..edge(hy + 1, hud.h, view.h) {
            let out = &mut view.px[(y * view.w) as usize..][..view.w as usize];
            for &(a, b, p) in &runs {
                if p >> 24 == 255 {
                    out[a..b].fill(p);
                } else {
                    out[a..b].iter_mut().for_each(|d| *d = blend(*d, p));
                }
            }
        }
    }
}

/// Grey version of a picture (the dead player's face).
pub fn greyscale(s: &Surface) -> Surface {
    s.clone().map(|p| {
        let c = unpack(p);
        let g = (c[0] as f64 * 0.299 + c[1] as f64 * 0.587 + c[2] as f64 * 0.114) as u8;
        p & 0xff00_0000 | rgb((g, g, g)) & 0xff_ffff
    })
}
