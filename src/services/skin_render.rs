//! Rendering of a player's head or whole body, and export of the raw skin texture.
//!
//! Pure image manipulation, no network access.

use image::imageops::{self, FilterType};
use image::{ImageFormat, RgbaImage};
use std::io::Cursor;

/// Upscale factor of the 8x8 head canvas (128x128 output).
const HEAD_SCALE: u32 = 16;

/// Arm model of a skin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SkinModel {
    /// 4 pixels wide arms (Steve).
    Classic,
    /// 3 pixels wide arms (Alex).
    Slim,
}

impl SkinModel {
    /// Name of the model as used by Mojang's profile API.
    pub fn as_str(self) -> &'static str {
        match self {
            SkinModel::Classic => "classic",
            SkinModel::Slim => "slim",
        }
    }
}

/// A texture region: (x, y, width, height).
type Region = (u32, u32, u32, u32);

/// Whether the texture is the 64x32 pre-1.8 format (no left limbs, no outer layers).
fn is_legacy(texture: &RgbaImage) -> bool {
    texture.dimensions() == (64, 32)
}

fn check_size(texture: &RgbaImage) -> Result<(), String> {
    match texture.dimensions() {
        (64, 64) | (64, 32) => Ok(()),
        (w, h) => Err(format!("unexpected skin texture size {w}x{h}")),
    }
}

fn crop(texture: &RgbaImage, (x, y, w, h): Region) -> RgbaImage {
    imageops::crop_imm(texture, x, y, w, h).to_image()
}

fn has_transparency(image: &RgbaImage) -> bool {
    image.pixels().any(|p| p[3] < 255)
}

/// Draws `part` on `canvas` at (x, y), respecting its alpha.
fn paste(canvas: &mut RgbaImage, part: &RgbaImage, x: u32, y: u32) {
    imageops::overlay(canvas, part, i64::from(x), i64::from(y));
}

/// Renders the head (face plus hat layer) as a 128x128 image.
pub fn render_head(texture: &RgbaImage) -> Result<RgbaImage, String> {
    check_size(texture)?;
    let mut canvas = RgbaImage::new(8, 8);
    paste(&mut canvas, &crop(texture, (8, 8, 8, 8)), 0, 0);
    let hat = crop(texture, (40, 8, 8, 8));
    // On legacy skins the hat area is only meaningful if it has transparency.
    if !is_legacy(texture) || has_transparency(&hat) {
        paste(&mut canvas, &hat, 0, 0);
    }
    Ok(imageops::resize(
        &canvas,
        8 * HEAD_SCALE,
        8 * HEAD_SCALE,
        FilterType::Nearest,
    ))
}

/// Encodes the raw skin texture (64x64, or 64x32 for legacy skins) as PNG.
pub fn texture_png(texture: &RgbaImage) -> Result<Vec<u8>, String> {
    check_size(texture)?;
    encode_png(texture)
}

/// Encodes an image as PNG.
pub fn encode_png(image: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
        .map_err(|e| format!("failed to encode PNG: {e}"))?;
    Ok(bytes)
}

/// A box of the player model: texture origin, size and position (in texture pixels).
struct ModelBox {
    uv: (u32, u32),
    size: [f32; 3],
    /// Minimum corner: x to the viewer's right, y up from the feet, z towards the viewer.
    min: [f32; 3],
    /// Outer layers are slightly larger than the limb they cover.
    inflate: f32,
    /// Left limbs of legacy skins reuse the mirrored texture of the right ones.
    mirrored: bool,
    /// Outward rotation around the shoulder, in degrees.
    tilt: f32,
}

/// Arm width of a texture: slim skins leave the last columns of the arm empty.
pub fn detect_model(texture: &RgbaImage) -> SkinModel {
    if !is_legacy(texture) && (20..32).all(|y| texture.get_pixel(54, y)[3] == 0) {
        SkinModel::Slim
    } else {
        SkinModel::Classic
    }
}

