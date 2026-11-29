use crate::protocol::{Bounds, Fill, FillStyle, Point};
use mod_api::{BlockState, Host, HostBlockStates};

fn projection(point: Point, direction: Point) -> i64 {
    (0..3)
        .map(|i| i64::from(point[i]) * i64::from(direction[i]))
        .sum()
}

fn position_random(point: Point, seed: u64) -> u64 {
    let mut value = seed;
    for coordinate in point {
        value = value
            .wrapping_add(coordinate as i64 as u64)
            .wrapping_add(0x9e3779b97f4a7c15);
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d049bb133111eb);
        value ^= value >> 31;
    }
    value
}

pub fn gradient_range(bounds: Bounds, direction: Point) -> [i64; 2] {
    let first = std::array::from_fn(|i| {
        if direction[i] < 0 {
            bounds.max[i]
        } else {
            bounds.min[i]
        }
    });
    let last = std::array::from_fn(|i| {
        if direction[i] < 0 {
            bounds.min[i]
        } else {
            bounds.max[i]
        }
    });
    [projection(first, direction), projection(last, direction)]
}

pub fn gradient_index(
    point: Point,
    direction: Point,
    [first, last]: [i64; 2],
    count: usize,
    dithering: u8,
) -> usize {
    let d = dithering.clamp(1, 10);
    let sample = if last == first {
        0.5
    } else {
        (projection(point, direction) - first) as f64 / (last - first) as f64
    };
    let scaled = sample.clamp(0., 1.) * (count - 1) as f64;
    if d == 1 {
        return scaled.round() as usize;
    }
    let unit = |seed| (position_random(point, seed) >> 11) as f64 / ((1_u64 << 53) as f64);
    if d > 5 && unit(1) < f64::from(d - 5) / 5. {
        return (position_random(point, 2) % count as u64) as usize;
    }
    let left = scaled.floor() as usize;
    let threshold = if d >= 5 {
        unit(0)
    } else {
        let blend = f64::from(d - 1) / 4.;
        0.5 + (unit(0) - 0.5) * blend
    };
    left + usize::from(scaled.fract() >= threshold && left + 1 < count)
}

pub fn valid_weights(weights: &[u16; crate::protocol::MIX_SLOTS], count: usize) -> bool {
    (1..=weights.len()).contains(&count)
        && weights[..count].iter().all(|w| *w > 0)
        && weights[count..].iter().all(|w| *w == 0)
}

pub fn weighted_index(point: Point, weights: &[u16]) -> usize {
    let total = weights.iter().map(|&weight| u64::from(weight)).sum::<u64>();
    let mut pick = position_random(point, 0xc1e4_8a99_34ba_6137) % total;
    weights
        .iter()
        .position(|&weight| {
            let weight = u64::from(weight);
            let hit = pick < weight;
            pick = pick.saturating_sub(weight);
            hit
        })
        .unwrap_or(0)
}

pub const AIR: &str = "minecraft:air";

pub fn block(state: &str) -> &str {
    state.split('[').next().unwrap_or(state)
}

pub fn is_air(state: &str) -> bool {
    matches!(
        block(state),
        AIR | "minecraft:cave_air" | "minecraft:void_air"
    )
}

pub fn replacements(
    host: &dyn Host,
    fill: &Fill,
    bounds: Bounds,
    cells: &[(Point, String)],
) -> Result<Vec<String>, String> {
    let materials = fill
        .materials
        .iter()
        .map(|name| {
            host.block_state_id(name)
                .ok_or_else(|| format!("Unknown block state {name}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    if materials.is_empty()
        || materials.len() > crate::protocol::MAX_EDIT
        || fill.blocks.len() > crate::protocol::MAX_EDIT
    {
        return Err("Choose 1–65,536 materials and at most 65,536 filter blocks".into());
    }
    let gradient = match fill.style {
        FillStyle::Gradient {
            direction,
            dithering,
        } if direction != [0; 3]
            && direction.iter().all(|axis| (-1..=1).contains(axis))
            && (1..=10).contains(&dithering) =>
        {
            Some((direction, gradient_range(bounds, direction), dithering))
        }
        FillStyle::Gradient { .. } => return Err("Invalid gradient direction or dithering".into()),
        FillStyle::Weighted { weights } if !valid_weights(&weights, materials.len()) => {
            return Err("Enter a positive weight for each mix block".into());
        }
        FillStyle::Solid | FillStyle::Weighted { .. } => None,
    };
    let mut cache = std::collections::HashMap::new();
    cells
        .iter()
        .map(|(position, before)| {
            let index = match fill.style {
                FillStyle::Weighted { weights } => weighted_index(*position, &weights),
                _ => gradient.map_or(0, |(direction, range, dithering)| {
                    gradient_index(*position, direction, range, materials.len(), dithering)
                }),
            };
            if let Some(state) = cache.get(&(before.as_str(), index)) {
                return Ok(String::clone(state));
            }
            let after = if fill.preserve_states {
                transfer(host, before, materials[index])?
            } else {
                host.block_state_string(materials[index])
                    .ok_or("Cannot describe target state")?
            };
            cache.insert((before.as_str(), index), after.clone());
            Ok(after)
        })
        .collect()
}

pub fn properties(state: &str) -> std::collections::BTreeMap<&str, &str> {
    state
        .split_once('[')
        .into_iter()
        .flat_map(|(_, properties)| properties.trim_end_matches(']').split(','))
        .filter_map(|pair| pair.split_once('='))
        .collect()
}

pub fn property_name(id: &str, values: std::collections::BTreeMap<&str, &str>) -> String {
    if values.is_empty() {
        return id.to_owned();
    }
    let values = values
        .into_iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join(",");
    format!("{id}[{values}]")
}

fn transfer(host: &dyn Host, source: &str, target: BlockState) -> Result<String, String> {
    let target_string = host
        .block_state_string(target)
        .ok_or("Cannot describe target state")?;
    let mut values = properties(&target_string);
    let definitions = host.block_states().definition(target.block());
    for (key, value) in properties(source) {
        if definitions.as_ref().is_some_and(|defs| {
            defs.iter()
                .any(|def| def.name == key && def.values.iter().any(|v| v == value))
        }) {
            values.insert(key, value);
        }
    }
    let candidate = property_name(block(&target_string), values);
    Ok(host
        .block_state_id(&candidate)
        .and_then(|s| host.block_state_string(s))
        .unwrap_or(target_string))
}
