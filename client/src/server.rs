use crate::{decoration, edit, protocol::*};
use mod_api::*;
use mod_serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const HISTORY: usize = 12;
const HISTORY_BYTES: usize = 32 * 1024 * 1024;

#[derive(Default, Clone)]
pub struct Server {
    state: Arc<Mutex<State>>,
}

#[derive(Default)]
struct State {
    incoming: HashMap<u128, Incoming>,
    opening_singleplayer: bool,
    starter_pending: bool,
}

struct Incoming {
    id: u64,
    total: u16,
    next: u16,
    bytes: Vec<u8>,
    started: Instant,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(crate = "mod_serde")]
struct Change {
    point: Point,
    before: Voxel,
    after: Voxel,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(crate = "mod_serde")]
struct History {
    undo: VecDeque<Vec<Change>>,
    redo: VecDeque<Vec<Change>>,
}

impl Server {
    pub fn server_about_to_start(&self, host: &dyn ServerHost, dedicated: bool) {
        let mut state = self.state.lock().unwrap();
        state.opening_singleplayer = !dedicated;
        state.starter_pending = !dedicated && new_world(host);
    }

    pub fn level_save(&self, host: &dyn ServerHost, dimension: &str) {
        let mut state = self.state.lock().unwrap();
        if state.opening_singleplayer && dimension == "minecraft:overworld" && new_world(host) {
            state.starter_pending = true;
        }
    }

    pub fn server_starting(&self) {
        self.state.lock().unwrap().opening_singleplayer = false;
    }

    pub fn register(&self, r: &mut dyn Registrar) {
        let server = self.clone();
        let mut handlers = r.payload_handlers();
        let mut play = handlers.registrar(VERSION).optional();
        play.play_to_server(PayloadId(UP.into()), Arc::new(Receiver(server)));
        play.play_to_client(PayloadId(DOWN.into()), Some(Arc::new(ReplyReceiver)));
    }

    pub fn server_tick(&self, host: &mut dyn ServerHost, _: &mut ServerTickEvent) {
        let Some(owner) = host
            .players()
            .server_players()
            .into_iter()
            .find(|player| player.is_singleplayer_owner(host))
        else {
            return;
        };
        if std::mem::take(&mut self.state.lock().unwrap().starter_pending) {
            crate::orb::give_starter(host, owner);
        }
        let Some(root) = host.world_dir() else {
            return;
        };
        let inbox = root.join("sunrise-mod-data/sce-orb/request.json");
        let Ok(bytes) = read_limit(&inbox, MAX_MESSAGE) else {
            return;
        };
        if std::fs::remove_file(&inbox).is_err() {
            return;
        }
        let Ok(packet) = mod_json::from_slice::<Envelope>(&bytes) else {
            return;
        };
        if now().abs_diff(packet.time) > 20 {
            return;
        }
        let result = self.run(host, owner, packet);
        if let Ok(data) = mod_json::to_vec(&result) {
            let _ = write_atomic(&inbox.with_file_name("reply.json"), &data);
        }
    }

    pub fn player_logged_out(&self, _: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        let mut state = self.state.lock().unwrap();
        state.incoming.remove(&event.player);
    }

    pub fn server_stopping(&self, _: &mut dyn ServerHost, _: &mut ServerStoppingEvent) {
        *self.state.lock().unwrap() = State::default();
    }
}

fn new_world(host: &dyn ServerHost) -> bool {
    host.world_dir().is_some_and(|root| {
        ["level.dat", "level.dat_old"].iter().all(|name| {
            std::fs::symlink_metadata(root.join(name))
                .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
        })
    })
}

