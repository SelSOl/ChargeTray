//! The executable and the notification area use the same gradient and emblem.
//! The tiny numeral outlines are our own. Drawing in the build script and in
//! the app therefore needs neither a font installation nor a graphics context.
type Point = (f32, f32);

fn polygon(p: Point, path: &[Point], radius: f32) -> bool {
    let (x, y) = p;
    let mut inside = false;
    let mut a = path[path.len() - 1];
    for &b in path {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        if (a.1 > y) != (b.1 > y) && x < a.0 + (y - a.1) * dx / dy {
            inside = !inside;
        }
        // Distance to the nearest point of each segment gives round joins.
        if radius > 0.0 {
            let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            let (u, v) = (x - a.0 - t * dx, y - a.1 - t * dy);
            if u * u + v * v < radius * radius {
                return true;
            }
        }
        a = b;
    }
    inside
}

fn bolt(x: f32, y: f32) -> bool {
    polygon(
        (x, y),
        &[
            (19.5, 4.5),
            (7.5, 17.5),
            (15., 17.5),
            (12.5, 27.5),
            (24.5, 14.5),
            (17., 14.5),
        ],
        0.9,
    )
}

// All digits live in a 6 × 10 em box. Curved bowls are rounded rectangles
// with separately controlled inner and outer contours.
fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> bool {
    let dx = (x.abs() + r - w).max(0.0);
    let dy = (y.abs() + r - h).max(0.0);
    dx * dx + dy * dy <= r * r
}

fn numeral(digit: u8, x: f32, y: f32) -> bool {
    if !(0.0..6.0).contains(&x) || !(0.0..10.0).contains(&y) {
        return false;
    }
    let ring = |mid: f32, w: f32, h: f32, r: f32| {
        rounded(x - 3., y - mid, w, h, r) && !rounded(x - 3., y - mid, w - 1.85, h - 1.72, r - 1.7)
    };
    let shape = |path: &[Point]| polygon((x, y), path, 0.0);
    match digit {
        0 => ring(5., 3., 5., 2.85),
        1 => shape(&[
            (0.45, 1.92),
            (3.1, 0.),
            (5., 0.),
            (5., 10.),
            (3., 10.),
            (3., 2.3),
            (1.4, 3.44),
        ]),
        2 => shape(&[
            (0., 2.75),
            (0.15, 1.85),
            (0.55, 1.),
            (1.2, 0.43),
            (2., 0.1),
            (3., 0.),
            (4., 0.1),
            (4.85, 0.42),
            (5.5, 1.05),
            (5.9, 1.9),
            (6., 2.85),
            (5.9, 3.65),
            (5.52, 4.55),
            (5., 5.35),
            (2.32, 8.15),
            (6., 8.15),
            (6., 10.),
            (0., 10.),
            (0., 8.2),
            (3.35, 4.52),
            (3.8, 3.94),
            (4.05, 3.4),
            (4.1, 2.85),
            (3.95, 2.25),
            (3.6, 1.88),
            (3., 1.72),
            (2.4, 1.85),
            (2., 2.23),
            (1.82, 2.99),
        ]),
        3 => {
            let upper = rounded(x - 2.94, y - 2.88, 2.87, 2.88, 2.78)
                && !rounded(x - 2.94, y - 2.88, 1.03, 1.17, 0.98);
            let lower = ring(7.05, 3., 2.95, 2.85);
            (upper || lower) && !(x < 2.1 && (2.78..7.02).contains(&y))
        }
        4 => {
            shape(&[
                (0., 6.15),
                (2.9, 0.),
                (5.15, 0.),
                (5.15, 6.15),
                (6., 6.15),
                (6., 7.9),
                (5.15, 7.9),
                (5.15, 10.),
                (3.35, 10.),
                (3.35, 7.9),
                (0., 7.9),
            ]) && !shape(&[(1.62, 6.15), (3.35, 2.43), (3.35, 6.15)])
        }
        5 => {
            let bowl = rounded(x - 3., y - 6.64, 3., 3.36, 2.78)
                && !rounded(x - 3., y - 6.64, 1.12, 1.63, 1.03);
            (bowl && (x > 1.82 || !(4.4..7.1).contains(&y)))
                || shape(&[
                    (0.34, 0.),
                    (5.68, 0.),
                    (5.68, 1.78),
                    (2., 1.78),
                    (1.84, 5.08),
                    (0., 5.08),
                ])
        }
        6 => {
            let stem = rounded(x - 3., y - 4.9, 3., 4.9, 2.91)
                && !rounded(x - 3., y - 4.9, 1.15, 3.2, 1.09);
            (stem && (y < 2.78 || (x < 1.85 && y < 6.9))) || ring(6.78, 3., 3.22, 2.86)
        }
        7 => shape(&[
            (0., 0.),
            (6., 0.),
            (6., 1.65),
            (2.88, 10.),
            (0.74, 10.),
            (3.99, 1.86),
            (0., 1.86),
        ]),
        8 => ring(2.84, 2.84, 2.84, 2.76) || ring(7.09, 3., 2.91, 2.87),
        9 => numeral(6, 6. - x, 10. - y),
        _ => false,
    }
}

