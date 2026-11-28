use crate::protocol::{CLIENT_ID, read_limit, write_atomic};
use mod_api::ClientHost;
use mod_serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Deserialize, Serialize)]
#[serde(crate = "mod_serde", default)]
pub struct Settings {
    pub nightvision: bool,
    pub colors: [u32; 4],
    pub theme: Theme,
    pub dithering: BTreeMap<String, u8>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            nightvision: false,
            colors: [0x64e5ed, 0xffc474, 0x87d0d5, 0x8ee7df],
            theme: Theme::default(),
            dithering: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(crate = "mod_serde", rename_all = "kebab-case")]
pub enum Theme {
    #[default]
    EchoShard,
    Amethyst,
    CopperGlow,
    MossGarden,
    BlueHour,
    RoseQuartz,
}

impl Theme {
    pub const ALL: [Self; 6] = [
        Self::EchoShard,
        Self::Amethyst,
        Self::CopperGlow,
        Self::MossGarden,
        Self::BlueHour,
        Self::RoseQuartz,
    ];

    pub fn palette(self) -> (&'static str, u32, u32) {
        match self {
            Self::EchoShard => ("Echo Shard", 0xff8ee7df, 0xff13242f),
            Self::Amethyst => ("Amethyst", 0xffdbb6ff, 0xff29213d),
            Self::CopperGlow => ("Copper Glow", 0xffffbd83, 0xff302520),
            Self::MossGarden => ("Moss Garden", 0xffc6e498, 0xff222d25),
            Self::BlueHour => ("Blue Hour", 0xffa9d2ff, 0xff1b2741),
            Self::RoseQuartz => ("Rose Quartz", 0xffffb8cb, 0xff34232f),
        }
    }

    pub fn surface(self, echo: u32) -> u32 {
        if self == Self::EchoShard {
            return echo;
        }
        let base = self.palette().2.to_be_bytes();
        let reference = Self::EchoShard.palette().2.to_be_bytes();
        let bytes = echo.to_be_bytes();
        u32::from_be_bytes(std::array::from_fn(|i| {
            if i == 0 {
                bytes[i]
            } else {
                (i16::from(bytes[i]) + i16::from(base[i]) - i16::from(reference[i])).clamp(0, 255)
                    as u8
            }
        }))
    }
}

impl Settings {
    pub fn load(host: &dyn ClientHost) -> Self {
        let Ok(data) = read_limit(&path(host), 64 * 1024) else {
            return Self::default();
        };
        mod_json::from_slice(&data).unwrap_or_default()
    }

    pub fn save(&self, host: &dyn ClientHost) -> Result<(), String> {
        let bytes = mod_json::to_vec_pretty(self).map_err(|error| error.to_string())?;
        write_atomic(&path(host), &bytes).map_err(|error| error.to_string())
    }

    pub fn color(&self, index: usize) -> u32 {
        self.colors[index] & 0xffffff | 0xff000000
    }
}

fn path(host: &dyn ClientHost) -> PathBuf {
    host.instance_dir()
        .join("sunrise-mod-data")
        .join(CLIENT_ID)
        .join("editor-settings.json")
}
