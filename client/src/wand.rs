use crate::{Primitive, Schematic, State, orb, protocol::*, workflow::Placement};
use mod_api::*;
use mod_serde::{Deserialize, Serialize};
use std::hash::{BuildHasher, RandomState};

const DATA: &str = "sunrise_creative_editor:primitive_wand";
const MAX_DATA: usize = 48 * 1024;
const MODELS: [&str; 10] = [
    "wand_ringbound",
    "wand_three_prong",
    "wand_orbit_rail",
    "wand_compass",
    "wand_gyroscope",
    "wand_court_scepter",
    "wand_open_hook",
    "wand_twin_rail",
    "wand_spiral_grip",
    "wand_floating_tip",
];

#[derive(Clone, Serialize, Deserialize)]
#[serde(crate = "mod_serde")]
pub struct Wand {
    pub id: u64,
    pub primitive: Primitive,
    pub size: Point,
    materials: Vec<String>,
    style: FillStyle,
    hollow: bool,
}

pub struct Held {
    pub slot: u32,
    pub wand: Wand,
}

impl Wand {
    pub fn new(
        primitive: Primitive,
        size: Point,
        materials: Vec<String>,
        style: FillStyle,
        hollow: bool,
    ) -> Self {
        Self {
            id: RandomState::new().hash_one(0_u8),
            primitive,
            size,
            materials,
            style,
            hollow,
        }
    }

    fn valid(&self) -> bool {
        fits(self.size)
            && !self.materials.is_empty()
            && match self.style {
                FillStyle::Solid => self.materials.len() == 1,
                FillStyle::Gradient {
                    direction,
                    dithering,
                } => {
                    direction != [0; 3]
                        && direction.iter().all(|axis| (-1..=1).contains(axis))
                        && (1..=10).contains(&dithering)
                }
            }
    }

    fn model(&self) -> &'static str {
        MODELS[(self.id % MODELS.len() as u64) as usize]
    }

    fn name(&self) -> String {
        let shape = self.primitive.label();
        let fill = match self.style {
            FillStyle::Gradient { .. } => " Gradient",
            FillStyle::Solid
                if self
                    .materials
                    .first()
                    .is_some_and(|state| crate::edit::is_air(state)) =>
            {
                " Voiding"
            }
            FillStyle::Solid => "",
        };
        format!("{shape}{fill} Wand")
    }

    pub fn label(&self) -> String {
        format!("{} · {}", self.primitive.label(), size_label(self.size))
    }

    fn generate(&self, h: &dyn Host) -> Result<Schematic, String> {
        if !self.valid()
            || self
                .materials
                .iter()
                .any(|state| h.block_state_id(state).is_none())
        {
            return Err("This wand's shape or blocks are unavailable in this world".into());
        }
        self.primitive
            .generate(self.size, &self.materials, self.style, self.hollow)
    }

    fn encode(&self) -> Result<Tag, String> {
        let data = mod_json::to_string(self).map_err(|e| e.to_string())?;
        if data.len() > MAX_DATA {
            return Err("This gradient is too large to store in a wand".into());
        }
        Ok(Tag::String(data.as_str().into()))
    }
}

fn fits([x, y, z]: Point) -> bool {
    [x, y, z].iter().all(|&n| n > 0)
        && i64::from(x)
            .checked_mul(i64::from(y))
            .and_then(|area| area.checked_mul(i64::from(z)))
            .is_some_and(|volume| volume <= MAX_EDIT as i64)
}

fn next_size(size: Point, delta: i8) -> Point {
    if !matches!(delta, -1 | 1) {
        return size;
    }
    let next = size.map(|axis| (axis + i32::from(delta)).max(1));
    if fits(next) { next } else { size }
}

fn size_label([w, h, d]: Point) -> String {
    format!("{w} × {h} × {d}")
}

