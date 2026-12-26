//! A small software drawing library: just the parts of pygame's `draw` and `transform` the game
//! uses, following the same rasterisation rules so the pixel art comes out the same.

use std::f64::consts::TAU;

pub type Rgb = (u8, u8, u8);

/// Round to nearest, ties to even (Python's `round`).
pub fn round(v: f64) -> i32 {
    v.round_ties_even() as i32
}

/// Pixel value: 0xAARRGGBB, colours not premultiplied.
pub const fn rgba(c: Rgb, a: u8) -> u32 {
    (a as u32) << 24 | (c.0 as u32) << 16 | (c.1 as u32) << 8 | c.2 as u32
}
pub const fn rgb(c: Rgb) -> u32 {
    rgba(c, 255)
}
pub const fn unpack(p: u32) -> [i32; 4] {
    [(p >> 16 & 255) as i32, (p >> 8 & 255) as i32, (p & 255) as i32, (p >> 24) as i32]
}
fn pack(c: [i32; 4]) -> u32 {
    (c[3] as u32) << 24 | (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32
}

/// `src` over `dst`, with `src`'s alpha.
#[inline]
pub fn blend(dst: u32, src: u32) -> u32 {
    let a = src >> 24;
    if a == 255 || dst >> 24 == 0 {
        return if a == 0 { dst } else { src };
    }
    if a == 0 {
        return dst;
    }
    let (ia, da) = (256 - a, dst >> 24);
    let rb = ((src & 0xff00ff) * a + (dst & 0xff00ff) * ia) >> 8 & 0xff00ff;
    let g = ((src & 0xff00) * a + (dst & 0xff00) * ia) >> 8 & 0xff00;
    (a + da - a * da / 255) << 24 | rb | g
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Rect { x, y, w, h }
    }
    pub fn centered(cx: i32, cy: i32, w: i32, h: i32) -> Self {
        Rect { x: cx - w / 2, y: cy - h / 2, w, h }
    }
    pub fn inflate(self, dw: i32, dh: i32) -> Self {
        Rect { x: self.x - dw / 2, y: self.y - dh / 2, w: self.w + dw, h: self.h + dh }
    }
    pub fn right(self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(self) -> i32 {
        self.y + self.h
    }
    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }
}

#[derive(Clone, Default)]
pub struct Surface {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
}

impl Surface {
    /// Fully transparent.
    pub fn new(w: i32, h: i32) -> Self {
        Surface { w, h, px: vec![0; (w.max(0) * h.max(0)) as usize] }
    }

    pub fn filled(w: i32, h: i32, c: Rgb) -> Self {
        Surface { w, h, px: vec![rgb(c); (w * h) as usize] }
    }

    pub fn from_png(data: &[u8]) -> Self {
        let mut dec = png::Decoder::new(std::io::Cursor::new(data));
        dec.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
        let mut reader = dec.read_info().expect("embedded png");
        let mut buf = vec![0; reader.output_buffer_size().expect("embedded png size")];
        let info = reader.next_frame(&mut buf).expect("embedded png data");
        assert_eq!(info.color_type, png::ColorType::Rgba);
        let px = buf[..info.buffer_size()].chunks_exact(4).map(|c| rgba((c[0], c[1], c[2]), c[3])).collect();
        Surface { w: info.width as i32, h: info.height as i32, px }
    }

    #[inline]
    pub fn get(&self, x: i32, y: i32) -> u32 {
        self.px[(y * self.w + x) as usize]
    }

