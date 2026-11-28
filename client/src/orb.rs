use mod_api::*;

pub const NAME: &str = "Orb of Creation";
pub const MODEL: &str = "sunrise_creative_editor:orb_of_creation";
const MARKER: &str = "sunrise_creative_editor:orb_of_creation";

pub fn carrier(host: &dyn Host) -> Option<ItemKey> {
    host.item_key(&Identifier::parse("minecraft:echo_shard").ok()?)
}

fn is_orb(stack: ItemStackView<'_>, carrier: ItemKey) -> bool {
    stack.item() == carrier
        && stack.project().is_some_and(|stack| {
            let Some(data) = stack
                .components()
                .and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into()))
            else {
                return false;
            };
            data.get(MARKER) == Some(&Tag::Byte(1))
        })
}

pub fn held(host: &dyn ClientHost) -> bool {
    let Some((player, carrier)) = host.local_player().zip(carrier(host)) else {
        return false;
    };
    let Some(slot) = player.selected_slot(host) else {
        return false;
    };
    player.with_inventory(host, |inventory| {
        inventory
            .get(slot as u32)
            .is_some_and(|stack| is_orb(stack, carrier))
    }) == Some(true)
}

fn find(host: &dyn Host, player: PlayerRef, carrier: ItemKey) -> Option<u32> {
    player.with_inventory(host, |inventory| {
        inventory
            .iter()
            .find_map(|(slot, stack)| is_orb(stack, carrier).then_some(slot))
    })?
}

pub fn give_starter(host: &mut dyn ServerHost, player: PlayerRef) {
    if let Some(carrier) = carrier(host)
        && player.is_creative(host) == Some(true)
        && find(host, player, carrier).is_none()
        && let Ok(stack) = stack(carrier)
    {
        let _ = player.give_stack(host, stack);
    }
}

pub fn give(host: &mut dyn ClientHost) -> Result<String, String> {
    let player = host.local_player().ok_or("Player inventory unavailable")?;
    let carrier = carrier(host).ok_or("Orb item unavailable")?;
    if player.is_creative(host) != Some(true) {
        return Err(
            "Switch to Creative to get the Orb. Use /sce guide to open your schematics.".into(),
        );
    }
    if let Some(slot) = find(host, player, carrier) {
        if slot < 9 {
            let _ = host.select_hotbar_slot(slot as u8);
        }
        return Ok(format!("{NAME} is already in your inventory"));
    }

    let stack = stack(carrier)?;
    if player
        .give_creative(host, &stack)
        .map_err(|error| format!("Could not give the Orb: {error:?}"))?
        .is_some()
    {
        return Err("Make space in your inventory for the Orb".into());
    }
    if let Some(slot) = find(host, player, carrier).filter(|&slot| slot < 9) {
        let _ = host.select_hotbar_slot(slot as u8);
    }
    Ok(format!("Added {NAME} to your inventory"))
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
