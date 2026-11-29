use crate::protocol::Grant;
use mod_api::*;

pub const NAME: &str = "Orb of Creation";
pub const MODEL: &str = "sunrise_creative_editor:orb_of_creation";
const MARKER: &str = "sunrise_creative_editor:orb_of_creation";

pub fn carrier(host: &dyn Host) -> Option<ItemKey> {
    host.item_key(&Identifier::parse("minecraft:echo_shard").ok()?)
}

fn is_orb(stack: &ItemStack, carrier: ItemKey) -> bool {
    stack.item() == carrier
        && stack
            .components()
            .and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into()))
            .is_some_and(|data| data.get(MARKER) == Some(&Tag::Byte(1)))
}

pub fn held(host: &dyn ClientHost) -> bool {
    let Some((player, carrier)) = host.local_player().zip(carrier(host)) else {
        return false;
    };
    let Some(slot) = player.selected_slot(host) else {
        return false;
    };
    player.inventory_slots(host).is_some_and(|inventory| {
        inventory
            .iter()
            .any(|(index, stack)| *index == slot as u32 && is_orb(stack, carrier))
    })
}

fn find(host: &dyn Host, player: PlayerRef, carrier: ItemKey) -> Option<u32> {
    player
        .inventory_slots(host)?
        .into_iter()
        .find_map(|(slot, stack)| is_orb(&stack, carrier).then_some(slot))
}

pub fn give(host: &mut dyn ServerHost, player: PlayerRef, grant: Grant) -> Result<String, String> {
    if player.is_creative(host) != Some(true) {
        return Err("Switch to Creative to get an SCE item".into());
    }
    let (item, label, select) = match grant {
        Grant::Orb => {
            let carrier = carrier(host).ok_or("Orb item unavailable")?;
            if let Some(slot) = find(host, player, carrier) {
                if slot < 9 {
                    player.set_selected_slot(host, slot as usize);
                }
                return Ok(format!("{NAME} is already in your inventory"));
            }
            (stack(carrier)?, NAME.to_owned(), true)
        }
        Grant::Wand { wand, material } => {
            let (stack, name) = crate::wand::stack(host, wand, &material)?;
            (stack, name, true)
        }
        Grant::BuildList(rows) => (
            crate::workflow::build_book(host, &rows)?,
            "Build List book".into(),
            false,
        ),
    };
    let inventory = player
        .inventory_slots(host)
        .ok_or("Player inventory unavailable")?;
    let selected = player.selected_slot(host).unwrap_or(0) as u32;
    let slot = std::iter::once(selected)
        .chain(0..36)
        .find(|candidate| inventory.iter().all(|(slot, _)| slot != candidate))
        .ok_or("Make space in your inventory for the SCE item")?;
    player
        .set_inventory_slot(host, slot, Some(item))
        .map_err(|error| format!("Could not give the item: {error:?}"))?;
    if select && slot < 9 {
        player.set_selected_slot(host, slot as usize);
    }
    Ok(format!("Added {label} to your inventory"))
}

fn stack(carrier: ItemKey) -> Result<ItemStack, String> {
    let mut stack = ItemStack::of(carrier);
    stack
        .apply_components(
            &[
                ("minecraft:item_name".into(), Tag::String(NAME.into())),
                ("minecraft:item_model".into(), Tag::String(MODEL.into())),
                ("minecraft:max_stack_size".into(), Tag::Int(1)),
                (
                    "minecraft:custom_data".into(),
                    Tag::compound([(MARKER, Tag::Byte(1))]),
                ),
            ]
            .into(),
        )
        .map_err(|error| format!("Could not make the Orb: {error:?}"))?;
    Ok(stack)
}
