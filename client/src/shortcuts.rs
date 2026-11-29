use crate::{
    CLIENT_ID, Control, Mode, Primitive, RotationAxis, Schematic, State, Tab, edit, library,
    palettes,
    protocol::{MAX_EDIT, MIX_SLOTS, Point},
    settings::Theme,
    workflow::{Dialog, FileType, Placement, STACK_DIRECTIONS},
};
use mod_api::{ClientHost, Host};
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
pub enum PlacementCommand {
    Apply,
    Cancel,
    Anchor,
    Ghost,
    Rotate(RotationAxis),
    Mirror,
    Invert,
    Nudge(Point),
}

pub struct Radial {
    pub key: String,
    pub origin: Option<[f32; 2]>,
    pub mouse: Option<[f32; 2]>,
}

impl Radial {
    pub fn choice(&self) -> Option<usize> {
        let [x, y] = self.mouse?;
        let [cx, cy] = self.origin?;
        let [dx, dy] = [x - cx, y - cy];
        if dx.hypot(dy) < 18. {
            return None;
        }
        Some(if dx.abs() >= dy.abs() {
            if dx > 0. { 1 } else { 3 }
        } else if dy > 0. {
            2
        } else {
            0
        })
    }
}

pub const RADIAL: [(&str, &str, Control); 4] = [
    ("Cut", "cut", Control::Cut),
    ("Copy", "copy", Control::Copy),
    ("Stack", "stack", Control::Stack),
    ("Paste", "paste", Control::Place(Placement::Free)),
];

pub const COMMANDS: &[&str] = &[
    "remote",
    "r",
    "guide",
    "gradient add <name:text>",
    "gradient remove <name:text>",
    "pos1",
    "pos2",
    "pos1 <where:block_pos>",
    "pos2 <where:block_pos>",
    "set <block:text>",
    "replace <from:word> <to:word>",
    "copy",
    "paste",
    "apply",
    "undo",
    "redo",
    "hotkeys",
    "bind <action:word> <key:text>",
    "move",
    "cut",
    "stack",
    "stack <count:word>",
    "stack <count:word> <direction:word>",
    "save",
    "save <file:text>",
    "load",
    "load <file:text>",
    "paste a",
    "paste b",
    "paste free",
    "buildlist",
    "wand",
    "wand clipboard",
    "wand primitive",
    "place",
    "cancel",
    "placement",
    "anchor",
    "ghost",
    "mirror",
    "invert",
    "rotate",
    "rotate <axis:word>",
    "nudge <direction:word>",
    "clear",
    "resize",
    "orb <tab:word>",
    "mix",
    "mix <entries:text>",
    "solid <block:text>",
    "preserve",
    "gradient use <name:text>",
    "gradient direction <direction:word>",
    "gradient randomness <value:word>",
    "filter blocks",
    "filter states",
    "filter exposed",
    "filter air",
    "filter all",
    "filter none",
    "filter invert",
    "filter toggle <block:text>",
    "copy-air",
    "copy-dirt",
    "copy-water",
    "select-pasted",
    "primitive",
    "primitive <shape:word>",
    "size <width:word>",
    "size <width:word> <height:word> <depth:word>",
    "hollow",
    "shape",
    "shape a",
    "shape b",
    "shape free",
    "nightvision",
    "theme",
    "theme <name:text>",
    "color <corner:word> <hex:word>",
];

pub struct Invocation<'a> {
    pub action: &'a str,
    pub option: Option<&'a str>,
    args: BTreeMap<&'static str, &'a str>,
}

impl<'a> Invocation<'a> {
    pub fn parse(input: &'a str) -> Option<Self> {
        COMMANDS.iter().find_map(|usage| {
            let mut remaining = input.trim();
            let mut args = BTreeMap::new();
            let mut action = None;
            let mut option = None;
            for token in usage.split_whitespace() {
                let boundary = remaining
                    .find(char::is_whitespace)
                    .unwrap_or(remaining.len());
                let (word, rest) = remaining.split_at(boundary);
                if word.is_empty() {
                    return None;
                }

                if let Some(argument) = token.strip_prefix('<').and_then(|s| s.strip_suffix('>')) {
                    let (name, kind) = argument.split_once(':')?;
                    if kind == "text" || kind == "block_pos" {
                        args.insert(name, remaining);
                        remaining = "";
                    } else {
                        args.insert(name, word);
                        remaining = rest.trim_start();
                    }
                } else {
                    if token != word {
                        return None;
                    }
                    if action.is_none() {
                        action = Some(word);
                    } else {
                        option = Some(word);
                    }
                    remaining = rest.trim_start();
                }
            }
            remaining.is_empty().then_some(Self {
                action: action?,
                option,
                args,
            })
        })
    }

