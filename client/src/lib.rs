mod decoration;
mod edit;
mod gradient_strip;
mod guide;
pub mod native_controls;
mod orb;
mod palettes;
mod previews;
mod primitives;
mod protocol;
mod schematic;
mod selection_drag;
mod server;
mod settings;
mod shortcuts;
mod ui;
mod wand;
mod workflow;

use mod_api::text::TextContent;
use mod_api::*;
use primitives::Primitive;
use protocol::*;
use schematic::{RotationAxis, Schematic, Transform};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use workflow::{Dialog, FileType, Placement, Selection};

#[derive(Clone, Default)]
pub struct Editor {
    state: Arc<Mutex<State>>,
    server: server::Server,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Fill,
    Clipboard,
    Primitives,
    View,
    Hotkeys,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Solid,
    Gradient,
    Mix,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Block,
    FileName,
    Size(usize),
    AllSizes,
    Color(usize),
    MixBlock(usize),
    MixWeight(usize),
    StackCount,
}

#[derive(Clone)]
enum Control {
    Tab(Tab),
    Focus(Field),
    SubmitField,
    ModePicker,
    Mode(Mode),
    ChooseBlock(String),
    ChooseMixBlock(usize, String),
    ChooseProperty(String, String),
    PreserveStates,
    ToggleFilter(String),
    SelectAll(bool),
    SelectInvert,
    Scroll(ui::ScrollArea, usize),
    Air,
    GradientPicker,
    ChooseGradient(usize),
    DirectionNext,
    Dither(u8),
    PrimitivePicker,
    Primitive(Primitive),
    Hollow,
    PlacePrimitive(Placement),
    MakeWand,
    SelectPasted,
    Nightvision,
    ThemePicker,
    ChooseTheme(settings::Theme),
    ColorPicker(usize),
    ChooseColor(usize, u32),
    Apply,
    Undo,
    Redo,
    Copy,
    Cut,
    Move,
    Stack,
    StackPreview,
    StackDirection,
    ClipboardWand,
    ExactStates,
    ExposedOnly,
    AddMixBlock,
    RemoveMixBlock(usize),
    PlacementCommand(shortcuts::PlacementCommand),
    CopyAir,
    CopyDirt,
    CopyWater,
    OpenDialog(Dialog),
    ChooseFile(usize),
    ToggleFormat,
    ConfirmFile,
    Overwrite(bool),
    CancelDialog,
    Place(Placement),
    BuildList,
    Page(isize),
    Bind(usize),
    Rebind(usize, String, u32),
    Reset(usize),
    Unbind(usize),
}

#[derive(Default)]
struct State {
    tab: Tab,
    a: Option<Point>,
    b: Option<Point>,
    dimension: String,
    pick: Option<Field>,
    input: String,
    caret_clock: Option<Instant>,
    key_capture: Option<usize>,
    queued: Option<Control>,
    hit: Vec<ui::Hit>,
    open_pending: bool,
    close_pending: bool,
    message: String,
    status: String,
    permitted: bool,
    status_at: Option<Instant>,
    pending: Option<(u64, Instant, bool)>,
    pending_cut: Option<Schematic>,
    pending_wand_file: Option<PathBuf>,
    move_source: Option<Vec<(Point, Voxel)>>,
    stack_count: usize,
    stack_direction: usize,
    exact_states: bool,
    exposed_only: bool,
    mix: Vec<(String, u16)>,
    radial: Option<shortcuts::Radial>,
    slash_tap: Option<Instant>,
    slash_prefill: bool,
    command_running: bool,
    chat_reply: Option<u64>,
    serial: u64,
    toast: Option<(String, Instant)>,
    drag: Option<selection_drag::Drag>,
    settings: settings::Settings,
    slider_drag: bool,
    primitive: Primitive,
    primitive_size: Point,
    primitive_sizes_linked: bool,
    primitive_picker: bool,
    hollow: bool,
    theme_picker: bool,
    color_picker: Option<usize>,
    select_pasted: bool,
    pasted_bounds: Option<Bounds>,
    placement_schematic: Option<Schematic>,
    held_wand: Option<wand::Held>,
    wand_preview: Option<u64>,
    wand_transform: Transform,
    wand_steps: VecDeque<i8>,
    mode: Mode,
    material: String,
    primitive_blocks: BTreeSet<String>,
    preserve_states: bool,
    material_options: Vec<(String, Vec<String>)>,
    property_row: usize,
    previews: previews::Previews,
    filter: Option<BTreeSet<String>>,
    selection: Selection,
    scroll: usize,
    suggest: usize,
    suggestion_row: usize,
    mode_picker: bool,
    include_air: bool,
    gradient: usize,
    gradient_strip: gradient_strip::GradientStrip,
    direction: usize,
    presets: BTreeMap<String, Vec<String>>,
    choosing_gradient: bool,
    gradient_row: usize,
    gradient_cursor: Option<usize>,
    replace_row: usize,
    filter_split: f32,
    scrollbar_drag: Option<(ui::ScrollArea, f32)>,
    dialog: Option<Dialog>,
    file_type: FileType,
    file_selected: Option<usize>,
    overwrite: Option<PathBuf>,
    saving: Option<Schematic>,
    copy_flags: workflow::CopyFlags,
    build_rows: Vec<String>,
    clipboard: Option<Schematic>,
    transform: Transform,
    anchor: Option<Point>,
    placement: Option<Placement>,
    placement_offset: Point,
    placement_contact: workflow::PlacementContact,
    guide: guide::Guide,
    file_page: usize,
    registry: Vec<String>,
    library_files: Vec<PathBuf>,
    assets_dirty: bool,
}

const KEYS: &[(&str, &str, &str, u32)] = &[
    ("open", "Open Orb", "key.mouse.right", 0),
    ("corner_a", "Select A", "key.mouse.left", 0),
    ("corner_b", "Select B", "key.mouse.left", 1),
    ("overlay", "Toggle ghost overlay", "key.keyboard.h", 0),
    ("undo", "Undo", "key.keyboard.z", 2),
    ("redo", "Redo", "key.keyboard.y", 2),
    ("place", "Place schematic", "key.keyboard.p", 2),
    ("rotate", "Rotate around Y", "key.keyboard.r", 0),
    ("anchor", "Lock or release anchor", "key.keyboard.t", 0),
    ("mirror", "Mirror schematic", "key.keyboard.m", 0),
    ("invert", "Invert schematic", "key.keyboard.i", 0),
    ("nudge_west", "Nudge west (−X)", "key.keyboard.left", 0),
    ("nudge_east", "Nudge east (+X)", "key.keyboard.right", 0),
    ("nudge_north", "Nudge north (−Z)", "key.keyboard.up", 0),
    ("nudge_south", "Nudge south (+Z)", "key.keyboard.down", 0),
    (
        "cancel_placement",
        "Cancel placement",
        "key.keyboard.escape",
        0,
    ),
    ("drag_selection", "Drag selection", "key.keyboard.r", 0),
    ("copy", "Copy selection", "key.keyboard.c", 2),
    ("paste", "Let me place", "key.keyboard.v", 2),
    ("clear_selection", "Clear selection", "key.mouse.right", 1),
    ("rotate_x", "Rotate around X", "key.keyboard.r", 1),
    ("rotate_z", "Rotate around Z", "key.keyboard.r", 4),
    ("cut", "Cut selection", "key.keyboard.x", 2),
    ("move", "Move selection", "key.keyboard.m", 3),
    ("stack", "Stack selection", "key.keyboard.s", 3),
    ("radial", "Hold for radial menu", "key.keyboard.g", 0),
    ("paste_a", "Paste on A", "key.keyboard.unknown", 0),
    ("paste_b", "Paste on B", "key.keyboard.unknown", 0),
    ("save", "Save selection", "key.keyboard.unknown", 0),
    ("load", "Copy from file", "key.keyboard.unknown", 0),
    (
        "buildlist",
        "Generate build list",
        "key.keyboard.unknown",
        0,
    ),
    (
        "clipboard_wand",
        "Make clipboard wand",
        "key.keyboard.unknown",
        0,
    ),
    (
        "primitive_wand",
        "Make primitive wand",
        "key.keyboard.unknown",
        0,
    ),
    ("shape", "Preview primitive", "key.keyboard.unknown", 0),
    (
        "shape_a",
        "Preview primitive on A",
        "key.keyboard.unknown",
        0,
    ),
    (
        "shape_b",
        "Preview primitive on B",
        "key.keyboard.unknown",
        0,
    ),
    ("apply", "Apply fill", "key.keyboard.unknown", 0),
    (
        "exact_states",
        "Toggle exact state filter",
        "key.keyboard.unknown",
        0,
    ),
    (
        "exposed_only",
        "Toggle exposed surfaces",
        "key.keyboard.unknown",
        0,
    ),
    (
        "replace_air",
        "Toggle Replace Air",
        "key.keyboard.unknown",
        0,
    ),
    (
        "select_all",
        "Select all replacement blocks",
        "key.keyboard.unknown",
        0,
    ),
    (
        "select_none",
        "Select no replacement blocks",
        "key.keyboard.unknown",
        0,
    ),
    (
        "select_invert",
        "Invert replacement filters",
        "key.keyboard.unknown",
        0,
    ),
    ("copy_air", "Toggle Copy Air", "key.keyboard.unknown", 0),
    ("copy_dirt", "Toggle Copy Dirt", "key.keyboard.unknown", 0),
    ("copy_water", "Toggle Copy Water", "key.keyboard.unknown", 0),
    (
        "select_pasted",
        "Toggle selection after paste",
        "key.keyboard.unknown",
        0,
    ),
    (
        "preserve",
        "Toggle Preserve existing",
        "key.keyboard.unknown",
        0,
    ),
    (
        "hollow",
        "Toggle hollow primitive",
        "key.keyboard.unknown",
        0,
    ),
    (
        "nightvision",
        "Toggle Nightvision",
        "key.keyboard.unknown",
        0,
    ),
    (
        "placement_options",
        "Placement controls",
        "key.mouse.right",
        0,
    ),
    ("nudge_up", "Nudge up", "key.keyboard.unknown", 0),
    ("nudge_down", "Nudge down", "key.keyboard.unknown", 0),
    ("fill_tab", "Open Fill", "key.keyboard.unknown", 0),
    ("clipboard_tab", "Open Clipboard", "key.keyboard.unknown", 0),
    (
        "primitives_tab",
        "Open Primitives",
        "key.keyboard.unknown",
        0,
    ),
    ("view_tab", "Open View Settings", "key.keyboard.unknown", 0),
    ("hotkeys_tab", "Open Hotkeys", "key.keyboard.unknown", 0),
    ("mix", "Configure a weighted mix", "key.keyboard.unknown", 0),
];

