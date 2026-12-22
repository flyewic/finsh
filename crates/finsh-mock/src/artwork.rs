//! Deterministic procedural PNG artwork generator for mock posters, backdrops, and cast portraits.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Arc, Mutex, OnceLock};

/// Aspect-ratio presets for generated mock images.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ArtworkKind {
    /// 2:3 movie/series poster.
    Poster,
    /// 16:9 backdrop or episode thumbnail.
    Backdrop,
    /// 1:1 square cast avatar or album cover.
    Square,
}

impl ArtworkKind {
    const fn dimensions(self) -> (u32, u32) {
        match self {
            Self::Poster => (240, 360),
            Self::Backdrop => (480, 270),
            Self::Square => (180, 180),
        }
    }
}

type ArtworkCache = Mutex<HashMap<(String, ArtworkKind), Arc<[u8]>>>;

static PNG_CACHE: OnceLock<ArtworkCache> = OnceLock::new();

/// Generates (or retrieves from cache) a deterministic RGB PNG derived from `seed` and `kind`.
pub(crate) fn render_png(seed: &str, kind: ArtworkKind) -> Arc<[u8]> {
    let cache = PNG_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (seed.to_owned(), kind);
    if let Ok(guard) = cache.lock()
        && let Some(cached) = guard.get(&key)
    {
        return Arc::clone(cached);
    }

    let rendered: Arc<[u8]> = Arc::from(encode_png(seed, kind));
    if let Ok(mut guard) = cache.lock() {
        guard.insert(key, Arc::clone(&rendered));
    }
    rendered
}

fn encode_png(seed: &str, kind: ArtworkKind) -> Vec<u8> {
    let (width, height) = kind.dimensions();
    let hash = fnv1a_64(seed.as_bytes());
    let (r1, g1, b1) = palette_primary(hash);
    let (r2, g2, b2) = palette_secondary(hash);
    let (ar, ag, ab) = palette_accent(hash);

    let pixel_count = usize::try_from(width)
        .unwrap_or(0)
        .saturating_mul(usize::try_from(height).unwrap_or(0));
    let mut rgb = Vec::with_capacity(pixel_count.saturating_mul(3));

    let denom_x = width.saturating_sub(1).max(1);
    let denom_y = height.saturating_sub(1).max(1);
    let center_x = width / 2;
    let center_y = match kind {
        ArtworkKind::Poster => height * 2 / 5,
        ArtworkKind::Backdrop | ArtworkKind::Square => height / 2,
    };
    let ring_radius_sq = u64::from((width.min(height) / 4).pow(2));

    for y in 0..height {
        for x in 0..width {
            let mut r = lerp_u8(r1, r2, y, denom_y);
            let mut g = lerp_u8(g1, g2, y, denom_y);
            let mut b = lerp_u8(b1, b2, y, denom_y);

            // Subtle diagonal sheen
            let sheen = ((x + y) * 16) / (denom_x + denom_y);
            let sheen_u8 = u8::try_from(sheen).unwrap_or(0);
            r = r.saturating_add(sheen_u8);
            g = g.saturating_add(sheen_u8);
            b = b.saturating_add(sheen_u8);

            // Geometric focal emblem
            let dx = u64::from(x.abs_diff(center_x));
            let dy = u64::from(y.abs_diff(center_y));
            let dist_sq = dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy));
            if dist_sq <= ring_radius_sq {
                r = blend_u8(r, ar, 110);
                g = blend_u8(g, ag, 110);
                b = blend_u8(b, ab, 110);
            }

            // Subtle hairline border
            if x < 2 || y < 2 || x >= width.saturating_sub(2) || y >= height.saturating_sub(2) {
                r = blend_u8(r, 255, 32);
                g = blend_u8(g, 255, 32);
                b = blend_u8(b, 255, 32);
            }

            rgb.push(r);
            rgb.push(g);
            rgb.push(b);
        }
    }

    let mut out = Cursor::new(Vec::new());
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    if let Ok(mut writer) = encoder.write_header() {
        drop(writer.write_image_data(&rgb));
    }
    out.into_inner()
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn palette_primary(hash: u64) -> (u8, u8, u8) {
    const PALETTES: [(u8, u8, u8); 8] = [
        (18, 28, 52),
        (42, 22, 54),
        (16, 44, 48),
        (54, 24, 28),
        (26, 36, 58),
        (46, 34, 18),
        (20, 42, 34),
        (38, 24, 46),
    ];
    let idx = usize::try_from(hash % 8).unwrap_or(0);
    PALETTES.get(idx).copied().unwrap_or((18, 28, 52))
}

fn palette_secondary(hash: u64) -> (u8, u8, u8) {
    const PALETTES: [(u8, u8, u8); 8] = [
        (8, 12, 22),
        (16, 10, 24),
        (8, 18, 22),
        (20, 10, 14),
        (10, 14, 24),
        (18, 14, 10),
        (10, 18, 16),
        (14, 10, 20),
    ];
    let idx = usize::try_from((hash >> 3) % 8).unwrap_or(0);
    PALETTES.get(idx).copied().unwrap_or((8, 12, 22))
}

fn palette_accent(hash: u64) -> (u8, u8, u8) {
    const ACCENTS: [(u8, u8, u8); 8] = [
        (56, 189, 248),
        (168, 85, 247),
        (45, 212, 191),
        (251, 113, 133),
        (250, 204, 21),
        (251, 146, 60),
        (52, 211, 153),
        (96, 165, 250),
    ];
    let idx = usize::try_from((hash >> 6) % 8).unwrap_or(0);
    ACCENTS.get(idx).copied().unwrap_or((56, 189, 248))
}

fn lerp_u8(a: u8, b: u8, step: u32, total: u32) -> u8 {
    let a_i = i64::from(a);
    let b_i = i64::from(b);
    let val = a_i + ((b_i - a_i) * i64::from(step)) / i64::from(total);
    u8::try_from(val.clamp(0, 255)).unwrap_or(a)
}

fn blend_u8(base: u8, overlay: u8, alpha: u16) -> u8 {
    let inv = 255_u16.saturating_sub(alpha);
    let mixed = (u16::from(base) * inv + u16::from(overlay) * alpha) / 255;
    u8::try_from(mixed.min(255)).unwrap_or(base)
}