    #[inline]
    pub fn set(&mut self, x: i32, y: i32, p: u32) {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            self.px[(y * self.w + x) as usize] = p;
        }
    }

    pub fn map(mut self, f: impl Fn(u32) -> u32) -> Self {
        self.px.iter_mut().for_each(|p| *p = f(*p));
        self
    }

    /// Add then multiply the colours, leaving alpha alone.
    pub fn tinted(&self, add: Rgb, mult: Rgb) -> Self {
        let (add, mult) = ([add.0, add.1, add.2], [mult.0, mult.1, mult.2]);
        self.clone().map(|p| {
            let mut c = unpack(p);
            for i in 0..3 {
                let v = (c[i] + add[i] as i32).min(255) * mult[i] as i32;
                c[i] = if v == 0 { 0 } else { (v + 255) >> 8 };
            }
            pack(c)
        })
    }

    pub fn crop(&self, r: Rect) -> Self {
        let mut out = Surface::new(r.w, r.h);
        for y in 0..r.h {
            let s = ((r.y + y) * self.w + r.x) as usize;
            out.px[(y * r.w) as usize..][..r.w as usize].copy_from_slice(&self.px[s..s + r.w as usize]);
        }
        out
    }

    /// The smallest rectangle holding everything that isn't fully transparent.
    pub fn bounds(&self) -> Rect {
        let (mut x0, mut y0, mut x1, mut y1) = (self.w, self.h, 0, 0);
        for y in 0..self.h {
            for x in 0..self.w {
                if self.get(x, y) >> 24 != 0 {
                    x0 = x0.min(x);
                    x1 = x1.max(x + 1);
                    y0 = y0.min(y);
                    y1 = y1.max(y + 1);
                }
            }
        }
        if x1 <= x0 { Rect::default() } else { Rect::new(x0, y0, x1 - x0, y1 - y0) }
    }

    /// Without its transparent border.
    pub fn trimmed(&self) -> Self {
        self.crop(self.bounds())
    }

    pub fn flipped(&self) -> Self {
        let mut out = self.clone();
        out.px.chunks_exact_mut(self.w as usize).for_each(|row| row.reverse());
        out
    }

    // --- scaling and rotating ---

    /// Nearest-neighbour scaling.
    pub fn scaled(&self, w: i32, h: i32) -> Self {
        let mut out = Surface::new(w, h);
        for y in 0..h {
            let sy = (y as i64 * self.h as i64 / h as i64) as i32;
            for x in 0..w {
                out.px[(y * w + x) as usize] = self.get((x as i64 * self.w as i64 / w as i64) as i32, sy);
            }
        }
        out
    }

    /// Smooth scaling: averages when shrinking, interpolates when growing.
    pub fn smoothscaled(&self, w: i32, h: i32) -> Self {
        let (w, h) = (w.max(1), h.max(1));
        let (xs, ys) = (scale_weights(self.w, w), scale_weights(self.h, h));
        let mut mid = vec![[0f32; 4]; (w * self.h) as usize];
        for y in 0..self.h {
            for (x, ws) in xs.iter().enumerate() {
                let acc = &mut mid[(y * w) as usize + x];
                for &(i, k) in ws {
                    let c = unpack(self.get(i, y));
                    for j in 0..4 {
                        acc[j] += c[j] as f32 * k;
                    }
                }
            }
        }
        let mut out = Surface::new(w, h);
        for (y, ws) in ys.iter().enumerate() {
            for x in 0..w as usize {
                let mut acc = [0f32; 4];
                for &(i, k) in ws {
                    let c = mid[(i * w) as usize + x];
                    for j in 0..4 {
                        acc[j] += c[j] * k;
                    }
                }
                out.px[y * w as usize + x] = pack(acc.map(|v| (v + 0.01).clamp(0.0, 255.0) as i32));
            }
        }
        out
    }

    pub fn smoothscaled_by(&self, k: f64) -> Self {
        self.smoothscaled(round(self.w as f64 * k), round(self.h as f64 * k))
    }

    /// Rotated anticlockwise, nearest-neighbour, on a canvas grown to fit.
    pub fn rotated(&self, degrees: f64) -> Self {
        let (w, h) = (self.w, self.h);
        let quarter = (degrees / 90.0).rem_euclid(4.0);
        if quarter.fract() == 0.0 {
            let q = quarter as i32;
            let (ow, oh) = if q % 2 == 0 { (w, h) } else { (h, w) };
            let mut out = Surface::new(ow, oh);
            for y in 0..oh {
                for x in 0..ow {
                    let p = match q {
                        0 => self.get(x, y),
                        1 => self.get(w - 1 - y, x),
                        2 => self.get(w - 1 - x, h - 1 - y),
                        _ => self.get(y, h - 1 - x),
                    };
                    out.set(x, y, p);
                }
            }
            return out;
        }
        let (s, c) = degrees.to_radians().sin_cos();
        let (fw, fh) = (w as f64, h as f64);
        let ow = (c * fw + s * fh).abs().max((c * fw - s * fh).abs()) as i32;
        let oh = (c * fh + s * fw).abs().max((c * fh - s * fw).abs()) as i32;
        let mut out = Surface::new(ow, oh);
        for y in 0..oh {
            for x in 0..ow {
                let (dx, dy) = (x as f64 + 0.5 - ow as f64 / 2.0, y as f64 + 0.5 - oh as f64 / 2.0);
                let sx = (dx * c - dy * s + fw / 2.0).floor() as i32;
                let sy = (dx * s + dy * c + fh / 2.0).floor() as i32;
                if sx >= 0 && sy >= 0 && sx < w && sy < h {
                    out.set(x, y, self.get(sx, sy));
                }
            }
        }
        out
    }

    // --- blitting ---

    pub fn blit(&mut self, src: &Surface, x: i32, y: i32) {
        self.blit_alpha(src, x, y, 255);
    }

    /// Blit with the whole of `src` faded to `alpha` / 255.
    pub fn blit_alpha(&mut self, src: &Surface, x: i32, y: i32, alpha: i32) {
        let (x0, x1) = (x.max(0), (x + src.w).min(self.w));
        if x1 <= x0 || alpha <= 0 {
            return;
        }
        let n = (x1 - x0) as usize;
        for dy in y.max(0)..(y + src.h).min(self.h) {
            let s = &src.px[((dy - y) * src.w + x0 - x) as usize..][..n];
            let d = &mut self.px[(dy * self.w + x0) as usize..][..n];
            if alpha >= 255 {
                d.iter_mut().zip(s).for_each(|(d, &s)| *d = blend(*d, s));
            } else {
                d.iter_mut().zip(s).for_each(|(d, &s)| *d = blend(*d, fade(s, alpha as u32)));
            }
        }
    }

    /// Blit centred on a point.
    pub fn blit_center(&mut self, src: &Surface, cx: i32, cy: i32, alpha: i32) {
        self.blit_alpha(src, cx - src.w / 2, cy - src.h / 2, alpha);
    }

    /// Draw `src` stretched to `w` x `h`, turned `degrees` anticlockwise and centred on
    /// (`cx`, `cy`), smoothly.
    pub fn blit_transformed(&mut self, src: &Mips, cx: f64, cy: f64, w: f64, h: f64, degrees: f64) {
        if w < 1.0 || h < 1.0 {
            return;
        }
        let src = src.pick(w.max(1.0), h.max(1.0));
        let (s, c) = degrees.to_radians().sin_cos();
        let hw = ((c * w).abs() + (s * h).abs()) / 2.0 + 1.0;
        let hh = ((c * h).abs() + (s * w).abs()) / 2.0 + 1.0;
        let (kx, ky) = (src.w as f64 / w, src.h as f64 / h);
        let x0 = ((cx - hw).floor().max(0.0)) as i32;
        let x1 = ((cx + hw).ceil().min(self.w as f64)) as i32;
        // Source step per screen pixel to the right.
        let (du, dv) = ((c * kx) as f32, (s * ky) as f32);
        for y in ((cy - hh).floor().max(0.0)) as i32..((cy + hh).ceil().min(self.h as f64)) as i32 {
            let (dx, dy) = (x0 as f64 + 0.5 - cx, y as f64 + 0.5 - cy);
            let mut u = ((dx * c - dy * s) * kx + src.w as f64 / 2.0) as f32 - 0.5;
            let mut v = ((dx * s + dy * c) * ky + src.h as f64 / 2.0) as f32 - 0.5;
            for x in x0..x1 {
                if u > -1.0 && v > -1.0 && u < src.w as f32 && v < src.h as f32 {
                    let p = src.bilinear(u, v);
                    if p >> 24 != 0 {
                        let d = &mut self.px[(y * self.w + x) as usize];
                        *d = blend(*d, p);
                    }
                }
                u += du;
                v += dv;
            }
        }
    }

    /// Sample between pixels; outside the picture is transparent.
    fn bilinear(&self, u: f32, v: f32) -> u32 {
        let (x, y) = (u.floor(), v.floor());
        let (fx, fy) = (u - x, v - y);
        let (x, y) = (x as i32, y as i32);
        let mut acc = [0f32; 4];
        for (dx, dy, k) in [
            (0, 0, (1.0 - fx) * (1.0 - fy)),
            (1, 0, fx * (1.0 - fy)),
            (0, 1, (1.0 - fx) * fy),
            (1, 1, fx * fy),
        ] {
            let (px, py) = (x + dx, y + dy);
            if px >= 0 && py >= 0 && px < self.w && py < self.h {
                let c = unpack(self.get(px, py));
                let ka = k * c[3] as f32; // weigh colours by alpha so transparent pixels don't bleed in
                acc[0] += c[0] as f32 * ka;
                acc[1] += c[1] as f32 * ka;
                acc[2] += c[2] as f32 * ka;
                acc[3] += ka;
            }
        }
        if acc[3] < 1.0 {
            return 0;
        }
        pack([(acc[0] / acc[3]) as i32, (acc[1] / acc[3]) as i32, (acc[2] / acc[3]) as i32, (acc[3] + 0.5) as i32])
    }

    /// Lay translucent colour over a rectangle.
    pub fn tint(&mut self, c: Rgb, alpha: i32, r: Rect) {
        let p = rgba(c, alpha.clamp(0, 255) as u8);
        let (x0, x1) = (r.x.max(0), r.right().min(self.w));
        if x1 <= x0 || alpha <= 0 {
            return;
        }
        for y in r.y.max(0)..r.bottom().min(self.h) {
            self.px[(y * self.w + x0) as usize..(y * self.w + x1) as usize].iter_mut().for_each(|d| *d = blend(*d, p));
        }
    }

    // --- shapes (these overwrite pixels, alpha included, like pygame.draw) ---

    pub fn fill_rect(&mut self, p: u32, r: Rect) {
        for y in r.y..r.bottom() {
            self.hline(p, r.x, r.right() - 1, y);
        }
    }

    pub fn rect_outline(&mut self, p: u32, r: Rect) {
        self.hline(p, r.x, r.right() - 1, r.y);
        self.hline(p, r.x, r.right() - 1, r.bottom() - 1);
        for y in r.y..r.bottom() {
            self.set(r.x, y, p);
            self.set(r.right() - 1, y, p);
        }
    }

    /// Columns x0..=x1 of row y.
    fn hline(&mut self, p: u32, x0: i32, x1: i32, y: i32) {
        let (x0, x1) = (x0.max(0), x1.min(self.w - 1));
        if y >= 0 && y < self.h && x0 <= x1 {
            self.px[(y * self.w + x0) as usize..=(y * self.w + x1) as usize].fill(p);
        }
    }

    pub fn line(&mut self, p: u32, a: (i32, i32), b: (i32, i32), width: i32) {
        let ((mut x, mut y), (x2, y2)) = (a, b);
        let (dx, dy) = ((x2 - x).abs(), (y2 - y).abs());
        let (sx, sy) = (if x < x2 { 1 } else { -1 }, if y < y2 { 1 } else { -1 });
        let (lo, hi) = if width > 1 { (width / 2 - (1 - width % 2), width / 2) } else { (0, 0) };
        let mut err = (if dx > dy { dx } else { -dy }) / 2;
        loop {
            if dx <= dy {
                self.hline(p, x - lo, x + hi, y); // steep: thick sideways
            } else {
                for t in -lo..=hi {
                    self.set(x, y + t, p);
                }
            }
            if (x, y) == (x2, y2) {
                break;
            }
            let e = err;
            if e > -dx {
                err -= dy;
                x += sx;
            }
            if e < dy {
                err += dx;
                y += sy;
            }
        }
    }

    pub fn circle(&mut self, p: u32, (cx, cy): (i32, i32), r: i32) {
        let (mut f, mut ddx, mut ddy, mut x, mut y) = (1 - r, 0, -2 * r, 0, r);
        while x < y {
            if f >= 0 {
                y -= 1;
                ddy += 2;
                f += ddy;
            }
            x += 1;
            ddx += 2;
            f += ddx + 1;
            if f >= 0 {
                self.hline(p, cx - x, cx + x - 1, cy + y - 1);
                self.hline(p, cx - x, cx + x - 1, cy - y);
            }
            self.hline(p, cx - y, cx + y - 1, cy + x - 1);
            self.hline(p, cx - y, cx + y - 1, cy - x);
        }
    }

    /// One pixel wide.
    pub fn circle_outline(&mut self, p: u32, (cx, cy): (i32, i32), r: i32) {
        let (mut f, mut ddx, mut ddy, mut x, mut y) = (1 - r, 0, -2 * r, 0, r);
        while x < y {
            if f >= 0 {
                y -= 1;
                ddy += 2;
                f += ddy;
            }
            x += 1;
            ddx += 2;
            f += ddx + 1;
            for (a, b) in [(x, y), (y, x)] {
                for (px, py) in [(a - 1, b - 1), (-a, b - 1), (a - 1, -b), (-a, -b)] {
                    self.set(cx + px, cy + py, p);
                }
            }
        }
    }

    pub fn ellipse(&mut self, p: u32, r: Rect) {
        for (y, x0, x1) in ellipse_spans(r) {
            self.hline(p, x0, x1, y);
        }
    }

    pub fn ellipse_outline(&mut self, p: u32, r: Rect, width: i32) {
        let spans = ellipse_spans(r);
        let inside = |x: i32, y: i32| spans.iter().any(|s| s.0 == y && s.1 <= x && x <= s.2);
        for &(y, x0, x1) in &spans {
            for x in x0..=x1 {
                // on the outline = less than `width` steps from the outside
                if !(inside(x - width, y) && inside(x + width, y) && inside(x, y - width) && inside(x, y + width)) {
                    self.set(x, y, p);
                }
            }
        }
    }

    /// Part of an ellipse's outline, between two angles (radians, anticlockwise from the right).
    pub fn arc(&mut self, p: u32, r: Rect, start: f64, stop: f64, width: i32) {
        let (rx, ry) = (r.w as f64 / 2.0, r.h as f64 / 2.0);
        let (ix, iy) = (rx - width as f64, ry - width as f64);
        for y in r.y..r.bottom() {
            for x in r.x..r.right() {
                let (dx, dy) = ((x - r.x) as f64 + 0.5 - rx, (y - r.y) as f64 + 0.5 - ry);
                let within = |rx: f64, ry: f64| rx > 0.0 && ry > 0.0 && (dx / rx).powi(2) + (dy / ry).powi(2) <= 1.0;
                let a = (-dy).atan2(dx);
                if within(rx, ry) && !within(ix, iy) && (a - start).rem_euclid(TAU) <= stop - start {
                    self.set(x, y, p);
                }
            }
        }
    }

    pub fn polygon(&mut self, p: u32, pts: &[(i32, i32)]) {
        let (y0, y1) = (pts.iter().map(|p| p.1).min().unwrap(), pts.iter().map(|p| p.1).max().unwrap());
        let edges = || (0..pts.len()).map(|i| (pts[(i + pts.len() - 1) % pts.len()], pts[i]));
        for y in y0..=y1 {
            let mut xs: Vec<i32> = edges()
                .filter(|(a, b)| a.1 != b.1)
                .map(|(a, b)| if a.1 < b.1 { (a, b) } else { (b, a) })
                .filter(|(a, b)| (y >= a.1 && y < b.1) || (y == y1 && b.1 == y1))
                .map(|(a, b)| (y - a.1) * (b.0 - a.0) / (b.1 - a.1) + a.0)
                .collect();
            xs.sort();
            for pair in xs.chunks_exact(2) {
                self.hline(p, pair[0], pair[1], y);
            }
        }
        for (a, b) in edges().filter(|(a, b)| a.1 == b.1 && y0 < a.1 && a.1 < y1) {
            self.hline(p, a.0.min(b.0), a.0.max(b.0), a.1);
        }
    }
}