struct Receiver(Server);
impl IPayloadHandler for Receiver {
    fn handle(
        &self,
        bytes: PayloadBytes,
        cx: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        let (Ok(player), Some(part)) = (cx.player(), decode_part(&bytes.0)) else {
            return Ok(());
        };
        let Ok(host) = cx.server_host() else {
            return Ok(());
        };
        let id = part.id;
        let result = if let Err(reason) = authorized(host, player) {
            reply(id, DENIED, 0, &reason)
        } else {
            let Some(bytes) = self.0.receive(player.uuid(), part) else {
                return Ok(());
            };
            let Ok(message) = mod_json::from_slice::<Envelope>(&bytes) else {
                return Ok(());
            };
            if message.id != id {
                return Ok(());
            }
            self.0.run(host, player, message)
        };
        if let Ok(data) = mod_json::to_vec(&result) {
            let _ = cx.reply(&PayloadId(DOWN.into()), PayloadBytes(data));
        }
        Ok(())
    }
}

impl Server {
    fn receive(&self, player: u128, packet: Packet) -> Option<Vec<u8>> {
        if packet.total == 0
            || usize::from(packet.total) > MAX_MESSAGE.div_ceil(PART)
            || packet.part >= packet.total
            || packet.data.is_empty()
        {
            return None;
        }
        let mut state = self.state.lock().unwrap();
        if packet.part == 0 {
            state.incoming.insert(
                player,
                Incoming {
                    id: packet.id,
                    total: packet.total,
                    next: 0,
                    bytes: Vec::new(),
                    started: Instant::now(),
                },
            );
        }
        let current = state.incoming.get_mut(&player)?;
        if current.id != packet.id
            || current.total != packet.total
            || current.next != packet.part
            || current.started.elapsed() > Duration::from_secs(15)
            || (packet.part + 1 < packet.total && packet.data.len() != PART)
            || current.bytes.len() + packet.data.len() > MAX_MESSAGE
        {
            state.incoming.remove(&player);
            return None;
        }
        current.next += 1;
        current.bytes.extend(packet.data);
        if current.next == current.total {
            return state.incoming.remove(&player).map(|entry| entry.bytes);
        }
        None
    }

    fn run(&self, host: &mut dyn ServerHost, player: PlayerRef, message: Envelope) -> Reply {
        let id = message.id;
        if let Err(reason) = authorized(host, player) {
            return reply(id, DENIED, 0, &reason);
        }
        self.run_edit(host, player, message)
            .unwrap_or_else(|reason| reply(id, ERROR, 0, &reason))
    }

    fn run_edit(
        &self,
        h: &mut dyn ServerHost,
        player: PlayerRef,
        message: Envelope,
    ) -> Result<Reply, String> {
        let id = message.id;
        if matches!(message.action, Action::Status) {
            return Ok(reply(id, STATUS_ALLOWED, 0, "Creative edits enabled"));
        }
        let level = player.entity().level(h).ok_or("World unavailable")?;
        let dimension = level.dimension_id().to_owned();
        if message.dimension != dimension {
            return Err("The edit belongs to another dimension".into());
        }
        let uuid = player.uuid();
        match message.action {
            Action::Apply { bounds, fill } => commit(
                h,
                level,
                uuid,
                id,
                APPLIED,
                "Applied",
                Operation::Fill { bounds, fill },
            ),
            Action::Place { blocks } => commit(
                h,
                level,
                uuid,
                id,
                PLACED,
                "Placed",
                Operation::Paste { blocks },
            ),
            Action::Undo | Action::Redo => {
                let reverse = matches!(message.action, Action::Undo);
                let path = history_path(h, uuid, &dimension)?;
                let mut history = read_history(&path)?;
                let changes = if reverse {
                    history.undo.pop_back()
                } else {
                    history.redo.pop_back()
                }
                .ok_or(if reverse {
                    "No edit to undo"
                } else {
                    "No edit to redo"
                })?;
                let count = changes.len();
                apply(h, level, &changes, reverse)?;
                if reverse {
                    history.redo.push_back(changes);
                } else {
                    history.undo.push_back(changes);
                }
                let label = if reverse { "Undid" } else { "Redid" };
                let text = store_history(&path, &mut history).map_or_else(
                    |e| format!("{label} {count} changes. Could not store history: {e}"),
                    |()| format!("{label} {count} changes"),
                );
                Ok(reply(id, APPLIED, count, &text))
            }
            Action::ResizeWand {
                slot,
                id: wand,
                delta,
            } => {
                let message = crate::wand::resize(h, player, slot, wand, delta)?;
                Ok(reply(id, WAND_RESIZED, 0, &message))
            }
            Action::Status => unreachable!(),
        }
    }
}