    pub fn argument(&self, name: &str) -> Option<&'a str> {
        self.args.get(name).copied()
    }
}

pub fn local_command(path: &str) -> bool {
    matches!(
        path.split_whitespace().next(),
        Some("remote" | "r" | "guide" | "gradient")
    )
}

pub fn position(h: &dyn ClientHost, value: &str) -> Result<Point, String> {
    let [x, y, z]: [&str; 3] = value
        .split_whitespace()
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| "Enter x, y, and z coordinates")?;
    let origin = h
        .local_player()
        .and_then(|p| p.entity().position(h))
        .ok_or("Player position unavailable")?;
    let parse = |coordinate: &str, base: f64| -> Result<i32, String> {
        if let Some(relative) = coordinate.strip_prefix('~') {
            let offset = if relative.is_empty() {
                0.
            } else {
                relative
                    .parse()
                    .map_err(|_| "Invalid relative coordinate")?
            };
            let result = (base + offset).floor();
            if result.is_finite() && result >= i32::MIN as f64 && result <= i32::MAX as f64 {
                return Ok(result as i32);
            }
            return Err("Coordinate out of range".into());
        }
        coordinate
            .parse()
            .map_err(|_| "Enter a whole-number or relative coordinate".into())
    };
    Ok([
        parse(x, origin[0])?,
        parse(y, origin[1])?,
        parse(z, origin[2])?,
    ])
}

pub fn control(action: &str) -> Option<Control> {
    Some(match action {
        "cut" => Control::Cut,
        "copy" => Control::Copy,
        "move" => Control::Move,
        "stack" => Control::Stack,
        "paste" => Control::Place(Placement::Free),
        "paste_a" => Control::Place(Placement::A),
        "paste_b" => Control::Place(Placement::B),
        "save" => Control::OpenDialog(Dialog::Save),
        "load" => Control::OpenDialog(Dialog::Open),
        "buildlist" => Control::BuildList,
        "clipboard_wand" => Control::ClipboardWand,
        "primitive_wand" => Control::MakeWand,
        "shape" => Control::PlacePrimitive(Placement::Free),
        "shape_a" => Control::PlacePrimitive(Placement::A),
        "shape_b" => Control::PlacePrimitive(Placement::B),
        "apply" => Control::Apply,
        "undo" => Control::Undo,
        "redo" => Control::Redo,
        "exact_states" => Control::ExactStates,
        "exposed_only" => Control::ExposedOnly,
        "replace_air" => Control::Air,
        "select_all" => Control::SelectAll(true),
        "select_none" => Control::SelectAll(false),
        "select_invert" => Control::SelectInvert,
        "copy_air" => Control::CopyAir,
        "copy_dirt" => Control::CopyDirt,
        "copy_water" => Control::CopyWater,
        "select_pasted" => Control::SelectPasted,
        "preserve" => Control::PreserveStates,
        "hollow" => Control::Hollow,
        "nightvision" => Control::Nightvision,
        "placement_options" => Control::OpenDialog(Dialog::Placement),
        "place" => Control::PlacementCommand(PlacementCommand::Apply),
        "cancel_placement" => Control::PlacementCommand(PlacementCommand::Cancel),
        "anchor" => Control::PlacementCommand(PlacementCommand::Anchor),
        "overlay" => Control::PlacementCommand(PlacementCommand::Ghost),
        "rotate" => Control::PlacementCommand(PlacementCommand::Rotate(RotationAxis::Y)),
        "rotate_x" => Control::PlacementCommand(PlacementCommand::Rotate(RotationAxis::X)),
        "rotate_z" => Control::PlacementCommand(PlacementCommand::Rotate(RotationAxis::Z)),
        "mirror" => Control::PlacementCommand(PlacementCommand::Mirror),
        "invert" => Control::PlacementCommand(PlacementCommand::Invert),
        "nudge_west" => Control::PlacementCommand(PlacementCommand::Nudge([-1, 0, 0])),
        "nudge_east" => Control::PlacementCommand(PlacementCommand::Nudge([1, 0, 0])),
        "nudge_north" => Control::PlacementCommand(PlacementCommand::Nudge([0, 0, -1])),
        "nudge_south" => Control::PlacementCommand(PlacementCommand::Nudge([0, 0, 1])),
        "nudge_up" => Control::PlacementCommand(PlacementCommand::Nudge([0, 1, 0])),
        "nudge_down" => Control::PlacementCommand(PlacementCommand::Nudge([0, -1, 0])),
        _ => return None,
    })
}

