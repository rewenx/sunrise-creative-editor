use mod_api::{Host, IPayloadContext, IPayloadHandler, PayloadBytes, PayloadHandleError};
use mod_serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const UP: &str = "sunrise_creative_editor:edit_v5";
pub const DOWN: &str = "sunrise_creative_editor:result";
pub const VERSION: &str = "5";
pub const MAX_EDIT: usize = 65_536;
pub const MIX_SLOTS: usize = 6;
pub const PART: usize = 24_000;
pub const MAX_MESSAGE: usize = 8 * 1024 * 1024;
pub const MAX_REPLY: usize = 8_192;

pub type Point = [i32; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(crate = "mod_serde")]
pub struct Bounds {
    pub min: Point,
    pub max: Point,
}

impl Bounds {
    pub fn between(a: Point, b: Point) -> Self {
        Self {
            min: std::array::from_fn(|i| a[i].min(b[i])),
            max: std::array::from_fn(|i| a[i].max(b[i])),
        }
    }

    pub fn size(self) -> Option<[usize; 3]> {
        let mut dims = [0; 3];
        for (i, dim) in dims.iter_mut().enumerate() {
            let n = i64::from(self.max[i]) - i64::from(self.min[i]) + 1;
            if n <= 0 {
                return None;
            }
            *dim = usize::try_from(n).ok()?;
        }
        Some(dims)
    }

    pub fn volume(self) -> Option<usize> {
        self.size()?
            .into_iter()
            .try_fold(1_usize, usize::checked_mul)
    }

    pub fn cells(self) -> impl Iterator<Item = Point> {
        (self.min[1]..=self.max[1]).flat_map(move |y| {
            (self.min[2]..=self.max[2])
                .flat_map(move |z| (self.min[0]..=self.max[0]).map(move |x| [x, y, z]))
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(crate = "mod_serde")]
pub struct Fill {
    pub blocks: Vec<String>,
    pub include_air: bool,
    pub exact_states: bool,
    pub exposed_only: bool,
    pub materials: Vec<String>,
    pub style: FillStyle,
    #[serde(default = "preserve_states_default")]
    pub preserve_states: bool,
}

fn preserve_states_default() -> bool {
    true
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(crate = "mod_serde")]
pub enum FillStyle {
    Solid,
    Gradient { direction: Point, dithering: u8 },
    Weighted { weights: [u16; MIX_SLOTS] },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(crate = "mod_serde")]
pub struct Voxel {
    pub state: String,
    pub decoration: Option<Vec<u8>>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(crate = "mod_serde")]
pub enum Operation {
    Fill {
        bounds: Bounds,
        fill: Fill,
    },
    Paste {
        blocks: Vec<(Point, Voxel)>,
    },
    Transfer {
        source: Vec<(Point, Voxel)>,
        blocks: Vec<(Point, Voxel)>,
    },
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(crate = "mod_serde")]
pub enum Action {
    Status,
    Grant(Grant),
    Apply {
        bounds: Bounds,
        fill: Fill,
    },
    Place {
        blocks: Vec<(Point, Voxel)>,
    },
    Transfer {
        source: Vec<(Point, Voxel)>,
        blocks: Vec<(Point, Voxel)>,
    },
    ResizeWand {
        slot: u32,
        id: u64,
        delta: i8,
    },
    Undo,
    Redo,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(crate = "mod_serde")]
pub enum Grant {
    Orb,
    Wand {
        wand: crate::wand::Wand,
        material: String,
    },
    BuildList(Vec<String>),
}

#[derive(Serialize, Deserialize)]
#[serde(crate = "mod_serde")]
pub struct Packet {
    pub id: u64,
    pub part: u16,
    pub total: u16,
    pub data: Vec<u8>,
}

#[derive(Serialize, Deserialize)]
#[serde(crate = "mod_serde")]
pub struct Reply {
    pub id: u64,
    pub state: u8,
    pub count: u32,
    pub message: String,
}

pub struct ReplyReceiver;

impl IPayloadHandler for ReplyReceiver {
    fn handle(
        &self,
        bytes: PayloadBytes,
        context: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        if bytes.0.len() <= MAX_REPLY
            && let Ok(host) = context.client_host()
            && let Err(error) = write_atomic(&remote_reply_path(host), &bytes.0)
        {
            eprintln!("SCE could not deliver the server reply: {error}");
        }
        Ok(())
    }
}

// The network handler hands results to the client thread here.
pub fn remote_reply_path(host: &dyn Host) -> PathBuf {
    host.instance_dir().join(format!(
        "sunrise-mod-data/sce-orb/remote-reply-{}.json",
        std::process::id()
    ))
}

pub const STATUS_ALLOWED: u8 = 1;
pub const APPLIED: u8 = 3;
pub const PLACED: u8 = 6;
pub const WAND_RESIZED: u8 = 7;
pub const GRANTED: u8 = 8;
pub const DENIED: u8 = 4;
pub const ERROR: u8 = 5;

pub const CLIENT_ID: &str = "sunrise_creative_editor";

#[derive(Debug, Serialize, Deserialize)]
#[serde(crate = "mod_serde")]
pub struct Envelope {
    pub id: u64,
    pub time: u64,
    pub dimension: String,
    pub action: Action,
}

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|t| t.as_secs())
        .unwrap_or_default()
}

pub fn read_limit(path: &std::path::Path, cap: usize) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(cap as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > cap {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "SCE data exceeds its size limit",
        ));
    }
    Ok(bytes)
}

pub fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    let temporary = path.with_file_name(name);
    let mut file = std::fs::File::create(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    std::fs::rename(&temporary, path)
}

pub fn encode_part(id: u64, i: u16, total: u16, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + data.len());
    out.extend(id.to_le_bytes());
    out.extend(i.to_le_bytes());
    out.extend(total.to_le_bytes());
    out.extend(data);
    out
}

pub fn decode_part(data: &[u8]) -> Option<Packet> {
    if !(12..=12 + PART).contains(&data.len()) {
        return None;
    }
    Some(Packet {
        id: u64::from_le_bytes(data[..8].try_into().ok()?),
        part: u16::from_le_bytes(data[8..10].try_into().ok()?),
        total: u16::from_le_bytes(data[10..12].try_into().ok()?),
        data: data[12..].to_vec(),
    })
}
