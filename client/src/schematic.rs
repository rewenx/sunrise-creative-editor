use crate::decoration;
use crate::edit::{AIR, block, is_air};
use crate::protocol::{Bounds, Point, Voxel};
use mod_api::{Compound, Host, NbtDataType, Tag};
use mod_flate::{Compression, read::GzDecoder, write::GzEncoder};
use std::collections::{BTreeMap, HashMap};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;

pub const MAX_CELLS: usize = 2_097_152;
const MAX_INPUT: u64 = 16 * 1024 * 1024;
const MAX_EXPANDED: u64 = 64 * 1024 * 1024;
const VOID: &str = "minecraft:structure_void";
const MAX_COORD: u32 = 30_000_000;
const CURRENT_DATA: i32 = 5023;

#[derive(Clone, Debug, Default)]
pub struct Schematic {
    pub cells: BTreeMap<Point, Voxel>,
    pub omitted: usize,
    pub extent: Option<Bounds>,
}

impl Schematic {
    pub fn bounds(&self) -> Option<Bounds> {
        if let Some(extent) = self.extent {
            return Some(extent);
        }
        let first = *self.cells.first_key_value()?.0;
        Some(
            self.cells
                .keys()
                .fold(Bounds::between(first, first), |mut b, p| {
                    for i in 0..3 {
                        b.min[i] = b.min[i].min(p[i]);
                        b.max[i] = b.max[i].max(p[i]);
                    }
                    b
                }),
        )
    }

    pub fn load(path: &Path, host: &dyn Host) -> Result<Self, String> {
        let file = File::open(path).map_err(display)?;
        if file.metadata().map_err(display)?.len() > MAX_INPUT {
            return Err("Compressed schematic exceeds 16 MiB".into());
        }
        let mut data = Vec::new();
        GzDecoder::new(file.take(MAX_INPUT + 1))
            .take(MAX_EXPANDED + 1)
            .read_to_end(&mut data)
            .map_err(display)?;
        if data.len() as u64 > MAX_EXPANDED {
            return Err("Expanded schematic exceeds 64 MiB".into());
        }
        if data.first() != Some(&10) || data.len() < 3 {
            return Err("Expected an NBT compound".into());
        }
        let root_name = usize::from(u16::from_be_bytes([data[1], data[2]]));
        let tail = 3 + root_name;
        if tail >= data.len() {
            return Err("Truncated NBT root".into());
        }
        data[tail - 1] = 10;
        let root = &data[tail - 1..];
        let (root_tag, used) =
            Tag::from_network_bytes(root, Some(128 * 1024 * 1024)).map_err(display)?;
        if used != root.len() {
            return Err("Trailing schematic data".into());
        }
        match path.extension().and_then(|s| s.to_str()) {
            Some(ext) if ext.eq_ignore_ascii_case("schem") => load_sponge(&root_tag, host),
            Some(ext) if ext.eq_ignore_ascii_case("litematic") => load_litematica(&root_tag, host),
            _ => Err("Choose a .schem or .litematic file".into()),
        }
    }

