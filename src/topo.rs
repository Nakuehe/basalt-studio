//! Procedural topographic-contour backdrop — the signature visual of the
//! Basalt console: dense, thin iso-lines over near-black; slate-gray over the
//! left half, warming to ember across the right, and packing into a bright
//! amber→white nest at the bottom-right corner.
//!
//! Generated once at startup into a texture; drawn behind the central panel.

use egui::{Color32, ColorImage};

fn hash2(ix: i32, iy: i32, seed: u32) -> f32 {
    let mut h = (ix as u32).wrapping_mul(374761393)
        ^ (iy as u32).wrapping_mul(668265263)
        ^ seed.wrapping_mul(1442695041);
    h ^= h >> 13;
    h = h.wrapping_mul(1274126177);
    h ^= h >> 16;
    h as f32 / u32::MAX as f32
}

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

fn vnoise(x: f32, y: f32, seed: u32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - x.floor();
    let fy = y - y.floor();
    let a = hash2(ix, iy, seed);
    let b = hash2(ix + 1, iy, seed);
    let c = hash2(ix, iy + 1, seed);
    let d = hash2(ix + 1, iy + 1, seed);
    let ux = smooth(fx);
    let uy = smooth(fy);
    a + (b - a) * ux + (c - a) * uy + (a - b - c + d) * ux * uy
}

/// 5-octave value noise in ~[0,1]
fn field(x: f32, y: f32) -> f32 {
    let mut f = 0.0;
    let mut amp = 0.52;
    let mut freq = 1.0;
    for o in 0..5u32 {
        f += amp * vnoise(x * freq, y * freq, 11 + o * 131);
        amp *= 0.5;
        freq *= 2.03;
    }
    f
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |u: u8, v: u8| (u as f32 + (v as f32 - u as f32) * t) as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

fn sstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn topo_image(w: usize, h: usize) -> ColorImage {
    let bg = Color32::from_rgb(10, 12, 14);
    let gray = Color32::from_rgb(38, 43, 48);
    let ember = Color32::from_rgb(186, 82, 38);
    let amber = Color32::from_rgb(226, 158, 66);
    let white = Color32::from_rgb(236, 233, 223);

    let base_levels = 22.0f32;
    let aspect = (h as f32 / w as f32).max(0.55);
    let mut pixels = Vec::with_capacity(w * h);
    for j in 0..h {
        let y = j as f32 / h as f32;
        for i in 0..w {
            let x = i as f32 / w as f32;

            // slate on the left, ember across the right half
            let warmth = sstep(0.42, 0.92, x * 0.80 + y * 0.45);
            // hot nest packed into the bottom-right corner
            let dx = 1.0 - x;
            let dy = 1.0 - y;
            let dcorner = (dx * dx + dy * dy * 1.3).sqrt();
            let hot = 1.0 - sstep(0.10, 0.40, dcorner);

            let f = field(x * 2.6, y * 2.6 * aspect);
            // contours tighten inside the hot nest, like the reference art
            let v = f * base_levels * (1.0 + hot * 1.6);
            let d = (v - v.round()).abs();
            let lw = 0.045;
            let mut line = 1.0 - (d / lw).min(1.0);
            line = line * line * (3.0 - 2.0 * line);

            // The backdrop sits behind real content — keep it quiet enough not to compete.
            let col = mix(
                mix(mix(gray, ember, warmth), amber, hot * 0.8),
                white,
                hot * hot * 0.55,
            );
            let alpha = (0.34 + 0.16 * warmth + 0.28 * hot).min(1.0);
            pixels.push(mix(bg, col, (line * alpha).min(1.0)));
        }
    }
    ColorImage {
        size: [w, h],
        pixels,
    }
}
