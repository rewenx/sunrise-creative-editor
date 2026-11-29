use crate::{Point, State, Tab, edit, gradient_strip};
use mod_api::*;
use std::sync::OnceLock;

pub const GRID_COLUMNS: usize = 6;
pub const GRID_ROWS: usize = 3;
const TILE: usize = 16;

#[derive(Default)]
pub struct Previews {
    grid: Vec<String>,
    tint_at: Point,
    material: String,
    model: Option<Scene>,
}

impl State {
    pub fn refresh_previews(&mut self, host: &mut dyn ClientHost) {
        let at = self.a.unwrap_or([0; 3]);
        if self.tab == Tab::Fill {
            let row = self
                .replace_row
                .min(grid_max(self.replacing_blocks().len()));
            let names = self
                .replacing_blocks()
                .keys()
                .skip(row * GRID_COLUMNS)
                .take(GRID_COLUMNS * GRID_ROWS)
                .cloned()
                .collect::<Vec<_>>();
            if !names.is_empty() && (self.previews.grid != names || self.previews.tint_at != at) {
                let width = TILE * GRID_COLUMNS;
                let mut pixels = vec![0; width * TILE * GRID_ROWS * 4];
                for (i, block) in names.iter().enumerate() {
                    let face = gradient_strip::face(host, edit::block(block), at);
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
        if self.mode == crate::Mode::Solid && self.previews.material != self.material {
            self.previews.material.clone_from(&self.material);
            self.previews.model = host
                .block_state_id(&self.material)
                .map(|state| Scene::new(vec![SceneBlock::new([0; 3], state, None)]));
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
            tint,
        );
    }
}

pub fn model(draw: &mut dyn DrawContext, s: &State, dst: [f32; 4]) {
    if s.previews.material == s.material
        && let Some(scene) = &s.previews.model
    {
        let [x, y, w, h] = dst;
        let view = SceneView::new([0.5; 3], 45., 25., w.min(h) * 0.64);
        let _ = draw.draw_scene([x, y, x + w, y + h], scene, view);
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
    tint: u32,
) {
    let size = size as f32;
    draw.sprite(&id.to_string(), [uv[0], uv[1], size, size], dst, Some(tint));
}

fn grid_id() -> &'static Identifier {
    static ID: OnceLock<Identifier> = OnceLock::new();
    ID.get_or_init(|| Identifier::parse("sunrise_creative_editor:dynamic/replacing").unwrap())
}
