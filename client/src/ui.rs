use crate::{
    Control, Field, KEYS, Mode, Primitive, State, Tab, edit, mac_command, palettes, previews,
    settings::Theme,
    workflow::{self, Dialog, Placement},
};
use mod_api::*;

const WIDTH: f32 = 382.;
const HEIGHT: f32 = 244.;
const TEXT: u32 = 0xffedf3f5;
const MUTED: u32 = 0xff9eb3bf;
const GOLD: u32 = 0xffffce91;
const LINE: u32 = 0xff3a5261;

pub const GRADIENT_ROWS: usize = 7;
pub const PROPERTY_ROWS: usize = 4;
pub const SUGGESTION_ROWS: usize = 6;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ScrollArea {
    Replacing,
    Gradients,
    Properties,
    Suggestions,
}

#[derive(Clone, Copy)]
pub struct Scrollbar {
    pub area: ScrollArea,
    pub thumb: f32,
    pub height: f32,
    top: f32,
    travel: f32,
    max: usize,
}

impl Scrollbar {
    pub fn control(self, y: f32, offset: f32) -> Control {
        let position = ((y - self.top - offset) / self.travel).clamp(0., 1.);
        Control::Scroll(self.area, (position * self.max as f32).round() as usize)
    }
}

#[derive(Clone)]
pub struct Hit {
    rect: [f32; 4],
    pub action: Control,
    scrollbar: Option<Scrollbar>,
}

impl Hit {
    pub fn scrollbar(&self) -> Option<Scrollbar> {
        self.scrollbar
    }
    pub fn contains(&self, [x, y]: [f32; 2]) -> bool {
        let [left, top, width, height] = self.rect;
        x >= left && x < left + width && y >= top && y < top + height
    }

    pub fn slider_at(&self, x: f32) -> Option<u8> {
        if !matches!(self.action, Control::Dither(_)) {
            return None;
        }
        let normalized = ((x - self.rect[0]) / self.rect[2]).clamp(0., 1.);
        Some(1 + (normalized * 9.).round() as u8)
    }
}

struct Panel<'a> {
    draw: &'a mut dyn DrawContext,
    hits: Vec<Hit>,
    origin: [f32; 2],
    scale: f32,
    mouse: [f32; 2],
    accent: u32,
    theme: Theme,
    blink_caret: bool,
}

impl Panel<'_> {
    fn point(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        [
            self.origin[0] + x * self.scale,
            self.origin[1] + y * self.scale,
        ]
    }

    fn rect(&self, [x, y, width, height]: [f32; 4]) -> [f32; 4] {
        let [x, y] = self.point([x, y]);
        [x, y, width * self.scale, height * self.scale]
    }

    fn fill(&mut self, rect: [f32; 4], color: u32) {
        let color = match color {
            0xac0b131a | 0xc509141a | 0xff0e1d26 | 0xff0e2029 | 0xff101f28 | 0xff10212a
            | 0xff10212b | 0xff13242f | 0xff14212a | 0xff16303b | 0xff18252e | 0xff192a34
            | 0xff1e313e | 0xff233946 | 0xff254752 | 0xff293e4a | 0xff30545d | LINE
            | 0xff465d69 => self.theme.surface(color),
            _ => color,
        };
        self.draw.fill(self.rect(rect), color);
    }

    fn scrollbar(
        &mut self,
        rect: [f32; 4],
        area: ScrollArea,
        row: usize,
        max: usize,
        shown: usize,
    ) {
        if max == 0 {
            return;
        }
        let [x, y, w, h] = rect;
        let height = (h * shown as f32 / (max + shown) as f32).max(10.);
        let top = y + (h - height) * row.min(max) as f32 / max as f32;
        self.fill(rect, 0xff101f28);
        self.fill([x + 1., top, w - 2., height], self.accent);
        self.hits.push(Hit {
            rect: self.rect(rect),
            action: Control::Scroll(area, row),
            scrollbar: Some(Scrollbar {
                area,
                thumb: self.point([x, top])[1],
                height: height * self.scale,
                top: self.point([x, y])[1],
                travel: (h - height) * self.scale,
                max,
            }),
        });
    }

    fn line(&mut self, label: &str, x: f32, y: f32, width: f32, color: u32) {
        let value = fit(self.draw, label, width);
        let at = self.point([x, y]);
        self.draw.text_scaled(&value, at, self.scale, color, false);
    }

    fn button(&mut self, rect: [f32; 4], label: &str, action: Control, enabled: bool) {
        let hit = Hit {
            rect: self.rect(rect),
            action,
            scrollbar: None,
        };
        let accent = if enabled && hit.contains(self.mouse) {
            self.accent
        } else {
            LINE
        };
        let [x, y, w, h] = rect;
        self.fill(rect, accent);
        self.fill(
            [x + 1., y + 1., w - 2., h - 2.],
            if enabled { 0xff233946 } else { 0xff18252e },
        );
        let padding = if w <= 40. { 2. } else { 5. };
        self.line(
            label,
            x + padding,
            y + (h - 8.) / 2.,
            w - padding * 2.,
            if enabled { TEXT } else { MUTED },
        );
        if enabled {
            self.hits.push(hit);
        }
    }

    fn check(&mut self, rect: [f32; 4], label: &str, checked: bool, action: Control) {
        let [x, y, w, h] = rect;
        let hit = Hit {
            rect: self.rect(rect),
            action,
            scrollbar: None,
        };
        let border = if hit.contains(self.mouse) {
            self.accent
        } else if checked {
            LINE
        } else {
            0xff293e4a
        };
        self.fill(rect, border);
        self.fill(
            [x + 1., y + 1., w - 2., h - 2.],
            if checked { 0xff233946 } else { 0xff192a34 },
        );
        let cy = y + (h - 9.) / 2.;
        self.fill(
            [x + 5., cy, 9., 9.],
            if checked { self.accent } else { 0xff465d69 },
        );
        self.fill(
            [x + 6., cy + 1., 7., 7.],
            if checked { 0xff16303b } else { 0xff14212a },
        );
        if checked {
            for marks in [
                [[7., 4.], [8., 3.], [10., 5.], [9., 6.]],
                [[9., 5.], [12., 2.], [13., 3.], [10., 6.]],
            ] {
                let points = marks.map(|[dx, dy]| self.point([x + dx, cy + dy]));
                self.draw.quad(points, self.accent);
            }
        }
        self.line(
            label,
            x + 19.,
            y + (h - 8.) / 2.,
            w - 23.,
            if checked { TEXT } else { 0xff8499a5 },
        );
        self.hits.push(hit);
    }

    fn primary(&mut self, rect: [f32; 4], label: &str, action: Control, enabled: bool) {
        if !enabled {
            self.button(rect, label, action, false);
            return;
        }
        let [x, y, w, h] = rect;
        let hit = Hit {
            rect: self.rect(rect),
            action,
            scrollbar: None,
        };
        let hovered = hit.contains(self.mouse);
        self.fill(rect, self.accent);
        self.fill(
            [x + 1., y + 1., w - 2., h - 2.],
            if hovered { self.accent } else { 0xff30545d },
        );
        let center = x + (w - self.draw.text_width(label)) / 2.;
        self.line(
            label,
            center,
            y + (h - 8.) / 2.,
            w - 12.,
            if hovered { 0xff13242f } else { TEXT },
        );
        self.hits.push(hit);
    }

    fn slider(&mut self, rect: [f32; 4], value: u8) {
        let [x, y, w, h] = rect;
        self.fill([x + 4., y + h / 2. - 1., w - 8., 2.], LINE);
        let handle = x + 4. + (w - 8.) * f32::from(value - 1) / 9.;
        self.fill([x + 4., y + h / 2. - 1., handle - x - 4., 2.], self.accent);
        for stop in 0..10 {
            let at = x + 4. + (w - 8.) * stop as f32 / 9.;
            self.fill([at, y + h / 2. + 2., 1., 2.], MUTED);
        }
        self.fill([handle - 3., y + 1., 7., h - 2.], self.accent);
        self.hits.push(Hit {
            rect: self.rect(rect),
            action: Control::Dither(value),
            scrollbar: None,
        });
    }

    fn field(&mut self, rect: [f32; 4], label: &str, editing: bool, action: Control) {
        let [x, y, w, h] = rect;
        self.fill(rect, if editing { self.accent } else { LINE });
        self.fill([x + 1., y + 1., w - 2., h - 2.], 0xff101f28);
        let text_top = y + (h - 8.) / 2.;
        let available = w - 10.;
        if editing {
            let caret_width = self.draw.text_width("_");
            let visible_width = available - caret_width;
            let mut tail = label;
            while self.draw.text_width(tail) > visible_width {
                let Some(ch) = tail.chars().next() else { break };
                tail = &tail[ch.len_utf8()..];
            }
            self.line(tail, x + 5., text_top, visible_width, TEXT);
            if self.blink_caret {
                let at = x + 5. + self.draw.text_width(tail);
                self.line("_", at, text_top, caret_width, TEXT);
            }
        } else {
            self.line(label, x + 5., text_top, available, MUTED);
        }
        self.hits.push(Hit {
            rect: self.rect(rect),
            action,
            scrollbar: None,
        });
    }

    fn sheet(&mut self, rect: [f32; 4], text: &str) {
        self.fill(rect, 0xac0b131a);
        let [x, y, width, height] = rect;
        let w = self.draw.text_width(text);
        self.line(
            text,
            x + ((width - w) / 2.).max(7.),
            y + height / 2. - 4.,
            width - 14.,
            TEXT,
        );
    }

    fn instruction(&mut self, y: f32, before: &str, key: &str, after: &str) {
        let widths = [before, key, after].map(|text| self.draw.text_width(text));
        let x = (WIDTH - widths.iter().sum::<f32>()) / 2.;
        let key_x = x + widths[0];
        self.fill([key_x - 1., y - 1., widths[1] + 2., 10.], 0xff254752);
        self.line(before, x, y, widths[0], TEXT);
        self.line(key, key_x, y, widths[1], self.accent);
        self.line(after, key_x + widths[1], y, widths[2], TEXT);
    }
}

