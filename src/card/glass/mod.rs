//! Liquid glass: the card refracts the desktop behind it. `Driver` copies the
//! screen behind the card now and then, `gl` bends that copy inside each glass
//! shape, and `frosted` is the painted look when none of that is possible.

pub mod capture;
pub mod gl;

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use eframe::egui::{Color32, CornerRadius, Painter, Pos2, Rect, Stroke};
use windows::Win32::Foundation::HWND;

use crate::config::GlassQuality;

static ON: AtomicBool = AtomicBool::new(false);
static DARK: AtomicBool = AtomicBool::new(true);
static REFRACTION: AtomicU32 = AtomicU32::new(0);
/// Glass shapes added this frame; past `MAX_SHAPES` the rest are painted.
static SHAPES: AtomicU32 = AtomicU32::new(0);
const MAX_SHAPES: u32 = 48;

/// Called once a frame, before anything is drawn.
pub fn begin_frame(dark: bool, refraction: f32) {
    DARK.store(dark, Ordering::Relaxed);
    REFRACTION.store(refraction.to_bits(), Ordering::Relaxed);
    SHAPES.store(0, Ordering::Relaxed);
}

/// A glass surface for an inner element (a panel, chip, button). Returns false
/// when glass is off, the shape is too small or the frame's budget is spent:
/// then the caller paints its usual fill.
pub fn surface(p: &Painter, rect: Rect, radius_pt: f32, fill: Color32, kind: Kind) -> bool {
    if !on() || rect.width() < 8.0 || rect.height() < 8.0 || SHAPES.fetch_add(1, Ordering::Relaxed) >= MAX_SHAPES {
        return false;
    }
    gl::shape(p, rect, radius_pt, fill, look(kind, DARK.load(Ordering::Relaxed), f32::from_bits(REFRACTION.load(Ordering::Relaxed))));
    true
}

/// Whether this frame's glass shapes can really refract (the copy is ready, the shader built).
pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Keeps the desktop copy fresh: on every move or resize (at most every 33 ms),
/// and otherwise every few seconds. While glass is off the card shows up in
/// screenshots again.
#[derive(Default)]
pub struct Driver {
    grab: capture::Grabber,
    excluded: bool,
    failed: bool,
    last: Option<Instant>,
    /// The window's client rect (screen px) at the last copy.
    last_win: Option<[i32; 4]>,
    /// Where the uploaded copy starts on screen, px, and its size.
    cap: Option<[i32; 2]>,
    cap_size: [i32; 2],
    hash: u64,
}

fn sample_hash(px: &[u8]) -> u64 {
    let step = (px.len() / 4 / 64).max(1) * 4;
    px.chunks_exact(4).step_by(step / 4).fold(0xcbf29ce484222325u64, |h, c| (h ^ u32::from_le_bytes([c[0], c[1], c[2], 0]) as u64).wrapping_mul(0x100000001b3))
}

/// A gradient with stripes and discs, for screenshots (`PULSE_GLASS_BACKDROP=test`).
fn test_pattern(w: i32, h: i32) -> Vec<u8> {
    let mut v = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
            let mut c = [30.0 + 200.0 * fx, 90.0 + 80.0 * fy, 255.0 - 200.0 * fx];
            if (x / 24 + y / 24) % 2 == 0 {
                c = c.map(|v| v * 0.8);
            }
            if x % 90 < 6 {
                c = [255.0, 220.0, 60.0];
            }
            let (dx, dy) = (x as f32 - w as f32 * 0.7, y as f32 - h as f32 * 0.4);
            if dx * dx + dy * dy < 1600.0 {
                c = [250.0, 80.0, 90.0];
            }
            v.extend([c[2] as u8, c[1] as u8, c[0] as u8, 255]); // BGRA
        }
    }
    v
}

impl Driver {
    fn release(&mut self, hwnd: HWND) {
        if self.excluded {
            capture::exclude_from_capture(hwnd, false);
            self.excluded = false;
        }
        self.cap = None;
        self.last = None;
        self.last_win = None;
    }