pub fn tab(action: &str) -> Option<Tab> {
    Some(match action {
        "fill_tab" | "fill" | "mix" => Tab::Fill,
        "clipboard_tab" | "clipboard" => Tab::Clipboard,
        "primitives_tab" | "primitive" | "primitives" => Tab::Primitives,
        "view_tab" | "view" => Tab::View,
        "hotkeys_tab" | "hotkeys" => Tab::Hotkeys,
        _ => return None,
    })
}

pub fn block_name(h: &dyn Host, value: &str) -> Result<String, String> {
    let value = value.trim().to_ascii_lowercase();
    let id = if edit::block(&value).contains(':') {
        value
    } else {
        format!("minecraft:{value}")
    };
    let state = h
        .block_state_id(&id)
        .ok_or_else(|| format!("Unknown block {id}"))?;
    h.block_state_string(state)
        .ok_or_else(|| format!("Unknown block state {id}"))
}

fn positive_weight(value: &str) -> Result<u16, String> {
    value
        .parse::<u16>()
        .ok()
        .filter(|&w| w > 0)
        .ok_or("Enter a positive weight up to 65,535".into())
}

fn parse_mix(h: &dyn Host, input: &str) -> Result<Vec<(String, u16)>, String> {
    let mut inside = false;
    let mut entries = Vec::new();
    for entry in input.split(|c| {
        if c == '[' {
            inside = true;
        }
        if c == ']' {
            inside = false;
        }
        c == ',' && !inside
    }) {
        let (weight, block) = entry
            .trim()
            .split_once('%')
            .ok_or("Use a mix like 70%stone,30%andesite")?;
        entries.push((block_name(h, block)?, positive_weight(weight.trim())?));
        if entries.len() > MIX_SLOTS {
            return Err(format!("A mix fits up to {MIX_SLOTS} blocks"));
        }
    }
    Ok(entries)
}

fn placement(value: Option<&str>) -> Placement {
    match value {
        Some("a") => Placement::A,
        Some("b") => Placement::B,
        _ => Placement::Free,
    }
}

impl State {
    pub fn replacing_blocks(&self) -> &BTreeMap<String, usize> {
        if self.exact_states {
            &self.selection.states
        } else {
            &self.selection.blocks
        }
    }

    pub fn set_mix_block(
        &mut self,
        h: &dyn ClientHost,
        index: usize,
        value: &str,
    ) -> Result<(), String> {
        let material = block_name(h, value)?;
        self.mix.get_mut(index).ok_or("No mix entry")?.0 = material;
        self.pick = None;
        Ok(())
    }

    pub fn open_tab(&mut self, h: &mut dyn ClientHost, tab: Tab) -> Result<(), String> {
        self.perform(h, Control::Tab(tab))?;
        self.dialog = None;
        if h.mod_screen() != Some(CLIENT_ID) {
            self.open_pending = true;
        }
        Ok(())
    }

    pub fn placement_command(
        &mut self,
        h: &mut dyn ClientHost,
        action: PlacementCommand,
    ) -> Result<(), String> {
        if !self.placing() {
            return Err("Begin a placement first".into());
        }
        match action {
            PlacementCommand::Apply => {
                self.commit_placement(h)?;
                if self.dialog == Some(Dialog::Placement) {
                    self.close_dialog(h);
                }
            }
            PlacementCommand::Cancel => {
                self.end_placement();
                if self.dialog == Some(Dialog::Placement) {
                    self.close_dialog(h);
                }
            }
            PlacementCommand::Anchor => self.lock_anchor(h),
            PlacementCommand::Ghost => self.guide.visible = !self.guide.visible,
            PlacementCommand::Rotate(axis) => {
                self.transform.rotate(axis);
                self.placement_transformed(h);
            }
            PlacementCommand::Mirror => {
                self.transform.mirror = !self.transform.mirror;
                self.placement_transformed(h);
            }
            PlacementCommand::Invert => {
                self.transform.invert = !self.transform.invert;
                self.placement_transformed(h);
            }
            PlacementCommand::Nudge(delta) => self.nudge(h, delta),
        }
        Ok(())
    }