/// Scale a pixel's alpha by `alpha` / 255.
#[inline]
fn fade(p: u32, alpha: u32) -> u32 {
    (p & 0xffffff) | ((p >> 24) * alpha / 255) << 24
}

/// For each output pixel, the input pixels it's made of and their weights.
fn scale_weights(from: i32, to: i32) -> Vec<Vec<(i32, f32)>> {
    (0..to)
        .map(|i| {
            if to >= from {
                let pos = i as f64 * (from - 1) as f64 / to as f64;
                let (a, f) = (pos as i32, pos.fract() as f32);
                return vec![(a, 1.0 - f), ((a + 1).min(from - 1), f)];
            }
            let k = from as f64 / to as f64;
            let (lo, hi) = (i as f64 * k, ((i + 1) as f64 * k).min(from as f64));
            (lo as i32..(hi.ceil() as i32).min(from))
                .map(|s| (s, ((hi.min(s as f64 + 1.0) - lo.max(s as f64)) / k) as f32))
                .collect()
        })
        .collect()
}

/// (row, first column, last column) of a filled ellipse.
fn ellipse_spans(r: Rect) -> Vec<(i32, i32, i32)> {
    let mut rows: Vec<(i32, i32, i32)> = Vec::new();
    if r.w <= 0 || r.h <= 0 {
        return rows;
    }
    let (x0, y0) = (r.x + r.w / 2, r.y + r.h / 2);
    let (ox, oy) = ((r.w + 1) % 2, (r.h + 1) % 2);
    let (w, h) = ((r.w / 2) as i64, (r.h / 2) as i64);
    let (ww, hh) = (w * w, h * h);
    let (mut x, mut y) = (0i64, h);
    let mut widest = std::collections::BTreeMap::new();
    let mut put = |x: i64, y: i64| {
        let e = widest.entry(y).or_insert(x);
        *e = x.max(*e);
    };
    let mut d1 = hh as f64 - (ww * h) as f64 + 0.25 * ww as f64;
    let (mut dx, mut dy) = (0i64, 2 * ww * y);
    while dx < dy {
        put(x, y);
        x += 1;
        dx += 2 * hh;
        if d1 < 0.0 {
            d1 += (dx + hh) as f64;
        } else {
            y -= 1;
            dy -= 2 * ww;
            d1 += (dx - dy + hh) as f64;
        }
    }
    let mut d2 = hh as f64 * (x as f64 + 0.5).powi(2) + (ww * (y - 1) * (y - 1)) as f64 - (ww * hh) as f64;
    while y >= 0 {
        put(x, y);
        y -= 1;
        dy -= 2 * ww;
        if d2 > 0.0 {
            d2 += (ww - dy) as f64;
        } else {
            x += 1;
            dx += 2 * hh;
            d2 += (dx - dy + ww) as f64;
        }
    }
    for (&y, &x) in &widest {
        let (x, y) = (x as i32, y as i32);
        rows.push((y0 - y, x0 - x, x0 + x - ox));
        if y0 + y - oy != y0 - y {
            rows.push((y0 + y - oy, x0 - x, x0 + x - ox));
        }
    }
    rows
}

/// A picture with half, quarter... size copies, so it can be drawn at any size without shimmering.
#[derive(Clone)]
pub struct Mips(pub Vec<Surface>);

impl Mips {
    pub fn new(img: Surface) -> Self {
        let mut levels = vec![img];
        while let Some(last) = levels.last().filter(|l| l.w > 8 && l.h > 8) {
            let next = last.smoothscaled(last.w / 2, last.h / 2);
            levels.push(next);
        }
        Mips(levels)
    }

    /// Size of the full picture.
    pub fn size(&self) -> (f64, f64) {
        (self.0[0].w as f64, self.0[0].h as f64)
    }

    /// The smallest copy that's still at least as big as what's being drawn.
    fn pick(&self, w: f64, h: f64) -> &Surface {
        self.0.iter().rev().find(|s| s.w as f64 >= w * 0.75 && s.h as f64 >= h * 0.75).unwrap_or(&self.0[0])
    }
}