    pub fn save_as(&self, path: &Path, overwrite: bool) -> Result<(), String> {
        let root = if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("litematic"))
        {
            self.litematic(path)?
        } else {
            self.sponge()?
        };
        write_schematic(&root, path, overwrite)
    }

    fn sponge(&self) -> Result<Tag, String> {
        let b = self.bounds().ok_or("Nothing to save")?;
        let [w, h, l] = b.size().ok_or("Invalid schematic dimensions")?;
        if b.volume().is_none_or(|volume| volume > MAX_CELLS)
            || [w, h, l].iter().any(|n| *n > usize::from(u16::MAX))
        {
            return Err("Schematic bounds exceed the export limit".into());
        }
        let mut indices = HashMap::new();
        let mut palette = Compound::new();
        let mut bytes = Vec::new();
        let mut entities = Vec::new();
        for p in b.cells() {
            let state = self
                .cells
                .get(&p)
                .map_or(VOID, |voxel| voxel.state.as_str());
            let next = indices.len() as u32;
            let index = *indices.entry(state).or_insert_with(|| {
                palette.insert(state.into(), Tag::Int(next as i32));
                next
            });
            write_varint(index, &mut bytes);
            if let Some(data) = self
                .cells
                .get(&p)
                .and_then(|cell| cell.decoration.as_deref())
            {
                let id = block(state);
                let mut tag = decoration::decode(id, data)?;
                let kind = if id.ends_with("_hanging_sign") {
                    "minecraft:hanging_sign"
                } else if id.ends_with("_sign") {
                    "minecraft:sign"
                } else {
                    "minecraft:banner"
                };
                let mut entity = Compound::new();
                entity.insert("Id".into(), Tag::String(kind.into()));
                entity.insert(
                    "Pos".into(),
                    Tag::IntArray((0..3).map(|i| p[i] - b.min[i]).collect()),
                );
                tag.retain(|key, _| !decoration::is_metadata(key));
                entity.insert("Data".into(), Tag::Compound(tag));
                entities.push(Tag::Compound(entity));
            }
        }
        let blocks = Tag::compound([
            ("Palette", Tag::Compound(palette)),
            ("Data", Tag::ByteArray(bytes)),
            ("BlockEntities", Tag::List(entities)),
        ]);
        let root = Tag::compound([(
            "Schematic",
            Tag::compound([
                ("Version", Tag::Int(3)),
                ("DataVersion", Tag::Int(CURRENT_DATA)),
                ("Width", Tag::Short(w as i16)),
                ("Height", Tag::Short(h as i16)),
                ("Length", Tag::Short(l as i16)),
                ("Offset", Tag::IntArray(b.min.to_vec())),
                ("Blocks", blocks),
            ]),
        )]);
        Ok(root)
    }

    fn litematic(&self, path: &Path) -> Result<Tag, String> {
        let region = self.bounds().ok_or("Nothing to save")?;
        let size = region.size().ok_or("Invalid schematic dimensions")?;
        let count = region
            .volume()
            .filter(|&n| n <= MAX_CELLS)
            .ok_or("Schematic bounds exceed the export limit")?;
        let mut indices = HashMap::new();
        let mut palette = Vec::new();
        let mut cells = Vec::with_capacity(count);
        let mut entities = Vec::new();
        for p in region.cells() {
            let voxel = self.cells.get(&p);
            let state = voxel.map_or(VOID, |block| block.state.as_str());
            let index = *indices.entry(state).or_insert_with(|| {
                let index = palette.len();
                palette.push(state_tag(state));
                index
            });
            cells.push(index);
            if let Some(bytes) = voxel.and_then(|v| v.decoration.as_deref()) {
                let id = block(state);
                let mut nbt = decoration::decode(id, bytes)?;
                let kind = if id.ends_with("_hanging_sign") {
                    "minecraft:hanging_sign"
                } else if id.ends_with("_sign") {
                    "minecraft:sign"
                } else {
                    "minecraft:banner"
                };
                nbt.insert("id".into(), Tag::String(kind.into()));
                for (i, axis) in ["x", "y", "z"].into_iter().enumerate() {
                    nbt.insert(axis.into(), Tag::Int(p[i] - region.min[i]));
                }
                entities.push(Tag::Compound(nbt));
            }
        }
        let bits = (usize::BITS - (palette.len() - 1).leading_zeros()).max(2) as usize;
        let mut packed = vec![0_i64; (count * bits).div_ceil(64)];
        for (i, state) in cells.into_iter().enumerate() {
            let bit = i * bits;
            let (word, shift) = (bit / 64, bit % 64);
            packed[word] |= ((state as u64) << shift) as i64;
            if shift + bits > 64 {
                packed[word + 1] |= (state as u64 >> (64 - shift)) as i64;
            }
        }
        let size = size.map(|n| n as i32);
        let label = path.file_stem().unwrap_or_default().to_string_lossy();
        let metadata = Tag::compound([
            ("Name", Tag::String(label.as_ref().into())),
            ("Author", Tag::String("Sunrise Creative Editor".into())),
            ("Description", Tag::String("".into())),
            ("RegionCount", Tag::Int(1)),
            ("TotalVolume", Tag::Int(count as i32)),
            (
                "TotalBlocks",
                Tag::Int(self.cells.values().filter(|v| !is_air(&v.state)).count() as i32),
            ),
            ("EnclosingSize", vector_tag(size)),
            (
                "TimeCreated",
                Tag::Long(crate::protocol::now() as i64 * 1000),
            ),
            (
                "TimeModified",
                Tag::Long(crate::protocol::now() as i64 * 1000),
            ),
        ]);
        let region = Tag::compound([
            ("Position", vector_tag(region.min)),
            ("Size", vector_tag(size)),
            ("BlockStatePalette", Tag::List(palette)),
            ("BlockStates", Tag::LongArray(packed)),
            ("TileEntities", Tag::List(entities)),
            ("Entities", Tag::List(Vec::new())),
            ("PendingBlockTicks", Tag::List(Vec::new())),
            ("PendingFluidTicks", Tag::List(Vec::new())),
        ]);
        Ok(Tag::compound([
            ("Version", Tag::Int(7)),
            ("SubVersion", Tag::Int(1)),
            ("MinecraftDataVersion", Tag::Int(CURRENT_DATA)),
            ("Metadata", metadata),
            ("Regions", Tag::compound([("Selection", region)])),
        ]))
    }

    pub fn transformed(
        &self,
        host: &dyn Host,
        origin: Point,
        transform: Transform,
        include_air: bool,
    ) -> Result<Vec<(Point, Voxel)>, String> {
        let y_offset = self.bounds().map_or(0, |b| transform.y_offset(b));
        let mut states = HashMap::new();
        self.cells
            .iter()
            .filter(|(_, v)| include_air || !is_air(&v.state))
            .map(|(&p, v)| {
                let p = transform
                    .point(p, origin, y_offset)
                    .filter(|p| p.iter().all(|axis| axis.unsigned_abs() <= MAX_COORD))
                    .ok_or("Placement is out of range")?;
                let state = states.entry(v.state.as_str()).or_insert_with(|| {
                    let mapped = transform.state(&v.state);
                    if mapped != v.state && host.block_state_id(&mapped).is_none() {
                        v.state.clone()
                    } else {
                        mapped
                    }
                });
                Ok((
                    p,
                    Voxel {
                        state: state.clone(),
                        decoration: v.decoration.clone(),
                    },
                ))
            })
            .collect()
    }
}