    pub fn shortcut_command(
        &mut self,
        h: &mut dyn ClientHost,
        i: &Invocation<'_>,
        action: &str,
    ) -> Result<(), String> {
        let literal = i.option;
        let arg = |name| i.argument(name);
        match (action, literal) {
            ("paste", _) => self.perform(h, Control::Place(placement(literal))),
            ("shape", _) => self.perform(h, Control::PlacePrimitive(placement(literal))),
            ("wand", _) => self.perform(
                h,
                if literal == Some("primitive") {
                    Control::MakeWand
                } else {
                    Control::ClipboardWand
                },
            ),
            ("stack", _) if arg("count").is_some() => {
                self.stack_count = arg("count")
                    .and_then(|v| v.parse().ok())
                    .filter(|n| (1..=MAX_EDIT).contains(n))
                    .ok_or("Enter a positive copy count")?;
                if let Some(name) = arg("direction") {
                    self.stack_direction = STACK_DIRECTIONS
                        .iter()
                        .position(|(label, _)| label.eq_ignore_ascii_case(name))
                        .ok_or("Use facing, up, down, north, south, east, or west")?;
                }
                self.stack_preview(h)
            }
            ("orb", _) => {
                let target = tab(arg("tab").unwrap_or_default())
                    .ok_or("Choose fill, clipboard, primitives, view, or hotkeys")?;
                self.open_tab(h, target)
            }
            ("mix", _) => {
                if let Some(entries) = arg("entries") {
                    self.mix = parse_mix(h, entries)?;
                    self.perform(h, Control::Mode(Mode::Mix))
                } else {
                    self.open_tab(h, Tab::Fill)?;
                    self.perform(h, Control::Mode(Mode::Mix))
                }
            }
            ("solid", _) => {
                self.set_block(h, arg("block").ok_or("Choose a block")?)?;
                self.perform(h, Control::Mode(Mode::Solid))
            }
            ("gradient", Some("use")) => {
                let name = arg("name").unwrap_or_default();
                self.gradient = palettes::PRESETS
                    .iter()
                    .map(|(label, _)| *label)
                    .chain(self.presets.keys().map(String::as_str))
                    .position(|label| name.eq_ignore_ascii_case(label))
                    .ok_or("Unknown gradient")?;
                self.gradient_strip.invalidate();
                self.perform(h, Control::Mode(Mode::Gradient))
            }
            ("gradient", Some("direction")) => {
                self.direction = palettes::DIRECTIONS
                    .iter()
                    .position(|(name, _)| Some(*name) == arg("direction"))
                    .ok_or("Choose a gradient direction shown in the Orb")?;
                Ok(())
            }
            ("gradient", Some("randomness")) => {
                let value = arg("value")
                    .and_then(|v| v.parse().ok())
                    .filter(|n| (1..=10).contains(n))
                    .ok_or("Choose Randomness 1–10")?;
                self.perform(h, Control::Dither(value))
            }
            ("filter", _) => {
                let option = match literal {
                    Some("states") if !self.exact_states => Control::ExactStates,
                    Some("blocks") if self.exact_states => Control::ExactStates,
                    Some("states" | "blocks") => return Ok(()),
                    Some("exposed") => Control::ExposedOnly,
                    Some("air") => Control::Air,
                    Some("all") => Control::SelectAll(true),
                    Some("none") => Control::SelectAll(false),
                    Some("invert") => Control::SelectInvert,
                    Some("toggle") => {
                        let block = block_name(h, arg("block").unwrap_or_default())?;
                        Control::ToggleFilter(if self.exact_states {
                            block
                        } else {
                            edit::block(&block).into()
                        })
                    }
                    _ => return Err("Choose a replacement filter".into()),
                };
                self.perform(h, option)
            }
            ("primitive", _) => {
                if let Some(value) = arg("shape") {
                    let primitive = Primitive::ALL
                        .into_iter()
                        .find(|p| p.label().eq_ignore_ascii_case(value))
                        .ok_or("Choose a primitive shown in the Orb")?;
                    self.perform(h, Control::Primitive(primitive))
                } else {
                    self.open_tab(h, Tab::Primitives)
                }
            }
            ("size", _) => {
                let parse = |value: &str| {
                    value
                        .parse::<i32>()
                        .ok()
                        .filter(|n| (1..=MAX_EDIT as i32).contains(n))
                };
                let x = arg("width")
                    .and_then(parse)
                    .ok_or("Enter positive dimensions")?;
                self.primitive_size = [
                    x,
                    arg("height")
                        .map_or(Some(x), parse)
                        .ok_or("Enter a positive height")?,
                    arg("depth")
                        .map_or(Some(x), parse)
                        .ok_or("Enter a positive depth")?,
                ];
                self.primitive_sizes_linked = arg("height").is_none();
                Ok(())
            }
            ("rotate", _) => {
                let axis = match arg("axis").unwrap_or("y") {
                    "x" => RotationAxis::X,
                    "y" => RotationAxis::Y,
                    "z" => RotationAxis::Z,
                    _ => return Err("Choose x, y, or z".into()),
                };
                self.placement_command(h, PlacementCommand::Rotate(axis))
            }
            ("nudge", _) => {
                let direction = match arg("direction") {
                    Some("left") => [-1, 0, 0],
                    Some("right") => [1, 0, 0],
                    Some("forward") => [0, 0, -1],
                    Some("back") => [0, 0, 1],
                    Some("up") => [0, 1, 0],
                    Some("down") => [0, -1, 0],
                    _ => return Err("Choose left, right, forward, back, up, or down".into()),
                };
                self.placement_command(h, PlacementCommand::Nudge(direction))
            }
            ("clear", _) => {
                self.set_selection(None, None);
                self.notify("Selection cleared");
                Ok(())
            }
            ("resize", _) => {
                self.a.zip(self.b).ok_or("Select both corners to resize")?;
                self.toggle_drag(h);
                Ok(())
            }
            ("theme", _) => {
                if let Some(name) = arg("name") {
                    let theme = Theme::ALL
                        .into_iter()
                        .find(|theme| theme.palette().0.eq_ignore_ascii_case(name.trim()))
                        .ok_or("Choose a palette shown in View Settings")?;
                    self.perform(h, Control::ChooseTheme(theme))
                } else {
                    self.open_tab(h, Tab::View)?;
                    self.perform(h, Control::ThemePicker)
                }
            }
            ("color", _) => {
                let index = match arg("corner") {
                    Some("a") => 0,
                    Some("b") => 1,
                    Some("middle") => 2,
                    _ => return Err("Choose a, b, or middle".into()),
                };
                let hex = arg("hex").unwrap_or_default().trim_start_matches('#');
                let color = (hex.len() == 6)
                    .then(|| u32::from_str_radix(hex, 16).ok())
                    .flatten()
                    .ok_or("Enter a six-digit hex color")?;
                self.perform(h, Control::ChooseColor(index, color))
            }
            ("load" | "save", _) if arg("file").is_some() => {
                let file = arg("file").unwrap_or_default().trim();
                if file.is_empty()
                    || file.starts_with('.')
                    || file.chars().any(|c| c.is_control() || "/\\:".contains(c))
                {
                    return Err("Enter a local schematic filename".into());
                }
                if action == "load" {
                    let path = library(h).join(if file.contains('.') {
                        file.to_owned()
                    } else {
                        format!("{file}.schem")
                    });
                    self.set_clipboard(Schematic::load(&path, h)?);
                    Ok(())
                } else {
                    self.open_dialog(h, Dialog::Save)?;
                    let (label, format) = if let Some(name) = file.strip_suffix(".litematic") {
                        (name, FileType::Litematica)
                    } else {
                        (
                            file.strip_suffix(".schem").unwrap_or(file),
                            FileType::Sponge,
                        )
                    };
                    self.input = label.into();
                    self.file_type = format;
                    self.confirm_file(h, false)?;
                    self.open_pending = self.overwrite.is_some();
                    Ok(())
                }
            }
            _ => {
                let key = match action {
                    "cancel" => "cancel_placement",
                    "placement" => "placement_options",
                    "ghost" => "overlay",
                    other => other,
                }
                .replace('-', "_");
                self.perform(h, control(&key).ok_or("Unknown SCE action")?)
            }
        }
    }
}