fn commit(
    h: &mut dyn ServerHost,
    level: LevelRef,
    uuid: u128,
    id: u64,
    state: u8,
    label: &str,
    operation: Operation,
) -> Result<Reply, String> {
    let changes = plan(h, level, operation)?;
    let count = changes.len();
    if count == 0 {
        return Ok(reply(id, state, 0, "No blocks needed changing"));
    }
    let path = history_path(h, uuid, level.dimension_id())?;
    let mut history = read_history(&path)?;
    apply(h, level, &changes, false)?;
    history.undo.push_back(changes);
    history.redo.clear();
    let text = store_history(&path, &mut history).map_or_else(
        |error| format!("{label} {count} blocks. Could not store undo history: {error}"),
        |()| format!("{label} {count} blocks"),
    );
    Ok(reply(id, state, count, &text))
}

fn reply(id: u64, state: u8, count: usize, message: &str) -> Reply {
    Reply {
        id,
        state,
        count: count as u32,
        message: message.to_owned(),
    }
}

fn authorized(h: &dyn ServerHost, player: PlayerRef) -> Result<(), String> {
    if player.game_mode(h) != Some(GameMode::Creative)
        && player.permission_level(h).unwrap_or_default() < 2
    {
        return Err("Requires Creative mode or OP to place.".into());
    }
    if player.is_singleplayer_owner(h) {
        return Ok(());
    }
    if player.permission_level(h).unwrap_or_default() < 2 {
        return Err("This server requires OP level 2".into());
    }
    if !h.world_dir().is_some_and(|world| {
        read_limit(&world.join("sunrise-mod-data/sce-orb/allow-remote.txt"), 16)
            .is_ok_and(|bytes| std::str::from_utf8(&bytes).is_ok_and(|s| s.trim() == "true"))
    }) {
        return Err("The server owner has disabled SCE multiplayer edits".into());
    }
    Ok(())
}

fn history_path(h: &dyn ServerHost, player: u128, dimension: &str) -> Result<PathBuf, String> {
    let root = h.world_dir().ok_or("World directory unavailable")?;
    let dimension = dimension
        .as_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    Ok(root
        .join("sunrise-mod-data/sce-orb/history")
        .join(format!("{player:032x}-{dimension}.json")))
}

