use mod_api::{Compound, Identifier, JavaString, Tag};

pub fn supported(id: &str) -> bool {
    id.starts_with("minecraft:") && (id.ends_with("_sign") || id.ends_with("_banner"))
}

fn signature_text(tag: &Tag, out: &mut String, depth: u8) {
    if depth > 8 || out.len() >= 384 {
        return;
    }
    match tag {
        Tag::String(s) => out.extend(s.to_string_lossy().chars().take(384 - out.len())),
        Tag::Compound(_) => {
            if let Some(text) = tag.get("text") {
                signature_text(text, out, depth + 1);
            }
            if let Some(extra) = tag.get("extra") {
                signature_text(extra, out, depth + 1);
            }
        }
        Tag::List(values) => {
            for item in values.iter().take(32) {
                signature_text(item, out, depth + 1);
            }
        }
        _ => {}
    }
}

fn tag_string(tag: &Tag) -> Option<String> {
    match tag {
        Tag::String(value) => Some(value.to_string_lossy()),
        _ => None,
    }
}

pub fn sanitize(state: &str, from: &Compound) -> Compound {
    let mut data = Compound::new();
    if !supported(state) {
        return data;
    }
    if state.ends_with("_sign") {
        for face in ["front_text", "back_text"] {
            let Some(Tag::Compound(raw)) = from.get(&face.into()) else {
                continue;
            };
            let mut sign = Compound::new();
            if let Some(Tag::List(messages)) = raw.get(&"messages".into()) {
                let messages = (0..4)
                    .map(|i| {
                        let mut out = String::new();
                        if let Some(message) = messages.get(i) {
                            signature_text(message, &mut out, 0);
                        }
                        Tag::String(out.as_str().into())
                    })
                    .collect::<Vec<_>>();
                if messages
                    .iter()
                    .any(|tag| matches!(tag, Tag::String(s) if !s.to_string_lossy().is_empty()))
                {
                    sign.insert("messages".into(), Tag::List(messages));
                }
            }
            if let Some(color) = raw.get(&"color".into()).and_then(tag_string)
                && color != "black"
                && COLORS.contains(&color.as_str())
            {
                sign.insert("color".into(), Tag::String(color.as_str().into()));
            }
            if raw
                .get(&"has_glowing_text".into())
                .is_some_and(|tag| matches!(tag,Tag::Byte(n) if *n!=0))
            {
                sign.insert("has_glowing_text".into(), Tag::Byte(1));
            }
            if !sign.is_empty() {
                data.insert(face.into(), Tag::Compound(sign));
            }
        }
    } else if let Some(Tag::List(layers)) = from.get(&"patterns".into()) {
        let layers = layers
            .iter()
            .take(20)
            .filter_map(|layer| {
                let pattern = tag_string(layer.get("pattern")?)?;
                let color = tag_string(layer.get("color")?)?;
                if !COLORS.contains(&color.as_str())
                    || Identifier::parse_namespaced(&pattern).is_none()
                    || pattern.len() > 96
                {
                    return None;
                }
                Some(Tag::compound([
                    ("pattern", Tag::String(pattern.as_str().into())),
                    ("color", Tag::String(color.as_str().into())),
                ]))
            })
            .collect::<Vec<_>>();
        if !layers.is_empty() {
            data.insert("patterns".into(), Tag::List(layers));
        }
    }
    data
}

const COLORS: &[&str] = &[
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];

pub fn encode(state: &str, data: &Compound) -> Option<Vec<u8>> {
    let clean = sanitize(state, data);
    if clean.is_empty() {
        return None;
    }
    Tag::Compound(clean).to_network_bytes().ok()
}

pub fn decode(state: &str, bytes: &[u8]) -> Result<Compound, String> {
    if !supported(state) || bytes.len() > 24_000 {
        return Err("Unsupported decorative data".into());
    }
    let (Tag::Compound(data), consumed) =
        Tag::from_network_bytes(bytes, Some(96_000)).map_err(|_| "Invalid decorative data")?
    else {
        return Err("Invalid decoration root".into());
    };
    if consumed != bytes.len() {
        return Err("Trailing decorative data".into());
    }
    Ok(sanitize(state, &data))
}

pub fn is_metadata(key: &JavaString) -> bool {
    matches!(
        key.to_string_lossy().as_str(),
        "id" | "Id" | "x" | "y" | "z" | "Pos"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoration_normalizes_engine_defaults_and_strips_sign_interactions() {
        let Tag::Compound(blank) = Tag::compound([(
            "front_text",
            Tag::compound([
                ("messages", Tag::List(vec![Tag::String("".into()); 4])),
                ("color", Tag::String("black".into())),
                ("has_glowing_text", Tag::Byte(0)),
            ]),
        )]) else {
            unreachable!()
        };
        assert!(sanitize("minecraft:oak_sign", &blank).is_empty());
        let Tag::Compound(sign) = Tag::compound([(
            "front_text",
            Tag::compound([
                (
                    "messages",
                    Tag::List(vec![Tag::compound([
                        ("text", Tag::String("Welcome".into())),
                        ("click_event", Tag::String("discard me".into())),
                    ])]),
                ),
                ("color", Tag::String("blue".into())),
            ]),
        )]) else {
            unreachable!()
        };
        let clean = Tag::Compound(sanitize("minecraft:oak_sign", &sign));
        let face = clean.get("front_text").unwrap();
        let Some(Tag::List(messages)) = face.get("messages") else {
            panic!("sign text missing");
        };
        assert_eq!(messages[0], Tag::String("Welcome".into()));
        assert_eq!(face.get("color"), Some(&Tag::String("blue".into())));
    }
}