fn ink(pct: Option<u8>, x: f32, y: f32, small: bool) -> bool {
    let Some(value) = pct else {
        return bolt(2. * x, 2. * y);
    };
    let digit =
        |d, left, width, height| numeral(d, (x - left) * 6. / width, (y - 8.) * 10. / height + 5.);
    // At 16 px the two-digit stems use whole pixels. Other sizes allow
    // a slightly wider outside margin without sacrificing legibility.
    match value {
        0..=9 => digit(value, 4., 8., 11.),
        100 if small => {
            digit(1, 0.6, 4.1, 10.) || digit(0, 4.82, 4.43, 10.) || digit(0, 10.22, 4.68, 10.)
        }
        100 => digit(1, 0.6, 4.1, 10.) || digit(0, 4.85, 4.65, 10.) || digit(0, 10.35, 4.65, 10.),
        _ if small => digit(value / 10, 1., 6., 10.) || digit(value % 10, 9., 6., 10.),
        _ => digit(value / 10, 1.42, 5.88, 10.) || digit(value % 10, 8.70, 5.88, 10.),
    }
}

/// 32-bit Windows icon DIB: BITMAPINFOHEADER, bottom-up BGRA pixels, AND mask.
pub fn dib(size: usize, pct: Option<u8>) -> Vec<u8> {
    let (start, end) = match pct {
        Some(0..=10) => ([255, 148, 133], [255, 99, 110]),
        Some(11..=20) => ([255, 218, 122], [255, 177, 57]),
        _ => ([104, 243, 195], [52, 217, 179]),
    };
    let fg = [9, 34, 41];
    let mask_stride = size.div_ceil(32) * 4;
    let mask = 40 + size * size * 4;
    let mut out = vec![0; mask + mask_stride * size];
    for (i, v) in [40, size as u32, 2 * size as u32, (32 << 16) | 1]
        .iter()
        .enumerate()
    {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    let scale = 16. / size as f32;
    const AA: usize = 4;
    const SAMPLES: u32 = (AA * AA) as u32;
    for y in 0..size {
        let line = size - 1 - y;
        for x in 0..size {
            let (mut samples, mut dark) = (0u32, 0u32);
            for j in 0..AA {
                for i in 0..AA {
                    let coord = |n, k| ((AA * n + k) as f32 + 0.5) * scale / AA as f32;
                    let (u, v) = (coord(x, i), coord(y, j));
                    if rounded(u - 8., v - 8., 8., 8., 4.15) {
                        samples += 1;
                        dark += u32::from(ink(pct, u, v, size == 16));
                    }
                }
            }
            if samples == 0 {
                out[mask + line * mask_stride + x / 8] |= 128 >> (x % 8);
                continue;
            }
            let pixel = 40 + (line * size + x) * 4;
            let t = (x + y + 1) as u32;
            let span = 2 * size as u32;
            for k in 0..3 {
                let bg = (start[k] * (span - t) + end[k] * t) / span;
                out[pixel + 2 - k] = ((bg * (samples - dark) + fg[k] * dark) / samples) as u8;
            }
            out[pixel + 3] = ((255 * samples + SAMPLES / 2) / SAMPLES) as u8;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn small_icons_are_unique() {
        let icons: std::collections::HashSet<_> = (0..=100)
            .map(Some)
            .chain([None])
            .map(|v| dib(16, v))
            .collect();
        assert_eq!(icons.len(), 102);
    }

    #[test]
    fn dib_masks_match_alpha_at_every_scale() {
        for size in [16usize, 20, 24, 32, 48, 64, 128] {
            let bytes = dib(size, None);
            let start = 40 + size * size * 4;
            let stride = size.div_ceil(32) * 4;
            assert_eq!(bytes.len(), start + stride * size);
            assert_eq!(bytes[43], 0);
            assert_eq!(bytes[43 + 4 * (size / 2 * size + size / 2)], 255);
            for y in 0..size {
                for x in 0..size {
                    let transparent = bytes[43 + 4 * (y * size + x)] == 0;
                    let masked = bytes[start + stride * y + x / 8] & (128 >> (x % 8)) != 0;
                    assert_eq!(transparent, masked);
                }
            }
        }
    }
}