fn read_history(path: &std::path::Path) -> Result<History, String> {
    match read_limit(path, HISTORY_BYTES) {
        Ok(bytes) => {
            mod_json::from_slice(&bytes).map_err(|e| format!("Could not read edit history: {e}"))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(History::default()),
        Err(e) => Err(format!("Could not read edit history: {e}")),
    }
}

fn store_history(path: &std::path::Path, history: &mut History) -> Result<(), String> {
    while history.undo.len() + history.redo.len() > HISTORY {
        history.undo.pop_front();
    }
    loop {
        let bytes = mod_json::to_vec(history).map_err(|e| e.to_string())?;
        if bytes.len() <= HISTORY_BYTES {
            return write_atomic(path, &bytes).map_err(|e| e.to_string());
        }
        if history.undo.len() <= 1 && history.redo.len() <= 1 {
            return Err("The edit exceeded the history size limit".into());
        }
        if history.undo.len() > 1 {
            history.undo.pop_front();
        } else {
            history.redo.pop_front();
        }
    }
}

fn state_at(
    h: &dyn ServerHost,
    level: LevelRef,
    pos: Point,
) -> Result<(BlockState, String), String> {
    let [x, _, z] = pos;
    let border_allows = level
        .world_border(h)
        .is_some_and(|[left, top, right, bottom]| {
            f64::from(x) >= left
                && f64::from(x) < right
                && f64::from(z) >= top
                && f64::from(z) < bottom
        });
    if !border_allows || !level.is_loaded(h, pos) {
        return Err(format!("Outside loaded editable area at {pos:?}"));
    }
    let state = level
        .block_state(h, pos)
        .ok_or_else(|| format!("Invalid block position {pos:?}"))?;
    let name = h
        .block_state_string(state)
        .ok_or("Current block state is unavailable")?;
    Ok((state, name))
}

fn original(
    h: &dyn ServerHost,
    level: LevelRef,
    pos: Point,
    state: BlockState,
    name: String,
) -> Result<Voxel, String> {
    let decoration = if h.block_states().has_block_entity(state) == Some(true) {
        if !decoration::supported(edit::block(&name)) {
            return Err(format!("Protected block entity at {pos:?}"));
        }
        let mut data = h
            .block_entity(level, pos)
            .and_then(|entity| entity.data(h))
            .ok_or_else(|| format!("Could not read decoration at {pos:?}"))?;
        data.retain(|key, _| !decoration::is_metadata(key));
        Some(
            Tag::Compound(data)
                .to_network_bytes()
                .map_err(|_| "Could not record decorative data")?,
        )
    } else {
        None
    };
    Ok(Voxel {
        state: name,
        decoration,
    })
}

fn plan(h: &dyn ServerHost, level: LevelRef, op: Operation) -> Result<Vec<Change>, String> {
    let mut changes = Vec::new();
    match op {
        Operation::Fill { bounds, fill } => {
            if bounds.volume().is_none_or(|n| n > MAX_EDIT) {
                return Err("World edits support at most 65,536 positions".into());
            }
            let filter: HashSet<_> = fill.blocks.iter().map(String::as_str).collect();
            let mut cells = Vec::new();
            let mut states = Vec::new();
            for pos in bounds.cells() {
                let (state, name) = state_at(h, level, pos)?;
                let matches = if edit::is_air(&name) {
                    fill.include_air
                } else {
                    filter.is_empty() || filter.contains(edit::block(&name))
                };
                if matches {
                    cells.push((pos, name));
                    states.push(state);
                }
            }
            let updated = edit::replacements(h, &fill, bounds, &cells)?;
            for (((pos, name), state), next) in cells.into_iter().zip(states).zip(updated) {
                if name == next {
                    continue;
                }
                changes.push(change(
                    h,
                    level,
                    pos,
                    state,
                    name,
                    Voxel {
                        state: next,
                        decoration: None,
                    },
                )?);
            }
        }
        Operation::Paste { blocks } => {
            if blocks.len() > MAX_EDIT {
                return Err("World edits support at most 65,536 positions".into());
            }
            let mut seen = HashSet::with_capacity(blocks.len());
            for (pos, voxel) in blocks {
                if !seen.insert(pos) {
                    return Err(format!("Duplicate paste position {pos:?}"));
                }
                let (state, name) = state_at(h, level, pos)?;
                if name == voxel.state && voxel.decoration.is_none() {
                    continue;
                }
                let c = change(h, level, pos, state, name, voxel)?;
                if c.before != c.after {
                    changes.push(c);
                }
            }
        }
    }
    Ok(changes)
}

fn change(
    h: &dyn ServerHost,
    level: LevelRef,
    point: Point,
    state: BlockState,
    name: String,
    mut after: Voxel,
) -> Result<Change, String> {
    let next = h
        .block_state_id(&after.state)
        .ok_or_else(|| format!("Unresolved block {}", after.state))?;
    after.state = h
        .block_state_string(next)
        .ok_or("Target block state is unavailable")?;
    let id = edit::block(&after.state);
    if h.block_states().has_block_entity(next) == Some(true) && !decoration::supported(id) {
        return Err(format!("Unsupported destination block entity at {point:?}"));
    }
    if let Some(bytes) = &after.decoration {
        let data = decoration::decode(id, bytes)?;
        after.decoration = Some(
            Tag::Compound(data)
                .to_network_bytes()
                .map_err(|_| "Invalid decoration")?,
        );
    } else if decoration::supported(id) && after.state == name {
        return Err("A same-block decorative replacement needs explicit data".into());
    }
    Ok(Change {
        point,
        before: original(h, level, point, state, name)?,
        after,
    })
}

fn unpack(bytes: &[u8]) -> Result<Compound, String> {
    let (Tag::Compound(data), n) =
        Tag::from_network_bytes(bytes, None).map_err(|_| "Invalid decoration")?
    else {
        return Err("Invalid decoration".into());
    };
    if n != bytes.len() {
        return Err("Invalid decoration length".into());
    }
    Ok(data)
}

fn data_equal(expected: &Voxel, current: &Voxel) -> Result<bool, String> {
    if expected.state != current.state {
        return Ok(false);
    }
    let id = edit::block(&expected.state);
    let get = |v: &Voxel| -> Result<Compound, String> {
        Ok(v.decoration
            .as_deref()
            .map(unpack)
            .transpose()?
            .map_or_else(Compound::new, |data| decoration::sanitize(id, &data)))
    };
    Ok(get(expected)? == get(current)?)
}

fn apply(
    h: &mut dyn ServerHost,
    level: LevelRef,
    changes: &[Change],
    reverse: bool,
) -> Result<(), String> {
    h.transaction(|h, _| {
        let mut edit = BlockEdit::default();
        let mut palette = HashMap::new();
        let mut decorations = Vec::new();
        for change in changes {
            let (want, next) = if reverse {
                (&change.after, &change.before)
            } else {
                (&change.before, &change.after)
            };
            let point = change.point;
            let (state, name) = state_at(h, level, point)?;
            let current = original(h, level, point, state, name)?;
            if !data_equal(want, &current)? {
                return Err(format!("Edit conflict at {point:?}. Try the edit again"));
            }
            let next_id = h
                .block_state_id(&next.state)
                .ok_or("A previously used block is unavailable")?;
            if next_id != state {
                let index = *palette.entry(next_id).or_insert_with(|| {
                    let index = edit.palette.len() as u32;
                    edit.palette.push(next_id);
                    index
                });
                let [x, y, z] = point;
                edit.runs.push(BlockRun {
                    x,
                    y,
                    z,
                    height: 1,
                    surface: None,
                    block: index,
                    only: None,
                });
            }
            if decoration::supported(edit::block(&next.state))
                && (next.decoration.is_some() || next_id == state)
            {
                let nbt = next
                    .decoration
                    .as_deref()
                    .map(unpack)
                    .transpose()?
                    .unwrap_or_default();
                decorations.push((point, nbt, edit::block(&next.state)));
            }
        }
        if !edit.runs.is_empty() {
            let written = level
                .edit_blocks(h, &edit)
                .map_err(|e| format!("Sunrise refused the edit: {e:?}"))?;
            if written != edit.runs.len() as u64 {
                return Err("A target block was skipped".into());
            }
        }
        for (pos, data, id) in decorations {
            let entity = h
                .block_entity(level, pos)
                .ok_or_else(|| format!("Missing decorative block at {pos:?}"))?;
            let expected = decoration::sanitize(id, &data);
            entity
                .replace_data(h, data)
                .map_err(|e| format!("Could not write decoration at {pos:?}: {e:?}"))?;
            if entity
                .data(h)
                .is_none_or(|found| decoration::sanitize(id, &found) != expected)
            {
                return Err(format!("Sunrise did not retain decoration at {pos:?}"));
            }
        }
        Ok(())
    })
    .map_err(|error| format!("{error:?}"))
}