fn read(view: ItemStackView<'_>, carrier: ItemKey) -> Option<(ItemStack, Wand)> {
    if view.item() != carrier {
        return None;
    }
    let stack = view.project()?;
    let Tag::String(data) = stack
        .components()?
        .as_nbt()
        .get(&"minecraft:custom_data".into())?
        .get(DATA)?
    else {
        return None;
    };
    if data.modified_utf8_len() > MAX_DATA {
        return None;
    }
    let wand: Wand = mod_json::from_str(&data.to_string().ok()?).ok()?;
    wand.valid().then_some((stack, wand))
}

pub fn held(h: &dyn ClientHost) -> Option<Held> {
    let player = h.local_player()?;
    let carrier = orb::carrier(h)?;
    let slot = player.selected_slot(h)? as u32;
    player.with_inventory(h, |inventory| {
        let (_, wand) = read(inventory.get(slot)?, carrier)?;
        Some(Held { slot, wand })
    })?
}

pub fn give(h: &mut dyn ClientHost, wand: Wand, material_name: &str) -> Result<String, String> {
    let player = h.local_player().ok_or("Player inventory unavailable")?;
    let carrier = orb::carrier(h).ok_or("Wand item unavailable")?;
    if player.is_creative(h) != Some(true) {
        return Err("Switch to Creative to make a wand".into());
    }
    if !wand.valid() {
        return Err("Choose a fill and a size of at most 65,536 blocks".into());
    }
    let name = wand.name();
    let mut stack = ItemStack::of(carrier);
    stack
        .apply_components(
            &[
                (
                    "minecraft:item_name".into(),
                    Tag::String(name.as_str().into()),
                ),
                (
                    "minecraft:item_model".into(),
                    Tag::String(
                        format!("sunrise_creative_editor:{}", wand.model())
                            .as_str()
                            .into(),
                    ),
                ),
                ("minecraft:max_stack_size".into(), Tag::Int(1)),
                (
                    "minecraft:custom_data".into(),
                    Tag::compound([(DATA, wand.encode()?)]),
                ),
            ]
            .into(),
        )
        .map_err(|e| format!("Could not make the wand: {e:?}"))?;
    stack
        .set_lore(h, &[Text::literal(material_name)])
        .map_err(|e| format!("Could not write the wand tooltip: {e:?}"))?;
    if player
        .give_creative(h, &stack)
        .map_err(|e| format!("Could not give the wand: {e:?}"))?
        .is_some()
    {
        return Err("Make space in your inventory for the wand".into());
    }
    let hotbar = player
        .with_inventory(h, |inventory| {
            inventory
                .iter()
                .filter(|(slot, _)| *slot < 9)
                .find_map(|(slot, stack)| {
                    read(stack, carrier)
                        .filter(|(_, w)| w.id == wand.id)
                        .map(|_| slot)
                })
        })
        .flatten();
    if let Some(slot) = hotbar {
        let _ = h.select_hotbar_slot(slot as u8);
    }
    Ok(format!("Added {name} to your inventory"))
}

pub fn resize(
    h: &mut dyn ServerHost,
    player: PlayerRef,
    slot: u32,
    id: u64,
    delta: i8,
) -> Result<String, String> {
    if slot >= 9 || player.selected_slot(h) != Some(slot as usize) || !matches!(delta, -1 | 1) {
        return Err("Hold the wand you want to resize".into());
    }
    let carrier = orb::carrier(h).ok_or("Wand item unavailable")?;
    let (mut stack, mut wand) = player
        .with_inventory(h, |inventory| read(inventory.get(slot)?, carrier))
        .flatten()
        .filter(|(_, wand)| wand.id == id)
        .ok_or("Hold the wand you want to resize")?;
    let next = next_size(wand.size, delta);
    if next == wand.size {
        return Ok(if delta > 0 {
            "Wand is at the size limit"
        } else {
            "Wand is already 1 × 1 × 1"
        }
        .into());
    }
    wand.size = next;
    let data = stack
        .components()
        .and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into()))
        .and_then(|tag| match tag {
            Tag::Compound(data) => Some(data.clone()),
            _ => None,
        })
        .ok_or("Wand data unavailable")?;
    let mut data = data;
    data.insert(DATA.into(), wand.encode()?);
    stack
        .apply_components(&[("minecraft:custom_data".into(), Tag::Compound(data))].into())
        .map_err(|e| format!("Could not update the wand: {e:?}"))?;
    player
        .set_inventory_slot(h, slot, Some(stack))
        .map_err(|e| format!("Could not resize the wand: {e:?}"))?;
    Ok(size_label(next))
}

