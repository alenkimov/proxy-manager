//! Minimalist geometric "Prism Switch" icon renderer (4x4 supersampled RGBA)
//! Used for the Windows system tray icon (transparent background + optional subtle status dot)
//! so the tray, .exe icon, favicon, and sidebar SVG share one cohesive visual identity.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayBadge {
    None,
    Warning,
    Critical,
}

/// Renders a crisp 4x4 antialiased RGBA bitmap of the minimalist Prism Switch icon.
/// - `with_tile`: if true, draws a subtle dark squircle tile behind the prism (great for .ico / high contrast).
///   For the Windows tray we use `with_tile = true` with a crisp transparent outside so it looks razor-sharp
///   on BOTH dark and light Windows taskbars!
pub fn render_prism_rgba(size: u32, with_tile: bool, badge: TrayBadge) -> Vec<u8> {
    let mut out = vec![0u8; (size * size * 4) as usize];
    let samples = 4u32;
    let inv_s = 1.0 / (samples as f32);
    let inv_n = 1.0 / ((samples * samples) as f32);

    for py in 0..size {
        for px in 0..size {
            let mut acc_r = 0.0f32;
            let mut acc_g = 0.0f32;
            let mut acc_b = 0.0f32;
            let mut acc_a = 0.0f32;

            for sy in 0..samples {
                for sx in 0..samples {
                    // Normalize sample coordinates to 0..64 viewBox matching favicon.svg
                    let x = ((px as f32) + ((sx as f32) + 0.5) * inv_s) * (64.0 / (size as f32));
                    let y = ((py as f32) + ((sy as f32) + 0.5) * inv_s) * (64.0 / (size as f32));

                    let (r, g, b, a) = sample_prism(x, y, with_tile, badge);
                    // Premultiplied alpha accumulation for clean anti-aliasing
                    acc_r += r * a;
                    acc_g += g * a;
                    acc_b += b * a;
                    acc_a += a;
                }
            }

            let a = (acc_a * inv_n).clamp(0.0, 1.0);
            let (r, g, b) = if a > 1e-4 {
                (
                    (acc_r * inv_n / a).clamp(0.0, 1.0),
                    (acc_g * inv_n / a).clamp(0.0, 1.0),
                    (acc_b * inv_n / a).clamp(0.0, 1.0),
                )
            } else {
                (0.0, 0.0, 0.0)
            };

            let idx = ((py * size + px) * 4) as usize;
            out[idx] = (r * 255.0).round() as u8;
            out[idx + 1] = (g * 255.0).round() as u8;
            out[idx + 2] = (b * 255.0).round() as u8;
            out[idx + 3] = (a * 255.0).round() as u8;
        }
    }
    out
}

fn sample_prism(x: f32, y: f32, with_tile: bool, badge: TrayBadge) -> (f32, f32, f32, f32) {
    let mut col = (0.0f32, 0.0f32, 0.0f32, 0.0f32);

    // 1. Optional dark squircle tile (transparent corners)
    if with_tile {
        let d_box = sdf_rounded_box(x - 32.0, y - 32.0, 29.5, 29.5, 13.5);
        if d_box <= 0.0 {
            // Subtle dark graphite fill (#121216) + hairline border
            col = if d_box >= -2.1 {
                (0.24, 0.24, 0.28, 1.0)
            } else {
                (0.071, 0.071, 0.086, 1.0)
            };
        }
    }

    // 2. Incoming white beam: (8, 36.5) -> (25.5, 31)
    if dist_segment(x, y, 8.0, 36.5, 25.5, 31.0) <= 2.2 {
        col = blend(col, (0.96, 0.96, 0.97, 1.0));
    }

    // 3. Outgoing upper cool blue beam (#60A5FA): (39.0, 27.5) -> (56.5, 20.0)
    if dist_segment(x, y, 39.0, 27.5, 56.5, 20.0) <= 2.3 {
        col = blend(col, (0.376, 0.647, 0.980, 1.0));
    }
    // Internal faint blue ray
    if dist_segment(x, y, 25.5, 31.0, 39.0, 27.5) <= 1.4 {
        col = blend(col, (0.376, 0.647, 0.980, 0.72));
    }

    // 4. Outgoing lower emerald beam (#34D399): (41.5, 35.0) -> (56.5, 42.0)
    if dist_segment(x, y, 41.5, 35.0, 56.5, 42.0) <= 2.3 {
        col = blend(col, (0.204, 0.827, 0.600, 1.0));
    }
    // Internal faint emerald ray
    if dist_segment(x, y, 25.5, 31.0, 41.5, 35.0) <= 1.4 {
        col = blend(col, (0.204, 0.827, 0.600, 0.72));
    }

    // 5. Crisp geometric triangle prism: (32, 13) -> (50, 47) -> (14, 47)
    let p1 = (32.0, 13.0);
    let p2 = (50.0, 47.0);
    let p3 = (14.0, 47.0);
    if point_in_triangle(x, y, p1, p2, p3) {
        col = blend(col, (1.0, 1.0, 1.0, 0.06));
    }
    let edge_d = dist_segment(x, y, p1.0, p1.1, p2.0, p2.1)
        .min(dist_segment(x, y, p2.0, p2.1, p3.0, p3.1))
        .min(dist_segment(x, y, p3.0, p3.1, p1.0, p1.1));
    if edge_d <= 2.1 {
        col = blend(col, (0.96, 0.96, 0.97, 1.0));
    }

    // 6. Optional subtle status badge in bottom-right corner (only Warning / Critical)
    if badge != TrayBadge::None {
        let bx = 52.0;
        let by = 52.0;
        let d = ((x - bx).powi(2) + (y - by).powi(2)).sqrt();
        if d <= 9.8 {
            col = blend(col, (0.071, 0.071, 0.086, 1.0)); // crisp dark cutout ring
        }
        if d <= 6.8 {
            let dot = match badge {
                TrayBadge::Warning => (0.961, 0.620, 0.043, 1.0), // #F59E0B
                TrayBadge::Critical => (0.937, 0.267, 0.267, 1.0), // #EF4444
                TrayBadge::None => unreachable!(),
            };
            col = blend(col, dot);
        }
    }

    col
}

