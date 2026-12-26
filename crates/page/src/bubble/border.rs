//! Draws the living border of the window on one small canvas, and only while it is open.
//! The shapes come from `glass_sound_core::wave`; this puts them on the screen.

use glass_sound_core::wave::{self, Point, Wave};
use glass_sound_web::events::Alarm;
use glass_sound_web::window;
use std::cell::RefCell;
use std::f64::consts::PI;
use wasm_bindgen::prelude::*;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, HtmlElement, Path2d};

/// Room around the window for the waves and their glow, as in `bubble.css`.
const PAD: f64 = 40.0;
const RADIUS: f64 = 26.0;
/// Each colour is drawn three times: a soft outer glow, the wave, and a bright core.
/// (how far out, colour)
const COLORS: [[(f64, &str); 3]; 3] = [
    [(1.5, "rgba(168, 85, 247, .2)"), (1.0, "rgba(172, 94, 247, .85)"), (0.45, "rgba(225, 196, 252, .7)")],
    [(1.5, "rgba(124, 58, 237, .2)"), (1.0, "rgba(131, 68, 238, .85)"), (0.45, "rgba(209, 186, 249, .7)")],
    [(1.5, "rgba(232, 121, 249, .2)"), (1.0, "rgba(233, 128, 249, .85)"), (0.45, "rgba(247, 208, 253, .7)")],
];

#[wasm_bindgen]
extern "C" {
    /// Colours handed over once, instead of as new text for every wave in every frame.
    type Paint;
    #[wasm_bindgen(method, setter, js_name = fillStyle)]
    fn set_fill(this: &Paint, color: &JsValue);
}

pub struct Border {
    state: RefCell<State>,
    next: Alarm,
}

struct State {
    canvas: HtmlCanvasElement,
    halo: HtmlElement,
    ctx: Option<CanvasRenderingContext2d>,
    colors: [[JsValue; 3]; 3],
    size: (f64, f64),
    dpr: f64,
    line: Option<Path2d>,
    points: Vec<Point>,
    waves: Vec<Wave>,
    heights: Vec<f64>,
    open: bool,
    playing: bool,
    /// How lively it is now: 0 calm, 1 with music.
    amp: f64,
    last: f64,
    /// It keeps moving until then while the window fades out.
    closing_until: f64,
    halo_shown: f64,
}

fn clock() -> f64 {
    window().performance().map_or(0.0, |p| p.now())
}
/// Did the user ask their system for less movement?
fn still() -> bool {
    window().match_media("(prefers-reduced-motion: reduce)").ok().flatten().is_some_and(|m| m.matches())
}

impl Border {
    pub fn new(canvas: HtmlCanvasElement, halo: HtmlElement) -> Border {
        let state = State {
            canvas,
            halo,
            ctx: None,
            colors: COLORS.map(|c| c.map(|(_, color)| color.into())),
            size: (0.0, 0.0),
            dpr: 0.0,
            line: None,
            points: Vec::new(),
            waves: Vec::new(),
            heights: Vec::new(),
            open: false,
            playing: false,
            amp: 0.0,
            last: 0.0,
            closing_until: 0.0,
            halo_shown: -1.0,
        };
        Border { state: RefCell::new(state), next: Alarm::on_frame(|now| { super::with(|b| b.border.frame(now)); }) }
    }

    pub fn stop(&self) {
        self.next.clear();
    }
    pub fn set_playing(&self, on: bool) {
        self.state.borrow_mut().playing = on;
        if self.state.borrow().open {
            self.next.next_frame();
        }
    }
    pub fn show(&self, open: bool) {
        let mut s = self.state.borrow_mut();
        s.open = open;
        if !open {
            s.closing_until = clock() + 500.0;
        }
        self.next.next_frame();
    }
    pub fn resize(&self, w: f64, h: f64) {
        let dpr = window().device_pixel_ratio().clamp(1.0, 2.0);
        let mut s = self.state.borrow_mut();
        if s.size == (w, h) && s.dpr == dpr {
            return;
        }
        s.size = (w, h);
        s.dpr = dpr;
        if s.rebuild().is_ok() && s.open {
            self.next.next_frame();
        }
    }

    fn frame(&self, now: f64) {
        let mut s = self.state.borrow_mut();
        let moving = s.open || now < s.closing_until;
        let calm = !s.playing && s.amp < 0.02;
        let still = still();
        // the calm line is fine with some 30 frames a second
        if moving && calm && now - s.last < 32.0 {
            return self.next.next_frame();
        }
        let _ = s.draw(now, still);
        if moving && !still {
            self.next.next_frame();
        }
    }
}