fn vector_tag([x, y, z]: Point) -> Tag {
    Tag::compound([("x", Tag::Int(x)), ("y", Tag::Int(y)), ("z", Tag::Int(z))])
}

fn write_schematic(root: &Tag, path: &Path, overwrite: bool) -> Result<(), String> {
    let encoded = root.to_network_bytes().map_err(display)?;
    let mut gzip = GzEncoder::new(Vec::new(), Compression::default());
    gzip.write_all(&[10, 0, 0]).map_err(display)?;
    gzip.write_all(&encoded[1..]).map_err(display)?;
    let bytes = gzip.finish().map_err(display)?;
    if bytes.len() as u64 > MAX_INPUT {
        return Err("Compressed schematic exceeds 16 MiB".into());
    }
    let scratch = path.with_extension(format!("sce-{}.tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&scratch)
        .map_err(display)?;
    let result = (|| {
        file.write_all(&bytes)?;
        file.sync_all()?;
        if overwrite {
            std::fs::rename(&scratch, path)
        } else {
            std::fs::hard_link(&scratch, path)
        }
    })();
    if scratch.exists() {
        let _ = std::fs::remove_file(&scratch);
    }
    result.map_err(display)
}

fn display(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub fn add(a: Point, b: Point) -> Option<Point> {
    let p = [
        a[0].checked_add(b[0])?,
        a[1].checked_add(b[1])?,
        a[2].checked_add(b[2])?,
    ];
    p.iter().all(|c| c.unsigned_abs() <= MAX_COORD).then_some(p)
}

fn integer(tag: Option<&Tag>) -> Option<i32> {
    match tag? {
        Tag::Int(n) => Some(*n),
        Tag::Short(n) => Some(i32::from(*n)),
        _ => None,
    }
}

fn string(tag: Option<&Tag>) -> Option<String> {
    match tag? {
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}

fn vec3(tag: &Tag) -> Option<Point> {
    match tag {
        Tag::IntArray(coords) => coords.as_slice().try_into().ok(),
        Tag::Compound(_) => Some([
            integer(tag.get("x"))?,
            integer(tag.get("y"))?,
            integer(tag.get("z"))?,
        ]),
        _ => None,
    }
}

fn bounds(min: Point, dimensions: [usize; 3]) -> Result<Bounds, String> {
    let [w, h, l] = dimensions;
    if dimensions.contains(&0)
        || w.checked_mul(h)
            .and_then(|n| n.checked_mul(l))
            .is_none_or(|n| n > MAX_CELLS)
    {
        return Err("Schematic dimensions exceed the limit".into());
    }
    let max =
        add(min, [(w - 1) as i32, (h - 1) as i32, (l - 1) as i32]).ok_or("Region out of range")?;
    Ok(Bounds { min, max })
}

fn read_varints(data: &[u8], count: usize) -> Result<Vec<usize>, String> {
    let mut indices = Vec::with_capacity(count);
    let mut value = 0;
    let mut shift = 0;
    for &byte in data {
        if shift == 28 && byte > 15 {
            return Err("Oversized palette index".into());
        }
        value |= u32::from(byte & 127) << shift;
        if byte & 128 == 0 {
            if indices.len() == count {
                return Err("Extra block indices".into());
            }
            indices.push(value as usize);
            value = 0;
            shift = 0;
        } else {
            shift += 7;
        }
    }
    if shift != 0 || indices.len() != count {
        return Err("Truncated block indices".into());
    }
    Ok(indices)
}

fn write_varint(mut value: u32, out: &mut Vec<u8>) {
    while value >= 128 {
        out.push(value as u8 | 128);
        value >>= 7;
    }
    out.push(value as u8);
}

fn describe_state(state: &Tag) -> Option<String> {
    let mut name = string(state.get("Name"))?;
    if let Some(Tag::Compound(props)) = state.get("Properties") {
        let mut props = props
            .iter()
            .filter_map(|(k, v)| Some((k.to_string_lossy(), string(Some(v))?)))
            .collect::<Vec<_>>();
        props.sort();
        if !props.is_empty() {
            name.push('[');
            name.push_str(
                &props
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join(","),
            );
            name.push(']');
        }
    }
    Some(name)
}

fn state_tag(name: &str) -> Tag {
    let mut state = Compound::new();
    state.insert("Name".into(), Tag::String(block(name).into()));
    if let Some((_, props)) = name.split_once('[') {
        let vals = props.trim_end_matches(']').split(',').filter_map(|p| {
            let (k, v) = p.split_once('=')?;
            Some((k, Tag::String(v.into())))
        });
        state.insert("Properties".into(), Tag::compound(vals));
    }
    Tag::Compound(state)
}

fn upgrade_state(host: &dyn Host, state: &Tag, version: i32) -> Result<String, String> {
    let Tag::Compound(map) = state else {
        return Err("Invalid block palette entry".into());
    };
    if version > CURRENT_DATA {
        return Err("Schematic was saved in a newer Minecraft version".into());
    }
    if version != CURRENT_DATA {
        let fixed = host
            .upgrade_nbt(NbtDataType::BlockState, version, map.clone())
            .map_err(|e| format!("Block-state upgrade failed: {e:?}"))?;
        return describe_state(&Tag::Compound(fixed)).ok_or("Missing upgraded block name".into());
    }
    describe_state(state).ok_or("Missing block name".into())
}

fn store_decoration(
    file: &mut Schematic,
    p: Point,
    host: &dyn Host,
    entity: &Tag,
    version: i32,
    sponge: bool,
) {
    let Some(cell) = file.cells.get_mut(&p) else {
        return;
    };
    let id = block(&cell.state);
    if !decoration::supported(id) {
        file.omitted += 1;
        return;
    }
    let (Some(kind), Some(Tag::Compound(raw))) = (if sponge {
        (string(entity.get("Id")), entity.get("Data"))
    } else {
        (string(entity.get("id")), Some(entity))
    }) else {
        file.omitted += 1;
        return;
    };
    let mut raw = raw.clone();
    raw.insert("id".into(), Tag::String(kind.as_str().into()));
    let data = if version == CURRENT_DATA {
        Some(raw)
    } else {
        host.upgrade_nbt(NbtDataType::BlockEntity, version, raw)
            .ok()
    };
    let Some(data) = data else {
        file.omitted += 1;
        return;
    };
    cell.decoration = decoration::encode(id, &data);
}

fn load_sponge(root: &Tag, host: &dyn Host) -> Result<Schematic, String> {
    let root = root.get("Schematic").unwrap_or(root);
    if integer(root.get("Version")) != Some(3) {
        return Err("SCE reads Sponge .schem version 3".into());
    }
    let version = integer(root.get("DataVersion")).ok_or("Missing DataVersion")?;
    let dimension = |key| {
        integer(root.get(key))
            .map(|n| usize::from(n as u16))
            .ok_or("Missing dimensions")
    };
    let offset = root.get("Offset").and_then(vec3).unwrap_or([0; 3]);
    let b = bounds(
        offset,
        [
            dimension("Width")?,
            dimension("Height")?,
            dimension("Length")?,
        ],
    )?;
    let blocks = root.get("Blocks").ok_or("Missing Blocks")?;
    let Some(Tag::Compound(palette)) = blocks.get("Palette") else {
        return Err("Missing palette".into());
    };
    let mut states = HashMap::new();
    for (name, index) in palette.iter() {
        let index = integer(Some(index))
            .and_then(|n| usize::try_from(n).ok())
            .ok_or("Invalid palette index")?;
        if states
            .insert(
                index,
                upgrade_state(host, &state_tag(&name.to_string_lossy()), version)?,
            )
            .is_some()
        {
            return Err("Duplicate palette index".into());
        }
    }
    let Some(Tag::ByteArray(data)) = blocks.get("Data") else {
        return Err("Missing block data".into());
    };
    let data: Vec<_> = data.iter().map(|&v| v as u8).collect();
    let indices = read_varints(&data, b.volume().ok_or("Invalid volume")?)?;
    let mut file = Schematic {
        extent: Some(b),
        ..Schematic::default()
    };
    for (p, index) in b.cells().zip(indices) {
        let state = states.get(&index).ok_or("Palette index is missing")?;
        if state != VOID {
            file.cells.insert(
                p,
                Voxel {
                    state: state.clone(),
                    decoration: None,
                },
            );
        }
    }
    if let Some(Tag::List(entities)) = blocks.get("BlockEntities") {
        for e in entities {
            if let Some(p) = e.get("Pos").and_then(vec3).and_then(|p| add(offset, p)) {
                store_decoration(&mut file, p, host, e, version, true);
            }
        }
    }
    if let Some(Tag::List(entities)) = root.get("Entities") {
        file.omitted += entities.len();
    }
    file.omitted += usize::from(root.get("Biomes").is_some());
    Ok(file)
}

fn load_litematica(root: &Tag, host: &dyn Host) -> Result<Schematic, String> {
    if !matches!(integer(root.get("Version")), Some(5..=7)) {
        return Err("SCE imports Litematica versions 5–7".into());
    }
    let version =
        integer(root.get("MinecraftDataVersion")).ok_or("Missing MinecraftDataVersion")?;
    let Some(Tag::Compound(regions)) = root.get("Regions") else {
        return Err("Missing regions".into());
    };
    let mut named = regions
        .iter()
        .map(|(n, t)| (n.to_string_lossy(), t))
        .collect::<Vec<_>>();
    named.sort_by(|a, b| a.0.cmp(&b.0));
    let mut file = Schematic::default();
    let mut owners = BTreeMap::new();
    let mut total = 0;
    for (name, region) in &named {
        let origin = region
            .get("Position")
            .and_then(vec3)
            .ok_or("Invalid region position")?;
        let size = region
            .get("Size")
            .and_then(vec3)
            .ok_or("Invalid region size")?;
        let min = add(origin, size.map(|s| if s < 0 { s + 1 } else { 0 }))
            .ok_or("Region out of range")?;
        let b = bounds(min, size.map(|s| s.unsigned_abs() as usize))?;
        file.extent = Some(file.extent.map_or(b, |prev| Bounds {
            min: std::array::from_fn(|i| b.min[i].min(prev.min[i])),
            max: std::array::from_fn(|i| b.max[i].max(prev.max[i])),
        }));
        let count = b.volume().ok_or("Invalid region volume")?;
        total += count;
        if total > MAX_CELLS {
            return Err("Combined regions exceed the schematic limit".into());
        }
        let Some(Tag::List(palette)) = region.get("BlockStatePalette") else {
            return Err("Missing block palette".into());
        };
        if palette.is_empty() || palette.len() > MAX_CELLS {
            return Err("Invalid palette size".into());
        }
        let palette = palette
            .iter()
            .map(|s| upgrade_state(host, s, version))
            .collect::<Result<Vec<_>, _>>()?;
        let Some(Tag::LongArray(data)) = region.get("BlockStates") else {
            return Err("Missing packed block data".into());
        };
        let bits = (usize::BITS - (palette.len() - 1).leading_zeros()).max(2) as usize;
        if data.len() != (count * bits).div_ceil(64) {
            return Err("Incorrect packed block length".into());
        }
        let mut part = Schematic::default();
        for (i, p) in b.cells().enumerate() {
            let shift = (i * bits) % 64;
            let word = (i * bits) / 64;
            let mut index = (data[word] as u64) >> shift;
            if shift + bits > 64 {
                index |= (data[word + 1] as u64) << (64 - shift);
            }
            let state = palette
                .get((index & ((1 << bits) - 1)) as usize)
                .ok_or("Palette index is missing")?;
            if state != VOID {
                part.cells.insert(
                    p,
                    Voxel {
                        state: state.clone(),
                        decoration: None,
                    },
                );
            }
        }
        if let Some(Tag::List(entities)) = region.get("TileEntities") {
            for e in entities {
                if let Some(p) = vec3(e)
                    .or_else(|| e.get("pos").and_then(vec3))
                    .and_then(|p| add(min, p))
                {
                    store_decoration(&mut part, p, host, e, version, false);
                }
            }
        }
        if let Some(Tag::List(entities)) = region.get("Entities") {
            part.omitted += entities.len();
        }
        for (p, v) in part.cells {
            if let Some(old) = file.cells.get(&p) {
                if !is_air(&old.state) && !is_air(&v.state) && *old != v {
                    return Err(format!(
                        "Regions {} and {name} disagree at {p:?}",
                        owners[&p]
                    ));
                }
                if !is_air(&old.state) {
                    continue;
                }
            }
            if !is_air(&v.state) {
                owners.insert(p, name);
            }
            file.cells.insert(p, v);
        }
        file.omitted += part.omitted;
    }
    Ok(file)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transform {
    axes: [i8; 3],
    pub mirror: bool,
    pub invert: bool,
}

#[derive(Clone, Copy)]
pub enum RotationAxis {
    X,
    Y,
    Z,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            axes: [1, 2, 3],
            mirror: false,
            invert: false,
        }
    }
}

impl Transform {
    pub fn rotate(&mut self, axis: RotationAxis) {
        let map: [i8; 3] = match axis {
            RotationAxis::X => [1, 3, -2],
            RotationAxis::Y => [3, 2, -1],
            RotationAxis::Z => [2, -1, 3],
        };
        self.axes = self.axes.map(|d| d.signum() * map[axis_index(d)]);
    }

    fn direction_axes(self) -> [i8; 3] {
        let mut axes = self.axes;
        if self.mirror {
            axes[0] = -axes[0];
        }
        if self.invert {
            axes = axes.map(|d| if d.abs() == 2 { -d } else { d });
        }
        axes
    }

    fn y_offset(self, bounds: Bounds) -> i64 {
        if !self.invert {
            return 0;
        }
        let axes = Self {
            invert: false,
            ..self
        }
        .direction_axes();
        let axis = axes.iter().position(|a| a.abs() == 2).unwrap();
        (i64::from(bounds.min[axis]) + i64::from(bounds.max[axis])) * i64::from(axes[axis].signum())
    }

    fn point(self, point: Point, origin: Point, y_offset: i64) -> Option<Point> {
        let mut result = [0; 3];
        for (coordinate, direction) in point.into_iter().zip(self.direction_axes()) {
            let axis = axis_index(direction);
            let offset = if axis == 1 { y_offset } else { 0 };
            result[axis] = i32::try_from(
                i64::from(coordinate) * i64::from(direction.signum())
                    + i64::from(origin[axis])
                    + offset,
            )
            .ok()?;
        }
        Some(result)
    }

    pub fn bounds(self, bounds: Bounds) -> Option<Bounds> {
        let y_offset = self.y_offset(bounds);
        let a = self.point(bounds.min, [0; 3], y_offset)?;
        let b = self.point(bounds.max, [0; 3], y_offset)?;
        Some(Bounds::between(a, b))
    }

    fn direction(self, direction: &str) -> &str {
        let axis: i8 = match direction {
            "east" => 1,
            "up" => 2,
            "south" => 3,
            "west" => -1,
            "down" => -2,
            "north" => -3,
            _ => return direction,
        };
        match axis.signum() * self.direction_axes()[axis_index(axis)] {
            1 => "east",
            2 => "up",
            3 => "south",
            -1 => "west",
            -2 => "down",
            _ => "north",
        }
    }

    fn state(self, state: &str) -> String {
        let axes = self.direction_axes();
        if axes == [1, 2, 3] {
            return state.to_owned();
        }
        let Some((id, props)) = state.split_once('[') else {
            return state.to_owned();
        };
        let mut out = Vec::new();
        let props = props.trim_end_matches(']');
        let vertical = axes[1].abs() == 2;
        let upside_down = axes[1] == -2;
        let horizontal_reflection = if vertical {
            let south = bearing(self.direction("south"));
            bearing(self.direction("west")) != (south + 4) % 16
        } else {
            self.mirror
        };
        let swap_vertical_keys = upside_down
            && props.split(',').any(|prop| prop.starts_with("up="))
            && props.split(',').any(|prop| prop.starts_with("down="));
        for prop in props.split(',') {
            let Some((key, value)) = prop.split_once('=') else {
                return state.to_owned();
            };
            let mapped = match key {
                "facing" | "horizontal_facing" | "vertical_direction" => {
                    self.direction(value).into()
                }
                "half" | "type" if upside_down && value == "top" => "bottom".into(),
                "half" | "type" if upside_down && value == "bottom" => "top".into(),
                "half" if upside_down && value == "upper" => "lower".into(),
                "half" if upside_down && value == "lower" => "upper".into(),
                "face" if upside_down && value == "floor" => "ceiling".into(),
                "face" if upside_down && value == "ceiling" => "floor".into(),
                "axis" if matches!(value, "x" | "y" | "z") => {
                    let source = usize::from(value.as_bytes()[0] - b'x');
                    ["x", "y", "z"][axis_index(axes[source])].into()
                }
                "rotation" if vertical => value
                    .parse::<i32>()
                    .ok()
                    .filter(|r| (0..16).contains(r))
                    .map(|r| {
                        let r = if horizontal_reflection { -r } else { r };
                        (r + bearing(self.direction("south")))
                            .rem_euclid(16)
                            .to_string()
                    })
                    .unwrap_or_else(|| value.into()),
                "hinge" | "shape" | "type" if horizontal_reflection && value.ends_with("left") => {
                    format!("{}right", value.trim_end_matches("left"))
                }
                "hinge" | "shape" | "type" if horizontal_reflection && value.ends_with("right") => {
                    format!("{}left", value.trim_end_matches("right"))
                }
                "shape" if value.starts_with("ascending_") => format!(
                    "ascending_{}",
                    self.direction(value.trim_start_matches("ascending_"))
                ),
                "shape"
                    if vertical
                        && matches!(value, "north_south" | "east_west")
                        && axes[0].abs() == 3 =>
                {
                    if value == "north_south" {
                        "east_west".into()
                    } else {
                        "north_south".into()
                    }
                }
                "shape"
                    if matches!(
                        value,
                        "south_east" | "south_west" | "north_east" | "north_west"
                    ) =>
                {
                    let (a, b) = value.split_once('_').unwrap();
                    let a = self.direction(a);
                    let b = self.direction(b);
                    if a == "east" || a == "west" {
                        format!("{b}_{a}")
                    } else {
                        format!("{a}_{b}")
                    }
                }
                _ => value.into(),
            };
            let key = if !vertical
                && matches!(key, "north" | "south" | "east" | "west" | "up" | "down")
            {
                return state.to_owned();
            } else if matches!(key, "up" | "down") && !swap_vertical_keys {
                key
            } else {
                self.direction(key)
            };
            out.push(format!("{key}={mapped}"));
        }
        format!("{id}[{}]", out.join(","))
    }
}

fn axis_index(axis: i8) -> usize {
    usize::from(axis.unsigned_abs() - 1)
}

fn bearing(direction: &str) -> i32 {
    match direction {
        "west" => 4,
        "north" => 8,
        "east" => 12,
        _ => 0,
    }
}

pub fn air() -> Voxel {
    Voxel {
        state: AIR.into(),
        decoration: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sponge_serialization_preserves_signed_offset_and_region_gaps() {
        let point_a = [-1, 4, -3];
        let point_b = [1, 4, -3];
        let mut schematic = Schematic::default();
        schematic.cells.insert(
            point_a,
            Voxel {
                state: "minecraft:stone".into(),
                decoration: None,
            },
        );
        schematic.cells.insert(point_b, air());
        let tmp = std::env::temp_dir().join(format!("sce-format-{}.schem", std::process::id()));
        schematic.save_as(&tmp, true).unwrap();
        let mut bytes = Vec::new();
        GzDecoder::new(File::open(&tmp).unwrap())
            .read_to_end(&mut bytes)
            .unwrap();
        std::fs::remove_file(tmp).unwrap();
        assert_eq!(&bytes[..3], &[10, 0, 0]);
        bytes[2] = 10;
        let (root, used) = Tag::from_network_bytes(&bytes[2..], None).unwrap();
        assert_eq!(used, bytes.len() - 2);
        let root = root.get("Schematic").unwrap();
        assert_eq!(root.get("Offset").and_then(vec3), Some(point_a));
        let blocks = root.get("Blocks").unwrap();
        let palette = blocks.get("Palette").unwrap();
        assert_eq!(palette.get("minecraft:stone"), Some(&Tag::Int(0)));
        assert_eq!(palette.get("minecraft:structure_void"), Some(&Tag::Int(1)));
        assert_eq!(palette.get("minecraft:air"), Some(&Tag::Int(2)));
        assert_eq!(blocks.get("Data"), Some(&Tag::ByteArray(vec![0, 1, 2])));
    }

    #[test]
    fn palette_varints_and_transforms() {
        let mut bytes = Vec::new();
        for n in [0, 127, 128, 16_384] {
            write_varint(n, &mut bytes);
        }
        assert_eq!(
            read_varints(&bytes.into_iter().map(|v| v as u8).collect::<Vec<_>>(), 4).unwrap(),
            [0, 127, 128, 16_384]
        );
        let mut t = Transform {
            mirror: true,
            ..Default::default()
        };
        t.rotate(RotationAxis::Y);
        assert_eq!(t.point([2, 4, 3], [0; 3], 0), Some([-3, 4, -2]));
        assert_eq!(
            t.state("minecraft:oak_stairs[facing=north,shape=inner_left]"),
            "minecraft:oak_stairs[facing=east,shape=inner_right]"
        );
        assert_eq!(
            t.state("minecraft:rail[shape=south_east]"),
            "minecraft:rail[shape=north_west]"
        );
    }

    #[test]
    fn quarter_turns_move_the_voxels_and_directional_states_on_all_axes() {
        let bounds = Bounds::between([0, 0, 0], [2, 6, 3]);
        for (axis, size, log_axis) in [
            (RotationAxis::X, [3, 4, 7], "z"),
            (RotationAxis::Y, [4, 7, 3], "y"),
            (RotationAxis::Z, [7, 3, 4], "x"),
        ] {
            let mut turn = Transform::default();
            turn.rotate(axis);
            assert_eq!(turn.bounds(bounds).unwrap().size(), Some(size));
            assert_eq!(
                turn.state("minecraft:oak_log[axis=y]"),
                format!("minecraft:oak_log[axis={log_axis}]")
            );
            for _ in 0..3 {
                turn.rotate(axis);
            }
            assert_eq!(turn, Transform::default());
        }
        let mut turns = Transform::default();
        turns.rotate(RotationAxis::X);
        turns.rotate(RotationAxis::Y);
        assert_eq!(turns.direction("up"), "west");
        turns.invert = true;
        assert_eq!(
            turns.bounds(bounds),
            Transform {
                invert: false,
                ..turns
            }
            .bounds(bounds)
        );
    }
}
