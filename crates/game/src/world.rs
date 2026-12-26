//! The level: tiles, collision, line of sight, pathfinding, free spots.

use std::collections::VecDeque;

pub const LEVEL: [&str; 24] = [
    "11111111111111111111111111111111",
    "1P.....1..........1............1",
    "1......1..........1............1",
    "1......1...2..2...1....3333....1",
    "1..............................1",
    "1......1...2..2...1....3..3....1",
    "1......1..........1....3..3....1",
    "1111.1111111..11111....3..3....1",
    "1..............1...............1",
    "1..............1.......3333....1",
    "1...22....22...1...............1",
    "1...2......2...111111..111111111",
    "1..............................1",
    "1...2......2...1...............1",
    "1...22....22...1...33.....33...1",
    "1..............1...3.......3...1",
    "1111111..111111111.............1",
    "1..............1...3.......3...1",
    "1..333.........1...33.....33...1",
    "1..3...........................1",
    "1..3....2222...1...............1",
    "1..............1.......2.......1",
    "1..............1...............1",
    "11111111111111111111111111111111",
];

pub struct Hit {
    pub dist: f64,
    pub side: usize, // 0 = a wall facing east/west, 1 = north/south
    pub tile: u8,
    pub u: f64, // 0..1 across the wall
}

pub struct World {
    pub w: i32,
    pub h: i32,
    grid: Vec<u8>, // 0 = floor, else wall texture
    pub start: (f64, f64),
    flow: Vec<u32>, // steps to the flow target from each tile
    flow_src: Option<(i32, i32)>,
}

impl World {
    pub fn new(rows: &[&str]) -> Self {
        let (w, h) = (rows[0].len() as i32, rows.len() as i32);
        let mut start = (1.5, 1.5);
        let mut grid = Vec::new();
        for (y, row) in rows.iter().enumerate() {
            for (x, ch) in row.bytes().enumerate() {
                grid.push(if ch.is_ascii_digit() { ch - b'0' } else { 0 });
                if ch == b'P' {
                    start = (x as f64 + 0.5, y as f64 + 0.5);
                }
            }
        }
        World { w, h, flow: vec![u32::MAX; grid.len()], grid, start, flow_src: None }
    }

    #[inline]
    pub fn tile(&self, x: i32, y: i32) -> u8 {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            self.grid[(y * self.w + x) as usize]
        } else {
            1
        }
    }

    /// Is this point inside a wall?
    pub fn solid(&self, x: f64, y: f64) -> bool {
        self.tile(x.floor() as i32, y.floor() as i32) != 0
    }

    /// Step through the grid along (dx, dy) to the first wall. Distances are in lengths of (dx, dy).
    pub fn cast(&self, ox: f64, oy: f64, dx: f64, dy: f64) -> Hit {
        let (mut mx, mut my) = (ox.floor() as i32, oy.floor() as i32);
        let ddx = if dx != 0.0 { (1.0 / dx).abs() } else { 1e30 };
        let ddy = if dy != 0.0 { (1.0 / dy).abs() } else { 1e30 };
        let (sx, mut sdx) = if dx < 0.0 { (-1, (ox - mx as f64) * ddx) } else { (1, (mx as f64 + 1.0 - ox) * ddx) };
        let (sy, mut sdy) = if dy < 0.0 { (-1, (oy - my as f64) * ddy) } else { (1, (my as f64 + 1.0 - oy) * ddy) };
        for _ in 0..64 {
            let side = if sdx < sdy {
                sdx += ddx;
                mx += sx;
                0
            } else {
                sdy += ddy;
                my += sy;
                1
            };
            let tile = self.tile(mx, my);
            if tile != 0 {
                let dist = if side == 0 { sdx - ddx } else { sdy - ddy };
                let along = if side == 0 { oy + dist * dy } else { ox + dist * dx };
                return Hit { dist, side, tile, u: along - along.floor() };
            }
        }
        Hit { dist: 1e30, side: 0, tile: 1, u: 0.0 }
    }

    /// Distance to the wall in a direction.
    pub fn wall_dist(&self, ox: f64, oy: f64, ang: f64) -> f64 {
        self.cast(ox, oy, ang.cos(), ang.sin()).dist
    }

    pub fn line_of_sight(&self, ax: f64, ay: f64, bx: f64, by: f64) -> bool {
        self.wall_dist(ax, ay, (by - ay).atan2(bx - ax)) > (bx - ax).hypot(by - ay)
    }

    /// Move something of radius `r` from (x, y), sliding along walls.
    pub fn slide(&self, (mut x, mut y): (f64, f64), r: f64, dx: f64, dy: f64) -> (f64, f64) {
        if dx != 0.0 && !self.solid(x + dx + r.copysign(dx), y) {
            x += dx;
        }
        if dy != 0.0 && !self.solid(x, y + dy + r.copysign(dy)) {
            y += dy;
        }
        (x, y)
    }

    /// Work out the way to the target from everywhere, so enemies can path around walls.
    pub fn update_flow(&mut self, tx: f64, ty: f64) {
        let src = (tx as i32, ty as i32);
        if self.flow_src == Some(src) {
            return;
        }
        self.flow_src = Some(src);
        self.flow.fill(u32::MAX);
        self.flow[(src.1 * self.w + src.0) as usize] = 0;
        let mut queue = VecDeque::from([src]);
        while let Some((x, y)) = queue.pop_front() {
            let d = self.flow[(y * self.w + x) as usize];
            for (nx, ny) in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
                if self.tile(nx, ny) == 0 && self.flow[(ny * self.w + nx) as usize] == u32::MAX {
                    self.flow[(ny * self.w + nx) as usize] = d + 1;
                    queue.push_back((nx, ny));
                }
            }
        }
    }

    /// Centre of the neighbouring tile that is one step closer to the flow target.
    pub fn next_step(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let (tx, ty) = (x as i32, y as i32);
        let at = |x: i32, y: i32| if self.tile(x, y) == 0 { self.flow[(y * self.w + x) as usize] } else { u32::MAX };
        let (bx, by) = [(tx + 1, ty), (tx - 1, ty), (tx, ty + 1), (tx, ty - 1)].into_iter().min_by_key(|t| at(t.0, t.1))?;
        (at(bx, by) < at(tx, ty)).then_some((bx as f64 + 0.5, by as f64 + 0.5))
    }

    /// Centres of the floor tiles at least `min_dist` from a point.
    pub fn free_tiles(&self, px: f64, py: f64, min_dist: f64) -> Vec<(f64, f64)> {
        (0..self.w * self.h)
            .filter(|&i| self.grid[i as usize] == 0)
            .map(|i| ((i % self.w) as f64 + 0.5, (i / self.w) as f64 + 0.5))
            .filter(|t| (t.0 - px).hypot(t.1 - py) >= min_dist)
            .collect()
    }
}