fn blend(dst: (f32, f32, f32, f32), src: (f32, f32, f32, f32)) -> (f32, f32, f32, f32) {
    let out_a = src.3 + dst.3 * (1.0 - src.3);
    if out_a <= 1e-5 {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let r = (src.0 * src.3 + dst.0 * dst.3 * (1.0 - src.3)) / out_a;
    let g = (src.1 * src.3 + dst.1 * dst.3 * (1.0 - src.3)) / out_a;
    let b = (src.2 * src.3 + dst.2 * dst.3 * (1.0 - src.3)) / out_a;
    (r, g, b, out_a)
}

fn sdf_rounded_box(px: f32, py: f32, bx: f32, by: f32, r: f32) -> f32 {
    let qx = px.abs() - bx + r;
    let qy = py.abs() - by + r;
    let out_d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let in_d = qx.max(qy).min(0.0);
    out_d + in_d - r
}

fn dist_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let vx = bx - ax;
    let vy = by - ay;
    let wx = px - ax;
    let wy = py - ay;
    let len_sq = vx * vx + vy * vy;
    let t = if len_sq > 1e-6 {
        ((wx * vx + wy * vy) / len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let cx = ax + t * vx;
    let cy = ay + t * vy;
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt()
}

fn point_in_triangle(px: f32, py: f32, a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    let sign = |p1: (f32, f32), p2: (f32, f32), p3: (f32, f32)| -> f32 {
        (p1.0 - p3.0) * (p2.1 - p3.1) - (p2.0 - p3.0) * (p1.1 - p3.1)
    };
    let d1 = sign((px, py), a, b);
    let d2 = sign((px, py), b, c);
    let d3 = sign((px, py), c, a);
    let has_neg = (d1 < 0.0) || (d2 < 0.0) || (d3 < 0.0);
    let has_pos = (d1 > 0.0) || (d2 > 0.0) || (d3 > 0.0);
    !(has_neg && has_pos)
}

/// Generates a valid multi-resolution Windows `.ico` (16x16, 32x32, 48x48, 64x64)
/// using standard 32-bit BGRA BMP-in-ICO entries (no external encoder crate required!).
pub fn build_ico_bytes() -> Vec<u8> {
    let sizes: &[u32] = &[16, 32, 48, 64];
    let mut images: Vec<(u32, Vec<u8>)> = Vec::with_capacity(sizes.len());

    for &sz in sizes {
        let rgba = render_prism_rgba(sz, true, TrayBadge::None);
        let bmp = rgba_to_ico_dib(&rgba, sz);
        images.push((sz, bmp));
    }

    let mut ico = Vec::new();
    // ICONDIR header (6 bytes)
    ico.extend_from_slice(&0u16.to_le_bytes()); // reserved
    ico.extend_from_slice(&1u16.to_le_bytes()); // type = 1 (ICO)
    ico.extend_from_slice(&(images.len() as u16).to_le_bytes());

    let mut offset = 6u32 + (images.len() as u32) * 16;
    for (sz, bmp) in &images {
        ico.push(if *sz >= 256 { 0 } else { *sz as u8 });
        ico.push(if *sz >= 256 { 0 } else { *sz as u8 });
        ico.push(0); // color palette
        ico.push(0); // reserved
        ico.extend_from_slice(&1u16.to_le_bytes()); // planes
        ico.extend_from_slice(&32u16.to_le_bytes()); // bpp
        ico.extend_from_slice(&(bmp.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += bmp.len() as u32;
    }

    for (_, bmp) in images {
        ico.extend_from_slice(&bmp);
    }
    ico
}

fn rgba_to_ico_dib(rgba: &[u8], size: u32) -> Vec<u8> {
    let and_row_bytes = (((size + 31) / 32) * 4) as usize;
    let pixel_bytes = (size * size * 4) as usize;
    let mask_bytes = and_row_bytes * (size as usize);
    let mut dib = Vec::with_capacity(40 + pixel_bytes + mask_bytes);

    // BITMAPINFOHEADER (40 bytes), height is doubled for XOR + AND masks in ICO format
    dib.extend_from_slice(&40u32.to_le_bytes());
    dib.extend_from_slice(&(size as i32).to_le_bytes());
    dib.extend_from_slice(&((size * 2) as i32).to_le_bytes());
    dib.extend_from_slice(&1u16.to_le_bytes()); // planes
    dib.extend_from_slice(&32u16.to_le_bytes()); // 32-bit BGRA
    dib.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    dib.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
    dib.extend_from_slice(&0i32.to_le_bytes());
    dib.extend_from_slice(&0i32.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());

    // Bottom-up BGRA pixels
    for y in (0..size).rev() {
        for x in 0..size {
            let idx = ((y * size + x) * 4) as usize;
            dib.push(rgba[idx + 2]); // B
            dib.push(rgba[idx + 1]); // G
            dib.push(rgba[idx]); // R
            dib.push(rgba[idx + 3]); // A
        }
    }
    // AND mask (all 0s since 32-bit alpha channel controls transparency)
    dib.resize(dib.len() + mask_bytes, 0);
    dib
}