pub fn draw(host: &dyn ClientHost, s: &mut State, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
    if s.radial.is_some() {
        draw_radial(s, draw, mouse);
        return;
    }
    let [w, h] = draw.size();
    let scale = ((w - 12.) / WIDTH).min((h - 12.) / HEIGHT).min(1.35);
    if scale <= 0. {
        return;
    }
    let mut p = Panel {
        draw,
        hits: Vec::new(),
        origin: [
            ((w - WIDTH * scale) / 2.).floor(),
            ((h - HEIGHT * scale) / 2.).floor(),
        ],
        scale,
        mouse,
        accent: s.settings.theme.palette().1,
        theme: s.settings.theme,
        blink_caret: s
            .caret_clock
            .is_none_or(|started| started.elapsed().as_millis() % 1000 < 500),
    };
    s.filter_split = p.point([145., 0.])[0];
    p.draw.fill([0., 0., w, h], p.theme.surface(0x620c151c));
    p.fill([3., 3., WIDTH, HEIGHT], 0xc509141a);
    p.fill([0., 0., WIDTH, HEIGHT], LINE);
    p.fill([1., 1., WIDTH - 2., HEIGHT - 2.], 0xff13242f);
    if let Some(dialog) = s.dialog {
        file_dialog(&mut p, s, dialog);
    } else {
        tabs(&mut p, s);
        if matches!(s.tab, Tab::Fill | Tab::Clipboard) {
            let stats = selection_text(s);
            p.line(&stats, 10., 30., WIDTH - 20., MUTED);
            p.fill([9., 44., WIDTH - 18., 1.], LINE);
        } else {
            p.fill([9., 28., WIDTH - 18., 1.], LINE);
        }
        match s.tab {
            Tab::Fill => fill(&mut p, host, s),
            Tab::Clipboard => clipboard(&mut p, s),
            Tab::Primitives => primitives(&mut p, host, s),
            Tab::View => view_settings(&mut p, s),
            Tab::Hotkeys => hotkeys(&mut p, host, s),
        }
    }
    p.fill([9., 225., WIDTH - 18., 1.], LINE);
    p.line(
        if s.message.is_empty() {
            if s.permitted { "" } else { &s.status }
        } else {
            &s.message
        },
        10.,
        231.,
        WIDTH - 20.,
        GOLD,
    );
    s.hit = p.hits;
}

fn tabs(p: &mut Panel<'_>, s: &State) {
    for (i, (tab, name, tint, bg)) in [
        (Tab::Fill, "Fill", 0xff74d7ca, 0xff245050),
        (Tab::Clipboard, "Clipboard", 0xffffc581, 0xff5d4737),
        (Tab::Primitives, "Primitives", 0xffabdfa4, 0xff38573e),
        (Tab::View, "View Settings", 0xffedb8d5, 0xff573d55),
        (Tab::Hotkeys, "Hotkeys", 0xffb7bcff, 0xff3f4567),
    ]
    .into_iter()
    .enumerate()
    {
        let x = 7. + 74. * i as f32;
        let w = 72.;
        let rect = [x, 5., w, 19.];
        let hit = Hit {
            rect: p.rect(rect),
            action: Control::Tab(tab),
            scrollbar: None,
        };
        let on = s.tab == tab;
        p.fill(
            rect,
            if (on || hit.contains(p.mouse)) && p.theme != Theme::EchoShard {
                0xff30545d
            } else if on || hit.contains(p.mouse) {
                bg
            } else {
                0xff1e313e
            },
        );
        p.fill([x, 23., w, 1.], if on { p.accent } else { tint });
        let offset = ((w - p.draw.text_width(name)) / 2.).max(2.);
        p.line(name, x + offset, 11., w - 4., if on { TEXT } else { tint });
        p.hits.push(hit);
    }
}

