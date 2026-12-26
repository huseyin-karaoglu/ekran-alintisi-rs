//! Görüntüden pencere sınırı kestirimi (Wayland'de pencere listesi API'si yok).
//!
//! Python sürümündeki `app/detect.py` ile aynı yöntem:
//! - `content_bbox`: seçimin içindeki boş kenar boşluklarını kırpar ("Mükemmel ekran görüntüsü").
//! - `Detector`: 1/4 ölçekte bulanıklaştırılmış görüntüde işaret tutarlı basamak kenarlarını arar,
//!   ekran kenarlarını sanal çizgi sayar, imlecin üstündeki adayları içten dışa sıralar.

use crate::gnome::WindowInfo;
use image::RgbaImage;

const SCALE: i32 = 4;

fn luminance(p: &[u8; 4]) -> f32 {
    p[0] as f32 * 0.299 + p[1] as f32 * 0.587 + p[2] as f32 * 0.114
}

/// `rect=(x,y,w,h)` içindeki içeriği saran en küçük kutuya daraltır.
pub fn content_bbox(img: &RgbaImage, rect: [i32; 4]) -> [i32; 4] {
    let (x, y, w, h) = (rect[0], rect[1], rect[2], rect[3]);
    let (iw, ih) = (img.width() as i32, img.height() as i32);
    let (x0, y0) = (x.max(0), y.max(0));
    let (x1, y1) = ((x + w).min(iw), (y + h).min(ih));
    if x1 - x0 < 8 || y1 - y0 < 8 {
        return rect;
    }
    let (sw, sh) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let mut g = vec![0f32; sw * sh];
    for yy in 0..sh {
        for xx in 0..sw {
            let px = img.get_pixel((x0 as usize + xx) as u32, (y0 as usize + yy) as u32).0;
            g[yy * sw + xx] = luminance(&px);
        }
    }
    let thr = 16.0f32;
    let mut row_hits = vec![0i32; sh];
    let mut col_hits = vec![0i32; sw];
    for yy in 0..sh {
        for xx in 0..sw {
            let c = g[yy * sw + xx];
            let ex = xx + 1 < sw && (g[yy * sw + xx + 1] - c).abs() > thr;
            let ey = yy + 1 < sh && (g[(yy + 1) * sw + xx] - c).abs() > thr;
            if ex || ey {
                row_hits[yy] += 1;
                col_hits[xx] += 1;
            }
        }
    }
    let rmin = 3.max((sw as f32 * 0.004) as i32);
    let cmin = 3.max((sh as f32 * 0.004) as i32);
    let rows: Vec<usize> = (0..sh).filter(|y| row_hits[*y] > rmin).collect();
    let cols: Vec<usize> = (0..sw).filter(|x| col_hits[*x] > cmin).collect();
    if rows.is_empty() || cols.is_empty() {
        return rect;
    }
    let (t, b) = (rows[0] as i32, rows[rows.len() - 1] as i32 + 1);
    let (l, r) = (cols[0] as i32, cols[cols.len() - 1] as i32 + 1);
    let pad = 6;
    let (nw, nh) = (r - l + 2 * pad, b - t + 2 * pad);
    if (nw * nh) as f32 <= 0.05 * (w * h) as f32 || nw < 8 || nh < 8 {
        return rect;
    }
    let nx0 = x.max(x0 + l - pad);
    let ny0 = y.max(y0 + t - pad);
    let nx1 = (x + w).min(x0 + r + pad);
    let ny1 = (y + h).min(y0 + b + pad);
    [nx0, ny0, (nx1 - nx0).max(1), (ny1 - ny0).max(1)]
}

fn blur3(v: &mut [f32], w: usize, h: usize) {
    // yatay sonra dikey: [1,2,1]/4 (kenarlarda kopyalama)
    let mut tmp = vec![0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let l = v[y * w + x.saturating_sub(1)];
            let c = v[y * w + x];
            let r = v[y * w + (x + 1).min(w - 1)];
            tmp[y * w + x] = (l + 2.0 * c + r) / 4.0;
        }
    }
    for y in 0..h {
        for x in 0..w {
            let u = tmp[y.saturating_sub(1) * w + x];
            let c = tmp[y * w + x];
            let d = tmp[(y + 1).min(h - 1) * w + x];
            v[y * w + x] = (u + 2.0 * c + d) / 4.0;
        }
    }
}

