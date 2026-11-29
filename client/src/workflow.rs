use crate::{
    State, Tab, Transform, edit, palettes, preset_path,
    protocol::*,
    schematic::{self, Schematic},
};
use mod_api::*;
use std::collections::BTreeMap;

#[derive(Default)]
pub struct Selection {
    bounds: Option<Bounds>,
    next: usize,
    pub blocks: BTreeMap<String, usize>,
    pub states: BTreeMap<String, usize>,
    pub non_air: usize,
    pub missing: usize,
    pub ready: bool,
}

impl Selection {
    pub fn update(&mut self, h: &dyn ClientHost, level: LevelRef, bounds: Option<Bounds>) {
        if self.bounds != bounds {
            *self = Self {
                bounds,
                ..Self::default()
            };
        }
        let Some(bounds) = bounds else {
            return;
        };
        let Some([width, _, depth]) = bounds.size() else {
            return;
        };
        let Some(total) = bounds.volume().filter(|&n| n <= schematic::MAX_CELLS) else {
            return;
        };
        if self.ready {
            return;
        }
        let end = (self.next + 2048).min(total);
        for i in self.next..end {
            let offset = [i % width, i / width / depth, (i / width) % depth];
            let point = std::array::from_fn(|axis| bounds.min[axis] + offset[axis] as i32);
            let Some(value) = state_at(h, level, point) else {
                self.missing += 1;
                continue;
            };
            if !edit::is_air(&value) {
                self.non_air += 1;
                *self.blocks.entry(edit::block(&value).into()).or_default() += 1;
                *self.states.entry(value).or_default() += 1;
            }
        }
        self.next = end;
        self.ready = end == total;
    }
}

fn state_at(h: &dyn ClientHost, level: LevelRef, point: Point) -> Option<String> {
    level
        .is_loaded(h, point)
        .then(|| level.block_state(h, point))
        .flatten()
        .and_then(|state| h.block_state_string(state))
}

