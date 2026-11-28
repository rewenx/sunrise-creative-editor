use crate::{Point, State, Tab, edit, gradient_strip};
use mod_api::*;
use std::{collections::HashMap, sync::OnceLock};

pub const GRID_COLUMNS: usize = 6;
pub const GRID_ROWS: usize = 4;
const TILE: usize = 16;
const PREVIEW: usize = 48;

#[derive(Default)]
pub struct Previews {
    assets: u64,
    grid: Vec<String>,
    tint_at: Point,
    material: String,
}

impl State {
    pub fn refresh_previews(&mut self, host: &mut dyn ClientHost) {
        let assets = host.block_sprites_version();
        if self.previews.assets != assets {
            self.previews = Previews {
                assets,
                ..Default::default()
            };
        }
        let at = self.a.unwrap_or([0; 3]);
        if self.tab == Tab::Fill {
            let row = self.replace_row.min(grid_max(self.selection.blocks.len()));
            let names = self
                .selection
                .blocks
                .keys()
                .skip(row * GRID_COLUMNS)
                .take(GRID_COLUMNS * GRID_ROWS)
                .cloned()
                .collect::<Vec<_>>();
            if !names.is_empty() && (self.previews.grid != names || self.previews.tint_at != at) {
                let width = TILE * GRID_COLUMNS;
                let mut pixels = vec![0; width * TILE * GRID_ROWS * 4];
                for (i, block) in names.iter().enumerate() {
                    let face = gradient_strip::face(host, block, at);
                    for (j, pixel) in face.iter().enumerate() {
                        let x = (i % GRID_COLUMNS) * TILE + j % TILE;
                        let y = (i / GRID_COLUMNS) * TILE + j / TILE;
                        let offset = (y * width + x) * 4;
                        pixels[offset..offset + 4].copy_from_slice(pixel);
                    }
                }
                if upload(host, grid_id(), width, TILE * GRID_ROWS, &pixels) {
                    self.previews.grid = names;
                    self.previews.tint_at = at;
                }
            }
        }
        if self.mode == crate::Mode::Solid
            && !self.material.is_empty()
            && self.previews.material != self.material
            && let Some(state) = host.block_state_id(&self.material)
        {
            let image = preview(host, state, at);
            if upload(host, model_id(), PREVIEW, PREVIEW, &image) {
                self.previews.material.clone_from(&self.material);
            }
        }
    }
}

pub fn grid_max(blocks: usize) -> usize {
    blocks.div_ceil(GRID_COLUMNS).saturating_sub(GRID_ROWS)
}

pub fn grid(
    draw: &mut dyn DrawContext,
    s: &State,
    index: usize,
    name: &str,
    dst: [f32; 4],
    tint: u32,
) {
    if s.previews
        .grid
        .get(index)
        .is_some_and(|block| block == name)
    {
        blit(
            draw,
            grid_id(),
            dst,
            [
                ((index % GRID_COLUMNS) * TILE) as f32,
                ((index / GRID_COLUMNS) * TILE) as f32,
            ],
            TILE,
            [TILE * GRID_COLUMNS, TILE * GRID_ROWS],
            tint,
        );
    }
}

pub fn model(draw: &mut dyn DrawContext, s: &State, dst: [f32; 4]) {
    if s.previews.material == s.material && !s.material.is_empty() {
        blit(
            draw,
            model_id(),
            dst,
            [0.; 2],
            PREVIEW,
            [PREVIEW; 2],
            u32::MAX,
        );
    }
}

fn upload(h: &mut dyn ClientHost, id: &Identifier, w: usize, hgt: usize, rgba: &[u8]) -> bool {
    let w = w as u32;
    let hgt = hgt as u32;
    match h.update_dynamic_texture(id, w, hgt, rgba) {
        Err(DynamicTextureError::Unknown) => h.create_dynamic_texture(id, w, hgt, rgba).is_ok(),
        result => result.is_ok(),
    }
}

fn blit(
    draw: &mut dyn DrawContext,
    id: &Identifier,
    dst: [f32; 4],
    uv: [f32; 2],
    size: usize,
    texture: [usize; 2],
    tint: u32,
) {
    let _ = draw.draw_gui(&mut |canvas| {
        canvas.texture(
            id,
            dst,
            GuiBlitRegion::new(uv, [size as i32; 2], texture.map(|v| v as i32)),
            tint,
        )
    });
}

fn grid_id() -> &'static Identifier {
    static ID: OnceLock<Identifier> = OnceLock::new();
    ID.get_or_init(|| Identifier::parse("sunrise_creative_editor:dynamic/replacing").unwrap())
}

fn model_id() -> &'static Identifier {
    static ID: OnceLock<Identifier> = OnceLock::new();
    ID.get_or_init(|| Identifier::parse("sunrise_creative_editor:dynamic/state_preview").unwrap())
}