struct Prefix {
    w: usize,
    h: usize,
    p: Vec<i32>,
}

impl Prefix {
    fn build(src: &[bool], w: usize, h: usize) -> Self {
        let mut p = vec![0i32; (w + 1) * (h + 1)];
        for y in 0..h {
            let mut row = 0i32;
            for x in 0..w {
                row += src[y * w + x] as i32;
                p[(y + 1) * (w + 1) + x + 1] = p[y * (w + 1) + x + 1] + row;
            }
        }
        Self { w, h, p }
    }
    fn rect(&self, x0: i32, y0: i32, x1: i32, y1: i32) -> i32 {
        let (x0, y0) = (x0.clamp(0, self.w as i32), y0.clamp(0, self.h as i32));
        let (x1, y1) = (x1.clamp(0, self.w as i32), y1.clamp(0, self.h as i32));
        if x1 <= x0 || y1 <= y0 {
            return 0;
        }
        let (x0, y0, x1, y1) = (x0 as usize, y0 as usize, x1 as usize, y1 as usize);
        let s = self.w + 1;
        self.p[y1 * s + x1] - self.p[y0 * s + x1] - self.p[y1 * s + x0] + self.p[y0 * s + x0]
    }
}

pub struct Detector {
    w: usize,
    h: usize,
    big_w: i32,
    big_h: i32,
    ivp: Prefix,
    ivn: Prefix,
    ihp: Prefix,
    ihn: Prefix,
    cols: Vec<i32>,
    rows: Vec<i32>,
    // tam çözünürlük kenar gradyanları
    gx: Vec<f32>, // (W-1) x H
    gy: Vec<f32>, // W x (H-1)
    fw: i32,
    fh: i32,
    min_side: i32,
    thr: f32,
    cov: f32,
    x11: Vec<WindowInfo>,
}

impl Detector {
    pub fn new(img: &RgbaImage, x11: Vec<WindowInfo>) -> Self {
        let (fw, fh) = (img.width() as i32, img.height() as i32);
        let (w, h) = ((fw / SCALE).max(2) as usize, (fh / SCALE).max(2) as usize);
        let mut small = vec![0f32; w * h];
        for sy in 0..h {
            for sx in 0..w {
                let mut acc = 0f32;
                for dy in 0..SCALE {
                    for dx in 0..SCALE {
                        let px = sx as i32 * SCALE + dx;
                        let py = sy as i32 * SCALE + dy;
                        let pr = img.get_pixel(px as u32, py as u32).0;
                        acc += (pr[0] as f32 + pr[1] as f32 + pr[2] as f32) / 3.0;
                    }
                }
                small[sy * w + sx] = acc / (SCALE * SCALE) as f32;
            }
        }
        blur3(&mut small, w, h);
        let mut dv = vec![0f32; w * h];
        let mut dh = vec![0f32; w * h];
        for y in 0..h {
            for x in 4..w {
                dv[y * w + x] = small[y * w + x] - small[y * w + x - 4];
            }
        }
        for y in 4..h {
            for x in 0..w {
                dh[y * w + x] = small[y * w + x] - small[(y - 4) * w + x];
            }
        }
        let thr = 5.0f32;
        let cov = 0.5f32;
        let min_side = 24usize; // 96 / 4
        let mp: Vec<bool> = dv.iter().map(|v| *v > thr).collect();
        let mn: Vec<bool> = dv.iter().map(|v| *v < -thr).collect();
        let hp: Vec<bool> = dh.iter().map(|v| *v > thr).collect();
        let hn: Vec<bool> = dh.iter().map(|v| *v < -thr).collect();
        let ivp = Prefix::build(&mp, w, h);
        let ivn = Prefix::build(&mn, w, h);
        let ihp = Prefix::build(&hp, w, h);
        let ihn = Prefix::build(&hn, w, h);

        let mut det = Self {
            w,
            h,
            big_w: fw,
            big_h: fh,
            ivp,
            ivn,
            ihp,
            ihn,
            cols: vec![],
            rows: vec![],
            gx: vec![],
            gy: vec![],
            fw,
            fh,
            min_side: min_side as i32,
            thr,
            cov,
            x11,
        };
        // uzun çizgiler
        let lmin_v = (h as f32 * 0.18).max(min_side as f32) as i32;
        let lmin_h = (w as f32 * 0.18).max(min_side as f32) as i32;
        let mut cvals: Vec<i32> = vec![];
        for x in 2..w.saturating_sub(2) {
            let n = det.vcount(x as i32);
            if n >= lmin_v {
                cvals.push(x as i32);
            }
        }
        let mut rvals: Vec<i32> = vec![];
        for y in 2..h.saturating_sub(2) {
            let n = det.hcount(y as i32);
            if n >= lmin_h {
                rvals.push(y as i32);
            }
        }
        det.cols = vec![0, w as i32 - 1];
        det.cols.extend(cluster(&cvals));
        det.rows = vec![0, h as i32 - 1];
        det.rows.extend(cluster(&rvals));

        // tam çözünürlük gri ton ve gradyanlar
        let mut gray = vec![0f32; (fw as usize) * (fh as usize)];
        for y in 0..fh as usize {
            for x in 0..fw as usize {
                let pr = img.get_pixel(x as u32, y as u32).0;
                gray[y * fw as usize + x] = (pr[0] as f32 + pr[1] as f32 + pr[2] as f32) / 3.0;
            }
        }
        let mut gx = vec![0f32; (fw as usize).saturating_sub(1) * fh as usize];
        for y in 0..fh as usize {
            for x in 0..(fw as usize).saturating_sub(1) {
                gx[y * (fw as usize - 1) + x] = (gray[y * fw as usize + x + 1] - gray[y * fw as usize + x]).abs();
            }
        }
        let mut gy = vec![0f32; fw as usize * (fh as usize).saturating_sub(1)];
        for y in 0..(fh as usize).saturating_sub(1) {
            for x in 0..fw as usize {
                gy[y * fw as usize + x] = (gray[(y + 1) * fw as usize + x] - gray[y * fw as usize + x]).abs();
            }
        }
        det.gx = gx;
        det.gy = gy;
        det
    }