pub struct CopyFlags {
    pub air: bool,
    pub dirt: bool,
    pub water: bool,
}
impl Default for CopyFlags {
    fn default() -> Self {
        Self {
            air: false,
            dirt: true,
            water: true,
        }
    }
}
impl CopyFlags {
    pub fn includes(&self, state: &str) -> bool {
        (self.air || !edit::is_air(state))
            && (self.dirt || edit::block(state) != "minecraft:dirt")
            && (self.water || edit::block(state) != "minecraft:water")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    A,
    B,
    Free,
    Locked,
    Stack,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialog {
    Save,
    Open,
    BuildList,
    Stack,
    Placement,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FileType {
    #[default]
    Sponge,
    Litematica,
}
impl FileType {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Sponge => "schem",
            Self::Litematica => "litematic",
        }
    }
    pub fn next(self) -> Self {
        match self {
            Self::Sponge => Self::Litematica,
            Self::Litematica => Self::Sponge,
        }
    }
}

pub const STACK_DIRECTIONS: [(&str, Option<Point>); 7] = [
    ("Facing", None),
    ("Up", Some([0, 1, 0])),
    ("Down", Some([0, -1, 0])),
    ("North", Some([0, 0, -1])),
    ("South", Some([0, 0, 1])),
    ("East", Some([1, 0, 0])),
    ("West", Some([-1, 0, 0])),
];

fn stack_file(file: Schematic, copies: usize, direction: Point) -> Result<Schematic, String> {
    if copies == 0
        || file
            .cells
            .len()
            .checked_mul(copies)
            .is_none_or(|n| n > MAX_EDIT)
    {
        return Err("Choose at least one copy with a total of at most 65,536 positions".into());
    }
    let size = file
        .bounds()
        .and_then(Bounds::size)
        .ok_or("The selection is empty")?;
    let axis = direction
        .iter()
        .position(|n| *n != 0)
        .ok_or("Choose a stack direction")?;
    let step = i32::try_from(size[axis]).map_err(|_| "Stack is out of range")? * direction[axis];
    let mut result = Schematic::default();
    for copy in 1..=copies {
        let shift = step
            .checked_mul(copy as i32)
            .ok_or("Stack is out of range")?;
        for (&position, voxel) in &file.cells {
            let mut destination = position;
            destination[axis] = destination[axis]
                .checked_add(shift)
                .ok_or("Stack is out of range")?;
            result.cells.insert(destination, voxel.clone());
        }
    }
    Ok(result)
}

pub fn name(id: &str) -> String {
    id.split(':')
        .next_back()
        .unwrap_or(id)
        .split('_')
        .map(|word| {
            let mut letters = word.chars();
            letters
                .next()
                .into_iter()
                .flat_map(char::to_uppercase)
                .chain(letters)
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Default)]
pub struct PlacementContact {
    layers: [Vec<Point>; 2],
}

impl PlacementContact {
    fn from_cells(cells: &[(Point, Voxel)]) -> Self {
        let mut layers = [Vec::new(), Vec::new()];
        for (point, _) in cells {
            for (layer, sign) in layers.iter_mut().zip([1, -1]) {
                if layer.first().is_some_and(|old: &Point| {
                    i64::from(point[1]) * sign < i64::from(old[1]) * sign
                }) {
                    layer.clear();
                }
                if layer.first().is_none_or(|old| old[1] == point[1]) {
                    layer.push(*point);
                }
            }
        }
        Self { layers }
    }

    fn pivot(&self, ray: crate::selection_drag::Ray, surface: Point) -> Point {
        let plane = &self.layers[usize::from(ray.direction[1] > 0.)];
        let Some(bounds) = crate::guide::bounds(plane.iter().copied()) else {
            return [0; 3];
        };
        let center = [0, 2].map(|i| (f64::from(bounds.min[i]) + f64::from(bounds.max[i])) * 0.5);
        let distance = |point: &Point| {
            [0, 2]
                .into_iter()
                .zip(center)
                .map(|(i, center)| {
                    let shifted = f64::from(surface[i]) + 0.5 + (f64::from(point[i]) - center);
                    (shifted - ray.origin[i]).powi(2)
                })
                .sum::<f64>()
        };
        plane
            .iter()
            .min_by(|a, b| distance(a).total_cmp(&distance(b)).then_with(|| a.cmp(b)))
            .copied()
            .unwrap_or_default()
    }
}

fn view_nudge(delta: Point, yaw: f32) -> Point {
    // Snap to the nearest heading so every tap moves exactly one block.
    let quadrant = (yaw / 90.).round() as i32;
    let [x, _, z] = delta;
    let [x, z] = match quadrant.rem_euclid(4) {
        0 => [-x, -z],
        1 => [z, -x],
        2 => [x, z],
        _ => [-z, x],
    };
    [x, delta[1], z]
}

fn pin(
    file: &Schematic,
    transform: Transform,
    point: Point,
    nudge: Point,
) -> Result<Point, String> {
    let minimum = file
        .bounds()
        .and_then(|bounds| transform.bounds(bounds))
        .ok_or("Schematic has no placement bounds")?
        .min;
    schematic::add(point, [0, 1, 0])
        .and_then(|top| schematic::add(top, nudge))
        .and_then(|target| schematic::add(target, minimum.map(i32::saturating_neg)))
        .ok_or_else(|| "Placement is out of range".into())
}

impl State {
    pub fn suggestions(&self) -> Vec<&str> {
        let query = self
            .input
            .split_whitespace()
            .collect::<Vec<_>>()
            .join("_")
            .to_ascii_lowercase();
        if query.is_empty() {
            return Vec::new();
        }
        let mut results = self
            .registry
            .iter()
            .map(String::as_str)
            .filter(|id| {
                id.contains(&query)
                    && (self.tab != Tab::Primitives || self.primitive_blocks.contains(*id))
            })
            .collect::<Vec<_>>();
        results.sort_by_key(|id| {
            let name = id.split_once(':').map_or(*id, |(_, name)| name);
            if *id == query || name == query {
                0
            } else if id.starts_with(&query) || name.starts_with(&query) {
                1
            } else {
                2
            }
        });
        results
    }

    pub fn gradient_command(
        &mut self,
        h: &dyn ClientHost,
        add: bool,
        label: &str,
    ) -> Result<(), String> {
        let label = label.trim();
        if label.is_empty() || label.len() > 48 || label.chars().any(char::is_control) {
            return Err("Enter a gradient name of 1–48 bytes".into());
        }
        if palettes::PRESETS
            .iter()
            .any(|(stock, _)| stock.eq_ignore_ascii_case(label))
        {
            return Err("Choose a different name. Stock gradients are built in.".into());
        }
        let mut next = self.presets.clone();
        if add {
            let bounds = self
                .bounds()
                .ok_or("Select a row of at least two blocks first")?;
            let size = bounds.size().ok_or("Selection is out of range")?;
            if size == [1; 3] {
                return Err(
                    "A gradient needs at least two blocks. Your selection is a single block."
                        .into(),
                );
            }
            if size.iter().filter(|&&n| n > 1).count() != 1 {
                return Err("A gradient selection must be one block wide along a single axis. Select one row or column.".into());
            }
            if size.iter().any(|&n| n > MAX_EDIT) || next.len() >= 128 {
                return Err(
                    "The selection or saved gradient library exceeds its size limit".into(),
                );
            }
            if next.contains_key(label) {
                return Err(
                    "A gradient with that name already exists. Remove it before replacing it."
                        .into(),
                );
            }
            let level = h
                .local_player()
                .and_then(|p| p.level(h))
                .ok_or("World unavailable")?;
            let mut values = bounds
                .cells()
                .map(|p| state_at(h, level, p).ok_or("Load the whole gradient selection first"))
                .collect::<Result<Vec<_>, _>>()?;
            if self.a.zip(self.b).is_some_and(|(a, b)| a > b) {
                values.reverse();
            }
            next.insert(label.into(), values);
        } else if next.remove(label).is_none() {
            return Err(format!("No saved gradient named {label}"));
        }
        let selected = self.current_gradient().0.to_owned();
        let bytes = mod_json::to_vec_pretty(&next).map_err(|e| e.to_string())?;
        if bytes.len() > 256_000 {
            return Err("The saved gradient library exceeds 256 KB".into());
        }
        write_atomic(&preset_path(h), &bytes).map_err(|e| e.to_string())?;
        self.presets = next;
        self.gradient_strip.invalidate();
        self.gradient = if add {
            palettes::PRESETS.len() + self.presets.keys().position(|n| n == label).unwrap()
        } else if self.gradient < palettes::PRESETS.len() {
            self.gradient
        } else {
            self.presets
                .keys()
                .position(|n| n == &selected)
                .map_or(0, |i| palettes::PRESETS.len() + i)
        };
        self.message = if add {
            format!("Saved gradient {label}")
        } else {
            format!("Removed gradient {label}")
        };
        Ok(())
    }

    pub fn cut_selection(&mut self, h: &mut dyn ClientHost) -> Result<(), String> {
        let file = self.capture_for_transfer(h)?;
        let source = self.source_cells(h, &file)?;
        self.send(
            h,
            Action::Transfer {
                source,
                blocks: Vec::new(),
            },
        )?;
        self.pending_cut = Some(file);
        Ok(())
    }

    pub fn move_selection(&mut self, h: &mut dyn ClientHost) -> Result<(), String> {
        let file = self.capture_for_transfer(h)?;
        let source = self.source_cells(h, &file)?;
        self.begin_placement_with(h, Placement::Free, Some(file))?;
        self.move_source = Some(source);
        Ok(())
    }

    fn capture_for_transfer(&self, h: &dyn ClientHost) -> Result<Schematic, String> {
        let file = self.capture(h)?;
        if file.cells.is_empty() {
            return Err("The copy options exclude every selected block".into());
        }
        if file.omitted != 0 {
            return Err("The selection contains block data that SCE cannot transfer safely".into());
        }
        if file.cells.len() > MAX_EDIT {
            return Err("Transfer supports at most 65,536 positions".into());
        }
        Ok(file)
    }

    fn source_cells(
        &self,
        h: &dyn ClientHost,
        file: &Schematic,
    ) -> Result<Vec<(Point, Voxel)>, String> {
        let bounds = self.bounds().ok_or("Select at least one block first")?;
        file.transformed(h, bounds.min, Transform::default(), true)
    }

    pub fn stack_preview(&mut self, h: &mut dyn ClientHost) -> Result<(), String> {
        use crate::selection_drag::Ray;
        let bounds = self.bounds().ok_or("Select at least one block to stack")?;
        let file = self.capture(h)?;
        if file.cells.is_empty() {
            return Err("The copy options exclude every selected block".into());
        }
        let direction = STACK_DIRECTIONS[self.stack_direction].1.unwrap_or_else(|| {
            let direction = Ray::player(h).map_or([0., 0., 1.], |ray| ray.direction);
            let axis = if direction[0].abs() > direction[2].abs() {
                0
            } else {
                2
            };
            let mut step = [0; 3];
            step[axis] = if direction[axis] < 0. { -1 } else { 1 };
            step
        });
        let stacked = stack_file(file, self.stack_count, direction)?;
        self.begin_placement_with(h, Placement::Stack, Some(stacked))?;
        self.move_anchor(h, bounds.min);
        self.dialog = None;
        Ok(())
    }

    pub fn set_clipboard(&mut self, schematic: Schematic) {
        self.message = format!("Copied {} positions", schematic.cells.len());
        self.clipboard = Some(schematic);
        self.end_placement();
    }

    pub fn open_dialog(&mut self, h: &dyn ClientHost, dialog: Dialog) -> Result<(), String> {
        self.saving = if dialog == Dialog::Save {
            let file = self.capture(h)?;
            if file.cells.is_empty() {
                return Err("The copy options exclude every selected block".into());
            }
            Some(file)
        } else {
            None
        };
        if matches!(dialog, Dialog::Save | Dialog::Open) {
            self.refresh_library(h)?;
        }
        self.dialog = Some(dialog);
        self.pick = None;
        self.input.clear();
        self.file_selected = None;
        self.overwrite = None;
        self.file_page = 0;
        self.file_type = FileType::Sponge;
        self.close_pending = h.mod_screen() == Some(CLIENT_ID);
        self.open_pending = true;
        Ok(())
    }

    pub fn close_dialog(&mut self, _: &dyn ClientHost) {
        self.dialog = None;
        self.pick = None;
        self.overwrite = None;
        self.saving = None;
        self.close_pending = true;
    }

    pub fn choose_file(&mut self, index: usize) {
        let Some(file) = self.library_files.get(index) else {
            return;
        };
        self.file_selected = Some(index);
        self.overwrite = None;
        if self.dialog == Some(Dialog::Save) {
            self.input = file
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            self.file_type = if file
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("litematic"))
            {
                FileType::Litematica
            } else {
                FileType::Sponge
            };
        }
    }

    pub fn confirm_file(&mut self, h: &mut dyn ClientHost, overwrite: bool) -> Result<(), String> {
        if self.dialog == Some(Dialog::Open) {
            let path = self
                .file_selected
                .and_then(|i| self.library_files.get(i))
                .ok_or("Select a schematic")?;
            let file = Schematic::load(path, h)?;
            self.set_clipboard(file);
            self.close_dialog(h);
            self.tab = crate::Tab::Clipboard;
            self.open_pending = true;
            return Ok(());
        }
        let snapshot = self.saving.as_ref().ok_or("No selection to save")?;
        let label = self.input.trim();
        if label.is_empty()
            || label.len() > 120
            || label.starts_with('.')
            || label.chars().any(|c| c.is_control() || "/\\:".contains(c))
        {
            return Err("Enter a file name without path separators".into());
        }
        let path = self
            .file_selected
            .and_then(|i| self.library_files.get(i))
            .filter(|file| {
                file.file_stem().is_some_and(|s| s == label)
                    && file
                        .extension()
                        .is_some_and(|s| s.eq_ignore_ascii_case(self.file_type.extension()))
            })
            .cloned()
            .unwrap_or_else(|| {
                crate::library(h).join(format!("{label}.{}", self.file_type.extension()))
            });
        if path.exists() && !overwrite {
            self.overwrite = Some(path);
            return Ok(());
        }
        if overwrite && self.overwrite.as_ref() != Some(&path) {
            return Err("Confirm the current file name before overwriting".into());
        }
        snapshot.save_as(&path, overwrite)?;
        self.message = format!(
            "Saved {}",
            path.file_name().unwrap_or_default().to_string_lossy()
        );
        let _ = h.chat_line(Text::literal(format!("SCE · {}", self.message)));
        self.close_dialog(h);
        Ok(())
    }

    pub fn begin_placement(
        &mut self,
        h: &mut dyn ClientHost,
        placement: Placement,
    ) -> Result<(), String> {
        self.begin_placement_with(h, placement, None)
    }

    pub fn begin_placement_with(
        &mut self,
        h: &mut dyn ClientHost,
        placement: Placement,
        primitive: Option<Schematic>,
    ) -> Result<(), String> {
        let file = primitive
            .as_ref()
            .or(self.clipboard.as_ref())
            .filter(|s| !s.cells.is_empty())
            .ok_or("Copy Something First")?;
        let top = match placement {
            Placement::A => Some(self.a.ok_or("Select A first")?),
            Placement::B => Some(self.b.ok_or("Select B first")?),
            _ => None,
        };
        let anchor = top
            .map(|point| pin(file, Transform::default(), point, [0; 3]))
            .transpose()?;
        self.move_source = None;
        self.anchor = anchor;
        self.placement = Some(placement);
        self.placement_schematic = primitive;
        self.placement_offset = [0; 3];
        self.transform = Default::default();
        self.refresh_placement_contact(h);
        self.drag = None;
        self.guide.disconnect();
        self.guide.visible = true;
        self.message.clear();
        crate::native_controls::set_placing(true);
        self.close_pending = h.mod_screen() == Some(CLIENT_ID);
        if self.anchor.is_some() {
            self.rebuild_guide(h);
        } else {
            self.follow_placement(h);
        }
        Ok(())
    }

    fn placement_file(&self) -> Option<&Schematic> {
        self.placement_schematic
            .as_ref()
            .or(self.clipboard.as_ref())
    }

    pub fn follow_placement(&mut self, h: &dyn ClientHost) -> bool {
        if self.placement != Some(Placement::Free) {
            return false;
        }
        let Some(hit) = h.raycast(crate::selection_drag::REACH) else {
            return false;
        };
        let point = [hit.block_x, hit.block_y, hit.block_z];
        let Some(ray) = crate::selection_drag::Ray::player(h) else {
            return false;
        };
        let normal = match h.crosshair_target() {
            Some(CrosshairTarget::Block { pos, hit, .. }) if [pos.x, pos.y, pos.z] == point => {
                hit.face
            }
            _ => {
                let Some((axis, high, _)) = ray.face(Bounds::between(point, point)) else {
                    return false;
                };
                let mut normal = [0; 3];
                normal[axis] = if high { 1 } else { -1 };
                normal
            }
        };
        let Some(surface) = schematic::add(point, normal) else {
            return false;
        };
        let pivot = self.placement_contact.pivot(ray, surface);
        let Some(anchor) = schematic::add(surface, pivot.map(i32::saturating_neg))
            .and_then(|point| schematic::add(point, self.placement_offset))
        else {
            return false;
        };
        self.move_anchor(h, anchor);
        true
    }

    fn move_anchor(&mut self, h: &dyn ClientHost, anchor: Point) {
        if self.anchor != Some(anchor) {
            if let Some(previous) = self.anchor.replace(anchor) {
                self.guide
                    .translate(std::array::from_fn(|i| anchor[i] - previous[i]));
            } else {
                self.rebuild_guide(h);
            }
        }
    }

    fn refresh_placement_contact(&mut self, h: &dyn ClientHost) {
        self.placement_contact = self
            .placement_file()
            .and_then(|file| {
                file.transformed(h, [0; 3], self.transform, file.cells.len() <= MAX_EDIT)
                    .ok()
            })
            .map_or_else(PlacementContact::default, |cells| {
                PlacementContact::from_cells(&cells)
            });
    }

    pub fn placement_transformed(&mut self, h: &dyn ClientHost) {
        if self.wand_preview.is_some() {
            self.wand_transform = self.transform;
        }
        self.refresh_placement_contact(h);
        let pinned = match self.placement {
            Some(Placement::A) => self.a,
            Some(Placement::B) => self.b,
            _ => None,
        };
        if let Some((file, point)) = self.placement_file().zip(pinned) {
            match pin(file, self.transform, point, self.placement_offset) {
                Ok(anchor) => self.anchor = Some(anchor),
                Err(error) => {
                    self.anchor = None;
                    self.guide.disconnect();
                    self.message = error;
                    return;
                }
            }
        }
        self.follow_placement(h);
        self.rebuild_guide(h);
    }

    pub fn rebuild_guide(&mut self, h: &dyn ClientHost) {
        let Some((file, anchor)) = self.placement_file().zip(self.anchor) else {
            return;
        };
        let show_air = file.cells.len() <= MAX_EDIT;
        match file.transformed(h, anchor, self.transform, show_air) {
            Ok(cells) => self.guide.replace(h, cells, show_air),
            Err(e) => {
                self.guide.disconnect();
                self.message = e;
            }
        }
    }

    pub fn lock_anchor(&mut self, h: &dyn ClientHost) {
        if self.placement == Some(Placement::Free) {
            if self.anchor.is_some() {
                self.placement = Some(Placement::Locked);
            }
        } else {
            self.placement = Some(Placement::Free);
            self.placement_offset = [0; 3];
            self.follow_placement(h);
        }
    }

    pub fn nudge(&mut self, h: &dyn ClientHost, mut delta: Point) {
        if matches!(self.placement, Some(Placement::Free | Placement::Locked))
            && let Some([yaw, _]) = h.local_player().and_then(|p| p.entity().rotation(h))
        {
            delta = view_nudge(delta, yaw);
        }
        if self.placement == Some(Placement::Free) {
            if let Some(offset) = schematic::add(self.placement_offset, delta) {
                self.placement_offset = offset;
            }
            if self.follow_placement(h) {
                return;
            }
        }
        if let Some(anchor) = self.anchor.and_then(|p| schematic::add(p, delta)) {
            if matches!(self.placement, Some(Placement::A | Placement::B))
                && let Some(offset) = schematic::add(self.placement_offset, delta)
            {
                self.placement_offset = offset;
            }
            self.move_anchor(h, anchor);
        }
    }

    pub fn end_placement(&mut self) {
        crate::native_controls::set_placing(false);
        self.placement = None;
        self.move_source = None;
        self.wand_preview = None;
        self.placement_schematic = None;
        self.placement_contact = PlacementContact::default();
        self.anchor = None;
        self.guide.disconnect();
    }

    pub fn commit_placement(&mut self, h: &mut dyn ClientHost) -> Result<(), String> {
        if !crate::command_allowed(h) {
            let text = "Requires Creative mode or OP to place.";
            let _ = h.chat_line(Text::literal(text));
            return Err(text.into());
        }
        if self.placement == Some(Placement::Free) && !self.follow_placement(h) {
            return Err("Aim at a block within 200 blocks".into());
        }
        let file = self.placement_file().ok_or("Copy Something First")?;
        let anchor = self
            .anchor
            .ok_or("Aim at a block or lock an anchor first")?;
        if file.cells.len() > MAX_EDIT {
            return Err("World placement supports at most 65,536 positions".into());
        }
        let blocks = file.transformed(h, anchor, self.transform, true)?;
        let selected = ((self.select_pasted || self.move_source.is_some())
            && self.wand_preview.is_none())
        .then(|| crate::guide::bounds(blocks.iter().map(|(position, _)| *position)))
        .flatten();
        let action = match &self.move_source {
            Some(source) => Action::Transfer {
                source: source.clone(),
                blocks,
            },
            None => Action::Place { blocks },
        };
        self.send(h, action)?;
        self.pasted_bounds = selected;
        Ok(())
    }

    pub fn build_list(&mut self, h: &mut dyn ClientHost) -> Result<(), String> {
        let file = self.clipboard.as_ref().ok_or("Copy Something First")?;
        let mut counts = BTreeMap::<&str, usize>::new();
        for voxel in file.cells.values().filter(|v| !edit::is_air(&v.state)) {
            *counts.entry(edit::block(&voxel.state)).or_default() += 1;
        }
        self.build_rows = counts
            .into_iter()
            .map(|(id, count)| format!("{} × {count}", name(id)))
            .collect();
        self.build_rows.sort();
        if self.build_rows.is_empty() {
            return Err("The clipboard contains no non-air blocks".into());
        }
        if h.local_player()
            .is_some_and(|p| p.is_creative(h) == Some(true))
            && self.build_rows.len() <= 700
            && self
                .grant(h, Grant::BuildList(self.build_rows.clone()))
                .is_ok()
        {
            return Ok(());
        }
        self.open_dialog(h, Dialog::BuildList)
    }
}

pub fn build_book(h: &dyn Host, rows: &[String]) -> Result<ItemStack, String> {
    if rows.is_empty() || rows.len() > 700 || rows.iter().any(|row| row.len() > 256) {
        return Err("Build List is too large for one book".into());
    }
    let item = Identifier::parse("minecraft:written_book")
        .ok()
        .and_then(|id| h.item_key(&id))
        .ok_or("Written book unavailable")?;
    let mut book = ItemStack::of(item);
    let pages = rows
        .chunks(7)
        .map(|rows| Tag::compound([("raw", Tag::String(rows.join("\n").as_str().into()))]))
        .collect();
    let content = Tag::compound([
        (
            "title",
            Tag::compound([("raw", Tag::String("SCE Build List".into()))]),
        ),
        ("author", Tag::String("Sunrise Creative Editor".into())),
        ("pages", Tag::List(pages)),
        ("resolved", Tag::Byte(1)),
    ]);
    book.apply_components(&[("minecraft:written_book_content".into(), content)].into())
        .map_err(|e| format!("Could not create the build list book: {e:?}"))?;
    Ok(book)
}

#[cfg(test)]
mod placement_tests {
    use super::*;
    use crate::selection_drag::Ray;