fn fill(p: &mut Panel<'_>, h: &dyn ClientHost, s: &mut State) {
    p.fill([145., 48., 1., 152.], LINE);
    p.line("Replacing", 10., 54., 128., p.accent);
    p.line("Select:", 10., 72., 36., MUTED);
    let available = !s.replacing_blocks().is_empty();
    for (rect, label, action) in [
        ([47., 68., 21., 15.], "All", Control::SelectAll(true)),
        ([70., 68., 29., 15.], "None", Control::SelectAll(false)),
        ([101., 68., 39., 15.], "Invert", Control::SelectInvert),
    ] {
        p.button(rect, label, action, available);
    }
    p.check(
        [10., 86., 130., 15.],
        "Replace Air",
        s.include_air,
        Control::Air,
    );
    p.check(
        [10., 102., 130., 15.],
        "Match exact states",
        s.exact_states,
        Control::ExactStates,
    );
    p.check(
        [10., 118., 130., 15.],
        "Exposed surfaces",
        s.exposed_only,
        Control::ExposedOnly,
    );
    let blocks = s.replacing_blocks();
    let max = previews::grid_max(blocks.len());
    let row = s.replace_row.min(max);
    let mut tooltip = None;
    for (i, id) in blocks
        .keys()
        .skip(row * previews::GRID_COLUMNS)
        .take(previews::GRID_COLUMNS * previews::GRID_ROWS)
        .enumerate()
    {
        let x = 10. + (i % previews::GRID_COLUMNS) as f32 * 20.;
        let y = 136. + (i / previews::GRID_COLUMNS) as f32 * 19.;
        let rect = [x, y, 18., 18.];
        let checked = s.filter.as_ref().is_none_or(|filter| filter.contains(id));
        let hit = Hit {
            rect: p.rect(rect),
            action: Control::ToggleFilter(id.clone()),
            scrollbar: None,
        };
        let hover = hit.contains(p.mouse) && !s.choosing_gradient;
        p.fill(
            rect,
            if hover {
                p.accent
            } else if checked {
                LINE
            } else {
                0xff18252e
            },
        );
        let texture = p.rect([x + 1., y + 1., 16., 16.]);
        previews::grid(
            p.draw,
            s,
            i,
            id,
            texture,
            if checked { u32::MAX } else { 0xff626262 },
        );
        if !checked {
            p.fill([x + 1., y + 1., 16., 16.], 0x42212830);
        }
        if hover {
            let title = if s.exact_states && id.contains('[') {
                id.strip_prefix("minecraft:").unwrap_or(id).to_owned()
            } else {
                workflow::name(id)
            };
            tooltip = Some((x, y, title));
        }
        p.hits.push(hit);
    }
    p.scrollbar(
        [133., 136., 7., 55.],
        ScrollArea::Replacing,
        row,
        max,
        previews::GRID_ROWS,
    );
    if !s.selection.ready && s.bounds().is_some() {
        p.line("Scanning…", 10., 197., 130., MUTED);
    } else if s.selection.missing > 0 {
        p.line("Some blocks are unloaded", 10., 197., 130., GOLD);
    }
    let available = s.permitted;
    p.button([10., 207., 63., 16.], "Undo", Control::Undo, available);
    p.button([76., 207., 64., 16.], "Redo", Control::Redo, available);
    let fits = s
        .bounds()
        .and_then(|b| b.volume())
        .is_some_and(|v| v <= crate::protocol::MAX_EDIT);
    p.primary(
        [153., 206., 219., 18.],
        "Apply",
        Control::Apply,
        available && fits && s.selection.ready && s.selection.missing == 0,
    );
    materials(p, h, s);
    if let Some((x, y, title)) = tooltip {
        let width = (p.draw.text_width(&title) + 9.).min(WIDTH - 14.);
        let x = x.min(WIDTH - width - 7.).max(7.);
        p.fill([x, y - 15., width, 14.], LINE);
        p.fill([x + 1., y - 14., width - 2., 12.], 0xff101f28);
        p.line(&title, x + 4., y - 12., width - 8., TEXT);
    }

    if s.bounds().is_none() {
        p.fill([9., 46., WIDTH - 18., 178.], 0xac0b131a);
        let title = "Select at least one block to enable fill.";
        let width = p.draw.text_width(title);
        p.line(title, (WIDTH - width) / 2., 105., width, TEXT);
        let a = key_label(h, "corner_a").replace(" click", "-click");
        let b = key_label(h, "corner_b").replace(" click", "-click");
        p.instruction(126., "", &a, " with the Orb to select point A,");
        p.instruction(139., "and ", &b, " to select point B.");
        p.instruction(
            154.,
            "Press ",
            &key_label(h, "drag_selection"),
            " to resize each face.",
        );
        p.hits.truncate(5);
    }
}