    fn vcount(&self, x: i32) -> i32 {
        self.ivp.rect(x, 0, x + 1, self.h as i32).max(self.ivn.rect(x, 0, x + 1, self.h as i32))
    }

    fn hcount(&self, y: i32) -> i32 {
        self.ihp.rect(0, y, self.w as i32, y + 1).max(self.ihn.rect(0, y, self.w as i32, y + 1))
    }

    fn vcov(&self, x: i32, y0: i32, y1: i32) -> f32 {
        if x == 0 || x == self.w as i32 - 1 {
            return 1.0;
        }
        let n = y1 - y0;
        if n <= 0 {
            return 0.0;
        }
        self.ivp.rect(x, y0, x + 1, y1).max(self.ivn.rect(x, y0, x + 1, y1)) as f32 / n as f32
    }

    fn hcov(&self, y: i32, x0: i32, x1: i32) -> f32 {
        if y == 0 || y == self.h as i32 - 1 {
            return 1.0;
        }
        let n = x1 - x0;
        if n <= 0 {
            return 0.0;
        }
        self.ihp.rect(x0, y, x1, y + 1).max(self.ihn.rect(x0, y, x1, y + 1)) as f32 / n as f32
    }

    /// İmleci içeren dikdörtgenler (tam görüntü koordinatı); en içteki önce.
    pub fn candidates(&self, x: i32, y: i32) -> Vec<[i32; 4]> {
        let cx = (x.max(0) / SCALE) as i32;
        let cy = (y.max(0) / SCALE) as i32;
        let left: Vec<i32> = {
            let mut v: Vec<i32> = self.cols.iter().cloned().filter(|c| *c <= cx).collect();
            v.sort();
            let start = v.len().saturating_sub(14);
            let mut out: Vec<i32> = v[start..].to_vec();
            if !out.contains(&0) {
                out.insert(0, 0);
            }
            out
        };
        let right: Vec<i32> = {
            let mut v: Vec<i32> = self.cols.iter().cloned().filter(|c| *c > cx).collect();
            v.sort();
            v.truncate(14);
            if !v.contains(&(self.w as i32 - 1)) {
                v.push(self.w as i32 - 1);
            }
            v
        };
        let top: Vec<i32> = {
            let mut v: Vec<i32> = self.rows.iter().cloned().filter(|c| *c <= cy).collect();
            v.sort();
            let start = v.len().saturating_sub(14);
            let mut out: Vec<i32> = v[start..].to_vec();
            if !out.contains(&0) {
                out.insert(0, 0);
            }
            out
        };
        let bottom: Vec<i32> = {
            let mut v: Vec<i32> = self.rows.iter().cloned().filter(|c| *c > cy).collect();
            v.sort();
            v.truncate(14);
            if !v.contains(&(self.h as i32 - 1)) {
                v.push(self.h as i32 - 1);
            }
            v
        };
        use std::collections::BTreeSet;
        let mut found: BTreeSet<[i32; 4]> = BTreeSet::new();
        for t in top.iter().rev() {
            for b in bottom.iter() {
                if b - t < self.min_side {
                    continue;
                }
                let l = left.iter().rev().find(|c| self.vcov(**c, *t, *b) >= self.cov).copied();
                let r = right.iter().find(|c| self.vcov(**c, *t, *b) >= self.cov).copied();
                let (Some(l), Some(r)) = (l, r) else { continue };
                if r - l < self.min_side {
                    continue;
                }
                if self.hcov(*t, l, r) < self.cov || self.hcov(*b, l, r) < self.cov {
                    continue;
                }
                found.insert([l * SCALE, t * SCALE, (r - l) * SCALE, (b - t) * SCALE]);
            }
        }
        // en dıştaki tutarlı çerçeve (gerçek çizgilerden)
        let lc: Vec<i32> = self.cols.iter().cloned().filter(|c| *c > 0 && *c < self.w as i32 - 1).collect();
        let lr: Vec<i32> = self.rows.iter().cloned().filter(|r| *r > 0 && *r < self.h as i32 - 1).collect();
        let mut outer: Option<[i32; 4]> = None;
        'o: for l in lc.iter() {
            for r in lc.iter().rev() {
                if r - l < self.min_side {
                    continue;
                }
                for t in lr.iter() {
                    if self.vcov(*l, *t, self.h as i32 - 1) < 0.0 {
                        continue;
                    }
                    for b in lr.iter().rev() {
                        if b - t < self.min_side {
                            continue;
                        }
                        if self.vcov(*l, *t, *b) >= self.cov
                            && self.vcov(*r, *t, *b) >= self.cov
                            && self.hcov(*t, *l, *r) >= self.cov
                            && self.hcov(*b, *l, *r) >= self.cov
                        {
                            outer = Some([l * SCALE, t * SCALE, (r - l) * SCALE, (b - t) * SCALE]);
                            break 'o;
                        }
                    }
                }
            }
        }
        if let Some(o) = outer {
            found.insert(o);
        }
        // 1) XWayland pencereleri (gerçek geometri): imlecin üstündekiler yalnız aday olur
        let mut x11_rects: Vec<[i32; 4]> = vec![];
        for it in &self.x11 {
            let rx = it.x.max(0);
            let ry = it.y.max(0);
            let rw = it.w.min(self.big_w - rx);
            let rh = it.h.min(self.big_h - ry);
            if rw < 64 || rh < 64 {
                continue;
            }
            if rx <= x && x < rx + rw && ry <= y && y < ry + rh {
                x11_rects.push([rx, ry, rw, rh]);
            }
        }
        if !x11_rects.is_empty() {
            let mut uniq: Vec<[i32; 4]> = vec![];
            for rc in x11_rects {
                if uniq.iter().any(|o| (rc[0] - o[0]).abs() <= 6 && (rc[1] - o[1]).abs() <= 6 && (rc[2] - o[2]).abs() <= 6 && (rc[3] - o[3]).abs() <= 6) {
                    continue;
                }
                uniq.push(rc);
            }
            return uniq;
        }
        // 2) görüntüden kestirim
        let screen = (self.big_w * self.big_h) as f32;
        let mut scored: Vec<(i32, i64, [i32; 4])> = vec![];
        for rc in found.iter() {
            let cl = rc[0] / SCALE;
            let ct = rc[1] / SCALE;
            let cw = rc[2] / SCALE;
            let ch = rc[3] / SCALE;
            let (cr, cb) = (cl + cw, ct + ch);
            let mut real = 0;
            if cl > 1 {
                real += 1;
            }
            if ct > 1 {
                real += 1;
            }
            if cr < self.w as i32 - 2 {
                real += 1;
            }
            if cb < self.h as i32 - 2 {
                real += 1;
            }
            scored.push((-real, -(rc[2] as i64 * rc[3] as i64), *rc));
        }
        scored.sort_by_key(|k| (k.0, k.1));
        let mut cand: Vec<(i32, [i32; 4])> = vec![];
        for (neg_real, _a, rc) in scored {
            let real = -neg_real;
            if real < 3 {
                continue;
            }
            let rc = self.refine(rc);
            if rc[2] < 160 || rc[3] < 110 {
                continue;
            }
            if (rc[2] * rc[3]) as f32 <= screen * 0.05 {
                continue;
            }
            if !cand.iter().any(|(_, o)| (rc[0] - o[0]).abs() <= 8 && (rc[1] - o[1]).abs() <= 8 && (rc[2] - o[2]).abs() <= 8 && (rc[3] - o[3]).abs() <= 8) {
                cand.push((real, rc));
            }
        }
        let inside = |a: [i32; 4], b: [i32; 4]| -> f32 {
            let ix = (a[0] + a[2]).min(b[0] + b[2]) - a[0].max(b[0]);
            let iy = (a[1] + a[3]).min(b[1] + b[3]) - a[1].max(b[1]);
            if ix <= 0 || iy <= 0 || a[2] <= 0 || a[3] <= 0 {
                return 0.0;
            }
            (ix * iy) as f32 / (a[2] * a[3]) as f32
        };
        let mut kept: Vec<(i32, [i32; 4])> = cand
            .iter()
            .filter(|(real, rc)| {
                !cand.iter().any(|(orl, o)| {
                    o != rc && *orl >= *real && (o[2] * o[3]) as f32 > (rc[2] * rc[3]) as f32 * 1.15 && inside(*rc, *o) >= 0.88
                })
            })
            .cloned()
            .collect();
        if let Some(o) = outer {
            // Dış çerçeve (tutarlı kenarlardan bulunan en dıştaki kutu) gerçek pencere sınırıdır;
            // içindeki satır/panel adayları (ör. başlık çubuğu) gürültüdür → yalnız dış çerçeveyi tut.
            kept.retain(|(_, rc)| inside(*rc, o) >= 0.88);
            kept.sort_by_key(|(real, rc)| {
                let is_outer = (rc[0] - o[0]).abs() <= 8 && (rc[1] - o[1]).abs() <= 8 && (rc[2] - o[2]).abs() <= 8 && (rc[3] - o[3]).abs() <= 8;
                (if is_outer { 0 } else { 1 }, -*real, -(rc[2] as i64 * rc[3] as i64))
            });
            return kept.into_iter().take(8).map(|(_, rc)| rc).collect();
        }
        kept.sort_by_key(|(real, rc)| (-*real, -(rc[2] as i64 * rc[3] as i64)));
        kept.into_iter().take(8).map(|(_, rc)| rc).collect()
    }

    pub fn detect(&self, x: i32, y: i32, level: usize) -> Option<[i32; 4]> {
        let c = self.candidates(x, y);
        if c.is_empty() {
            None
        } else {
            Some(c[level.min(c.len() - 1)])
        }
    }

    /// Kaba (1/4 ölçek) dikdörtgenin kenarlarını tam çözünürlükteki en güçlü çizgiye oturt.
    fn refine(&self, rect: [i32; 4]) -> [i32; 4] {
        let (x, y, w, h) = (rect[0], rect[1], rect[2], rect[3]);
        let (fw, fh) = (self.fw, self.fh);
        let (x1, y1) = (x + w, y + h);
        let r = (SCALE * 2).max(4);
        let (ys0, ys1) = ((y + 6).max(0), (y1 - 6).min(fh - 1));
        let (xs0, xs1) = ((x + 6).max(0), (x1 - 6).min(fw - 1));
        let edge_x = |guess: i32| -> i32 {
            let lo = (guess - r).max(1);
            let hi = (guess + r).min(fw - 1);
            if hi <= lo || ys1 <= ys0 {
                return guess;
            }
            let mut best = (lo, -1.0f32);
            for gx in lo..hi {
                let mut acc = 0f32;
                let mut n = 0f32;
                for yy in ys0..ys1 {
                    let idx = (yy as usize) * ((fw - 1) as usize) + (gx - 1) as usize;
                    if let Some(v) = self.gx.get(idx) {
                        acc += *v;
                        n += 1.0;
                    }
                }
                let m = if n > 0.0 { acc / n } else { 0.0 };
                if m > best.1 {
                    best = (gx, m);
                }
            }
            best.0
        };
        let edge_y = |guess: i32| -> i32 {
            let lo = (guess - r).max(1);
            let hi = (guess + r).min(fh - 1);
            if hi <= lo || xs1 <= xs0 {
                return guess;
            }
            let mut best = (lo, -1.0f32);
            for gy in lo..hi {
                let mut acc = 0f32;
                let mut n = 0f32;
                for xx in xs0..xs1 {
                    let idx = (gy - 1) as usize * fw as usize + xx as usize;
                    if let Some(v) = self.gy.get(idx) {
                        acc += *v;
                        n += 1.0;
                    }
                }
                let m = if n > 0.0 { acc / n } else { 0.0 };
                if m > best.1 {
                    best = (gy, m);
                }
            }
            best.0
        };
        let (nx, nx1) = (edge_x(x), edge_x(x1));
        let (ny, ny1) = (edge_y(y), edge_y(y1));
        if nx1 - nx < 48 || ny1 - ny < 48 {
            return rect;
        }
        [nx, ny, nx1 - nx, ny1 - ny]
    }
}

