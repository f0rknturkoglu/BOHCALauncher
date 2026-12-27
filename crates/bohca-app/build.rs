use std::{env, fs, io, path::PathBuf};

fn lerp_channel(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn lerp_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        lerp_channel(f32::from(a[0]), f32::from(b[0]), t),
        lerp_channel(f32::from(a[1]), f32::from(b[1]), t),
        lerp_channel(f32::from(a[2]), f32::from(b[2]), t),
    ]
}

fn blend(dst: [f32; 4], src: [f32; 4]) -> [f32; 4] {
    let sa = src[3];
    let da = dst[3];
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 1e-5 {
        return [0.0; 4];
    }
    [
        (src[0] * sa + dst[0] * da * (1.0 - sa)) / out_a,
        (src[1] * sa + dst[1] * da * (1.0 - sa)) / out_a,
        (src[2] * sa + dst[2] * da * (1.0 - sa)) / out_a,
        out_a,
    ]
}

fn sd_rounded_box(px: f32, py: f32, half_w: f32, half_h: f32, radius: f32) -> f32 {
    let qx = px.abs() - half_w + radius;
    let qy = py.abs() - half_h + radius;
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    ox.hypot(oy) + qx.max(qy).min(0.0) - radius
}

fn point_in_poly(px: f32, py: f32, poly: &[[f32; 2]]) -> bool {
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let [xi, yi] = poly[i];
        let [xj, yj] = poly[j];
        let intersect =
            ((yi > py) != (yj > py)) && (px < (xj - xi) * (py - yi) / ((yj - yi) + 1e-6) + xi);
        if intersect {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn sample_emblem(u: f32, v: f32) -> [f32; 4] {
    // Normalized 64x64 coordinate space
    let x = u * 64.0;
    let y = v * 64.0;
    let cx = x - 32.0;
    let cy = y - 32.0;

    let d_outer = sd_rounded_box(cx, cy, 30.0, 30.0, 15.0);
    if d_outer > 0.0 {
        return [0.0, 0.0, 0.0, 0.0];
    }

    let bg_t = ((x - 8.0 + y - 4.0) / 104.0).clamp(0.0, 1.0);
    let bg_rgb = if bg_t < 0.55 {
        lerp_rgb([34, 43, 60], [20, 25, 35], bg_t / 0.55)
    } else {
        lerp_rgb([20, 25, 35], [11, 14, 20], (bg_t - 0.55) / 0.45)
    };
    let mut color = [bg_rgb[0], bg_rgb[1], bg_rgb[2], 1.0];

    // Specular rim inside squircle border
    if d_outer > -1.8 {
        color = blend(color, [68.0, 82.0, 107.0, 0.58]);
    }

    // Top, left, right faces of the golden Bohca prism
    let top_face = [[32.0, 12.0], [49.0, 21.8], [32.0, 31.4], [15.0, 21.8]];
    let left_face = [[15.0, 21.8], [32.0, 31.4], [32.0, 52.0], [15.0, 42.2]];
    let right_face = [[49.0, 21.8], [32.0, 31.4], [32.0, 52.0], [49.0, 42.2]];

    if point_in_poly(x, y, &top_face) {
        let t = ((x - 15.0 + (y - 12.0)) / 42.0).clamp(0.0, 1.0);
        let rgb = lerp_rgb([255, 228, 148], [229, 166, 46], t);
        color = [rgb[0], rgb[1], rgb[2], 1.0];
    } else if point_in_poly(x, y, &left_face) {
        let t = ((y - 21.8) / 30.2).clamp(0.0, 1.0);
        let rgb = lerp_rgb([242, 184, 68], [185, 118, 18], t);
        color = [rgb[0], rgb[1], rgb[2], 1.0];
    } else if point_in_poly(x, y, &right_face) {
        let t = ((y - 21.8) / 30.2).clamp(0.0, 1.0);
        let rgb = lerp_rgb([218, 150, 33], [140, 85, 9], t);
        color = [rgb[0], rgb[1], rgb[2], 1.0];
    }

    // Crisp dark ribbon folds
    let rib_a = [[32.0, 12.0], [35.2, 13.85], [24.2, 33.4], [21.0, 31.55]];
    let rib_b = [[32.0, 12.0], [28.8, 13.85], [39.8, 33.4], [43.0, 31.55]];
    if point_in_poly(x, y, &rib_a) {
        color = blend(color, [15.0, 20.0, 29.0, 0.45]);
    }
    if point_in_poly(x, y, &rib_b) {
        color = blend(color, [15.0, 20.0, 29.0, 0.34]);
    }
    if (30.6..=33.4).contains(&x) && (31.2..=52.0).contains(&y) {
        color = blend(color, [14.0, 19.0, 28.0, 0.48]);
    }

    // Center diamond seal
    let diamond_dist = ((x - 32.0).abs() + (y - 31.0).abs()) / 1.414;
    if diamond_dist <= 5.9 {
        if diamond_dist >= 4.7 {
            color = [20.0, 25.0, 35.0, 1.0];
        } else if diamond_dist >= 2.2 {
            let t = ((y - 25.0) / 12.0).clamp(0.0, 1.0);
            let rgb = lerp_rgb([255, 247, 214], [247, 201, 92], t);
            color = [rgb[0], rgb[1], rgb[2], 1.0];
        } else {
            color = [212.0, 139.0, 23.0, 1.0];
        }
    }

    color
}

fn render_icon_frame(size: usize) -> Vec<u8> {
    let mut pixels = vec![0u8; size * size * 4];
    let samples = 4usize;
    let inv = 1.0 / (size as f32 * samples as f32);
    for y in 0..size {
        for x in 0..size {
            let mut acc = [0.0f32; 4];
            for sy in 0..samples {
                for sx in 0..samples {
                    let u = (x * samples + sx) as f32 * inv + 0.5 * inv;
                    let v = (y * samples + sy) as f32 * inv + 0.5 * inv;
                    let s = sample_emblem(u, v);
                    acc[0] += s[0] * s[3];
                    acc[1] += s[1] * s[3];
                    acc[2] += s[2] * s[3];
                    acc[3] += s[3];
                }
            }
            let count = (samples * samples) as f32;
            let a = (acc[3] / count).clamp(0.0, 1.0);
            let (r, g, b) = if a > 1e-4 {
                let scale = 1.0 / (acc[3]);
                (
                    (acc[0] * scale).round().clamp(0.0, 255.0) as u8,
                    (acc[1] * scale).round().clamp(0.0, 255.0) as u8,
                    (acc[2] * scale).round().clamp(0.0, 255.0) as u8,
                )
            } else {
                (0, 0, 0)
            };
            let idx = ((size - 1 - y) * size + x) * 4;
            pixels[idx] = b;
            pixels[idx + 1] = g;
            pixels[idx + 2] = r;
            pixels[idx + 3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    pixels
}

fn build_multi_res_ico(sizes: &[usize]) -> Vec<u8> {
    let mut frames = Vec::with_capacity(sizes.len());
    for &size in sizes {
        let pixels = render_icon_frame(size);
        let and_stride = size.div_ceil(32) * 4;
        let and_len = and_stride * size;
        let mut chunk = Vec::with_capacity(40 + pixels.len() + and_len);
        for val in [
            40u32,
            size as u32,
            (size * 2) as u32,
            0x0020_0001,
            0,
            pixels.len() as u32,
            0,
            0,
            0,
            0,
        ] {
            chunk.extend_from_slice(&val.to_le_bytes());
        }
        chunk.extend_from_slice(&pixels);
        chunk.resize(chunk.len() + and_len, 0);
        frames.push((size, chunk));
    }

    let mut ico = Vec::new();
    ico.extend_from_slice(&[0, 0, 1, 0]);
    ico.extend_from_slice(&(frames.len() as u16).to_le_bytes());

    let mut offset = 6 + frames.len() * 16;
    for (size, chunk) in &frames {
        let dim_byte = if *size >= 256 { 0u8 } else { *size as u8 };
        ico.extend_from_slice(&[dim_byte, dim_byte, 0, 0, 1, 0, 32, 0]);
        ico.extend_from_slice(&(chunk.len() as u32).to_le_bytes());
        ico.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += chunk.len();
    }
    for (_, chunk) in frames {
        ico.extend_from_slice(&chunk);
    }
    ico
}

fn main() -> io::Result<()> {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return Ok(());
    }
    let out = PathBuf::from(
        env::var_os("OUT_DIR").ok_or_else(|| io::Error::other("Missing Cargo OUT_DIR"))?,
    );
    let ico = build_multi_res_ico(&[16, 24, 32, 48, 64, 128]);
    let icon = out.join("bohca.ico");
    fs::write(&icon, ico)?;
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon(icon.to_string_lossy().as_ref());
    resource
        .set("ProductName", "BOHCA Launcher")
        .set(
            "FileDescription",
            "BOHCA Launcher — All your games. One bundle.",
        )
        .set("OriginalFilename", "bohca.exe")
        .set("LegalCopyright", "Copyright BOHCA contributors");
    resource.compile()
}