fn materials(p: &mut Panel<'_>, h: &dyn ClientHost, s: &mut State) {
    p.line("Fill With", 153., 54., 219., p.accent);
    p.button(
        [153., 68., 91., 18.],
        match s.mode {
            Mode::Solid => "Solid  ▾",
            Mode::Gradient => "Gradient  ▾",
            Mode::Mix => "Weighted mix  ▾",
        },
        Control::ModePicker,
        true,
    );
    match s.mode {
        Mode::Solid => {
            let focused = s.pick == Some(Field::Block);
            let material = s.visible_material(h);
            let label = if focused {
                &s.input
            } else if material.is_empty() {
                if s.tab == Tab::Primitives {
                    "Type a full block name…"
                } else {
                    "Type a block name…"
                }
            } else {
                edit::block(material)
            };
            p.field(
                [153., 93., 219., 18.],
                label,
                focused,
                Control::Focus(Field::Block),
            );
            if edit::is_air(material) && s.tab == Tab::Primitives {
                p.line("Air · clears blocks", 153., 120., 219., GOLD);
            } else if !material.is_empty() {
                let preview = p.rect([304., 118., 65., 65.]);
                previews::model(p.draw, s, preview);
            }
            if !focused && !material.is_empty() && !s.material_options.is_empty() {
                let current = edit::properties(material);
                let max = s.material_options.len().saturating_sub(PROPERTY_ROWS);
                let row = s.property_row.min(max);
                for (i, (property, values)) in s
                    .material_options
                    .iter()
                    .skip(row)
                    .take(PROPERTY_ROWS)
                    .enumerate()
                {
                    let y = 115. + 18. * i as f32;
                    let value = current.get(property.as_str()).copied().unwrap_or("");
                    let Some(first) = values.first() else {
                        continue;
                    };
                    let next = values
                        .iter()
                        .position(|v| v == value)
                        .and_then(|at| values.get(at + 1))
                        .unwrap_or(first);
                    let action = Control::ChooseProperty(property.clone(), next.clone());
                    let label = friendly(property);
                    if values.len() == 2
                        && values
                            .iter()
                            .all(|v| matches!(v.as_str(), "true" | "false"))
                    {
                        p.check([153., y, 131., 15.], &label, value == "true", action);
                    } else {
                        p.line(&label, 153., y + 4., 58., MUTED);
                        p.button(
                            [214., y, 70., 15.],
                            &format!("{} ›", friendly(value)),
                            action,
                            true,
                        );
                    }
                }
                p.scrollbar(
                    [288., 115., 7., 69.],
                    ScrollArea::Properties,
                    row,
                    max,
                    PROPERTY_ROWS,
                );
                if s.tab == Tab::Fill {
                    p.check(
                        [153., 187., 142., 15.],
                        "Preserve existing",
                        s.preserve_states,
                        Control::PreserveStates,
                    );
                }
            }
            if focused && !s.input.is_empty() {
                let matches = s.suggestions();
                let max = matches.len().saturating_sub(SUGGESTION_ROWS);
                let row = s.suggestion_row.min(max);
                if matches.is_empty() && !s.input.contains('[') {
                    p.line("No matching blocks", 153., 119., 219., MUTED);
                }
                for (i, &id) in matches.iter().enumerate().skip(row).take(SUGGESTION_ROWS) {
                    let label = format!(
                        "{}{}",
                        if i == s.suggest { "› " } else { "" },
                        id.strip_prefix("minecraft:").unwrap_or(id)
                    );
                    p.button(
                        [153., 115. + (i - row) as f32 * 15., 210., 14.],
                        &label,
                        Control::ChooseBlock(id.into()),
                        true,
                    );
                }
                p.scrollbar(
                    [365., 115., 7., 89.],
                    ScrollArea::Suggestions,
                    row,
                    max,
                    SUGGESTION_ROWS,
                );
            }
        }
        Mode::Mix => mix_materials(p, h, s),
        Mode::Gradient => {
            p.button(
                [248., 68., 124., 18.],
                &format!("{}  ▾", s.gradient_name()),
                Control::GradientPicker,
                true,
            );
            p.line("Direction", 153., 97., 62., MUTED);
            p.button(
                [218., 91., 78., 17.],
                palettes::DIRECTIONS[s.direction].0,
                Control::DirectionNext,
                true,
            );
            let strip = [153., 113., 219., 19.];
            p.fill(strip, 0xff0e1d26);
            let strip = p.rect(strip);
            s.gradient_strip.draw(p.draw, strip);
            p.line(
                &format!("Randomness  {}", s.dithering()),
                153.,
                143.,
                100.,
                p.accent,
            );
            p.slider([248., 139., 124., 16.], s.dithering());
            p.line("1", 250., 158., 18., MUTED);
            p.line("10", 359., 158., 13., MUTED);
            let command = "/sce gradient add";
            let command_x = 153. + p.draw.text_width("use ");
            let command_width = p.draw.text_width(command);
            p.fill([command_x - 1., 169., command_width + 2., 10.], 0xff254752);
            p.line("use ", 153., 170., 30., MUTED);
            p.line(command, command_x, 170., command_width, p.accent);
            p.line(
                " on a column",
                command_x + command_width + 1.,
                170.,
                94.,
                MUTED,
            );
            p.line(
                "or row of selected blocks to create",
                153.,
                180.,
                219.,
                MUTED,
            );
            p.line("gradients.", 153., 190., 219., MUTED);
        }
    }
    if s.mode_picker {
        p.button(
            [153., 88., 91., 15.],
            "Solid",
            Control::Mode(Mode::Solid),
            true,
        );
        p.button(
            [153., 104., 91., 15.],
            "Gradient",
            Control::Mode(Mode::Gradient),
            true,
        );
        p.button(
            [153., 120., 91., 15.],
            "Weighted mix",
            Control::Mode(Mode::Mix),
            true,
        );
    } else if s.choosing_gradient {
        let count = s.gradient_count();
        let max = count.saturating_sub(GRADIENT_ROWS);
        let row = s.gradient_row.min(max);
        p.fill([245., 88., 129., 104.], 0xff10212a);
        for i in (row..count).take(GRADIENT_ROWS) {
            let name = palettes::PRESETS
                .get(i)
                .map(|(name, _)| *name)
                .or_else(|| {
                    s.presets
                        .keys()
                        .nth(i - palettes::PRESETS.len())
                        .map(String::as_str)
                })
                .unwrap_or_default();
            let y = 90. + 14. * (i - row) as f32;
            let label = if s.gradient_cursor == Some(i) || s.gradient == i {
                format!("› {name}")
            } else {
                name.to_owned()
            };
            if s.gradient_cursor == Some(i) {
                p.fill([247., y - 1., 116., 15.], p.accent);
            }
            p.button(
                [248., y, 114., 13.],
                &label,
                Control::ChooseGradient(i),
                true,
            );
        }
        p.scrollbar(
            [365., 90., 7., 97.],
            ScrollArea::Gradients,
            row,
            max,
            GRADIENT_ROWS,
        );
    }
}

