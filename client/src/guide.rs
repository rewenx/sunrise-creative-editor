use crate::{State, decoration, edit, protocol::*};
use mod_api::*;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

const DRAWS: usize = 6_000;
const SCANS: usize = 2_048;

#[derive(Default)]
pub struct Guide {
    pub visible: bool,
    pub layers: u8,
    pub low: i32,
    pub high: i32,
    pub materials: bool,
    pub inspect: bool,
    pub info: String,
    cells: Vec<Ghost>,
    buckets: BTreeMap<(i32, i32), Vec<usize>>,
    scan: usize,
    pulse_from: Option<std::time::Instant>,
    removal_outline: Vec<(Point, Point)>,
    removals: usize,
    counts: [usize; 6],
    totals: BTreeMap<String, usize>,
    visible_totals: BTreeMap<String, usize>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Status {
    #[default]
    Unverified,
    Match,
    Missing,
    Block,
    State,
    Unresolved,
}

impl Status {
    fn removal(self) -> bool {
        matches!(self, Self::Block | Self::State)
    }
}

struct Ghost {
    point: Point,
    material: Option<String>,
    expected: Option<BlockState>,
    color: u32,
    shapes: Arc<[[f64; 6]]>,
    model: Option<ModelRef>,
    status: Status,
    data: Option<Vec<u8>>,
    state_name: String,
    erase: bool,
}

impl Guide {
    pub fn ready(&self) -> bool {
        !self.cells.is_empty()
    }

    pub fn layer_label(&self) -> String {
        match self.layers {
            1 => format!("Layer Y={}", self.low),
            2 => format!(
                "Layers Y={}–{}",
                self.low.min(self.high),
                self.high.max(self.low)
            ),
            _ => "All layers".into(),
        }
    }

    fn includes(&self, y: i32) -> bool {
        match self.layers {
            1 => self.low == y,
            2 => (self.low.min(self.high)..=self.high.max(self.low)).contains(&y),
            _ => true,
        }
    }

    pub fn invalidate_view(&mut self) {
        self.visible_totals.clear();
        for cell in &self.cells {
            if self.includes(cell.point[1])
                && let Some(item) = &cell.material
            {
                *self.visible_totals.entry(item.clone()).or_default() += 1;
            }
        }
    }

    pub fn disconnect(&mut self) {
        self.visible = false;
        self.pulse_from = None;
        self.removal_outline.clear();
        self.removals = 0;
        self.cells.clear();
        self.buckets.clear();
        self.counts = [0; 6];
        self.totals.clear();
        self.visible_totals.clear();
        self.info.clear();
    }

    pub fn replace(&mut self, h: &dyn ClientHost, cells: Vec<(Point, Voxel)>, preview_air: bool) {
        if preview_air && cells.iter().any(|(_, voxel)| edit::is_air(&voxel.state)) {
            self.pulse_from.get_or_insert_with(std::time::Instant::now);
        } else {
            self.pulse_from = None;
        }
        self.cells.clear();
        self.buckets.clear();
        self.scan = 0;
        self.removals = 0;
        self.counts = [0; 6];
        self.totals.clear();
        let lowest = cells.iter().map(|(p, _)| p[1]).min().unwrap_or(0);
        if self.layers == 0 {
            self.low = lowest;
            self.high = lowest;
        }
        let mut palettes = HashMap::new();
        for (point, voxel) in cells {
            let (expected, color, shapes, model) =
                palettes.entry(voxel.state.clone()).or_insert_with(|| {
                    let state = h.block_state_id(&voxel.state);
                    let color = state
                        .and_then(|id| h.block_states().map_color(id))
                        .and_then(|id| {
                            h.block_states()
                                .map_color_rgba(id.saturating_mul(4).saturating_add(2))
                        })
                        .map_or(0x66adc8e0, |[r, g, b, _]| {
                            0x73000000 | u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)
                        });
                    let shape = state
                        .and_then(|s| s.outline(&h.block_states()))
                        .filter(|shape| !shape.is_empty())
                        .map_or_else(
                            || vec![[0.02, 0.02, 0.02, 0.98, 0.98, 0.98]],
                            |shapes| shapes.to_vec(),
                        );
                    let model = state.and_then(|id| h.render_assets().block_state_model(id).ok());
                    (state, color, Arc::<[[f64; 6]]>::from(shape), model)
                });
            let erase = preview_air && edit::is_air(&voxel.state);
            let material = if !erase
                && !voxel.state.contains("half=upper")
                && !voxel.state.contains("part=head")
            {
                Some(material_name(&voxel.state))
            } else {
                None
            };
            if let Some(item) = &material {
                *self.totals.entry(item.clone()).or_default() += 1;
            }
            let status = if expected.is_some() {
                Status::Unverified
            } else {
                Status::Unresolved
            };
            let chunk = (point[0].div_euclid(16), point[2].div_euclid(16));
            self.buckets
                .entry(chunk)
                .or_default()
                .push(self.cells.len());
            self.counts[status as usize] += 1;
            self.cells.push(Ghost {
                point,
                material,
                expected: *expected,
                color: *color,
                shapes: Arc::clone(shapes),
                model: *model,
                status,
                data: voxel.decoration,
                state_name: voxel.state,
                erase,
            });
        }
        self.removal_outline = outline(
            self.cells
                .iter()
                .filter(|cell| cell.erase)
                .map(|cell| cell.point),
        );
        self.invalidate_view();
    }