fn preview(host: &dyn ClientHost, state: BlockState, at: Point) -> Vec<u8> {
    let mut rgba = vec![0; PREVIEW * PREVIEW * 4];
    let mut depth = [f32::NEG_INFINITY; PREVIEW * PREVIEW];
    let assets = host.render_assets();
    let mut sprites = HashMap::new();
    if let Ok(keys) = assets.block_state_models(state) {
        for key in keys.iter().take(48) {
            let Ok(model) = assets.baked_model(key) else {
                continue;
            };
            for quad in model.quads().take(256) {
                let sprite = sprites.entry(quad.sprite).or_insert_with(|| {
                    host.texture_sprites(&[quad.sprite])
                        .into_iter()
                        .next()
                        .flatten()
                        .and_then(|sprite| assets.atlas_sprite_pixels(sprite).ok())
                        .filter(|sprite| sprite.width != 0 && sprite.height != 0)
                });
                let Some(sprite) = sprite else { continue };
                let vertices = quad.positions.map(project);
                let tint = host
                    .block_tint_color(state, quad.tint_index, at)
                    .unwrap_or(u32::MAX)
                    .to_be_bytes();
                let baked = quad.baked_argb.unwrap_or(u32::MAX).to_be_bytes();
                let shade = if quad.shade {
                    match quad.facing {
                        Direction::Up => 1.,
                        Direction::Down => 0.55,
                        Direction::North | Direction::South => 0.79,
                        _ => 0.67,
                    }
                } else {
                    1.
                };
                let tint = std::array::from_fn(|i| {
                    (f32::from(tint[i + 1]) * f32::from(baked[i + 1]) * shade / 255.) as u8
                });
                for triangle in [[0, 1, 2], [0, 2, 3]] {
                    raster(
                        &mut rgba,
                        &mut depth,
                        triangle.map(|i| vertices[i]),
                        triangle.map(|i| quad.uvs[i]),
                        sprite,
                        tint,
                    );
                }
            }
        }
    }
    if rgba.chunks_exact(4).all(|p| p[3] == 0)
        && let Some(name) = host.block_state_string(state)
        && !edit::is_air(&name)
    {
        let face = gradient_strip::face(host, &name, at);
        for y in 7..41 {
            for x in 7..41 {
                let i = (y * PREVIEW + x) * 4;
                rgba[i..i + 4]
                    .copy_from_slice(&face[((y - 7) * TILE / 34) * TILE + (x - 7) * TILE / 34]);
            }
        }
    }
    rgba
}

fn project([x, y, z]: [f32; 3]) -> [f32; 3] {
    [
        24. + (x - z) * 17.,
        30. + (x + z) * 8. - y * 23.,
        x + z + y * 0.696,
    ]
}

fn raster(
    rgba: &mut [u8],
    depth: &mut [f32],
    p: [[f32; 3]; 3],
    uv: [[f32; 2]; 3],
    sprite: &AtlasSpritePixels,
    tint: [u8; 3],
) {
    let edge = |a: [f32; 3], b: [f32; 3], x: f32, y: f32| {
        (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0])
    };
    let area = edge(p[0], p[1], p[2][0], p[2][1]);
    if area.abs() < 1e-5 {
        return;
    }
    let limits = |axis| {
        let lo = p
            .iter()
            .map(|v: &[f32; 3]| v[axis])
            .fold(f32::INFINITY, f32::min);
        let hi = p.iter().map(|v| v[axis]).fold(f32::NEG_INFINITY, f32::max);
        (lo.floor().max(0.) as usize)..(hi.ceil().min(PREVIEW as f32) as usize)
    };
    for y in limits(1) {
        for x in limits(0) {
            let weights = [[1, 2], [2, 0], [0, 1]]
                .map(|[a, b]| edge(p[a], p[b], x as f32 + 0.5, y as f32 + 0.5) / area);
            if weights.iter().any(|&v| v < -0.0001) {
                continue;
            }
            let interpolate = |values: [f32; 3]| {
                values
                    .into_iter()
                    .zip(weights)
                    .map(|(v, w)| v * w)
                    .sum::<f32>()
            };
            let z = interpolate(p.map(|v| v[2]));
            let i = y * PREVIEW + x;
            if z <= depth[i] {
                continue;
            }
            let texel = |axis, size| {
                (interpolate(uv.map(|v| v[axis])) * size as f32)
                    .floor()
                    .clamp(0., (size - 1) as f32) as usize
            };
            let j = (texel(1, sprite.height) * sprite.width as usize + texel(0, sprite.width)) * 4;
            let pixel = &sprite.rgba[j..j + 4];
            if pixel[3] < 24 {
                continue;
            }
            depth[i] = z;
            for ch in 0..3 {
                rgba[i * 4 + ch] = (u16::from(tint[ch]) * u16::from(pixel[ch]) / 255) as u8;
            }
            rgba[i * 4 + 3] = pixel[3];
        }
    }
}