fn mix_materials(p: &mut Panel<'_>, h: &dyn ClientHost, s: &State) {
    p.line("Block", 153., 92., 136., MUTED);
    p.line("Weight", 308., 92., 58., MUTED);
    for (i, (block, weight)) in s.mix.iter().enumerate() {
        let y = 103. + i as f32 * 13.;
        let block_field = Field::MixBlock(i);
        let weight_field = Field::MixWeight(i);
        let block_active = s.pick == Some(block_field);
        let weight_active = s.pick == Some(weight_field);
        let block = block.strip_prefix("minecraft:").unwrap_or(block);
        let label = if block_active {
            &s.input
        } else if block.is_empty() {
            "Choose block…"
        } else {
            block
        };
        let weight = weight.to_string();
        p.field(
            [153., y, 148., 13.],
            label,
            block_active,
            Control::Focus(block_field),
        );
        p.field(
            [305., y, 45., 13.],
            if weight_active { &s.input } else { &weight },
            weight_active,
            Control::Focus(weight_field),
        );
        p.button([355., y, 17., 13.], "×", Control::RemoveMixBlock(i), true);
    }
    p.button(
        [153., 184., 88., 13.],
        "Add block",
        Control::AddMixBlock,
        s.mix.len() < crate::MIX_SLOTS,
    );
    let total: u32 = s.mix.iter().map(|(_, weight)| u32::from(*weight)).sum();
    p.line(&format!("Total weight {total}"), 247., 187., 124., MUTED);
    if let Some(Field::MixBlock(i)) = s.pick
        && !s.input.is_empty()
        && !s.mode_picker
    {
        let matches = s.suggestions();
        let row = s.suggest.saturating_sub(2);
        if matches.is_empty() || h.block_state_id(&s.input).is_some() {
            return;
        }
        p.fill([153., 119., 149., 42.], 0xff13242f);
        for (index, block) in matches.into_iter().enumerate().skip(row).take(3) {
            let name = block.strip_prefix("minecraft:").unwrap_or(block);
            let label = if index == s.suggest {
                format!("› {name}")
            } else {
                name.to_owned()
            };
            p.button(
                [154., 119. + 14. * (index - row) as f32, 148., 13.],
                &label,
                Control::ChooseMixBlock(i, block.to_owned()),
                true,
            );
        }
    }
}

fn primitives(p: &mut Panel<'_>, h: &dyn ClientHost, s: &mut State) {
    p.line("Shape", 10., 37., 130., p.accent);
    p.fill([145., 34., 1., 190.], LINE);
    p.button(
        [10., 50., 130., 18.],
        &format!("{}  ▾", s.primitive.label()),
        Control::PrimitivePicker,
        true,
    );
    p.check([10., 76., 130., 16.], "Hollow", s.hollow, Control::Hollow);
    for (i, label) in ["All", "Width (X)", "Height (Y)", "Depth (Z)"]
        .into_iter()
        .enumerate()
    {
        let y = 105. + 21. * i as f32;
        p.line(
            label,
            10.,
            y + 4.,
            72.,
            if i == 0 { p.accent } else { MUTED },
        );
        let field = i.checked_sub(1).map_or(Field::AllSizes, Field::Size);
        let editing = s.pick == Some(field);
        let value = if editing {
            s.input.clone()
        } else if i > 0 {
            s.primitive_size[i - 1].to_string()
        } else if s.primitive_sizes_linked {
            s.primitive_size[0].to_string()
        } else {
            String::new()
        };
        p.field([83., y, 57., 15.], &value, editing, Control::Focus(field));
    }
    p.fill([153., 202., 219., 1.], LINE);
    for (rect, label, placement, enabled) in [
        (
            [153., 206., 67., 18.],
            "Place on A",
            Placement::A,
            s.a.is_some(),
        ),
        (
            [223., 206., 67., 18.],
            "Place on B",
            Placement::B,
            s.b.is_some(),
        ),
        (
            [293., 206., 79., 18.],
            "Let Me Place",
            Placement::Free,
            true,
        ),
    ] {
        p.button(rect, label, Control::PlacePrimitive(placement), enabled);
    }
    p.origin[1] -= 17. * p.scale;
    materials(p, h, s);
    p.origin[1] += 17. * p.scale;
    p.button(
        [153., 183., 219., 17.],
        "Make Wand",
        Control::MakeWand,
        h.local_player()
            .is_some_and(|player| player.is_creative(h) == Some(true)),
    );
    if s.primitive_picker {
        p.fill(
            [9., 69., 132., 3. + Primitive::ALL.len() as f32 * 17.],
            0xff10212a,
        );
        for (i, primitive) in Primitive::ALL.into_iter().enumerate() {
            p.button(
                [10., 71. + i as f32 * 17., 130., 15.],
                primitive.label(),
                Control::Primitive(primitive),
                true,
            );
        }
    }
}

fn view_settings(p: &mut Panel<'_>, s: &State) {
    p.check(
        [10., 36., 362., 21.],
        "Nightvision",
        s.settings.nightvision,
        Control::Nightvision,
    );
    p.line("UI palette", 10., 69., 128., TEXT);
    p.button(
        [145., 63., 227., 19.],
        &format!("{}  ▾", s.settings.theme.palette().0),
        Control::ThemePicker,
        true,
    );
    for (i, label) in ["Selection A", "Selection B", "Selection middle"]
        .into_iter()
        .enumerate()
    {
        let y = 94. + 34. * i as f32;
        p.line(label, 10., y + 6., 127., TEXT);
        p.fill([149., y, 27., 20.], s.settings.color(i));
        let editing = s.pick == Some(Field::Color(i));
        let value = if editing {
            s.input.clone()
        } else {
            format!("#{:06X}", s.settings.color(i) & 0xffffff)
        };
        p.field(
            [184., y, 110., 20.],
            &value,
            editing,
            Control::Focus(Field::Color(i)),
        );
        p.button(
            [302., y, 70., 20.],
            "Presets ▾",
            Control::ColorPicker(i),
            true,
        );
    }
    if s.theme_picker {
        p.fill([145., 84., 229., 51.], 0xff0e2029);
        for (i, theme) in Theme::ALL.into_iter().enumerate() {
            let (name, accent, background) = theme.palette();
            let x = 148. + 111. * (i % 2) as f32;
            let y = 87. + 15. * (i / 2) as f32;
            p.button(
                [x, y, 108., 14.],
                &format!("     {name}"),
                Control::ChooseTheme(theme),
                true,
            );
            p.draw.fill(p.rect([x + 5., y + 3., 12., 8.]), background);
            p.draw.fill(p.rect([x + 5., y + 3., 4., 8.]), accent);
        }
    } else if let Some(index) = s.color_picker {
        const PRESETS: [(&str, u32); 10] = [
            ("Red", 0xdf5558),
            ("Orange", 0xffaa55),
            ("Yellow", 0xf3d35a),
            ("Green", 0x71d76a),
            ("Cyan", 0x64e5ed),
            ("Blue", 0x6292f1),
            ("Purple", 0xb285ec),
            ("Pink", 0xf68eb7),
            ("White", 0xf5f5f5),
            ("Gray", 0x9faab5),
        ];
        let y = 94. + 34. * index as f32;
        let top = if index <= 1 { y + 22. } else { y - 80. };
        p.fill([145., top, 229., 78.], 0xff0e2029);
        for (i, (label, color)) in PRESETS.into_iter().enumerate() {
            let x = 148. + 111. * (i % 2) as f32;
            let y = top + 3. + 14. * (i / 2) as f32;
            p.button(
                [x, y, 108., 13.],
                &format!("     {label}"),
                Control::ChooseColor(index, color),
                true,
            );
            p.fill([x + 5., y + 3., 11., 7.], color | 0xff000000);
        }
    }
}

