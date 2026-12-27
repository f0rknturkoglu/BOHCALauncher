//! Fast, deterministic dominant & accent color extraction for per-game page ambience.
//! Runs on background decode workers so the UI thread never scans image pixels.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AmbientColors {
    pub dominant: [u8; 3],
    pub accent: [u8; 3],
}

fn rgb_to_hsl(rgb: [u8; 3]) -> (f32, f32, f32) {
    let r = f32::from(rgb[0]) / 255.0;
    let g = f32::from(rgb[1]) / 255.0;
    let b = f32::from(rgb[2]) / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d <= 1e-5 {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - r).abs() <= 1e-5 {
        ((g - b) / d + if g < b { 6.0 } else { 0.0 }) / 6.0
    } else if (max - g).abs() <= 1e-5 {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    (h, s, l)
}

#[derive(Clone, Copy, Default)]
struct Bucket {
    weight: f32,
    r_sum: f32,
    g_sum: f32,
    b_sum: f32,
    sat_sum: f32,
    count: f32,
}

impl Bucket {
    fn add(&mut self, rgb: [u8; 3], weight: f32, sat: f32) {
        self.weight += weight;
        self.r_sum += f32::from(rgb[0]) * weight;
        self.g_sum += f32::from(rgb[1]) * weight;
        self.b_sum += f32::from(rgb[2]) * weight;
        self.sat_sum += sat * weight;
        self.count += 1.0;
    }

    fn avg_rgb(self) -> [u8; 3] {
        if self.weight <= 1e-5 {
            return [24, 28, 36];
        }
        [
            (self.r_sum / self.weight).round().clamp(0.0, 255.0) as u8,
            (self.g_sum / self.weight).round().clamp(0.0, 255.0) as u8,
            (self.b_sum / self.weight).round().clamp(0.0, 255.0) as u8,
        ]
    }
}

/// Extract a dark-friendly dominant mood color and a vibrant accent color from BGRA pixels.
/// Downsamples uniformly to at most ~48×48 points so it completes in well under a millisecond.
pub fn extract_ambient_colors(
    width: u32,
    height: u32,
    bgra: &[u8],
    is_logo: bool,
) -> Option<AmbientColors> {
    if width == 0
        || height == 0
        || bgra.len()
            < (width as usize)
                .saturating_mul(height as usize)
                .saturating_mul(4)
    {
        return None;
    }

    const HUE_BUCKETS: usize = 18; // 20-degree buckets
    let mut mood_buckets = [Bucket::default(); HUE_BUCKETS];
    let mut accent_buckets = [Bucket::default(); HUE_BUCKETS];
    let mut neutral_sum = [0.0_f32; 3];
    let mut neutral_weight = 0.0_f32;

    let step_x = (width / 48).max(1);
    let step_y = (height / 48).max(1);
    let min_alpha: u8 = if is_logo { 180 } else { 200 };

    let mut y = 0;
    while y < height {
        let mut x = 0;
        while x < width {
            let idx = ((y * width + x) as usize) * 4;
            let b = bgra[idx];
            let g = bgra[idx + 1];
            let r = bgra[idx + 2];
            let a = bgra[idx + 3];
            x += step_x;

            if a < min_alpha {
                continue;
            }
            let rgb = [r, g, b];
            let (h, s, l) = rgb_to_hsl(rgb);

            // Ignore near-black and near-white pixels for hue selection.
            if l < 0.07 || l > 0.93 {
                if !is_logo {
                    neutral_sum[0] += f32::from(r);
                    neutral_sum[1] += f32::from(g);
                    neutral_sum[2] += f32::from(b);
                    neutral_weight += 1.0;
                }
                continue;
            }

            let bucket_idx = ((h * HUE_BUCKETS as f32).floor() as usize).min(HUE_BUCKETS - 1);

            if s < 0.14 {
                if !is_logo {
                    neutral_sum[0] += f32::from(r) * 0.5;
                    neutral_sum[1] += f32::from(g) * 0.5;
                    neutral_sum[2] += f32::from(b) * 0.5;
                    neutral_weight += 0.5;
                }
                continue;
            }

            // Center pixels slightly matter more than outer dark vignettes.
            let nx = (x as f32 / width as f32) - 0.5;
            let ny = (y as f32 / height as f32) - 0.5;
            let center_boost = (1.15 - (nx * nx + ny * ny).sqrt()).clamp(0.65, 1.15);

            // Mood favors mid-to-low lightness and moderate saturation.
            let mood_l_factor = (1.0 - ((l - 0.36).abs() * 1.9)).clamp(0.2, 1.0);
            let mood_w = center_boost * mood_l_factor * (0.45 + s * 0.85);
            mood_buckets[bucket_idx].add(rgb, mood_w, s);

            // Accent strongly favors vivid, mid-bright colors.
            if s >= 0.22 && (0.16..=0.84).contains(&l) {
                let accent_l_factor = (1.0 - ((l - 0.52).abs() * 2.1)).clamp(0.15, 1.0);
                let accent_w =
                    center_boost * accent_l_factor * s * s * if is_logo { 1.6 } else { 1.0 };
                accent_buckets[bucket_idx].add(rgb, accent_w, s);
            }
        }
        y += step_y;
    }

    let best_mood = mood_buckets
        .iter()
        .copied()
        .filter(|b| b.count >= 2.0)
        .max_by(|a, b| a.weight.total_cmp(&b.weight));

    let best_accent = accent_buckets
        .iter()
        .copied()
        .filter(|b| b.count >= 1.0)
        .max_by(|a, b| a.weight.total_cmp(&b.weight));

    let dominant = if let Some(mood) = best_mood {
        mood.avg_rgb()
    } else if neutral_weight > 0.0 {
        [
            (neutral_sum[0] / neutral_weight).round().clamp(0.0, 255.0) as u8,
            (neutral_sum[1] / neutral_weight).round().clamp(0.0, 255.0) as u8,
            (neutral_sum[2] / neutral_weight).round().clamp(0.0, 255.0) as u8,
        ]
    } else {
        return None;
    };

    let accent = best_accent.map(Bucket::avg_rgb).unwrap_or(dominant);
    Some(AmbientColors { dominant, accent })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_vivid_blue_and_ignores_transparent_logo_pixels() {
        let mut bgra = vec![0u8; 32 * 32 * 4];
        for y in 0..32 {
            for x in 0..32 {
                let idx = (y * 32 + x) * 4;
                if (10..22).contains(&x) && (10..22).contains(&y) {
                    // Vivid cyan/blue (BGRA)
                    bgra[idx] = 240;
                    bgra[idx + 1] = 175;
                    bgra[idx + 2] = 30;
                    bgra[idx + 3] = 255;
                }
            }
        }
        let Some(colors) = extract_ambient_colors(32, 32, &bgra, true) else {
            panic!("should extract logo color");
        };
        assert!(colors.accent[2] > 200);
        assert!(colors.accent[0] < 80);
    }

    #[test]
    fn prefers_vivid_accent_over_muted_background() {
        let mut bgra = vec![0u8; 40 * 40 * 4];
        for y in 0..40 {
            for x in 0..40 {
                let idx = (y * 40 + x) * 4;
                if y < 30 {
                    // Deep slate-blue backdrop (BGRA)
                    bgra[idx] = 68;
                    bgra[idx + 1] = 44;
                    bgra[idx + 2] = 32;
                    bgra[idx + 3] = 255;
                } else {
                    // Bright crimson stripe (BGRA)
                    bgra[idx] = 60;
                    bgra[idx + 1] = 30;
                    bgra[idx + 2] = 230;
                    bgra[idx + 3] = 255;
                }
            }
        }
        let Some(colors) = extract_ambient_colors(40, 40, &bgra, false) else {
            panic!("should extract");
        };
        assert!(
            colors.accent[0] > 180,
            "expected vivid red accent, got {:?}",
            colors.accent
        );
        assert!(
            colors.dominant[2] > colors.dominant[0],
            "expected slate-blue dominant mood, got {:?}",
            colors.dominant
        );
    }
}