fn model_boxes(texture: &RgbaImage) -> Vec<ModelBox> {
    const ARM_TILT: f32 = 4.0;
    let legacy = is_legacy(texture);
    let arm = if detect_model(texture) == SkinModel::Slim {
        3.0
    } else {
        4.0
    };
    let mut boxes = Vec::new();
    let mut add = |uv, size, min, inflate, mirrored, tilt| {
        boxes.push(ModelBox {
            uv,
            size,
            min,
            inflate,
            mirrored,
            tilt,
        });
    };
    let (head, torso, limb) = ([8.0; 3], [8.0, 12.0, 4.0], [4.0, 12.0, 4.0]);
    let arm_size = [arm, 12.0, 4.0];
    let (right_arm, left_arm) = ([-4.0 - arm, 12.0, -2.0], [4.0, 12.0, -2.0]);
    let (right_leg, left_leg) = ([-4.0, 0.0, -2.0], [0.0, 0.0, -2.0]);
    let left = |uv, legacy_uv| if legacy { legacy_uv } else { uv };

    add((0, 0), head, [-4.0, 24.0, -4.0], 0.0, false, 0.0);
    add((16, 16), torso, [-4.0, 12.0, -2.0], 0.0, false, 0.0);
    add((40, 16), arm_size, right_arm, 0.0, false, -ARM_TILT);
    let uv = left((32, 48), (40, 16));
    add(uv, arm_size, left_arm, 0.0, legacy, ARM_TILT);
    add((0, 16), limb, right_leg, 0.0, false, 0.0);
    add(left((16, 48), (0, 16)), limb, left_leg, 0.0, legacy, 0.0);
    // On legacy skins the hat area is only meaningful if it has transparency.
    if !legacy || has_transparency(&crop(texture, (40, 8, 8, 8))) {
        add((32, 0), head, [-4.0, 24.0, -4.0], 0.5, false, 0.0);
    }
    if !legacy {
        add((16, 32), torso, [-4.0, 12.0, -2.0], 0.25, false, 0.0);
        add((40, 32), arm_size, right_arm, 0.25, false, -ARM_TILT);
        add((48, 48), arm_size, left_arm, 0.25, false, ARM_TILT);
        add((0, 32), limb, right_leg, 0.25, false, 0.0);
        add((0, 48), limb, left_leg, 0.25, false, 0.0);
    }
    boxes
}

/// One texture pixel in space: its corners in order, and its shaded colour.
type Texel = ([[f32; 3]; 4], [u8; 3]);

fn box_texels(texture: &RgbaImage, part: &ModelBox, texels: &mut Vec<Texel>) {
    let [w, h, d] = part.size;
    let (iw, ih, id) = (w as u32, h as u32, d as u32);
    let (u, v) = part.uv;
    // Texture region, brightness, and position on the unit box of a point (s, t) of the
    // region, s to the right and t downwards.
    type Face = (Region, f32, fn(f32, f32) -> [f32; 3]);
    let faces: [Face; 6] = [
        ((u + id, v + id, iw, ih), 0.96, |s, t| [s, 1.0 - t, 1.0]),
        ((u + id + iw, v + id, id, ih), 0.78, |s, t| {
            [1.0, 1.0 - t, 1.0 - s]
        }),
        ((u, v + id, id, ih), 0.78, |s, t| [0.0, 1.0 - t, s]),
        ((u + 2 * id + iw, v + id, iw, ih), 0.6, |s, t| {
            [1.0 - s, 1.0 - t, 0.0]
        }),
        ((u + id, v, iw, id), 1.0, |s, t| [s, 1.0, t]),
        ((u + id + iw, v, iw, id), 0.55, |s, t| [s, 0.0, t]),
    ];
    let (sin, cos) = part.tilt.to_radians().sin_cos();
    // The shoulder is the inner top corner of the arm.
    let pivot = [
        if part.tilt < 0.0 {
            part.min[0] + w
        } else {
            part.min[0]
        },
        part.min[1] + h,
    ];
    let place = |[mut x, y, z]: [f32; 3]| {
        if part.mirrored {
            x = 1.0 - x;
        }
        let grow =
            |min: f32, size: f32, at: f32| min - part.inflate + at * (size + 2.0 * part.inflate);
        let (px, py) = (
            grow(part.min[0], w, x) - pivot[0],
            grow(part.min[1], h, y) - pivot[1],
        );
        [
            pivot[0] + px * cos - py * sin,
            pivot[1] + px * sin + py * cos,
            grow(part.min[2], d, z),
        ]
    };
    for ((fx, fy, fw, fh), light, point) in faces {
        for ty in 0..fh {
            for tx in 0..fw {
                let pixel = texture.get_pixel(fx + tx, fy + ty);
                if pixel[3] < 128 {
                    continue;
                }
                let at = |dx: u32, dy: u32| {
                    place(point(
                        (tx + dx) as f32 / fw as f32,
                        (ty + dy) as f32 / fh as f32,
                    ))
                };
                texels.push((
                    [at(0, 0), at(1, 0), at(1, 1), at(0, 1)],
                    [pixel[0], pixel[1], pixel[2]].map(|c| (f32::from(c) * light) as u8),
                ));
            }
        }
    }
}