fn clipboard(p: &mut Panel<'_>, s: &State) {
    p.fill([190., 48., 1., 172.], LINE);
    p.line("Copy", 10., 54., 176., p.accent);
    p.button(
        [10., 70., 174., 22.],
        "Copy Selection",
        Control::Copy,
        s.bounds().is_some(),
    );
    p.button(
        [10., 96., 174., 22.],
        "Save Selection",
        Control::OpenDialog(Dialog::Save),
        s.bounds().is_some(),
    );
    p.button(
        [10., 122., 174., 22.],
        "Copy from File",
        Control::OpenDialog(Dialog::Open),
        true,
    );
    let selected = s.bounds().is_some() && s.permitted;
    p.button([10., 150., 52., 19.], "Cut", Control::Cut, selected);
    p.button([66., 150., 55., 19.], "Move", Control::Move, selected);
    p.button([125., 150., 59., 19.], "Stack", Control::Stack, selected);
    p.check(
        [10., 177., 80., 18.],
        "Copy Air",
        s.copy_flags.air,
        Control::CopyAir,
    );
    p.check(
        [94., 177., 90., 18.],
        "Copy Dirt",
        s.copy_flags.dirt,
        Control::CopyDirt,
    );
    p.check(
        [10., 199., 174., 18.],
        "Copy Water",
        s.copy_flags.water,
        Control::CopyWater,
    );
    let before = p.hits.len();
    p.line("Paste", 198., 54., 174., p.accent);
    let clipboard = s.clipboard.as_ref().filter(|f| !f.cells.is_empty());
    p.button(
        [198., 70., 174., 22.],
        "Paste on A",
        Control::Place(Placement::A),
        clipboard.is_some() && s.a.is_some(),
    );
    p.button(
        [198., 96., 174., 22.],
        "Paste on B",
        Control::Place(Placement::B),
        clipboard.is_some() && s.b.is_some(),
    );
    p.button(
        [198., 122., 174., 22.],
        "Let Me Place",
        Control::Place(Placement::Free),
        clipboard.is_some(),
    );
    p.button(
        [287., 196., 85., 22.],
        "Build List",
        Control::BuildList,
        clipboard.is_some(),
    );
    p.button(
        [198., 196., 85., 22.],
        "Make Wand",
        Control::ClipboardWand,
        clipboard.is_some(),
    );
    if let Some(file) = clipboard {
        p.check(
            [198., 170., 174., 19.],
            "Change selection to pasted",
            s.select_pasted,
            Control::SelectPasted,
        );
        if let Some([w, h, l]) = file.bounds().and_then(|b| b.size()) {
            p.line(&format!("{w} × {h} × {l}"), 198., 157., 175., MUTED);
        }
    } else {
        p.sheet([194., 49., 180., 173.], "Copy Something First");
        p.hits.truncate(before);
    }
}

fn file_dialog(p: &mut Panel<'_>, s: &State, dialog: Dialog) {
    let title = match dialog {
        Dialog::Save => "Save Selection",
        Dialog::Open => "Copy from File",
        Dialog::BuildList => "Build List",
        Dialog::Stack => "Stack Selection",
        Dialog::Placement => "Placement Controls",
    };
    p.line(title, 11., 13., 360., p.accent);
    p.fill([9., 27., WIDTH - 18., 1.], LINE);
    if dialog == Dialog::Stack {
        p.line("Additional copies", 13., 48., 150., TEXT);
        let count = s.stack_count.to_string();
        let editing = s.pick == Some(Field::StackCount);
        p.field(
            [156., 42., 70., 20.],
            if editing { &s.input } else { &count },
            editing,
            Control::Focus(Field::StackCount),
        );
        p.line("Direction", 13., 83., 140., TEXT);
        p.button(
            [156., 77., 114., 20.],
            &format!("{}  ›", workflow::STACK_DIRECTIONS[s.stack_direction].0),
            Control::StackDirection,
            true,
        );
        p.line(
            "Copies repeat edge to edge and use your Copy options.",
            13.,
            124.,
            355.,
            MUTED,
        );
        p.button(
            [181., 196., 79., 22.],
            "Cancel",
            Control::CancelDialog,
            true,
        );
        p.primary(
            [269., 196., 103., 22.],
            "Preview Stack",
            Control::StackPreview,
            true,
        );
        return;
    }
    if dialog == Dialog::Placement {
        placement_panel(p, s);
        return;
    }
    if dialog == Dialog::BuildList {
        let page = s.file_page.min(s.build_rows.len().saturating_sub(1) / 10);
        for (i, row) in s.build_rows.iter().skip(page * 10).take(10).enumerate() {
            p.line(row, 12., 37. + 14. * i as f32, 354., TEXT);
        }
        pager(p, page, s.build_rows.len().div_ceil(10));
        p.button([271., 196., 101., 22.], "Done", Control::CancelDialog, true);
        return;
    }
    if dialog == Dialog::Save {
        let label = if s.input.is_empty() && s.pick.is_none() {
            "File name…"
        } else {
            &s.input
        };
        p.field(
            [10., 35., 246., 20.],
            label,
            s.pick == Some(Field::FileName),
            Control::Focus(Field::FileName),
        );
        p.button(
            [263., 35., 109., 20.],
            &format!(".{}  ↔", s.file_type.extension()),
            Control::ToggleFormat,
            true,
        );
    }
    let page = s.file_page.min(s.library_files.len().saturating_sub(1) / 6);
    for (i, path) in s.library_files.iter().enumerate().skip(page * 6).take(6) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let label = format!(
            "{}{name}",
            if s.file_selected == Some(i) {
                "› "
            } else {
                ""
            }
        );
        p.button(
            [10., 61. + 20. * (i % 6) as f32, 362., 18.],
            &label,
            Control::ChooseFile(i),
            true,
        );
    }
    if s.library_files.is_empty() {
        p.line(
            "No schematics in this profile’s schematics folder",
            10.,
            70.,
            360.,
            MUTED,
        );
    }
    pager(p, page, s.library_files.len().div_ceil(6));
    p.button(
        [186., 196., 72., 22.],
        "Cancel",
        Control::CancelDialog,
        true,
    );
    p.button(
        [264., 196., 108., 22.],
        if dialog == Dialog::Save {
            "Save"
        } else {
            "Copy to Clipboard"
        },
        Control::ConfirmFile,
        if dialog == Dialog::Save {
            !s.input.trim().is_empty()
        } else {
            s.file_selected.is_some()
        },
    );
    if let Some(path) = &s.overwrite {
        p.hits.clear();
        p.fill([10., 35., 362., 181.], 0xff10212b);
        p.line("Overwrite the existing schematic?", 24., 79., 332., GOLD);
        p.line(
            &path.file_name().unwrap_or_default().to_string_lossy(),
            24.,
            101.,
            332.,
            TEXT,
        );
        p.button(
            [178., 152., 81., 22.],
            "No",
            Control::Overwrite(false),
            true,
        );
        p.button(
            [267., 152., 89., 22.],
            "Yes",
            Control::Overwrite(true),
            true,
        );
    }
}