    #[test]
    fn block_search_matches_inside_names_and_accepts_spaces() {
        let mut state = State {
            registry: [
                "minecraft:cobblestone_wall",
                "minecraft:mossy_cobblestone_wall",
                "minecraft:polished_blackstone_brick_wall",
                "minecraft:wall_torch",
                "minecraft:wool",
            ]
            .map(str::to_owned)
            .into(),
            input: "WaLL".into(),
            ..Default::default()
        };
        assert_eq!(
            state.suggestions(),
            [
                "minecraft:wall_torch",
                "minecraft:cobblestone_wall",
                "minecraft:mossy_cobblestone_wall",
                "minecraft:polished_blackstone_brick_wall"
            ]
        );
        state.input = "cobblestone   wall".into();
        assert_eq!(
            state.suggestions(),
            [
                "minecraft:cobblestone_wall",
                "minecraft:mossy_cobblestone_wall"
            ]
        );
    }

    #[test]
    fn nudges_are_relative_to_the_nearest_heading() {
        assert_eq!(view_nudge([1, 0, 0], 0.), [-1, 0, 0]);
        assert_eq!(view_nudge([0, 0, -1], 89.), [-1, 0, 0]);
        assert_eq!(view_nudge([0, 0, -1], -91.), [1, 0, 0]);
        assert_eq!(view_nudge([0, 1, 0], 114.), [0, 1, 0]);
    }

    #[test]
    fn reticle_contacts_the_near_voxel_on_the_visible_layer() {
        let cells = [[0, 0, 0], [2, 0, 0], [1, 4, 2]].map(|p| {
            (
                p,
                Voxel {
                    state: "minecraft:stone".into(),
                    decoration: None,
                },
            )
        });
        let shape = PlacementContact::from_cells(&cells);
        let surface = [10, 15, 30];
        for (x, hit) in [(1., [0, 0, 0]), (20., [2, 0, 0])] {
            assert_eq!(
                shape.pivot(
                    Ray {
                        origin: [x, 20., 30.],
                        direction: [0., -0.4, 1.]
                    },
                    surface
                ),
                hit
            );
        }
        assert_eq!(
            shape.pivot(
                Ray {
                    origin: [1., 3., 30.],
                    direction: [0., 0.4, 1.]
                },
                surface
            ),
            [1, 4, 2]
        );
    }
}