fn cluster(vals: &[i32]) -> Vec<i32> {
    let mut groups: Vec<Vec<i32>> = vec![];
    for v in vals {
        if let Some(last) = groups.last_mut() {
            if v - *last.last().unwrap() <= 1 {
                last.push(*v);
                continue;
            }
        }
        groups.push(vec![*v]);
    }
    groups
        .iter()
        .map(|g| (g.iter().sum::<i32>() as f32 / g.len() as f32).round() as i32)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_bbox_trims_uniform_border() {
        // 200x160 koyu zemin; ortada 120x90 parlak desenli pencere
        let mut im = RgbaImage::from_pixel(200, 160, image::Rgba([10, 10, 10, 255]));
        for y in 30..130 {
            for x in 40..170 {
                let v = if (x + y) % 7 == 0 { 240 } else { 200 };
                im.put_pixel(x, y, image::Rgba([v, v, v, 255]));
            }
        }
        let b = content_bbox(&im, [0, 0, 200, 160]);
        assert!(b[0] >= 30 && b[0] <= 40, "x0={}", b[0]);
        assert!(b[1] <= 30, "y0={}", b[1]);
        assert!(b[2] < 160 && b[3] < 130, "{b:?}");
    }

    #[test]
    fn detector_finds_window_from_edges() {
        // masaüstü: koyu; ortada açık renkli "pencere", içinde farklı bölgeler
        let mut im = RgbaImage::from_pixel(1280, 720, image::Rgba([30, 30, 34, 255]));
        for y in 100..620 {
            for x in 200..1080 {
                im.put_pixel(x, y, image::Rgba([225, 225, 228, 255]));
            }
        }
        // iç panel (pencere sanılmamalı)
        for y in 110..160 {
            for x in 210..1070 {
                im.put_pixel(x, y, image::Rgba([60, 60, 70, 255]));
            }
        }
        let det = Detector::new(&im, vec![]);
        let c = det.candidates(600, 400);
        assert!(!c.is_empty(), "aday yok");
        let r = c[0];
        assert!((r[0] - 200).abs() <= 12 && (r[1] - 100).abs() <= 12, "{c:?}");
        assert!((r[2] - 880).abs() <= 24 && (r[3] - 520).abs() <= 24, "{c:?}");
    }
}