#[mod_api::sunrise_mod]
impl Hooks for Editor {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        self.server.register(r);
        for &(id, label, key, modifiers) in KEYS {
            r.register_key_mapping(
                KeyRegistration::new(id, key)
                    .label(label)
                    .context(KeyConflictContext::InGame)
                    .modifiers(ClientModifiers::new(modifiers)),
            );
        }
    }

    fn server_tick(&self, h: &mut dyn ServerHost, event: &mut ServerTickEvent) {
        self.server.server_tick(h, event);
    }

    fn server_about_to_start(&self, _: &mut dyn ServerHost, event: &mut ServerAboutToStartEvent) {
        self.server.server_about_to_start(event.dedicated);
    }

    fn server_started(&self, h: &mut dyn ServerHost, _: &mut ServerStartedEvent) {
        self.server.server_started(h);
    }

    fn player_logged_out(&self, h: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        self.server.player_logged_out(h, event);
    }

    fn server_stopping(&self, h: &mut dyn ServerHost, event: &mut ServerStoppingEvent) {
        self.server.server_stopping(h, event);
    }

    fn client_level_unload(&self, _: &mut dyn ClientHost, _: &mut ClientLevelUnloadEvent<'_>) {
        let mut s = self.state.lock().unwrap();
        s.a = None;
        s.b = None;
        s.dimension.clear();
        s.status_at = None;
        s.pending = None;
        s.pending_cut = None;
        s.pending_wand_file = None;
        s.radial = None;
        s.slash_tap = None;
        s.permitted = false;
        s.status.clear();
        s.anchor = None;
        s.guide.disconnect();
        s.end_placement();
        s.held_wand = None;
        s.wand_steps.clear();
        s.wand_transform = Default::default();
        s.drag = None;
        s.pasted_bounds = None;
        s.dialog = None;
        s.selection = Selection::default();
    }

    fn client_block_changed(&self, _: &dyn ClientHost, e: &mut ClientBlockChangedEvent<'_>) {
        let mut s = self.state.lock().unwrap();
        if s.dimension == e.dimension
            && s.bounds().is_some_and(|b| {
                [e.pos.x, e.pos.y, e.pos.z]
                    .into_iter()
                    .enumerate()
                    .all(|(i, p)| (b.min[i]..=b.max[i]).contains(&p))
            })
        {
            s.selection = Selection::default();
        }
    }

    fn client_resources_reloaded(
        &self,
        _: &mut dyn ClientHost,
        _: &mut ClientResourcesReloadedEvent,
    ) {
        self.state.lock().unwrap().assets_dirty = true;
    }

    fn client_tick_pre(&self, h: &mut dyn ClientHost, _: &mut ClientTickPreEvent) {
        let Some(player) = h.local_player() else {
            return;
        };
        let Some(level) = player.level(h) else {
            return;
        };
        self.server.capture_local_owner(h, player);
        let mut s = self.state.lock().unwrap();
        if s.dimension != level.dimension_id() {
            s.dimension = level.dimension_id().to_owned();
            s.status_at = None;
            s.status.clear();
            s.permitted = false;
            s.a = None;
            s.b = None;
            s.end_placement();
            s.drag = None;
            s.pasted_bounds = None;
            s.pending = None;
            s.pending_cut = None;
            s.pending_wand_file = None;
        }
        if s.registry.is_empty() {
            s.registry = h.block_keys().into_iter().map(|k| k.id(h)).collect();
            s.registry.sort();
            s.primitive_blocks = s
                .registry
                .iter()
                .filter(|name| {
                    h.block_state_id(name)
                        .is_some_and(|state| primitives::solid_block(h, name, state))
                })
                .cloned()
                .collect();
            s.settings = settings::Settings::load(h);
            native_controls::set_nightvision(s.settings.nightvision);
            s.primitive_size = [9; 3];
            s.stack_count = 3;
            s.primitive_sizes_linked = true;
            let path = preset_path(h);
            if let Ok(data) = read_limit(&path, 256_000) {
                s.presets = mod_json::from_slice(&data).unwrap_or_default();
            }
        }
        if std::mem::take(&mut s.assets_dirty) {
            s.rebuild_guide(h);
            s.gradient_strip.invalidate();
            s.previews = previews::Previews::default();
        }
        if h.mod_screen() == Some(CLIENT_ID)
            && matches!(s.tab, Tab::Fill | Tab::Primitives)
            && s.mode == Mode::Gradient
        {
            s.refresh_gradient_strip(h);
        }
        let holding_orb = orb::held(h);
        let wand = wand::held(h);
        s.sync_wand(h, wand);
        s.poll(h, holding_orb);
        s.send_wand_resize(h);
        let bounds = s.bounds();
        s.selection.update(h, level, bounds);
        if h.mod_screen() == Some(CLIENT_ID) && matches!(s.tab, Tab::Fill | Tab::Primitives) {
            s.refresh_previews(h);
        }
        if h.observed_screen_id().is_none() {
            s.follow_placement(h);
            if let Some(drag) = &mut s.drag
                && let Some(ray) = selection_drag::Ray::player(h)
            {
                drag.update(ray);
            }
        }
        s.guide.tick(h, level);
        let screen = h.observed_screen_id();
        let queued = s.queued.take();
        let prefill = std::mem::take(&mut s.slash_prefill)
            && screen.as_ref().is_none_or(|screen| screen.id == "chat");
        let mut open = screen.is_none() && std::mem::take(&mut s.open_pending);
        if screen.is_none() {
            for (key, modifiers) in native_controls::take_placement_keys() {
                if !s.placing() {
                    break;
                }
                if key == "key.keyboard.escape" {
                    s.end_placement();
                } else if let Some(i) = find_binding(h, key, modifiers, true) {
                    s.hotkey(h, i, holding_orb);
                }
            }
            for (i, (key, _, _, _)) in KEYS.iter().enumerate() {
                let Some((binding, mods)) = h.mod_key(CLIENT_ID, key) else {
                    continue;
                };
                if binding.starts_with("key.mouse.") {
                    continue;
                }
                let mac = mac_command(i, mods.bits);
                let clicked = h.consume_click(CLIENT_ID, key);
                if clicked && !mac && !s.placing() && *key != "radial" {
                    open |= s.hotkey(h, i, holding_orb);
                }
            }
        }
        if let Some(c) = queued {
            s.execute(h, c);
        }
        let close = std::mem::take(&mut s.close_pending);
        drop(s);
        if prefill {
            if screen.is_some() {
                h.close_screen();
            }
            let _ = h.open_chat("/sce ");
        }
        if close {
            h.mod_screen_close(CLIENT_ID);
        }
        if open && !close && h.observed_screen_id().is_none() {
            h.mod_screen_open(CLIENT_ID);
        }
    }

    fn mouse_button_pre(&self, h: &mut dyn ClientHost, e: &mut MouseButtonPreEvent) -> Flow {
        if h.observed_screen_id().is_some() || h.local_player().is_none() {
            return Flow::Continue;
        }
        let Some(key) = mouse_key(e.button) else {
            return Flow::Continue;
        };
        let mut s = self.state.lock().unwrap();
        if matches!(e.button, 0 | 1)
            && let Some(wand) = wand::held(h)
        {
            if e.pressed {
                s.sync_wand(h, Some(wand));
                if let Err(reason) = s.wand_click(h, e.button, e.modifiers) {
                    s.notify(reason);
                }
            }
            return Flow::Cancel;
        }
        let active = orb::held(h);
        let selected = find_binding(h, key, e.modifiers, s.placing())
            .filter(|&i| active || !orb_key(KEYS[i].0));
        let Some(i) = selected else {
            return if s.placing() {
                Flow::Cancel
            } else {
                Flow::Continue
            };
        };
        let open = e.pressed && s.hotkey(h, i, active);
        drop(s);
        if open {
            h.mod_screen_open(CLIENT_ID);
        }
        Flow::Cancel
    }

    fn key_mapping_pre(&self, h: &mut dyn ClientHost, e: &mut KeyMappingPreEvent<'_>) -> Flow {
        if !e.pressed
            || h.observed_screen_id().is_some()
            || !matches!(e.mapping, "key.attack" | "key.use")
        {
            return Flow::Continue;
        }
        if wand::held(h).is_some() {
            return Flow::Cancel;
        }
        if !orb::held(h) || self.state.lock().unwrap().placement.is_some() {
            return Flow::Continue;
        }
        if KEYS.iter().any(|(id, _, _, _)| {
            orb_key(id)
                && h.mod_key(CLIENT_ID, id)
                    .is_some_and(|(key, _)| vanilla_binding(h, e.mapping, &key))
        }) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn screen_render_post(&self, h: &dyn ClientHost, e: &mut ScreenRenderPostEvent<'_>) {
        if h.mod_screen() == Some(CLIENT_ID) && e.screen.id == "mod" {
            ui::draw(h, &mut self.state.lock().unwrap(), e.draw, e.screen.mouse);
        }
    }

    fn render_gui_post(&self, h: &dyn ClientHost, e: &mut RenderGuiPostEvent<'_>) {
        if h.observed_screen_id().is_none() && h.hud_mode() == HudMode::AllVisible {
            ui::hud(h, &self.state.lock().unwrap(), e.draw);
        }
    }

    fn submit_custom_geometry(&self, h: &dyn ClientHost, e: &mut SubmitCustomGeometryEvent<'_>) {
        let s = self.state.lock().unwrap();
        if let Some(camera) = h.camera() {
            if s.held_wand.is_none() {
                let viewer = h
                    .local_player()
                    .and_then(|player| player.entity().position(h))
                    .unwrap_or(camera.position);
                guide::selection(&s, viewer, e.draw);
            }
            s.guide.draw(camera.position, e.draw);
        }
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        h: &dyn ClientHost,
        e: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if h.mod_screen() != Some(CLIENT_ID) || e.screen.id != "mod" {
            return Flow::Continue;
        }
        let mut s = self.state.lock().unwrap();
        if s.radial.is_some() {
            return Flow::Cancel;
        }
        if let Some(i) = s.key_capture.take() {
            if let Some(key) = mouse_key(e.button) {
                s.queued = Some(Control::Rebind(i, key.into(), e.modifiers));
            }
        } else if e.button == 0 {
            if let Some(hit) = s
                .hit
                .iter()
                .rev()
                .find(|hit| hit.contains(e.screen.mouse))
                .cloned()
            {
                if let Some(bar) = hit.scrollbar() {
                    let y = e.screen.mouse[1];
                    let offset = if (bar.thumb..=bar.thumb + bar.height).contains(&y) {
                        y - bar.thumb
                    } else {
                        bar.height / 2.
                    };
                    s.scrollbar_drag = Some((bar.area, offset));
                    s.queued = Some(bar.control(y, offset));
                } else {
                    s.queued = Some(
                        hit.slider_at(e.screen.mouse[0])
                            .map(Control::Dither)
                            .unwrap_or(hit.action),
                    );
                    s.slider_drag = matches!(s.queued, Some(Control::Dither(_)));
                }
            }
        }
        Flow::Cancel
    }

    fn screen_mouse_dragged_pre(
        &self,
        h: &dyn ClientHost,
        e: &mut ScreenMouseDraggedPreEvent<'_>,
    ) -> Flow {
        if h.mod_screen() != Some(CLIENT_ID) || e.screen.id != "mod" || e.button != 0 {
            return Flow::Continue;
        }
        let mut s = self.state.lock().unwrap();
        if let Some((area, offset)) = s.scrollbar_drag {
            s.queued = s
                .hit
                .iter()
                .filter_map(ui::Hit::scrollbar)
                .find(|bar| bar.area == area)
                .map(|bar| bar.control(e.screen.mouse[1], offset));
        } else if s.slider_drag {
            s.queued = s
                .hit
                .iter()
                .find_map(|hit| hit.slider_at(e.screen.mouse[0]))
                .map(Control::Dither);
        }
        Flow::Cancel
    }

    fn screen_mouse_button_released_pre(
        &self,
        h: &dyn ClientHost,
        e: &mut ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        if h.mod_screen() == Some(CLIENT_ID) && e.screen.id == "mod" && e.button == 0 {
            let mut s = self.state.lock().unwrap();
            s.slider_drag = false;
            s.scrollbar_drag = None;
        }
        Flow::Continue
    }

    fn screen_key_pressed_pre(
        &self,
        h: &dyn ClientHost,
        e: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        if h.mod_screen() != Some(CLIENT_ID) || e.screen.id != "mod" {
            return Flow::Continue;
        }
        let mut s = self.state.lock().unwrap();
        if s.radial.is_some() {
            if e.key == "key.keyboard.escape" {
                s.radial = None;
                s.open_pending = false;
                s.close_pending = true;
            }
            return Flow::Cancel;
        }
        if let Some(i) = s.key_capture {
            if [".shift", ".control", ".alt", ".win"]
                .iter()
                .any(|suffix| e.key.ends_with(suffix))
            {
                return Flow::Cancel;
            }
            s.key_capture = None;
            if e.key != "key.keyboard.escape" {
                s.queued = Some(Control::Rebind(i, e.key.into(), e.modifiers));
            }
            return Flow::Cancel;
        }
        if e.key == "key.keyboard.enter" && s.dialog == Some(Dialog::Placement) {
            s.queued = shortcuts::control("place");
            return Flow::Cancel;
        }
        if e.key == "key.keyboard.escape" && s.dialog.is_some() {
            s.queued = Some(Control::CancelDialog);
            return Flow::Cancel;
        }
        if s.choosing_gradient {
            let last = s.gradient_count().saturating_sub(1);
            let current = s.gradient_cursor.unwrap_or_else(|| {
                s.gradient.clamp(
                    s.gradient_row.min(last),
                    (s.gradient_row + ui::GRADIENT_ROWS - 1).min(last),
                )
            });
            match e.key {
                "key.keyboard.up" => s.highlight_gradient(current.saturating_sub(1)),
                "key.keyboard.down" => s.highlight_gradient((current + 1).min(last)),
                "key.keyboard.home" => s.highlight_gradient(0),
                "key.keyboard.end" => s.highlight_gradient(last),
                "key.keyboard.enter" | "key.keyboard.keypad.enter" => {
                    s.queued = Some(Control::ChooseGradient(current))
                }
                "key.keyboard.escape" => s.choosing_gradient = false,
                _ => return Flow::Continue,
            }
            return Flow::Cancel;
        }
        if let Some(i) = find_binding(h, e.key, e.modifiers, s.placing())
            && (s.pick.is_none() || e.modifiers & 10 != 0)
            && let Some(action) = shortcuts::control(KEYS[i].0)
            && !matches!(action, Control::OpenDialog(Dialog::Placement))
            && (s.dialog.is_none() || s.dialog == Some(Dialog::Placement))
        {
            s.queued = Some(action);
            return Flow::Cancel;
        }
        if s.pick.is_some() {
            match e.key {
                "key.keyboard.backspace" => {
                    s.input.pop();
                    s.caret_clock = Some(Instant::now());
                    s.update_dimensions();
                    s.suggest = 0;
                    s.suggestion_row = 0;
                    s.overwrite = None;
                }
                "key.keyboard.enter" | "key.keyboard.keypad.enter" => {
                    s.queued = Some(Control::SubmitField)
                }
                "key.keyboard.up" if matches!(s.pick, Some(Field::Block | Field::MixBlock(_))) => {
                    let index = s.suggest.saturating_sub(1);
                    s.highlight_suggestion(index);
                }
                "key.keyboard.down"
                    if matches!(s.pick, Some(Field::Block | Field::MixBlock(_))) =>
                {
                    let index = (s.suggest + 1).min(s.suggestions().len().saturating_sub(1));
                    s.highlight_suggestion(index);
                }
                "key.keyboard.tab" if matches!(s.pick, Some(Field::Block | Field::MixBlock(_))) => {
                    if let Some(block) = s.suggestions().get(s.suggest) {
                        s.queued = Some(match s.pick {
                            Some(Field::MixBlock(index)) => {
                                Control::ChooseMixBlock(index, (*block).into())
                            }
                            _ => Control::ChooseBlock((*block).into()),
                        });
                    }
                }
                "key.keyboard.escape" => {
                    s.pick = None;
                    s.input.clear();
                    s.overwrite = None;
                }
                _ => return Flow::Continue,
            }
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_char_typed_pre(
        &self,
        h: &dyn ClientHost,
        e: &mut ScreenCharTypedPreEvent<'_>,
    ) -> Flow {
        if h.mod_screen() != Some(CLIENT_ID) || e.screen.id != "mod" {
            if e.screen.id == "chat" && e.c != '/' {
                self.state.lock().unwrap().slash_tap = None;
            }
            return Flow::Continue;
        }
        let mut s = self.state.lock().unwrap();
        if s.radial.is_some() {
            return Flow::Cancel;
        }
        let sizing = matches!(
            s.pick,
            Some(Field::Size(_) | Field::AllSizes | Field::StackCount | Field::MixWeight(_))
        );
        if s.pick.is_some()
            && s.input.len() < if sizing { 5 } else { 512 }
            && !e.c.is_control()
            && (!sizing || e.c.is_ascii_digit())
        {
            s.input.push(e.c);
            s.caret_clock = Some(Instant::now());
            s.update_dimensions();
            s.suggest = 0;
            s.suggestion_row = 0;
            s.overwrite = None;
        }
        Flow::Cancel
    }

    fn screen_key_released_pre(
        &self,
        h: &dyn ClientHost,
        e: &mut ScreenKeyReleasedPreEvent<'_>,
    ) -> Flow {
        if h.mod_screen() != Some(CLIENT_ID) || e.screen.id != "mod" {
            return Flow::Continue;
        }
        let mut state = self.state.lock().unwrap();
        if let Some(radial) = state.radial.as_mut() {
            if radial.key == e.key {
                radial.mouse = Some(e.screen.mouse);
                state.finish_radial();
            }
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn input_key(&self, h: &mut dyn ClientHost, e: &mut InputKeyEvent<'_>) {
        let screen = h.observed_screen_id();
        let holding_orb = orb::held(h);
        let mut state = self.state.lock().unwrap();
        let radial_open = h.mod_screen() == Some(CLIENT_ID);
        if e.action == KeyAction::Release
            && (screen.is_none() || radial_open)
            && let Some(radial) = state.radial.as_mut().filter(|radial| radial.key == e.key)
        {
            if radial_open {
                radial.mouse = Some(h.cursor());
            }
            state.finish_radial();
            return;
        }
        if e.action != KeyAction::Press {
            return;
        }
        if screen.as_ref().is_none_or(|screen| screen.id == "chat")
            && e.modifiers & 15 == 0
            && (e.key == "key.keyboard.slash" || e.layout_key == Some("key.keyboard.slash"))
            && command_allowed(h)
        {
            // InputKey runs after vanilla handles the key, including opening chat.
            if state
                .slash_tap
                .take()
                .is_some_and(|time| time.elapsed() <= Duration::from_millis(450))
            {
                state.slash_prefill = true;
            } else {
                state.slash_tap = Some(Instant::now());
            }
        } else {
            state.slash_tap = None;
        }
        if screen.is_some() {
            return;
        }
        if state.placing() {
            if e.key == "key.keyboard.escape" {
                state.end_placement();
            } else if let Some(i) = find_binding(h, e.key, e.modifiers, true) {
                state.hotkey(h, i, holding_orb);
            }
            return;
        }
        if let Some(i) = find_binding(h, e.key, e.modifiers, false) {
            let id = KEYS[i].0;
            if id == "radial" && holding_orb && !state.placing() {
                state.dialog = None;
                state.pick = None;
                state.radial = Some(shortcuts::Radial {
                    key: e.key.to_owned(),
                    origin: Some(h.cursor()),
                    mouse: None,
                });
                state.open_pending = true;
            } else if cfg!(target_os = "macos") && e.modifiers & 8 != 0 {
                let bits = (e.modifiers & 7) | 2;
                if mac_command(i, bits) {
                    state.hotkey(h, i, holding_orb);
                }
            }
        }
    }

    fn mouse_scrolling(&self, h: &mut dyn ClientHost, e: &mut MouseScrollingEvent) -> Flow {
        let mut s = self.state.lock().unwrap();
        if s.wand_preview.is_some() || s.placement.is_none() || h.observed_screen_id().is_some() {
            return Flow::Continue;
        }
        if e.accumulated[1] != 0 {
            s.nudge(h, [0, e.accumulated[1].clamp(-8, 8), 0]);
        }
        Flow::Cancel
    }

    fn screen_mouse_scrolled_pre(
        &self,
        h: &dyn ClientHost,
        e: &mut ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        if h.mod_screen() != Some(CLIENT_ID) || e.screen.id != "mod" {
            return Flow::Continue;
        }
        let mut s = self.state.lock().unwrap();
        let change = |n: &mut usize| {
            *n = if e.scroll[1] > 0. {
                n.saturating_sub(1)
            } else {
                n.saturating_add(1)
            }
        };
        if e.scroll[1] != 0. {
            if s.dialog.is_some() {
                change(&mut s.file_page);
            } else if s.choosing_gradient {
                change(&mut s.gradient_row);
                s.gradient_row = s
                    .gradient_row
                    .min(s.gradient_count().saturating_sub(ui::GRADIENT_ROWS));
                s.gradient_cursor = None;
            } else if s.tab == Tab::Fill && e.screen.mouse[0] < s.filter_split {
                change(&mut s.replace_row);
                s.replace_row = s
                    .replace_row
                    .min(previews::grid_max(s.replacing_blocks().len()));
            } else if s.pick == Some(Field::Block) {
                let mut row = s.suggestion_row;
                change(&mut row);
                s.scroll_suggestions(row);
            } else if matches!(s.tab, Tab::Fill | Tab::Primitives) && s.mode == Mode::Solid {
                change(&mut s.property_row);
                s.property_row = s
                    .property_row
                    .min(s.material_options.len().saturating_sub(ui::PROPERTY_ROWS));
            } else {
                change(&mut s.scroll);
            }
        }
        Flow::Cancel
    }

    fn register_client_commands(
        &self,
        h: &mut dyn ClientHost,
        e: &mut RegisterClientCommandsEvent<'_>,
    ) {
        let can_edit = command_allowed(h);
        for path in shortcuts::COMMANDS {
            if can_edit || shortcuts::local_command(path) {
                e.commands.push(Command::new(&format!("sce {path}")));
            }
        }
    }

    fn command(&self, h: &mut dyn ClientHost, e: &mut CommandEvent<'_>) -> Flow {
        let (prefix, path) = e
            .command
            .split_once(char::is_whitespace)
            .unwrap_or((e.command, ""));
        if prefix != "sce" {
            return Flow::Continue;
        }
        let path = path.trim_start();
        if shortcuts::local_command(path) || command_allowed(h) {
            if let Some(invocation) = shortcuts::Invocation::parse(path) {
                self.state.lock().unwrap().command(h, &invocation);
            } else {
                let _ = h.chat_line(Text::literal("SCE · Unknown command or arguments"));
            }
        } else {
            let _ = h.chat_line(Text::literal("SCE · Requires Creative mode or OP"));
        }
        Flow::Cancel
    }
}

pub fn mac_command(index: usize, bits: u32) -> bool {
    cfg!(target_os = "macos")
        && bits & 2 != 0
        && KEYS.get(index).is_some_and(|entry| {
            matches!(
                entry.0,
                "undo" | "redo" | "copy" | "cut" | "paste" | "place" | "move" | "stack"
            )
        })
}

fn is_placement_key(id: &str) -> bool {
    matches!(
        id,
        "overlay"
            | "place"
            | "rotate"
            | "rotate_x"
            | "rotate_z"
            | "anchor"
            | "mirror"
            | "invert"
            | "cancel_placement"
            | "placement_options"
    ) || id.starts_with("nudge_")
}

fn orb_key(id: &str) -> bool {
    matches!(
        id,
        "open" | "corner_a" | "corner_b" | "clear_selection" | "placement_options" | "radial"
    )
}

fn find_binding(h: &dyn ClientHost, key: &str, modifiers: u32, placing: bool) -> Option<usize> {
    KEYS.iter()
        .enumerate()
        .filter_map(|(i, (id, _, _, _))| {
            if is_placement_key(id) != placing {
                return None;
            }
            let (binding, mods) = h.mod_key(CLIENT_ID, id)?;
            let expected = if mac_command(i, mods.bits) {
                (mods.bits & !2) | 8
            } else {
                mods.bits
            };
            (binding == key && expected == modifiers & 15).then_some(i)
        })
        .last()
}

fn vanilla_binding(h: &dyn ClientHost, action: &str, key: &str) -> bool {
    h.mapping(action)
        .ok()
        .flatten()
        .is_some_and(|m| match m.label.content {
            TextContent::Translatable { key: label, .. } | TextContent::Keybind(label) => {
                label == key
            }
            TextContent::Literal(label) => {
                let named = match key {
                    "key.mouse.left" => "Left Button",
                    "key.mouse.right" => "Right Button",
                    "key.mouse.middle" => "Middle Button",
                    "key.keyboard.slash" => "/",
                    _ => key.rsplit('.').next().unwrap_or(key),
                };
                label == key || label.eq_ignore_ascii_case(named)
            }
            _ => false,
        })
}

fn command_allowed(h: &dyn ClientHost) -> bool {
    h.local_player().is_some_and(|player| {
        player.is_creative(h) == Some(true) || player.permission_level(h).unwrap_or(0) >= 2
    })
}

fn mouse_key(button: i32) -> Option<&'static str> {
    [
        "key.mouse.left",
        "key.mouse.right",
        "key.mouse.middle",
        "key.mouse.4",
        "key.mouse.5",
        "key.mouse.6",
        "key.mouse.7",
        "key.mouse.8",
    ]
    .get(usize::try_from(button).ok()?)
    .copied()
}

fn preset_path(h: &dyn ClientHost) -> PathBuf {
    h.instance_dir()
        .join("sunrise-mod-data/sunrise_creative_editor/presets.json")
}

fn library(h: &dyn ClientHost) -> PathBuf {
    h.instance_dir().join("schematics")
}

fn local_mailbox(h: &dyn ClientHost) -> Option<PathBuf> {
    let server = h.client_session().client_server()?;
    if !server.integrated_local {
        return None;
    }
    let folder = server.save_folder?;
    let folder = Path::new(&folder);
    if folder.components().count() != 1 {
        return None;
    }
    Some(
        h.instance_dir()
            .join("saves")
            .join(folder)
            .join("sunrise-mod-data/sce-orb"),
    )
}

impl State {
    fn bounds(&self) -> Option<Bounds> {
        let a = self.a?;
        Some(Bounds::between(a, self.b.unwrap_or(a)))
    }

    fn placing(&self) -> bool {
        self.placement.is_some()
    }

    fn notify(&mut self, message: impl Into<String>) {
        self.toast = Some((message.into(), Instant::now()));
    }

    fn target(&self) -> String {
        match (self.a, self.b) {
            (Some(a), Some(b)) => format!("Selection: {a:?} → {b:?}"),
            (Some(a), None) => format!("Selection: {a:?}"),
            _ => "Select a block with the Orb".into(),
        }
    }

    fn hotkey(&mut self, h: &mut dyn ClientHost, i: usize, holding_orb: bool) -> bool {
        let id = KEYS[i].0;
        let placing = self.placing();
        if self.wand_preview.is_some()
            && !matches!(
                id,
                "rotate" | "rotate_x" | "rotate_z" | "mirror" | "invert" | "cancel_placement"
            )
        {
            return false;
        }
        match id {
            "open" if holding_orb && !placing => {
                self.dialog = None;
                self.pick = None;
                if self.selection.missing != 0 {
                    self.selection = Selection::default();
                }
                return true;
            }
            "corner_a" | "corner_b" if holding_orb && !placing => {
                self.crosshair(h, id == "corner_b")
            }
            "clear_selection" if holding_orb && !placing => {
                self.set_selection(None, None);
                self.notify("Selection cleared");
            }
            "drag_selection" if !placing && self.a.zip(self.b).is_some() => self.toggle_drag(h),
            "radial" => {}
            "mix" if !placing => {
                self.execute(h, Control::Mode(Mode::Mix));
                if let Err(reason) = self.open_tab(h, Tab::Fill) {
                    self.notify(reason);
                }
            }
            "placement_options" if placing && holding_orb => {
                self.execute(h, Control::OpenDialog(Dialog::Placement));
            }
            _ if !placing && shortcuts::tab(id).is_some() => {
                if let Some(tab) = shortcuts::tab(id) {
                    let _ = self.open_tab(h, tab);
                }
            }
            _ if is_placement_key(id) == placing
                && (placing || matches!(id, "copy" | "paste") || command_allowed(h)) =>
            {
                if let Some(action) = shortcuts::control(id) {
                    self.execute(h, action);
                }
            }
            _ => {}
        }
        false
    }

    fn finish_radial(&mut self) {
        if let Some(radial) = self.radial.take() {
            self.queued = radial
                .choice()
                .map(|index| shortcuts::RADIAL[index].2.clone());
            self.open_pending = false;
            self.close_pending = true;
        }
    }

    fn crosshair(&mut self, h: &dyn ClientHost, second: bool) {
        if let Some(CrosshairTarget::Block { pos, .. }) = h.crosshair_target() {
            self.corner(second, [pos.x, pos.y, pos.z]);
        } else {
            self.message = "Aim at a block".into();
        }
    }

    fn corner(&mut self, second: bool, pos: Point) {
        if second && self.a.is_none() {
            self.message = "Set corner A first".into();
            return;
        }
        if second {
            self.set_selection(self.a, Some(pos));
        } else {
            self.set_selection(Some(pos), None);
        }
    }

    fn set_selection(&mut self, a: Option<Point>, b: Option<Point>) {
        self.a = a;
        self.b = b;
        self.drag = None;
        self.filter = None;
        self.scroll = 0;
        self.replace_row = 0;
        self.selection = Selection::default();
        self.message.clear();
        self.gradient_strip.invalidate();
    }

    fn poll(&mut self, h: &mut dyn ClientHost, holding_orb: bool) {
        if self.pending.is_some() {
            let path = local_mailbox(h)
                .map_or_else(|| remote_reply_path(h), |mail| mail.join("reply.json"));
            if let Ok(bytes) = read_limit(&path, MAX_REPLY) {
                let _ = std::fs::remove_file(path);
                if let Ok(reply) = mod_json::from_slice(&bytes) {
                    self.response(h, reply);
                }
            }
        }
        if self
            .pending
            .is_some_and(|(_, time, _)| time.elapsed() > Duration::from_secs(12))
        {
            let (_, _, status) = self.pending.take().unwrap();
            if status {
                self.permitted = false;
                self.status = "Server editor is not responding".into();
            } else {
                self.pending_cut = None;
                self.pending_wand_file = None;
                self.pasted_bounds = None;
                self.message = "Timed out waiting for the server".into();
            }
        }
        if !command_allowed(h) {
            self.permitted = false;
            self.status = "Requires Creative mode or OP to place.".into();
            self.status_at = None;
            return;
        }
        if self.pending.is_none()
            && self
                .status_at
                .is_none_or(|at| at.elapsed() > Duration::from_secs(4))
            && (holding_orb
                || self.held_wand.is_some()
                || self.placement.is_some()
                || h.mod_screen() == Some(CLIENT_ID))
        {
            self.status_at = Some(Instant::now());
            if let Err(reason) = self.send(h, Action::Status) {
                self.status = reason;
                self.permitted = false;
            }
        }
    }

    fn send(&mut self, h: &mut dyn ClientHost, action: Action) -> Result<(), String> {
        let status = matches!(action, Action::Status);
        if self
            .pending
            .is_some_and(|(_, _, pending_status)| status || !pending_status)
        {
            return Err("Wait for the current edit to finish".into());
        }
        let id = if self.serial == 0 {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(1, |d| d.as_micros() as u64)
        } else {
            self.serial + 1
        };
        let message = Envelope {
            id,
            time: now(),
            dimension: self.dimension.clone(),
            action,
        };
        let bytes = mod_json::to_vec(&message).map_err(|e| e.to_string())?;
        if bytes.len() > MAX_MESSAGE {
            return Err(
                "The edit request exceeds 8 MiB. Split the edit into smaller selections.".into(),
            );
        }
        if let Some(mail) = local_mailbox(h) {
            write_atomic(&mail.join("request.json"), &bytes).map_err(|e| e.to_string())?;
        } else {
            let channel = PayloadId(UP.into());
            let total = bytes.len().div_ceil(PART) as u16;
            for (index, part) in bytes.chunks(PART).enumerate() {
                h.send_payload_to_server(
                    &channel,
                    PayloadBytes(encode_part(id, index as u16, total, part)),
                )
                .map_err(|e| match e {
                    PayloadSendError::UnsupportedPeer(_) => {
                        "Install the matching version of SCE on this server to edit its world"
                            .into()
                    }
                    _ => format!("The server could not receive the edit: {e:?}"),
                })?;
            }
        }
        self.serial = id;
        self.pending = Some((id, Instant::now(), status));
        if self.command_running && !status {
            self.chat_reply = Some(id);
        }
        if !status {
            self.message = "Waiting for the server…".into();
        }
        Ok(())
    }

    pub fn grant(&mut self, h: &mut dyn ClientHost, grant: Grant) -> Result<(), String> {
        if !h
            .local_player()
            .is_some_and(|p| p.is_creative(h) == Some(true))
        {
            return Err("Switch to Creative to get an SCE item".into());
        }
        self.send(h, Action::Grant(grant))
    }

    fn response(&mut self, h: &mut dyn ClientHost, reply: Reply) {
        let Some((id, _, status)) = self.pending else {
            return;
        };
        if reply.id != id {
            return;
        }
        self.pending = None;
        if self.chat_reply == Some(id) {
            self.chat_reply = None;
            let _ = h.chat_line(Text::literal(format!("SCE · {}", reply.message)));
        }
        if status || reply.state == DENIED {
            self.permitted = reply.state == STATUS_ALLOWED;
            self.status = reply.message.clone();
        }
        if !status {
            self.message = reply.message;
            if let Some(path) = self.pending_wand_file.take()
                && reply.state != GRANTED
            {
                let _ = std::fs::remove_file(path);
            }
            if matches!(reply.state, WAND_RESIZED | GRANTED) {
                self.notify(self.message.clone());
            }
            if let Some(file) = self.pending_cut.take()
                && reply.state == APPLIED
            {
                self.clipboard = Some(file);
                self.notify("Area cut to clipboard");
            }
            if reply.state == APPLIED {
                self.selection = Selection::default();
            }
            if reply.state == PLACED {
                if let Some(bounds) = self.pasted_bounds.take() {
                    let message = std::mem::take(&mut self.message);
                    self.set_selection(Some(bounds.min), Some(bounds.max));
                    self.message = message;
                }
                self.selection = Selection::default();
                self.end_placement();
                let _ = h.chat_line(Text::literal(format!("SCE · {}", self.message)));
            } else {
                self.pasted_bounds = None;
            }
        }
    }

    fn dimension_input(&self) -> Option<i32> {
        self.input.parse().ok().filter(|n| (1..=65_536).contains(n))
    }

    fn update_dimensions(&mut self) {
        if let Some(Field::MixWeight(index)) = self.pick {
            if let Some(weight) = self.input.parse::<u16>().ok().filter(|w| *w > 0)
                && let Some(entry) = self.mix.get_mut(index)
            {
                entry.1 = weight;
            }
            return;
        }
        let Some(value) = self.dimension_input() else {
            return;
        };
        match self.pick {
            Some(Field::StackCount) => self.stack_count = value as usize,
            Some(Field::AllSizes) => {
                self.primitive_size = [value; 3];
                self.primitive_sizes_linked = true;
            }
            Some(Field::Size(axis)) if self.primitive_size[axis] != value => {
                self.primitive_size[axis] = value;
                self.primitive_sizes_linked = false;
            }
            _ => {}
        }
    }

    fn highlight_suggestion(&mut self, index: usize) {
        self.suggest = index;
        self.suggestion_row = self
            .suggestion_row
            .clamp(index.saturating_sub(ui::SUGGESTION_ROWS - 1), index);
    }

    fn scroll_suggestions(&mut self, row: usize) {
        let count = self.suggestions().len();
        self.suggestion_row = row.min(count.saturating_sub(ui::SUGGESTION_ROWS));
        self.suggest = self.suggest.clamp(
            self.suggestion_row,
            self.suggestion_row + ui::SUGGESTION_ROWS - 1,
        );
    }

    fn highlight_gradient(&mut self, index: usize) {
        self.gradient_cursor = Some(index);
        self.gradient_row = self
            .gradient_row
            .clamp(index.saturating_sub(ui::GRADIENT_ROWS - 1), index);
    }

    fn gradient_count(&self) -> usize {
        palettes::PRESETS.len() + self.presets.len()
    }

    fn gradient_name(&self) -> &str {
        palettes::PRESETS
            .get(self.gradient)
            .map(|(name, _)| *name)
            .or_else(|| {
                self.presets
                    .keys()
                    .nth(self.gradient.saturating_sub(palettes::PRESETS.len()))
                    .map(String::as_str)
            })
            .unwrap_or("")
    }

    fn current_gradient(&self) -> (&str, Vec<String>) {
        let name = self.gradient_name();
        let materials = palettes::PRESETS.get(self.gradient).map_or_else(
            || self.presets.get(name).cloned().unwrap_or_default(),
            |(_, blocks)| {
                blocks
                    .iter()
                    .map(|block| format!("minecraft:{block}"))
                    .collect()
            },
        );
        (name, materials)
    }

    fn dithering(&self) -> u8 {
        self.settings
            .dithering
            .get(self.gradient_name())
            .copied()
            .unwrap_or(1)
            .clamp(1, 10)
    }

    fn fill_materials(&self) -> Result<(Vec<String>, FillStyle), String> {
        let (materials, style) = match self.mode {
            Mode::Solid => (vec![self.material.clone()], FillStyle::Solid),
            Mode::Mix => {
                let mut weights = [0; MIX_SLOTS];
                for (index, (_, weight)) in self.mix.iter().enumerate() {
                    weights[index] = *weight;
                }
                (
                    self.mix.iter().map(|(block, _)| block.clone()).collect(),
                    FillStyle::Weighted { weights },
                )
            }
            Mode::Gradient => (
                self.current_gradient().1,
                FillStyle::Gradient {
                    direction: palettes::DIRECTIONS[self.direction].1,
                    dithering: self.dithering(),
                },
            ),
        };
        if materials.is_empty() || materials.iter().any(String::is_empty) {
            return Err("Choose each fill block before applying".into());
        }
        Ok((materials, style))
    }

    fn apply_fill(
        &mut self,
        h: &mut dyn ClientHost,
        blocks: Option<Vec<String>>,
        include_air: bool,
    ) -> Result<(), String> {
        if !self.permitted {
            return Err(if self.status.is_empty() {
                "Checking world editing permissions…".into()
            } else {
                self.status.clone()
            });
        }
        let bounds = self
            .bounds()
            .ok_or("Select at least one block to enable fill.")?;
        let exact_states = blocks.is_none() && self.exact_states;
        let exposed_only = blocks.is_none() && self.exposed_only;
        let blocks = if let Some(blocks) = blocks {
            blocks
        } else if let Some(checked) = &self.filter {
            if checked.is_empty() {
                if !include_air {
                    return Err("Select a block to replace or enable Replace Air".into());
                }
                vec![edit::AIR.into()]
            } else {
                checked.iter().cloned().collect()
            }
        } else {
            Vec::new()
        };
        let (materials, style) = self.fill_materials()?;
        let sound = h
            .block_state_id(&materials[0])
            .and_then(|state| h.block_states().sound(state))
            .map(|sound| sound.place.to_owned())
            .unwrap_or_else(|| "minecraft:block.stone.place".into());
        self.send(
            h,
            Action::Apply {
                bounds,
                fill: Fill {
                    blocks,
                    include_air,
                    exact_states,
                    exposed_only,
                    materials,
                    style,
                    preserve_states: self.mode == Mode::Gradient || self.preserve_states,
                },
            },
        )?;
        let _ = h.play_local_sound(&SoundPlay::ui(&sound), 0);
        Ok(())
    }

    fn capture(&self, h: &dyn ClientHost) -> Result<Schematic, String> {
        let b = self.bounds().ok_or("Select at least one block first")?;
        if b.volume().is_none_or(|n| n > schematic::MAX_CELLS) {
            return Err("Selection exceeds the schematic size limit".into());
        }
        let level = h
            .local_player()
            .and_then(|p| p.level(h))
            .ok_or("World unavailable")?;
        let mut file = Schematic {
            extent: Some(Bounds::between(
                [0; 3],
                std::array::from_fn(|i| b.max[i] - b.min[i]),
            )),
            ..Schematic::default()
        };
        for point in b.cells() {
            let state = level
                .is_loaded(h, point)
                .then(|| level.block_state(h, point))
                .flatten()
                .ok_or_else(|| format!("Load the selection before copying. Missing {point:?}"))?;
            let id = h
                .block_state_string(state)
                .ok_or("Unknown block state in selection")?;
            if !self.copy_flags.includes(&id) {
                continue;
            }
            let decoration = if h.block_states().has_block_entity(state) == Some(true) {
                if decoration::supported(edit::block(&id)) {
                    let data = h.block_entity(level, point).and_then(|e| e.data(h));
                    if data.is_none() {
                        file.omitted += 1;
                    }
                    data.and_then(|d| decoration::encode(edit::block(&id), &d))
                } else {
                    file.omitted += 1;
                    None
                }
            } else {
                None
            };
            file.cells.insert(
                std::array::from_fn(|i| point[i] - b.min[i]),
                Voxel {
                    state: id,
                    decoration,
                },
            );
        }
        Ok(file)
    }

    fn history(&mut self, h: &mut dyn ClientHost, undo: bool) {
        if let Err(error) = self.send(h, if undo { Action::Undo } else { Action::Redo }) {
            self.message = error;
        }
    }

    fn refresh_library(&mut self, h: &dyn ClientHost) -> Result<(), String> {
        let directory = library(h);
        std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
        let mut files = std::fs::read_dir(directory)
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|p| {
                p.extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| {
                        matches!(ext.to_ascii_lowercase().as_str(), "schem" | "litematic")
                    })
                    && p.is_file()
            })
            .collect::<Vec<_>>();
        files.sort();
        self.library_files = files;
        Ok(())
    }

    fn bind(
        &mut self,
        h: &mut dyn ClientHost,
        index: usize,
        key: &str,
        mods: u32,
    ) -> Result<(), String> {
        let (id, _, _, _) = KEYS[index];
        let mods = if mods & 8 != 0 {
            if !mac_command(index, 2) {
                return Err("Use Shift, Ctrl, or Alt for this binding".into());
            }
            (mods & !8) | 2
        } else {
            mods
        };
        if id == "radial" && key.starts_with("key.mouse.") {
            return Err("Choose a keyboard key for the radial menu".into());
        }
        if key != "key.keyboard.unknown" {
            for (i, (other, label, _, _)) in KEYS.iter().enumerate() {
                if i == index || is_placement_key(id) != is_placement_key(other) {
                    continue;
                }
                if h.mod_key(CLIENT_ID, other)
                    .is_some_and(|(other, modifiers)| other == key && modifiers.bits == mods & 7)
                {
                    return Err(format!("Already assigned to {label}"));
                }
            }
            if !orb_key(id) && !is_placement_key(id) {
                for vanilla in [
                    "key.attack",
                    "key.use",
                    "key.forward",
                    "key.back",
                    "key.left",
                    "key.right",
                    "key.jump",
                    "key.sneak",
                    "key.sprint",
                    "key.inventory",
                    "key.chat",
                    "key.command",
                    "key.drop",
                    "key.swapOffhand",
                ] {
                    if mods & 7 == 0 && vanilla_binding(h, vanilla, key) {
                        return Err(format!(
                            "Conflicts with {}",
                            vanilla.trim_start_matches("key.")
                        ));
                    }
                }
            }
        }
        h.set_mod_key(CLIENT_ID, id, key, ClientModifiers::new(mods & 7))
            .map_err(|e| format!("{e:?}"))?;
        self.message = format!("Updated {}", KEYS[index].1);
        Ok(())
    }

    fn set_block(&mut self, h: &dyn ClientHost, value: &str) -> Result<(), String> {
        let value = value.trim();
        let id = if value.contains(':') {
            value.to_owned()
        } else {
            format!("minecraft:{value}")
        };
        let state = h
            .block_state_id(&id)
            .ok_or_else(|| format!("Unknown block {id}"))?;
        if self.tab == Tab::Primitives && !self.primitive_block(h, &id, state) {
            return Err("Choose a full block or Air for the primitive".into());
        }
        self.material = h.block_state_string(state).ok_or("Unknown block state")?;
        self.material_options = h
            .block_states()
            .definition(state.block())
            .into_iter()
            .flatten()
            .map(|option| (option.name.to_owned(), option.values.to_vec()))
            .collect();
        self.property_row = 0;
        self.pick = None;
        Ok(())
    }

    fn primitive_block(&self, h: &dyn ClientHost, name: &str, state: BlockState) -> bool {
        self.primitive_blocks.contains(edit::block(name)) && primitives::solid_block(h, name, state)
    }

    fn visible_material(&self, h: &dyn ClientHost) -> &str {
        if self.tab == Tab::Primitives
            && !h
                .block_state_id(&self.material)
                .is_some_and(|state| self.primitive_block(h, &self.material, state))
        {
            ""
        } else {
            &self.material
        }
    }

    fn execute(&mut self, h: &mut dyn ClientHost, c: Control) {
        if let Err(reason) = self.perform(h, c) {
            self.notify(reason.clone());
            self.message = reason;
        }
    }

    fn perform(&mut self, h: &mut dyn ClientHost, c: Control) -> Result<(), String> {
        if matches!(c, Control::Focus(_)) {
            self.caret_clock = Some(Instant::now());
        }
        match c {
            Control::Tab(tab) => {
                self.tab = tab;
                self.scroll = 0;
                self.pick = None;
                self.key_capture = None;
                self.mode_picker = false;
                self.choosing_gradient = false;
                self.color_picker = None;
                self.theme_picker = false;
                self.primitive_picker = false;
                self.scrollbar_drag = None;
            }
            Control::Focus(Field::Block) => {
                self.pick = Some(Field::Block);
                self.input.clear();
                self.suggest = 0;
                self.suggestion_row = 0;
            }
            Control::Focus(Field::FileName) => self.pick = Some(Field::FileName),
            Control::Focus(
                field @ (Field::MixBlock(_) | Field::MixWeight(_) | Field::StackCount),
            ) => {
                self.input.clear();
                self.pick = Some(field);
            }
            Control::Focus(field @ (Field::Size(_) | Field::AllSizes | Field::Color(_))) => {
                self.pick = Some(field);
                self.color_picker = None;
                self.input.clear();
            }
            Control::SubmitField if self.dialog == Some(Dialog::Stack) => self.stack_preview(h)?,
            Control::SubmitField if let Some(Field::MixBlock(index)) = self.pick => {
                let value = self.input.trim().to_owned();
                if self.suggest != 0 || self.set_mix_block(h, index, &value).is_err() {
                    let suggested = self
                        .suggestions()
                        .get(self.suggest)
                        .ok_or("Choose a block for the mix")?
                        .to_string();
                    self.set_mix_block(h, index, &suggested)?;
                }
            }
            Control::SubmitField if let Some(Field::MixWeight(index)) = self.pick => {
                let weight = self
                    .input
                    .parse::<u16>()
                    .ok()
                    .filter(|w| *w > 0)
                    .ok_or("Enter a positive weight")?;
                self.mix.get_mut(index).ok_or("No mix entry")?.1 = weight;
                self.pick = None;
            }
            Control::SubmitField if self.dialog == Some(Dialog::Save) => {
                self.confirm_file(h, false)?
            }
            Control::SubmitField if matches!(self.pick, Some(Field::Size(_) | Field::AllSizes)) => {
                self.dimension_input()
                    .ok_or("Choose a size between 1 and 65,536")?;
                self.pick = None;
            }
            Control::SubmitField if let Some(Field::Color(index)) = self.pick => {
                let value = self.input.trim().trim_start_matches('#');
                if value.len() != 6 {
                    return Err("Enter a six-digit hex color such as #8EE7DF".into());
                }
                self.settings.colors[index] = u32::from_str_radix(value, 16)
                    .map_err(|_| "Enter a six-digit hex color such as #8EE7DF")?;
                self.settings.save(h)?;
                self.pick = None;
            }
            Control::SubmitField => {
                let value = self.input.trim().to_owned();
                if self.suggest != 0 || self.set_block(h, &value).is_err() {
                    let suggested = self
                        .suggestions()
                        .get(self.suggest)
                        .ok_or(if self.tab == Tab::Primitives {
                            "Choose a full block or Air for the primitive"
                        } else {
                            "Choose a block"
                        })?
                        .to_string();
                    self.set_block(h, &suggested)?;
                }
            }
            Control::ModePicker => {
                self.mode_picker = !self.mode_picker;
                self.pick = None;
                self.choosing_gradient = false;
            }
            Control::Mode(mode) => {
                self.mode = mode;
                self.mode_picker = false;
                if mode == Mode::Mix && self.mix.is_empty() {
                    self.mix.push((self.material.clone(), 1));
                }
            }
            Control::ChooseBlock(block) => self.set_block(h, &block)?,
            Control::ChooseMixBlock(index, block) => self.set_mix_block(h, index, &block)?,
            Control::ChooseProperty(key, value) => {
                let mut properties = edit::properties(&self.material);
                properties.insert(&key, &value);
                let state = edit::property_name(edit::block(&self.material), properties);
                let id = h
                    .block_state_id(&state)
                    .ok_or("This combination of block states is unavailable")?;
                if self.tab == Tab::Primitives && !self.primitive_block(h, &state, id) {
                    return Err("This state does not fill a full block".into());
                }
                self.material = h.block_state_string(id).ok_or("Unknown block state")?;
            }
            Control::PreserveStates => self.preserve_states = !self.preserve_states,
            Control::ToggleFilter(block) => {
                if self.filter.is_none() {
                    self.filter = Some(self.replacing_blocks().keys().cloned().collect());
                }
                let checked = self.filter.as_mut().unwrap();
                if !checked.remove(&block) {
                    checked.insert(block);
                }
            }
            Control::SelectAll(all) => {
                self.filter = if all { None } else { Some(BTreeSet::new()) };
            }
            Control::SelectInvert => {
                self.filter = Some(
                    self.replacing_blocks()
                        .keys()
                        .filter(|id| {
                            self.filter
                                .as_ref()
                                .is_some_and(|checked| !checked.contains(*id))
                        })
                        .cloned()
                        .collect(),
                );
            }
            Control::Scroll(area, value) => match area {
                ui::ScrollArea::Replacing => self.replace_row = value,
                ui::ScrollArea::Gradients => {
                    self.gradient_row = value;
                    self.gradient_cursor = None;
                }
                ui::ScrollArea::Properties => self.property_row = value,
                ui::ScrollArea::Suggestions => self.scroll_suggestions(value),
            },
            Control::GradientPicker => {
                self.choosing_gradient = !self.choosing_gradient;
                if self.choosing_gradient {
                    self.gradient_row = 0;
                    self.highlight_gradient(self.gradient);
                }
                self.pick = None;
                self.mode_picker = false;
            }
            Control::ChooseGradient(index) => {
                if index < self.gradient_count() {
                    self.gradient = index;
                    self.gradient_strip.invalidate();
                }
                self.choosing_gradient = false;
            }
            Control::DirectionNext => {
                self.direction = (self.direction + 1) % palettes::DIRECTIONS.len();
            }
            Control::Air => {
                self.include_air = !self.include_air;
            }
            Control::Apply => self.apply_fill(h, None, self.include_air)?,
            Control::Dither(value) => {
                if self.dithering() != value {
                    self.settings
                        .dithering
                        .insert(self.gradient_name().to_owned(), value);
                    self.settings.save(h)?;
                }
            }
            Control::PrimitivePicker => {
                self.primitive_picker = !self.primitive_picker;
                self.pick = None;
            }
            Control::Primitive(primitive) => {
                self.primitive = primitive;
                self.primitive_picker = false;
            }
            Control::Hollow => self.hollow = !self.hollow,
            Control::MakeWand | Control::PlacePrimitive(_) => {
                if matches!(self.pick, Some(Field::Size(_) | Field::AllSizes))
                    && !self.input.is_empty()
                {
                    self.dimension_input()
                        .ok_or("Choose a size between 1 and 65,536")?;
                }
                self.pick = None;
                if self.mode == Mode::Solid && self.visible_material(h).is_empty() {
                    return Err("Choose a full block or Air for the primitive".into());
                }
                let (materials, style) = self.fill_materials()?;
                if self.mode == Mode::Mix
                    && materials.iter().any(|name| {
                        !h.block_state_id(name)
                            .is_some_and(|state| self.primitive_block(h, name, state))
                    })
                {
                    return Err("Choose full blocks or Air for the primitive mix".into());
                }
                if let Control::PlacePrimitive(placement) = c {
                    let file = self.primitive.generate(
                        self.primitive_size,
                        &materials,
                        style,
                        self.hollow,
                    )?;
                    self.begin_placement_with(h, placement, Some(file))?;
                } else {
                    let material_name = match style {
                        FillStyle::Solid => workflow::name(edit::block(&materials[0])),
                        FillStyle::Gradient { .. } => self.gradient_name().to_owned(),
                        FillStyle::Weighted { .. } => "Weighted Mix".into(),
                    };
                    let wand = wand::Wand::new(
                        self.primitive,
                        self.primitive_size,
                        materials,
                        style,
                        self.hollow,
                    );
                    self.grant(
                        h,
                        Grant::Wand {
                            wand,
                            material: material_name,
                        },
                    )?;
                    self.close_pending = true;
                }
            }
            Control::SelectPasted => self.select_pasted = !self.select_pasted,
            Control::ThemePicker => {
                self.pick = None;
                self.color_picker = None;
                self.theme_picker = !self.theme_picker;
            }
            Control::ChooseTheme(theme) => {
                self.settings.theme = theme;
                self.theme_picker = false;
                self.settings.save(h)?;
            }
            Control::ColorPicker(index) => {
                self.pick = None;
                self.theme_picker = false;
                self.color_picker = (self.color_picker != Some(index)).then_some(index);
            }
            Control::ChooseColor(index, value) => {
                self.settings.colors[index] = value;
                self.color_picker = None;
                self.settings.save(h)?;
            }
            Control::Nightvision => {
                self.settings.nightvision = !self.settings.nightvision;
                native_controls::set_nightvision(self.settings.nightvision);
                self.settings.save(h)?;
            }
            Control::Undo => self.history(h, true),
            Control::Redo => self.history(h, false),
            Control::Copy => {
                if self.pending_cut.is_some() {
                    return Err("Wait for the cut to finish".into());
                }
                let file = self.capture(h)?;
                if file.cells.is_empty() {
                    return Err("The copy options exclude every selected block".into());
                }
                self.set_clipboard(file);
                self.notify("Area copied to clipboard");
            }
            Control::Cut => self.cut_selection(h)?,
            Control::Move => self.move_selection(h)?,
            Control::Stack => {
                self.bounds().ok_or("Select at least one block to stack")?;
                self.open_dialog(h, Dialog::Stack)?;
            }
            Control::StackPreview => self.stack_preview(h)?,
            Control::StackDirection => {
                self.stack_direction = (self.stack_direction + 1) % workflow::STACK_DIRECTIONS.len()
            }
            Control::ClipboardWand => self.make_clipboard_wand(h)?,
            Control::ExactStates => {
                self.exact_states = !self.exact_states;
                self.filter = None;
                self.replace_row = 0;
            }
            Control::ExposedOnly => self.exposed_only = !self.exposed_only,
            Control::AddMixBlock => {
                if self.mix.len() < MIX_SLOTS {
                    let index = self.mix.len();
                    self.mix.push((String::new(), 1));
                    self.perform(h, Control::Focus(Field::MixBlock(index)))?;
                }
            }
            Control::RemoveMixBlock(index) => {
                if index < self.mix.len() {
                    self.mix.remove(index);
                    self.pick = None;
                }
            }
            Control::PlacementCommand(action) => self.placement_command(h, action)?,
            Control::CopyAir => self.copy_flags.air = !self.copy_flags.air,
            Control::CopyDirt => self.copy_flags.dirt = !self.copy_flags.dirt,
            Control::CopyWater => self.copy_flags.water = !self.copy_flags.water,
            Control::OpenDialog(Dialog::Placement) if !self.placing() => {
                return Err("Begin a placement first".into());
            }
            Control::OpenDialog(dialog) => self.open_dialog(h, dialog)?,
            Control::ChooseFile(i) => self.choose_file(i),
            Control::ToggleFormat => {
                self.file_type = self.file_type.next();
                self.file_selected = None;
                self.overwrite = None;
            }
            Control::ConfirmFile | Control::Overwrite(true) => {
                self.confirm_file(h, matches!(c, Control::Overwrite(true)))?
            }
            Control::Overwrite(false) => self.overwrite = None,
            Control::CancelDialog => self.close_dialog(h),
            Control::Place(placement) => self.begin_placement(h, placement)?,
            Control::BuildList => self.build_list(h)?,
            Control::Page(by) => self.file_page = self.file_page.saturating_add_signed(by),
            Control::Bind(i) => self.key_capture = Some(i),
            Control::Rebind(i, key, mods) => self.bind(h, i, &key, mods)?,
            Control::Reset(i) => {
                let (id, label, _, _) = KEYS[i];
                h.reset_mod_key(CLIENT_ID, id)
                    .map_err(|e| format!("{e:?}"))?;
                self.message = format!("Reset {label}");
            }
            Control::Unbind(i) => self.bind(h, i, "key.keyboard.unknown", 0)?,
        }
        Ok(())
    }

    fn command(&mut self, h: &mut dyn ClientHost, i: &shortcuts::Invocation<'_>) {
        let action = i.action;
        let arg = |name| i.argument(name);
        self.command_running = true;
        self.message.clear();
        let result = (|| match action {
            "remote" | "r" => self.grant(h, Grant::Orb),
            "guide" => {
                self.tab = Tab::Clipboard;
                self.open_pending = true;
                Ok(())
            }
            "gradient" if matches!(i.option, Some("add" | "remove")) => {
                self.gradient_command(h, i.option == Some("add"), arg("name").unwrap_or_default())
            }
            "pos1" | "pos2" => {
                let second = action == "pos2";
                if let Some(p) = arg("where") {
                    self.corner(second, shortcuts::position(h, p)?);
                } else {
                    self.crosshair(h, second);
                }
                Ok(())
            }
            "set" | "replace" => {
                self.mode = Mode::Solid;
                self.tab = Tab::Fill;
                self.set_block(
                    h,
                    arg(if action == "set" { "block" } else { "to" }).ok_or("Missing block")?,
                )?;
                let filter: Vec<String> = if let Some(from) = arg("from") {
                    let id = if from.contains(':') {
                        from.to_owned()
                    } else {
                        format!("minecraft:{from}")
                    };
                    let state = h.block_state_id(&id).ok_or("Unknown replacement block")?;
                    vec![
                        edit::block(
                            &h.block_state_string(state)
                                .ok_or("Unknown replacement block")?,
                        )
                        .into(),
                    ]
                } else {
                    Vec::new()
                };
                let include_air = action == "set" || filter.iter().any(|b| edit::is_air(b));
                self.apply_fill(h, Some(filter), include_air)
            }
            "copy" => self.perform(h, Control::Copy),
            "apply" => self.perform(h, Control::Apply),
            "undo" => self.perform(h, Control::Undo),
            "redo" => self.perform(h, Control::Redo),
            "hotkeys" => {
                self.tab = Tab::Hotkeys;
                self.open_pending = true;
                Ok(())
            }
            "bind" => {
                let key = arg("key").ok_or("Missing key")?;
                let name = arg("action").ok_or("Missing action")?;
                let index = KEYS
                    .iter()
                    .position(|(id, _, _, _)| *id == name)
                    .ok_or("Unknown Orb binding")?;
                if key == "reset" {
                    return self.perform(h, Control::Reset(index));
                }
                if key == "unbind" {
                    return self.perform(h, Control::Unbind(index));
                }
                let mut parts = key.split('+').peekable();
                let mut modifiers = 0;
                while let Some(part) = parts.next() {
                    if parts.peek().is_some() {
                        modifiers |= match part {
                            "shift" => 1,
                            "ctrl" | "control" => 2,
                            "alt" => 4,
                            "cmd" | "command" => 8,
                            _ => {
                                return Err(
                                    "Use Shift, Ctrl, Alt, or Cmd as binding modifiers".into()
                                );
                            }
                        };
                    } else {
                        let name = if part.starts_with("key.") {
                            part.to_owned()
                        } else {
                            format!("key.keyboard.{part}")
                        };
                        return self.bind(h, index, &name, modifiers);
                    }
                }
                Err("Missing key".into())
            }
            _ => self.shortcut_command(h, i, action),
        })();
        self.command_running = false;
        if let Err(error) = result {
            self.message = error;
        }
        if !self.message.is_empty() && self.chat_reply.is_none() {
            let _ = h.chat_line(Text::literal(format!("SCE · {}", self.message)));
        }
    }
}
