//! The living border of the window. A thin line runs along its edge; while something plays,
//! soft coloured waves swell out of it, slide along and fade away again.

use std::f64::consts::PI;

/// Pixels between the points along the edge. The curves are gentle: closer points would look
/// the same (a tenth of a pixel at most) and only cost more.
const STEP: f64 = 5.0;
/// The most points on each side of a wave's middle.
const MAX_HALF: usize = 120;

/// A point on the edge, and the direction straight out from there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
    pub nx: f64,
    pub ny: f64,
}

/// Points along a rounded rectangle, clockwise from its top left, moved in by `pad`.
pub fn outline(w: f64, h: f64, r: f64, pad: f64) -> Vec<Point> {
    let (top, side, arc) = (w - 2.0 * r, h - 2.0 * r, PI * r / 2.0);
    let around = 2.0 * (top + side) + 4.0 * arc;
    let n = (around / STEP).round() as usize;
    let edge = |x, y, nx, ny| Point { x, y, nx, ny };
    let corner = |cx: f64, cy: f64, a: f64| edge(cx + r * a.cos(), cy + r * a.sin(), a.cos(), a.sin());
    (0..n)
        .map(|i| {
            let mut d = (i as f64 + 0.5) * around / n as f64;
            let mut part = 0;
            let lengths = [top, arc, side, arc, top, arc, side, arc];
            while part < 7 && d > lengths[part] {
                d -= lengths[part];
                part += 1;
            }
            let turn = d / r;
            let p = match part {
                0 => edge(r + d, 0.0, 0.0, -1.0),
                1 => corner(w - r, r, turn - PI / 2.0),
                2 => edge(w, r + d, 1.0, 0.0),
                3 => corner(w - r, h - r, turn),
                4 => edge(w - r - d, h, 0.0, 1.0),
                5 => corner(r, h - r, turn + PI / 2.0),
                6 => edge(0.0, h - r - d, -1.0, 0.0),
                _ => corner(r, r, turn + PI),
            };
            Point { x: p.x + pad, y: p.y + pad, ..p }
        })
        .collect()
}

/// One coloured wave, from its birth somewhere on the edge until it has faded.
#[derive(Clone, Debug)]
pub struct Wave {
    /// Which colour it has.
    pub color: usize,
    /// Its middle, 0 to 1 along the edge, and how fast that slides.
    at: f64,
    drift: f64,
    /// Points on each side of the middle.
    half: usize,
    /// How many humps, and how they travel.
    humps: f64,
    phase: f64,
    spin: f64,
    height: f64,
    born: f64,
    /// Seconds it lives.
    life: f64,
}

impl Wave {
    /// A new wave at `now` (milliseconds) that has already lived `age` (0 to 1) of its life.
    /// `random` gives numbers from 0 to 1.
    pub fn new(color: usize, now: f64, age: f64, random: &mut dyn FnMut() -> f64) -> Wave {
        let life = 1.8 + random() * 2.4;
        let width = 180.0 + random() * 160.0;
        Wave {
            color,
            at: random(),
            drift: (random() - 0.5) * 0.04,
            half: ((width / STEP / 2.0).round() as usize).min(MAX_HALF),
            humps: 1.3 + random() * 1.5,
            phase: random() * PI,
            spin: (if random() < 0.5 { -1.0 } else { 1.0 }) * (1.2 + random() * 2.2),
            height: 0.6 + random() * 0.4,
            born: now - age * life * 1000.0,
            life,
        }
    }

    /// Moves on by `dt` seconds. A wave that has faded starts again somewhere else.
    pub fn step(&mut self, now: f64, dt: f64, random: &mut dyn FnMut() -> f64) {
        if self.age(now) >= 1.0 {
            *self = Wave::new(self.color, now, 0.0, random);
        }
        self.at = (self.at + self.drift * dt).rem_euclid(1.0);
        self.phase += self.spin * dt;
    }