    /// Call every frame. `want`: the glass skin is on. Returns whether glass can refract now.
    pub fn tick(&mut self, hwnd: HWND, want: bool, quality: GlassQuality) -> bool {
        let test = std::env::var("PULSE_GLASS_BACKDROP").as_deref() == Ok("test");
        if !want || self.failed || quality == GlassQuality::Off {
            self.release(hwnd);
            ON.store(false, Ordering::Relaxed);
            return false;
        }
        // Before Windows 10 2004 the flag blacks the window out of its own copy.
        if !test && !self.failed && crate::win::build_number() < 19041 {
            self.failed = true;
        }
        if self.failed {
            ON.store(false, Ordering::Relaxed);
            return false;
        }
        if !self.excluded && !test {
            self.excluded = capture::exclude_from_capture(hwnd, true);
            self.failed = !self.excluded;
            if self.failed {
                ON.store(false, Ordering::Relaxed);
                return false;
            }
        }
        let Some(win) = capture::client_rect(hwnd) else { return on() };
        let interval = if quality == GlassQuality::High { Duration::from_millis(500) } else { Duration::from_secs(5) };
        let since = self.last.map_or(Duration::MAX, |t| t.elapsed());
        let resized = self.last_win.is_none_or(|w| w[2] != win[2] || w[3] != win[3]);
        let moved = self.last_win.is_some_and(|w| w[0] != win[0] || w[1] != win[1]);
        if self.last.is_none() || resized || since >= interval || (moved && since >= Duration::from_millis(33)) {
            self.copy(win, test);
        }
        if let Some(cap) = self.cap {
            gl::shared().set_origin([(win[0] - cap[0]) as f32, (win[1] - cap[1]) as f32], [self.cap_size[0] as f32, self.cap_size[1] as f32]);
        }
        let ready = self.cap.is_some() && !gl::shared().broken();
        ON.store(ready, Ordering::Relaxed);
        ready
    }

    fn copy(&mut self, win: [i32; 4], test: bool) {
        let m = gl::MARGIN;
        let (cx, cy, cw, ch) = (win[0] - m, win[1] - m, win[2] + 2 * m, win[3] + 2 * m);
        self.last = Some(Instant::now());
        self.last_win = Some(win);
        let (bytes, hash) = if test {
            let p = test_pattern(cw, ch);
            let h = sample_hash(&p);
            (Some(p), h)
        } else {
            match self.grab.grab(cx, cy, cw, ch) {
                Some(px) => (Some(px.to_vec()), sample_hash(px)),
                None => (None, 0),
            }
        };
        let Some(bgra) = bytes else {
            self.failed = self.cap.is_none();
            return;
        };
        if self.cap.is_none() || hash != self.hash || self.cap_size != [cw, ch] {
            gl::shared().publish(gl::Frame { w: cw, h: ch, bgra });
            self.hash = hash;
            self.cap = Some([cx, cy]);
            self.cap_size = [cw, ch];
        }
    }
}

/// What a glass shape looks like, from the skin's brightness and the refraction setting (0..1).
pub fn look(kind: Kind, dark: bool, refraction: f32) -> gl::Look {
    let r = refraction.clamp(0.0, 1.0);
    let tint = |dark_a: f32, light_a: f32| if dark { dark_a } else { light_a };
    match kind {
        Kind::Body => gl::Look { bevel_pt: 14.0, refract_pt: 6.0 + 22.0 * r, blur_pt: 7.0, rim: 1.0, tint_amount: tint(0.58, 0.62), dispersion: 0.04 + 0.10 * r, dark },
        Kind::Panel => gl::Look { bevel_pt: 7.0, refract_pt: 3.0 + 10.0 * r, blur_pt: 4.0, rim: 0.75, tint_amount: tint(0.34, 0.52), dispersion: 0.03 + 0.07 * r, dark },
        Kind::Chip => gl::Look { bevel_pt: 4.0, refract_pt: 2.0 + 5.0 * r, blur_pt: 2.0, rim: 0.6, tint_amount: tint(0.3, 0.46), dispersion: 0.02 + 0.04 * r, dark },
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Body,
    Panel,
    Chip,
}

/// The painted stand-in: a tinted fill, a bright top edge and a soft rim.
pub fn frosted(p: &Painter, rect: Rect, radius: f32, fill: Color32, dark: bool) {
    let r = CornerRadius::same(radius.round() as u8);
    p.rect_filled(rect, r, fill);
    let (hi, lo) = if dark { (Color32::from_white_alpha(22), Color32::from_black_alpha(40)) } else { (Color32::from_white_alpha(120), Color32::from_black_alpha(14)) };
    let top = Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.top() + rect.height() * 0.45));
    p.rect_filled(top, CornerRadius { nw: r.nw, ne: r.ne, sw: 0, se: 0 }, hi.gamma_multiply(0.45));
    p.rect_stroke(rect, r, Stroke::new(1.0, lo), eframe::egui::StrokeKind::Inside);
    p.line_segment([Pos2::new(rect.left() + radius, rect.top() + 0.5), Pos2::new(rect.right() - radius, rect.top() + 0.5)], Stroke::new(1.0, hi));
}

/// The card's body: an opaque base (so a failed shader never leaves it black), glass over it.
pub fn body(p: &Painter, rect: Rect, fill: Color32, dark: bool, refraction: f32) {
    p.rect_filled(rect, CornerRadius::ZERO, fill);
    if on() {
        gl::shape(p, rect, 8.0, fill, look(Kind::Body, dark, refraction));
    } else {
        frosted(p, rect, 8.0, fill, dark);
    }
}