fn placement_panel(p: &mut Panel<'_>, s: &State) {
    let enabled = s.placement.is_some();
    for (i, (label, key)) in [
        ("Rotate Y", "rotate"),
        ("Rotate X", "rotate_x"),
        ("Rotate Z", "rotate_z"),
        ("Mirror", "mirror"),
        ("Invert", "invert"),
        ("Ghost", "overlay"),
        ("Nudge left", "nudge_west"),
        ("Nudge right", "nudge_east"),
        ("Lock / release", "anchor"),
        ("Nudge forward", "nudge_north"),
        ("Nudge back", "nudge_south"),
        ("Nudge up", "nudge_up"),
        ("Nudge down", "nudge_down"),
    ]
    .into_iter()
    .enumerate()
    {
        let x = 10. + 121. * (i % 3) as f32;
        let y = 41. + 26. * (i / 3) as f32;
        if let Some(action) = crate::shortcuts::control(key) {
            p.button([x, y, 117., 20.], label, action, enabled);
        }
    }
    p.button(
        [10., 196., 106., 22.],
        "Back to Preview",
        Control::CancelDialog,
        enabled,
    );
    if let Some(cancel) = crate::shortcuts::control("cancel_placement") {
        p.button([122., 196., 106., 22.], "Cancel Placement", cancel, enabled);
    }
    if let Some(place) = crate::shortcuts::control("place") {
        p.primary([234., 196., 138., 22.], "Apply Placement", place, enabled);
    }
}

fn draw_radial(s: &mut State, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
    let Some(radial) = s.radial.as_mut() else {
        return;
    };
    let [cx, cy] = *radial.origin.get_or_insert(mouse);
    radial.mouse = Some(mouse);
    let choice = radial.choice();
    let theme = s.settings.theme;
    let accent = theme.palette().1;
    let divides = |x: i32, y: i32| {
        if x.abs() >= y.abs() {
            if x > 0 { 1 } else { 3 }
        } else if y > 0 {
            2
        } else {
            0
        }
    };
    for y in -58_i32..=58 {
        let color = |x: i32| {
            let distance = x * x + y * y;
            if distance > 58 * 58 || distance < 18 * 18 || (x.abs() - y.abs()).abs() <= 1 {
                return 0;
            }
            if Some(divides(x, y)) == choice {
                accent
            } else {
                theme.surface(0xf0203642)
            }
        };
        let mut start = -58;
        let mut previous = color(start);
        for x in -57..=59 {
            let current = color(x);
            if current != previous {
                if previous != 0 {
                    draw.fill(
                        [cx + start as f32, cy + y as f32, (x - start) as f32, 1.],
                        previous,
                    );
                }
                start = x;
                previous = current;
            }
        }
    }
    for (i, (label, _, _)) in crate::shortcuts::RADIAL.iter().enumerate() {
        let [x, y] = [[0., -40.], [39., 0.], [0., 40.], [-39., 0.]][i];
        let w = draw.text_width(label);
        draw.text(
            label,
            [cx + x - w / 2., cy + y - 4.],
            if Some(i) == choice { 0xff14212a } else { TEXT },
            false,
        );
    }
}

fn pager(p: &mut Panel<'_>, page: usize, pages: usize) {
    if pages <= 1 {
        return;
    }
    p.button([10., 197., 23., 20.], "‹", Control::Page(-1), page > 0);
    p.button(
        [39., 197., 23., 20.],
        "›",
        Control::Page(1),
        page + 1 < pages,
    );
    p.line(&format!("{} / {}", page + 1, pages), 70., 204., 95., MUTED);
}

fn hotkeys(p: &mut Panel<'_>, h: &dyn ClientHost, s: &State) {
    let start = s.scroll.min(KEYS.len().saturating_sub(10));
    for (i, &(key, label, _, _)) in KEYS.iter().enumerate().skip(start).take(10) {
        let y = 33. + 18. * (i - start) as f32;
        p.line(label, 10., y + 5., 141., TEXT);
        p.button(
            [156., y, 105., 16.],
            &if s.key_capture == Some(i) {
                "Press a key…".into()
            } else {
                key_label(h, key)
            },
            Control::Bind(i),
            true,
        );
        p.button([268., y, 49., 16.], "Unbind", Control::Unbind(i), true);
        p.button([322., y, 50., 16.], "Reset", Control::Reset(i), true);
    }
    p.line("Scroll for all shortcuts", 10., 214., 245., MUTED);
    p.line(
        &format!(
            "{}–{} / {}",
            start + 1,
            (start + 10).min(KEYS.len()),
            KEYS.len()
        ),
        300.,
        214.,
        72.,
        MUTED,
    );
}

pub fn key_label(h: &dyn ClientHost, id: &str) -> String {
    let Some((key, mods)) = h.mod_key(crate::CLIENT_ID, id) else {
        return "Unavailable".into();
    };
    if key == "key.keyboard.unknown" {
        return "Unbound".into();
    }
    let mut label = String::new();
    let index = KEYS
        .iter()
        .position(|(key, _, _, _)| *key == id)
        .unwrap_or(usize::MAX);
    if mods.control() {
        label.push_str(if mac_command(index, mods.bits) {
            "Cmd "
        } else {
            "Ctrl "
        });
    }
    if mods.shift() {
        label.push_str("Shift+");
    }
    if mods.alt() {
        label.push_str(if cfg!(target_os = "macos") {
            "Option+"
        } else {
            "Alt+"
        });
    }
    label.push_str(&match key.as_str() {
        "key.mouse.left" => "Left click".into(),
        "key.mouse.right" => "Right click".into(),
        "key.mouse.middle" => "Middle click".into(),
        name => workflow::name(name.rsplit('.').next().unwrap_or(name)),
    });
    label
}