impl State {
    pub fn sync_wand(&mut self, h: &mut dyn ClientHost, held: Option<Held>) {
        let id = held.as_ref().map(|held| held.wand.id);
        let old_id = self.held_wand.as_ref().map(|held| held.wand.id);
        if id != old_id {
            if self.wand_preview.is_some() {
                self.end_placement();
            }
            self.wand_transform = Default::default();
            self.wand_steps.clear();
        }
        if let Some(current) = &held
            && self.wand_preview == id
            && self
                .held_wand
                .as_ref()
                .is_some_and(|old| current.wand.size != old.wand.size)
        {
            match current.wand.generate(h) {
                Ok(file) => {
                    self.placement_schematic = Some(file);
                    self.placement_transformed(h);
                }
                Err(reason) => {
                    self.end_placement();
                    self.notify(reason);
                }
            }
        }
        self.held_wand = held;
    }

    pub fn wand_click(
        &mut self,
        h: &mut dyn ClientHost,
        button: i32,
        modifiers: u32,
    ) -> Result<(), String> {
        let Some(held) = &self.held_wand else {
            return Ok(());
        };
        if modifiers & 1 != 0 {
            if !crate::command_allowed(h) {
                return Err("Requires Creative mode or OP to resize".into());
            }
            if self.wand_steps.len() < 16 {
                self.wand_steps.push_back(if button == 0 { -1 } else { 1 });
            }
        } else if button == 1 {
            if !crate::command_allowed(h) {
                return Err("Requires Creative mode or OP to place".into());
            }
            let id = held.wand.id;
            if self.wand_preview == Some(id) {
                if !self.wand_steps.is_empty() {
                    return Err("Wait for the wand to resize".into());
                }
                self.commit_placement(h)?;
            } else {
                let file = held.wand.generate(h)?;
                self.begin_placement_with(h, Placement::Free, Some(file))?;
                self.wand_preview = Some(id);
                let transform = self.wand_transform;
                if transform != Default::default() {
                    self.transform = transform;
                    self.placement_transformed(h);
                }
            }
        }
        Ok(())
    }

    pub fn send_wand_resize(&mut self, h: &mut dyn ClientHost) {
        if self.pending.is_some_and(|(_, _, status)| !status) {
            return;
        }
        if let Some((held, delta)) = self.held_wand.as_ref().zip(self.wand_steps.pop_front())
            && let Err(reason) = self.send(
                h,
                Action::ResizeWand {
                    slot: held.slot,
                    id: held.wand.id,
                    delta,
                },
            )
        {
            self.wand_steps.clear();
            self.notify(reason);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solid_air_wands_use_the_voiding_name() {
        let mut wand = Wand::new(
            Primitive::Spheroid,
            [9; 3],
            vec![crate::edit::AIR.into()],
            FillStyle::Solid,
            false,
        );
        assert_eq!(wand.name(), "Spheroid Voiding Wand");
        wand.style = FillStyle::Gradient {
            direction: [0, 1, 0],
            dithering: 1,
        };
        assert_eq!(wand.name(), "Spheroid Gradient Wand");
        wand.style = FillStyle::Solid;
        wand.materials[0] = "minecraft:gold_block".into();
        assert_eq!(wand.name(), "Spheroid Wand");
    }

    #[test]
    fn uniform_size_changes_respect_minimum_and_volume() {
        assert_eq!(next_size([9, 5, 7], -1), [8, 4, 6]);
        assert_eq!(next_size([1, 2, 1], -1), [1; 3]);
        assert_eq!(next_size([1; 3], -1), [1; 3]);
        assert_eq!(next_size([39; 3], 1), [40; 3]);
        assert_eq!(next_size([40; 3], 1), [40; 3]);
    }
}