/// Renders the whole player, turned three quarters, standing at the bottom centre of a
/// transparent `width` x `height` image.
pub fn render_body(texture: &RgbaImage, width: u32, height: u32) -> Result<RgbaImage, String> {
    const YAW: f32 = 32.0;
    const PITCH: f32 = 12.0;
    /// Distance of the camera, in texture pixels: a light perspective.
    const CAMERA: f32 = 110.0;
    const SAMPLES: u32 = 4;
    check_size(texture)?;
    let mut texels = Vec::new();
    for part in model_boxes(texture) {
        box_texels(texture, &part, &mut texels);
    }
    if texels.is_empty() || width == 0 || height == 0 {
        return Err("empty skin render".into());
    }

    // Screen position (y downwards) and nearness, which is linear on screen.
    let (yaw_sin, yaw_cos) = YAW.to_radians().sin_cos();
    let (pitch_sin, pitch_cos) = PITCH.to_radians().sin_cos();
    let project = |[x, y, z]: [f32; 3]| {
        let y = y - 16.0;
        let (x, z) = (x * yaw_cos - z * yaw_sin, x * yaw_sin + z * yaw_cos);
        let (y, z) = (y * pitch_cos - z * pitch_sin, y * pitch_sin + z * pitch_cos);
        let near = 1.0 / (CAMERA - z);
        [x * near, -y * near, near]
    };
    let mut quads: Vec<([[f32; 3]; 4], [u8; 3])> = texels
        .into_iter()
        .map(|(corners, color)| (corners.map(project), color))
        .collect();
    let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
    for corner in quads.iter().flat_map(|(corners, _)| corners) {
        for axis in 0..2 {
            low[axis] = low[axis].min(corner[axis]);
            high[axis] = high[axis].max(corner[axis]);
        }
    }
    let (canvas_w, canvas_h) = (width * SAMPLES, height * SAMPLES);
    let scale = (canvas_w as f32 / (high[0] - low[0])).min(canvas_h as f32 / (high[1] - low[1]));
    let left = (canvas_w as f32 - (high[0] - low[0]) * scale) / 2.0;
    for corner in quads.iter_mut().flat_map(|(corners, _)| corners) {
        corner[0] = (corner[0] - low[0]) * scale + left;
        corner[1] = canvas_h as f32 - (high[1] - corner[1]) * scale;
    }

    let mut canvas: Vec<Option<[u8; 3]>> = vec![None; (canvas_w * canvas_h) as usize];
    let mut depth = vec![0f32; canvas.len()];
    for ([a, b, c, d], color) in quads {
        for [a, b, c] in [[a, b, c], [a, c, d]] {
            let edge = |p: [f32; 3], q: [f32; 3], x: f32, y: f32| {
                (q[0] - p[0]) * (y - p[1]) - (q[1] - p[1]) * (x - p[0])
            };
            let area = edge(a, b, c[0], c[1]);
            if area.abs() < f32::EPSILON {
                continue;
            }
            let range = |axis: usize, limit: u32| {
                let min = a[axis].min(b[axis]).min(c[axis]).max(0.0) as u32;
                let max = a[axis].max(b[axis]).max(c[axis]).max(0.0) as u32 + 1;
                min..max.min(limit)
            };
            for y in range(1, canvas_h) {
                for x in range(0, canvas_w) {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let weights = [edge(b, c, px, py), edge(c, a, px, py), edge(a, b, px, py)]
                        .map(|weight| weight / area);
                    if weights.iter().any(|&weight| weight < 0.0) {
                        continue;
                    }
                    let near = weights[0] * a[2] + weights[1] * b[2] + weights[2] * c[2];
                    let index = (y * canvas_w + x) as usize;
                    if near > depth[index] {
                        depth[index] = near;
                        canvas[index] = Some(color);
                    }
                }
            }
        }
    }

    // Average the samples; uncovered ones only lower the opacity.
    Ok(RgbaImage::from_fn(width, height, |x, y| {
        let (mut sum, mut covered) = ([0u32; 3], 0u32);
        for sy in 0..SAMPLES {
            for sx in 0..SAMPLES {
                let index = (y * SAMPLES + sy) * canvas_w + x * SAMPLES + sx;
                if let Some(color) = canvas[index as usize] {
                    covered += 1;
                    for (total, value) in sum.iter_mut().zip(color) {
                        *total += u32::from(value);
                    }
                }
            }
        }
        let [r, g, b] = sum.map(|total| (total / covered.max(1)) as u8);
        let alpha = (covered * 255 / (SAMPLES * SAMPLES)) as u8;
        image::Rgba([r, g, b, alpha])
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    const RED: Rgba<u8> = Rgba([255, 0, 0, 255]);
    const BLUE: Rgba<u8> = Rgba([0, 0, 255, 255]);
    const BLACK: Rgba<u8> = Rgba([0, 0, 0, 255]);

    fn texture(w: u32, h: u32) -> RgbaImage {
        RgbaImage::new(w, h)
    }

    fn fill(img: &mut RgbaImage, x: u32, y: u32, w: u32, h: u32, color: Rgba<u8>) {
        for py in y..y + h {
            for px in x..x + w {
                img.put_pixel(px, py, color);
            }
        }
    }

    #[test]
    fn head_is_128_and_uses_face_then_hat() {
        let mut tex = texture(64, 64);
        fill(&mut tex, 8, 8, 8, 8, RED);
        tex.put_pixel(40, 8, BLUE);
        let head = render_head(&tex).unwrap();
        assert_eq!(head.dimensions(), (128, 128));
        assert_eq!(*head.get_pixel(0, 0), BLUE);
        assert_eq!(*head.get_pixel(127, 127), RED);
    }

    #[test]
    fn legacy_opaque_hat_is_ignored() {
        let mut tex = texture(64, 32);
        fill(&mut tex, 8, 8, 8, 8, RED);
        fill(&mut tex, 40, 8, 8, 8, BLACK);
        let head = render_head(&tex).unwrap();
        assert_eq!(*head.get_pixel(0, 0), RED);
    }

    #[test]
    fn rejects_unexpected_texture_size() {
        let tex = texture(128, 128);
        assert!(render_head(&tex).is_err());
    }

    #[test]
    fn texture_png_keeps_texture() {
        let mut tex = texture(64, 64);
        tex.put_pixel(8, 8, RED);
        let decoded = image::load_from_memory(&texture_png(&tex).unwrap())
            .unwrap()
            .to_rgba8();
        assert_eq!(decoded.dimensions(), (64, 64));
        assert_eq!(*decoded.get_pixel(8, 8), RED);
    }

    #[test]
    fn texture_png_accepts_legacy() {
        let bytes = texture_png(&texture(64, 32)).unwrap();
        let decoded = image::load_from_memory(&bytes).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (64, 32));
    }

    #[test]
    fn texture_png_rejects_unexpected_size() {
        assert!(texture_png(&texture(128, 128)).is_err());
    }

    #[test]
    fn body_shows_the_front_and_the_left_side_of_the_player() {
        let mut tex = texture(64, 64);
        fill(&mut tex, 20, 20, 8, 12, RED); // torso, front
        fill(&mut tex, 32, 20, 8, 12, BLACK); // torso, back
        fill(&mut tex, 24, 52, 4, 12, BLUE); // left leg, outer side
        fill(&mut tex, 0, 20, 4, 12, BLACK); // right leg, outer side
        let body = render_body(&tex, 60, 120).unwrap();
        assert_eq!(body.dimensions(), (60, 120));
        let count = |channel: usize| body.pixels().filter(|p| p[channel] > 150).count();
        assert!(count(0) > 100, "front visible");
        assert!(count(2) > 100, "left side visible");
        assert_eq!(body.get_pixel(0, 0)[3], 0);
        assert!(render_body(&texture(128, 128), 60, 120).is_err());
        assert!(render_body(&texture(64, 64), 60, 120).is_err());
    }

    #[test]
    fn arm_width_is_read_from_the_texture() {
        let mut tex = texture(64, 64);
        assert_eq!(detect_model(&tex), SkinModel::Slim);
        fill(&mut tex, 40, 20, 16, 12, RED);
        assert_eq!(detect_model(&tex), SkinModel::Classic);
        assert_eq!(detect_model(&texture(64, 32)), SkinModel::Classic);
    }

    #[test]
    fn legacy_skins_have_two_arms_and_two_legs() {
        let mut tex = texture(64, 32);
        fill(&mut tex, 0, 16, 16, 16, RED);
        let boxes = model_boxes(&tex);
        assert_eq!(boxes.iter().filter(|part| part.mirrored).count(), 2);
        assert!(render_body(&tex, 60, 120).is_ok());
    }

    #[test]
    fn encode_png_round_trips() {
        let img = texture(128, 256);
        let bytes = encode_png(&img).unwrap();
        let decoded = image::load_from_memory(&bytes).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (128, 256));
    }
}
