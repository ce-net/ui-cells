//! Draw the native CE-Net node mark at every required macOS icon density.
use image::{Rgba, RgbaImage};
use std::{env, fs, path::PathBuf};
fn main() {
    let out = PathBuf::from(env::args_os().nth(1).expect("output iconset directory"));
    fs::create_dir_all(&out).unwrap();
    let nodes = [(0.0, -0.52), (-0.46, 0.12), (0.46, 0.12), (0.0, 0.52)];
    for size in [16, 32, 128, 256, 512] {
        for scale in [1, 2] {
            let n = size * scale;
            let rgba = RgbaImage::from_fn(n, n, |i, j| {
                let x = (i as f64 + 0.5) * 2. / n as f64 - 1.;
                let y = (j as f64 + 0.5) * 2. / n as f64 - 1.;
                let dist = (x.abs() - 0.5).max(0.).hypot((y.abs() - 0.5).max(0.));
                let mut colour = [
                    (22. - 8. * y) as u8,
                    (88. - 28. * y) as u8,
                    (186. - 26. * y) as u8,
                    ((0.397 - dist) * n as f64 * 128. + 127.).clamp(0., 255.) as u8,
                ];
                for (i, j) in [(0, 1), (0, 2), (1, 2), (1, 3), (2, 3)] {
                    let (a, b) = nodes[i];
                    let (c, d) = nodes[j];
                    let t = (((x - a) * (c - a) + (y - b) * (d - b))
                        / ((c - a) * (c - a) + (d - b) * (d - b)))
                        .clamp(0., 1.);
                    if (x - a - (c - a) * t).hypot(y - b - (d - b) * t) < 0.037
                        || (x - a).hypot(y - b) < 0.112
                        || (x - c).hypot(y - d) < 0.112
                    {
                        colour = [247, 252, 255, 255];
                    }
                }
                Rgba(colour)
            });
            let suffix = if scale == 2 { "@2x" } else { "" };
            rgba.save(out.join(format!("icon_{size}x{size}{suffix}.png")))
                .unwrap()
        }
    }
}