    pub fn translate(&mut self, delta: Point) {
        self.buckets.clear();
        self.counts = [0; 6];
        self.removals = 0;
        self.scan = 0;
        for (start, end) in &mut self.removal_outline {
            for (axis, change) in delta.into_iter().enumerate() {
                start[axis] += change;
                end[axis] += change;
            }
        }
        for (i, cell) in self.cells.iter_mut().enumerate() {
            for (coordinate, change) in cell.point.iter_mut().zip(delta) {
                *coordinate += change;
            }
            cell.status = if cell.expected.is_some() {
                Status::Unverified
            } else {
                Status::Unresolved
            };
            self.counts[cell.status as usize] += 1;
            let chunk = (cell.point[0].div_euclid(16), cell.point[2].div_euclid(16));
            self.buckets.entry(chunk).or_default().push(i);
        }
    }

    pub fn tick(&mut self, h: &dyn ClientHost, level: LevelRef) {
        if self.cells.is_empty() {
            return;
        }
        let len = self.cells.len();
        for _ in 0..len.min(SCANS) {
            let cell = &mut self.cells[self.scan];
            self.scan = (self.scan + 1) % len;
            let loaded = level.is_loaded(h, cell.point);
            let status = match (cell.expected, loaded) {
                (None, _) => Status::Unresolved,
                (_, false) => Status::Unverified,
                (Some(expected), true) => match level.block_state(h, cell.point) {
                    None => Status::Unverified,
                    Some(found) if found == expected => Status::Match,
                    Some(found) if h.block_states().is_air(found) == Some(true) => Status::Missing,
                    Some(found) if found.block() == expected.block() => Status::State,
                    _ => Status::Block,
                },
            };
            if status != cell.status {
                if cell.erase {
                    self.removals -= usize::from(cell.status.removal());
                    self.removals += usize::from(status.removal());
                }
                self.counts[cell.status as usize] -= 1;
                self.counts[status as usize] += 1;
                cell.status = status;
            }
        }
        if self.inspect {
            let pointed = match h.crosshair_target() {
                Some(CrosshairTarget::Block { pos, .. }) => Some([pos.x, pos.y, pos.z]),
                _ => None,
            };
            let item = self
                .cells
                .iter()
                .find(|c| pointed == Some(c.point))
                .filter(|c| c.data.is_some())
                .or_else(|| self.cells.iter().find(|c| c.data.is_some()));
            self.info = item.map_or_else(
                || "No sign text or banner patterns in this schematic".into(),
                |c| {
                    let data =
                        decoration::decode(edit::block(&c.state_name), c.data.as_deref().unwrap())
                            .ok();
                    let detail = data.as_ref().map(decorative_summary).unwrap_or_default();
                    format!("{:?}  {detail}", c.point)
                },
            );
        }
    }

