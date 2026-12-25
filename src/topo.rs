//! Procedural topographic-contour backdrop — the signature visual of the
//! Basalt console first-run screen: faint iso-lines over near-black that glow
//! ember → amber → white toward the bottom-right corner.
//!
//! Generated once at startup into a texture; drawn behind the central panel
//! and full-bleed on the first-run gate.

use egui::{Color32, ColorImage};

fn hash2(ix: i32, iy: i32, seed: u32) -> f32 {
    let mut h = (ix as u32)
        .wrapping_mul(374761393)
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

/// 4-octave value noise in ~[0,1]
fn field(x: f32, y: f32) -> f32 {
    let mut f = 0.0;
    let mut amp = 0.54;
    let mut freq = 1.0;
    for o in 0..4u32 {
        f += amp * vnoise(x * freq, y * freq, 7 + o * 101);
        amp *= 0.5;
        freq *= 2.07;
    }
    f
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |u: u8, v: u8| (u as f32 + (v as f32 - u as f32) * t) as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

pub fn topo_image(w: usize, h: usize) -> ColorImage {
    let bg = Color32::from_rgb(11, 13, 15);
    let dim = Color32::from_rgb(41, 46, 51);
    let ember = Color32::from_rgb(206, 88, 38);
    let amber = Color32::from_rgb(255, 178, 64);
    let white = Color32::from_rgb(240, 238, 230);

    let levels = 13.0f32;
    let aspect = h as f32 / w as f32;
    let mut pixels = Vec::with_capacity(w * h);
    for j in 0..h {
        let y = j as f32 / h as f32;
        for i in 0..w {
            let x = i as f32 / w as f32;
            let f = field(x * 3.4, y * 3.4 * aspect.max(0.55));
            let v = f * levels;
            let d = (v - v.round()).abs();
            let lw = 0.05;
            let mut line = 1.0 - (d / lw).min(1.0);
            line *= line;

            // glow rises toward the bottom-right corner
            let dx = 1.0 - x;
            let dy = 1.0 - y;
            let dist = (dx * dx + dy * dy * 1.35).sqrt();
            let glow = (1.0 - (dist / 0.98).min(1.0)).powf(2.4);

            let line_col = if glow < 0.45 {
                mix(dim, ember, glow / 0.45)
            } else if glow < 0.75 {
                mix(ember, amber, (glow - 0.45) / 0.30)
            } else {
                mix(amber, white, (glow - 0.75) / 0.25)
            };
            let strength = (line * (0.38 + 0.62 * glow)).min(1.0);
            pixels.push(mix(bg, line_col, strength));
        }
    }
    ColorImage {
        size: [w, h],
        pixels,
    }
}