    fn age(&self, now: f64) -> f64 {
        (now - self.born) / 1000.0 / self.life
    }

    /// Fills `heights` with how far the wave reaches out at each of its points, and returns the
    /// first point's place on an edge of `n` points. None while it is too small to see.
    pub fn shape(&self, now: f64, strength: f64, n: usize, heights: &mut Vec<f64>) -> Option<usize> {
        let tall = 24.0 * strength * self.height * (PI * self.age(now)).sin(); // swells in, fades out
        if tall < 0.3 || n == 0 {
            return None;
        }
        let last = (self.half * 2) as f64;
        heights.clear();
        heights.extend((0..=self.half * 2).map(|j| {
            let u = j as f64 / last * 2.0 - 1.0; // -1 to 1 across the wave
            let ends = (1.0 - u * u).powi(2); // soft, rounded ends
            let hump = (self.humps * PI * (u + 1.0) / 2.0 + self.phase).sin();
            tall * ends * hump * hump
        }));
        let start = (self.at * n as f64).round() as i64 - self.half as i64;
        Some(start.rem_euclid(n as i64) as usize)
    }
}

/// How lively the music feels at `t` seconds: a slow, uneven breathing around 0.7.
pub fn energy(t: f64) -> f64 {
    0.7 + 0.18 * (t * 2.3).sin() + 0.12 * (t * 5.3 + 1.3).sin()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dice() -> impl FnMut() -> f64 {
        let mut n = 7u64;
        move || {
            n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (n >> 33) as f64 / (1u64 << 31) as f64
        }
    }

    #[test]
    fn the_outline_follows_the_edge_all_the_way_round() {
        let points = outline(392.0, 660.0, 26.0, 40.0);
        let gap = |a: &Point, b: &Point| (a.x - b.x).hypot(a.y - b.y);
        for (i, p) in points.iter().enumerate() {
            let next = &points[(i + 1) % points.len()];
            assert!((STEP - 1.0..STEP + 0.2).contains(&gap(p, next)), "gap {} at {i}", gap(p, next));
            assert!((p.nx.hypot(p.ny) - 1.0).abs() < 1e-9, "a direction is one long");
            assert!((40.0..=432.0).contains(&p.x) && (40.0..=700.0).contains(&p.y));
            // straight out means away from the middle
            assert!((p.x - 236.0) * p.nx + (p.y - 370.0) * p.ny > 0.0);
        }
    }

    #[test]
    fn a_wave_swells_fades_and_is_born_again() {
        let mut random = dice();
        let mut wave = Wave::new(0, 0.0, 0.0, &mut random);
        let mut heights = Vec::new();
        let life = wave.life * 1000.0;
        assert!(wave.shape(0.0, 1.0, 700, &mut heights).is_none(), "nothing at birth");
        let start = wave.shape(life / 2.0, 1.0, 700, &mut heights).expect("tall in the middle of its life");
        assert!(start < 700);
        assert_eq!(heights.len(), wave.half * 2 + 1);
        assert!(heights.iter().all(|h| (0.0..=24.0).contains(h)));
        assert!(heights[0] == 0.0 && *heights.last().unwrap() == 0.0, "soft ends");
        assert!(wave.shape(life / 2.0, 0.0, 700, &mut heights).is_none(), "calm without music");
        wave.step(life + 1.0, 0.016, &mut random);
        assert!(wave.age(life + 1.0) < 0.01, "a new life");
    }

    #[test]
    fn waves_stay_on_the_edge() {
        let (mut random, mut heights) = (dice(), Vec::new());
        for color in 0..200 {
            let mut wave = Wave::new(color, 0.0, 0.5, &mut random);
            wave.step(0.0, 0.05, &mut random);
            if let Some(start) = wave.shape(0.0, 1.0, 300, &mut heights) {
                assert!(start < 300 && heights.len() <= 2 * MAX_HALF + 1);
            }
        }
    }
}