    pub fn summary(&self) -> String {
        format!(
            "{} missing · {} wrong blocks · {} wrong states",
            self.counts[Status::Missing as usize],
            self.counts[Status::Block as usize],
            self.counts[Status::State as usize]
        )
    }

    pub fn unchecked(&self) -> String {
        format!(
            "{} unverified · {} unresolved",
            self.counts[Status::Unverified as usize],
            self.counts[Status::Unresolved as usize]
        )
    }

    pub fn material_rows(&self) -> impl Iterator<Item = (&str, usize, usize)> {
        self.totals.iter().map(|(name, &total)| {
            (
                name.as_str(),
                total,
                self.visible_totals.get(name).copied().unwrap_or_default(),
            )
        })
    }

    pub fn draw(&self, camera: [f64; 3], draw: &mut dyn WorldDrawContext) {
        if !self.visible || self.cells.is_empty() {
            return;
        }
        let cx = (camera[0] as i32).div_euclid(16);
        let cz = (camera[2] as i32).div_euclid(16);
        let mut quads = Vec::new();
        let mut lines = Vec::new();
        let mut rendered = 0;
        let mut models: HashMap<ModelRef, Vec<ModelInstance>> = HashMap::new();
        for dx in -13..=13 {
            for dz in -13..=13 {
                let Some(bucket) = self.buckets.get(&(cx + dx, cz + dz)) else {
                    continue;
                };
                for i in bucket {
                    let cell = &self.cells[*i];
                    if !self.includes(cell.point[1])
                        || (!cell.erase && cell.status == Status::Match)
                    {
                        continue;
                    }
                    if (f64::from(cell.point[1]) - camera[1]).abs() > 205.0 {
                        continue;
                    }
                    if rendered >= DRAWS {
                        break;
                    }
                    rendered += 1;
                    let p = cell.point.map(f64::from);
                    if cell.erase {
                        let low = p.map(|v| v - 0.008);
                        let high = p.map(|v| v + 1.008);
                        if !cell.status.removal() {
                            if matches!(cell.status, Status::Missing | Status::Match) {
                                box_quads(low, high, 0x214ddcc9, &mut quads);
                            }
                            if lines.len() < 12_000 {
                                box_edges(low, high, 0x866be2d7, 1., &mut lines);
                            }
                        }
                        continue;
                    }
                    let (fill, edge) = match cell.status {
                        Status::Block => (0x61fc6571, Some(0xfffc6571)),
                        Status::State => (0x61ffbe5e, Some(0xffffbe5e)),
                        Status::Unresolved => (0x658a66fc, Some(0xffa88afc)),
                        Status::Unverified => (0x435680a0, None),
                        _ => (cell.color, None),
                    };
                    if let Some(model) = cell.model {
                        let tint = if cell.status == Status::Unverified {
                            0x48ffffff
                        } else {
                            0x73ffffff
                        };
                        models
                            .entry(model)
                            .or_default()
                            .push(ModelInstance::at(p, u32::MAX).with_color(tint));
                    } else {
                        for shape in cell.shapes.iter().take(8) {
                            // Inset slightly to avoid coplanar seams against the live terrain.
                            let low = std::array::from_fn(|i| p[i] + shape[i] + 0.004);
                            let high = std::array::from_fn(|i| p[i] + shape[i + 3] - 0.004);
                            box_quads(low, high, fill, &mut quads);
                        }
                    }
                    if let Some(edge) = edge
                        && lines.len() < 12_000
                    {
                        box_edges(
                            p.map(|v| v - 0.007),
                            p.map(|v| v + 1.007),
                            edge,
                            1.1,
                            &mut lines,
                        );
                    }
                }
            }
        }
        for (model, instances) in models {
            let _ = draw.draw_model_instances(model, &instances);
        }
        let _ = draw.quads(&quads);
        let _ = draw.lines(&lines);
        if self.removals != 0
            && let Some(started) = self.pulse_from
        {
            let pulse =
                ((started.elapsed().as_secs_f32() * std::f32::consts::TAU / 1.65).cos() + 1.) * 0.5;
            let alpha = (104. + pulse * 151.) as u32;
            let perimeter: Vec<_> = self
                .removal_outline
                .iter()
                .filter(|(start, end)| {
                    (0..3).all(|axis| {
                        f64::from(start[axis]) <= camera[axis] + 208.
                            && f64::from(end[axis]) >= camera[axis] - 208.
                    })
                })
                .take(DRAWS * 2)
                .map(|(start, end)| {
                    WorldLine::new(
                        start.map(f64::from),
                        end.map(f64::from),
                        alpha << 24 | 0xf94851,
                        1.6 + pulse * 1.6,
                        WorldDepth::ThroughWalls,
                    )
                })
                .collect();
            let _ = draw.lines(&perimeter);
        }
    }
}