fn selection_text(s: &State) -> String {
    let coords = s.target();
    if let Some([w, h, l]) = s.bounds().and_then(|b| b.size()) {
        let blocks = if s.selection.ready && s.selection.missing == 0 {
            format!("{} non-air", s.selection.non_air)
        } else {
            "count pending".into()
        };
        format!("{coords}  ·  {w} × {h} × {l}  ·  {blocks}")
    } else {
        coords
    }
}

pub fn hud(h: &dyn ClientHost, s: &State, d: &mut dyn DrawContext) {
    let [width, _] = d.size();
    let accent = s.settings.theme.palette().1;
    if s.a.is_some() && s.held_wand.is_none() {
        let text = if let Some(drag) = &s.drag {
            let [a, b] = drag.preview;
            format!(
                "Dragging selection {a:?} → {b:?} · {} to finish",
                key_label(h, "drag_selection")
            )
        } else {
            selection_text(s)
        };
        let text = fit(d, &text, width - 18.);
        let tw = d.text_width(&text);
        let x = (width - tw) / 2.;
        d.fill(
            [x - 4., 8., tw + 8., 13.],
            s.settings.theme.surface(0xb714232c),
        );
        d.text(&text, [x, 11.], TEXT, true);
    }
    if let Some((message, started)) = &s.toast
        && started.elapsed().as_secs_f32() < 2.5
    {
        let text = fit(d, message, width - 18.);
        let tw = d.text_width(&text);
        let x = (width - tw) / 2.;
        d.fill(
            [x - 4., 25., tw + 8., 13.],
            s.settings.theme.surface(0xb714232c),
        );
        d.text(&text, [x, 28.], accent, true);
    }
    if let Some(held) = &s.held_wand {
        let preview = s.wand_preview == Some(held.wand.id);
        let mut rows = vec![(
            "Right-click".into(),
            if preview { "Place" } else { "Preview" },
        )];
        if !held.wand.clipboard {
            rows.extend([
                ("Shift+Left-click".into(), "Shrink"),
                ("Shift+Right-click".into(), "Grow"),
            ]);
        }
        if preview {
            rows.extend([
                (key_label(h, "rotate"), "Rotate Y"),
                (key_label(h, "rotate_x"), "Rotate X"),
                (key_label(h, "rotate_z"), "Rotate Z"),
                (key_label(h, "invert"), "Invert"),
                (key_label(h, "mirror"), "Mirror"),
                (key_label(h, "cancel_placement"), "Cancel"),
            ]);
        }
        hud_card(d, s.settings.theme, &held.wand.label(), &rows, None);
        return;
    }
    let Some(placement) = s.placement else {
        return;
    };
    let creative = h
        .local_player()
        .is_some_and(|player| player.is_creative(h) == Some(true));
    let heading = match placement {
        Placement::A => "Above A",
        Placement::B => "Above B",
        Placement::Free | Placement::Locked if s.move_source.is_some() => "Move selection",
        Placement::Free => "Free placement",
        Placement::Locked => "Anchor locked",
        Placement::Stack => "Stack preview",
    };
    let rows = [
        (key_label(h, "place"), "Place"),
        (key_label(h, "placement_options"), "Placement controls"),
        (key_label(h, "rotate"), "Rotate Y"),
        (key_label(h, "rotate_x"), "Rotate X"),
        (key_label(h, "rotate_z"), "Rotate Z"),
        (key_label(h, "mirror"), "Mirror"),
        (key_label(h, "invert"), "Invert"),
        (key_label(h, "anchor"), "Lock / release anchor"),
        (
            format!(
                "{}/{}",
                key_label(h, "nudge_west"),
                key_label(h, "nudge_east")
            ),
            if matches!(placement, Placement::Free | Placement::Locked) {
                "Nudge left / right"
            } else {
                "Nudge X"
            },
        ),
        (
            format!(
                "{}/{}",
                key_label(h, "nudge_north"),
                key_label(h, "nudge_south")
            ),
            if matches!(placement, Placement::Free | Placement::Locked) {
                "Nudge forward / back"
            } else {
                "Nudge Z"
            },
        ),
        ("Scroll".into(), "Nudge Y"),
        (key_label(h, "overlay"), "Toggle ghost"),
        ("Esc".into(), "Cancel"),
    ];
    let note = if !s.message.is_empty() {
        Some(s.message.clone())
    } else if !s.guide.ready() {
        Some("Aim at a block within 200 blocks".into())
    } else if !creative {
        Some(s.guide.summary())
    } else {
        None
    };
    hud_card(d, s.settings.theme, heading, &rows, note.as_deref());
}

fn hud_card(
    d: &mut dyn DrawContext,
    theme: Theme,
    heading: &str,
    rows: &[(String, &str)],
    note: Option<&str>,
) {
    let [width, height] = d.size();
    let accent = theme.palette().1;
    let scale = 0.78;
    let controls_width = rows
        .iter()
        .map(|(key, label)| (d.text_width(key) + d.text_width(label)) * scale + 4.)
        .fold(d.text_width(heading) * scale, f32::max);
    let width = (controls_width + 11.).min(width - 14.);
    let card = 16. + rows.len() as f32 * 9. + if note.is_some() { 10. } else { 0. };
    let y = (height / 2. - card / 2.).max(38.);
    d.fill([7., y, width, card], theme.surface(0x96172935));
    d.fill([7., y, 1., card], accent);
    d.text_scaled(heading, [12., y + 5.], scale, TEXT, true);
    for (i, (key, label)) in rows.iter().enumerate() {
        let line = y + 15. + i as f32 * 9.;
        d.text_scaled(key, [12., line], scale, accent, true);
        let action_x = 16. + d.text_width(key) * scale;
        let action = fit(d, label, (width + 4. - action_x) / scale);
        d.text_scaled(&action, [action_x, line], scale, TEXT, true);
    }
    if let Some(note) = note {
        d.text_scaled(
            &fit(d, note, (width - 10.) / scale),
            [12., y + card - 10.],
            scale,
            GOLD,
            true,
        );
    }
}

fn friendly(value: &str) -> String {
    let mut chars = value.chars();
    chars
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .chain(chars.map(|c| if c == '_' { ' ' } else { c }))
        .collect()
}

fn fit(draw: &dyn DrawContext, text: &str, width: f32) -> String {
    if draw.text_width(text) <= width {
        return text.to_owned();
    }
    let mut out = String::new();
    for ch in text.chars() {
        out.push(ch);
        if draw.text_width(&out) + draw.text_width("…") > width {
            out.pop();
            break;
        }
    }
    out.push('…');
    out
}