impl State {
    fn rebuild(&mut self) -> Result<(), JsValue> {
        let ((w, h), dpr, r) = (self.size, self.dpr, RADIUS);
        let (cw, ch) = (w + 2.0 * PAD, h + 2.0 * PAD);
        self.canvas.set_width((cw * dpr).round() as u32);
        self.canvas.set_height((ch * dpr).round() as u32);
        self.canvas.style().set_property("width", &format!("{cw}px"))?;
        self.canvas.style().set_property("height", &format!("{ch}px"))?;
        self.ctx = self.canvas.get_context("2d")?.and_then(|c| c.dyn_into().ok());
        self.points = wave::outline(w, h, r, PAD);

        let line = Path2d::new()?;
        let (l, t) = (PAD, PAD);
        for (x, y, a) in [(l + r, t + r, PI), (l + w - r, t + r, 1.5 * PI), (l + w - r, t + h - r, 0.0), (l + r, t + h - r, 0.5 * PI)] {
            line.arc(x, y, r, a, a + PI / 2.0)?;
        }
        line.close_path();
        self.line = Some(line);

        if self.waves.is_empty() {
            let now = clock();
            for color in 0..COLORS.len() {
                for i in 0..3 {
                    let age = color as f64 / 9.0 + f64::from(i) / 3.0;
                    self.waves.push(Wave::new(color, now, age, &mut js_sys::Math::random));
                }
            }
        }
        Ok(())
    }

    fn draw(&mut self, now: f64, still: bool) -> Result<(), JsValue> {
        let (Some(ctx), Some(line)) = (&self.ctx, &self.line) else { return Ok(()) };
        let dt = if self.last > 0.0 { ((now - self.last) / 1000.0).min(0.05) } else { 0.0 };
        self.last = now;
        let t = if still { 0.0 } else { now / 1000.0 };
        let goal = if self.playing { 1.0 } else { 0.0 };
        self.amp += (goal - self.amp) * if still { 1.0 } else { 0.06 };
        let energy = wave::energy(t);

        ctx.set_transform(self.dpr, 0.0, 0.0, self.dpr, 0.0, 0.0)?;
        ctx.clear_rect(0.0, 0.0, self.size.0 + 2.0 * PAD, self.size.1 + 2.0 * PAD);

        if self.amp > 0.01 {
            ctx.set_global_composite_operation("lighter")?; // where colours meet they glow towards white
            for w in &mut self.waves {
                w.step(now, if still { 0.0 } else { dt }, &mut js_sys::Math::random);
                let Some(start) = w.shape(now, self.amp * energy, self.points.len(), &mut self.heights) else { continue };
                let along = |j: usize| self.points[(start + j) % self.points.len()];
                for ((far, _), color) in COLORS[w.color].iter().zip(&self.colors[w.color]) {
                    ctx.begin_path();
                    for (j, h) in self.heights.iter().enumerate() {
                        let (p, h) = (along(j), h * far);
                        ctx.line_to(p.x + p.nx * h, p.y + p.ny * h);
                    }
                    for (j, h) in self.heights.iter().enumerate().rev() {
                        let (p, h) = (along(j), h * far * 0.35); // back along the inside, thinner
                        ctx.line_to(p.x - p.nx * h, p.y - p.ny * h);
                    }
                    ctx.close_path();
                    ctx.unchecked_ref::<Paint>().set_fill(color);
                    ctx.fill();
                }
            }
            ctx.set_global_composite_operation("source-over")?;
        }

        // the thin line itself: all that is left when nothing plays
        let pulse = 0.75 + 0.25 * (t * 1.6).sin();
        for (color, alpha, width) in [("168, 85, 247", 0.25 * pulse, 6.0), ("237, 225, 255", 0.6 + 0.25 * pulse, 1.4)] {
            ctx.set_stroke_style_str(&format!("rgba({color}, {alpha:.3})"));
            ctx.set_line_width(width);
            ctx.stroke_with_path(line);
        }

        // the glow behind the window breathes along
        let halo = ((0.35 + 0.5 * self.amp * energy) * 100.0).round() / 100.0;
        if halo != self.halo_shown {
            self.halo_shown = halo;
            self.halo.style().set_property("opacity", &halo.to_string())?;
        }
        Ok(())
    }
}