fn outline(points: impl Iterator<Item = Point>) -> Vec<(Point, Point)> {
    let voxels: HashSet<_> = points.collect();
    let mut edges = HashMap::<_, u8>::new();
    for point in &voxels {
        for normal in 0..3 {
            for side in 0..2 {
                let mut neighbor = *point;
                neighbor[normal] += if side == 0 { -1 } else { 1 };
                if voxels.contains(&neighbor) {
                    continue;
                }
                let face = 1 << (normal * 2 + side);
                for along in (0..3).filter(|&axis| axis != normal) {
                    let across = 3 - normal - along;
                    for offset in 0..2 {
                        let mut edge = *point;
                        edge[normal] += side as i32;
                        edge[across] += offset;
                        // Adjacent faces in the same plane cancel their shared edge.
                        *edges.entry((along, edge)).or_default() ^= face;
                    }
                }
            }
        }
    }
    let mut edges: Vec<_> = edges
        .into_iter()
        .filter(|(_, faces)| *faces != 0)
        .map(|((axis, p), _)| (axis, p[(axis + 1) % 3], p[(axis + 2) % 3], p[axis]))
        .collect();
    edges.sort_unstable();
    let mut lines: Vec<(Point, Point)> = Vec::new();
    for (axis, u, v, coordinate) in edges {
        let mut start = [0; 3];
        start[axis] = coordinate;
        start[(axis + 1) % 3] = u;
        start[(axis + 2) % 3] = v;
        let mut end = start;
        end[axis] += 1;
        if let Some((previous, tip)) = lines.last_mut()
            && *tip == start
            && previous[axis] != tip[axis]
        {
            *tip = end;
        } else {
            lines.push((start, end));
        }
    }
    lines
}

fn material_name(name: &str) -> String {
    let id = edit::block(name);
    if let Some(name) = id.strip_suffix("_wall_sign") {
        format!("{name}_sign")
    } else if let Some(name) = id.strip_suffix("_wall_hanging_sign") {
        format!("{name}_hanging_sign")
    } else if let Some(name) = id.strip_suffix("_wall_banner") {
        format!("{name}_banner")
    } else if let Some(name) = id.strip_suffix("wall_torch") {
        format!("{name}torch")
    } else {
        id.into()
    }
}

fn decorative_summary(data: &Compound) -> String {
    let mut lines = Vec::new();
    for side in ["front_text", "back_text"] {
        if let Some(Tag::Compound(face)) = data.get(&side.into())
            && let Some(Tag::List(strings)) = face.get(&"messages".into())
        {
            let joined = strings
                .iter()
                .filter_map(|s| match s {
                    Tag::String(text) => Some(text.to_string_lossy()),
                    _ => None,
                })
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" / ");
            if !joined.is_empty() {
                lines.push(joined);
            }
        }
    }
    if let Some(Tag::List(patterns)) = data.get(&"patterns".into()) {
        for pattern in patterns {
            if let (Some(Tag::String(color)), Some(Tag::String(id))) =
                (pattern.get("color"), pattern.get("pattern"))
            {
                lines.push(format!(
                    "{} {}",
                    color.to_string_lossy(),
                    id.to_string_lossy().replace("minecraft:", "")
                ));
            }
        }
    }
    if lines.is_empty() {
        "Blank decoration".into()
    } else {
        lines.join(" · ")
    }
}

