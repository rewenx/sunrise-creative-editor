use crate::{State, edit, protocol::Point};
use mod_api::*;
use std::{collections::BTreeMap, sync::OnceLock};

const FACE: usize = 16;
type Tile = [[u8; 4]; FACE * FACE];

#[derive(Default)]
pub struct GradientStrip {
    requested: usize,
    uploaded: usize,
    dirty: bool,
}

impl GradientStrip {
    pub fn invalidate(&mut self) {
        self.dirty = true;
    }

    pub fn draw(&mut self, draw: &mut dyn DrawContext, [x, y, w, h]: [f32; 4]) {
        // Divide the entire row into square faces, with space for more on wider GUIs.
        self.requested = ((w / FACE as f32) as usize).max((w / h).ceil() as usize);
        if self.uploaded == 0 || self.dirty {
            return;
        }
        let height = w / self.uploaded as f32;
        let size = [(FACE * self.uploaded) as i32, FACE as i32];
        let result = draw.draw_gui(&mut |canvas| {
            canvas.texture(
                texture_id(),
                [x, y + (h - height) / 2., w, height],
                GuiBlitRegion::new([0., 0.], size, size),
                0xffffffff,
            )
        });
        if matches!(result, Err(GuiDrawError::UnknownTexture)) {
            self.uploaded = 0;
        }
    }
}

impl State {
    pub fn refresh_gradient_strip(&mut self, h: &mut dyn ClientHost) {
        let count = self.gradient_strip.requested;
        if count == 0 || (self.gradient_strip.uploaded == count && !self.gradient_strip.dirty) {
            return;
        }
        let (_, materials) = self.current_gradient();
        if materials.is_empty() {
            self.gradient_strip.uploaded = 0;
            self.gradient_strip.dirty = false;
            return;
        }
        let width = count * FACE;
        let at = self.a.unwrap_or([0; 3]);
        let mut rgba = vec![0; width * FACE * 4];
        let mut tiles = BTreeMap::new();
        for i in 0..count {
            let index = if materials.len() <= count {
                i * materials.len() / count
            } else {
                i * (materials.len() - 1) / (count - 1)
            };
            let material = materials[index].as_str();
            let tile = tiles
                .entry(material)
                .or_insert_with(|| face(h, material, at));
            for (j, pixel) in tile.iter().enumerate() {
                let offset = ((j / FACE) * width + i * FACE + j % FACE) * 4;
                rgba[offset..offset + 4].copy_from_slice(pixel);
            }
        }
        let id = texture_id();
        let result = match h.update_dynamic_texture(id, width as u32, FACE as u32, &rgba) {
            Err(DynamicTextureError::Unknown) => {
                h.create_dynamic_texture(id, width as u32, FACE as u32, &rgba)
            }
            result => result,
        };
        if result.is_ok() {
            self.gradient_strip.uploaded = count;
            self.gradient_strip.dirty = false;
        }
    }
}

fn texture_id() -> &'static Identifier {
    static ID: OnceLock<Identifier> = OnceLock::new();
    ID.get_or_init(|| Identifier::parse("sunrise_creative_editor:dynamic/gradient").unwrap())
}

pub fn face(h: &dyn ClientHost, material: &str, at: Point) -> Tile {
    let sprite = block_face(h, material, at)
        .and_then(|(sprite, tint)| {
            h.render_assets()
                .atlas_sprite_pixels(sprite)
                .ok()
                .map(|pixels| (pixels, tint))
        })
        .filter(|(pixels, _)| pixels.width > 0 && pixels.height > 0);
    let Some((pixels, tint)) = sprite else {
        let colors = if edit::is_air(material) {
            [[36, 53, 62, 255], [56, 75, 83, 255]]
        } else {
            [[90, 42, 88, 255], [130, 73, 127, 255]]
        };
        return std::array::from_fn(|i| colors[((i / FACE / 4) + (i % FACE / 4)) % 2]);
    };
    let [_, red, green, blue] = tint.to_be_bytes();
    std::array::from_fn(|i| {
        let x = (i % FACE) * pixels.width as usize / FACE;
        let y = (i / FACE) * pixels.height as usize / FACE;
        let offset = (y * pixels.width as usize + x) * 4;
        let [r, g, b, alpha] = pixels.rgba[offset..offset + 4].try_into().unwrap();
        let tint = |channel, multiplier| (u16::from(channel) * u16::from(multiplier) / 255) as u8;
        [tint(r, red), tint(g, green), tint(b, blue), alpha]
    })
}

fn block_face(h: &dyn ClientHost, material: &str, at: Point) -> Option<(SpriteRef, u32)> {
    let state = h.block_state_id(material)?;
    if let Some(sprites) = h.block_sprites(&[state]).into_iter().next().flatten() {
        let faces = &sprites.sides;
        if let Some(face) = faces[1]
            .first()
            .or_else(|| faces.iter().skip(2).flatten().next())
        {
            return Some((
                face.sprite,
                h.block_tint_color(state, face.tint_index, at)
                    .unwrap_or(u32::MAX),
            ));
        }
        if let Some(sprite) = sprites.particle {
            return Some((sprite, u32::MAX));
        }
    }
    let texture = match edit::block(material) {
        "minecraft:water" => "minecraft:block/water_still",
        "minecraft:lava" => "minecraft:block/lava_still",
        _ => return None,
    };
    let sprite = h.texture_sprites(&[texture]).into_iter().next().flatten()?;
    Some((sprite, h.block_tint_color(state, 0, at).unwrap_or(u32::MAX)))
}