pub fn bounds(points: impl Iterator<Item = Point>) -> Option<Bounds> {
    let mut points = points;
    let first = points.next()?;
    Some(points.fold(Bounds::between(first, first), |mut bounds, p| {
        for (i, v) in p.into_iter().enumerate() {
            bounds.min[i] = bounds.min[i].min(v);
            bounds.max[i] = bounds.max[i].max(v);
        }
        bounds
    }))
}

pub fn selection(s: &State, camera: [f64; 3], draw: &mut dyn WorldDrawContext) {
    let mut lines = Vec::new();
    let mut quads = Vec::new();
    let [a, b] = s.render_corners();
    let dragging = s.drag.is_some();
    if let Some(a) = a {
        let bounds = Bounds::between(a, b.unwrap_or(a));
        let color = s.settings.color(2) & 0xffffff;
        let low = bounds.min.map(|v| f64::from(v) - 0.025);
        let high = bounds.max.map(|v| f64::from(v) + 1.025);
        let (edge, fill, width) = if dragging {
            (0xff000000, 0x38000000, 2.4)
        } else {
            (0xdc000000, 0x12000000, 1.4)
        };
        box_edges(low, high, color | edge, width, &mut lines);
        box_quads(low, high, color | fill, &mut quads);
    }
    for (i, (point, label, hint)) in [
        (a, "A", "Left-Click to choose a new point A."),
        (b, "B", "Shift-Left-Click to choose a new point B."),
    ]
    .into_iter()
    .enumerate()
    {
        if let Some(p) = point {
            let color = s.settings.color(i);
            let center = p.map(|v| f64::from(v) + 0.5);
            let options = NameTagOptions::new(false, true, 0xff);
            let _ = draw.name_tag(
                [center[0], center[1] + 0.72, center[2]],
                &Text::literal(label),
                options,
            );
            if center
                .into_iter()
                .zip(camera)
                .map(|(a, b)| (a - b).powi(2))
                .sum::<f64>()
                <= 36.
            {
                let _ = draw.name_tag(
                    [center[0], center[1] + 0.44, center[2]],
                    &Text::literal(hint),
                    options,
                );
            }
            box_edges(
                p.map(|v| f64::from(v) - 0.017),
                p.map(|v| f64::from(v) + 1.017),
                color,
                if dragging { 3. } else { 2.4 },
                &mut lines,
            );
            box_quads(
                p.map(|v| f64::from(v) - 0.013),
                p.map(|v| f64::from(v) + 1.013),
                color & 0x00ffffff | if dragging { 0x59000000 } else { 0x35000000 },
                &mut quads,
            );
        }
    }
    let _ = draw.quads(&quads);
    let _ = draw.lines(&lines);
}

fn corners(low: [f64; 3], high: [f64; 3]) -> [[f64; 3]; 8] {
    std::array::from_fn(|n| {
        std::array::from_fn(|axis| {
            if n & (1 << axis) == 0 {
                low[axis]
            } else {
                high[axis]
            }
        })
    })
}

fn box_edges(low: [f64; 3], high: [f64; 3], color: u32, width: f32, out: &mut Vec<WorldLine>) {
    let c = corners(low, high);
    for i in 0..8 {
        for shift in [1, 2, 4] {
            if i & shift == 0 {
                out.push(WorldLine::new(
                    c[i],
                    c[i | shift],
                    color,
                    width,
                    WorldDepth::Tested,
                ));
            }
        }
    }
}

#[cfg(test)]
mod outline_tests {
    use super::*;

    #[test]
    fn outline_merges_box_edges_and_keeps_concave_perimeters() {
        let volume = Bounds::between([-1, 1, -3], [1, 4, 1]);
        let cuboid = outline(volume.cells());
        assert_eq!(cuboid.len(), 12);
        let border = outline(volume.cells().filter(|p| p[0] != 0 || p[2] != -1));
        assert_eq!(border.len(), 24);
        assert!(border.contains(&([0, 1, -1], [0, 5, -1])));
    }
}

fn box_quads(low: [f64; 3], high: [f64; 3], color: u32, out: &mut Vec<WorldQuad>) {
    let c = corners(low, high);
    for face in [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ] {
        out.push(WorldQuad::new(
            face.map(|i| c[i]),
            color,
            WorldDepth::Tested,
        ));
    }
}
