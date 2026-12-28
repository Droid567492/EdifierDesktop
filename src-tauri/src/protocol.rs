//! Edifier M60 / M90 / MR3 BLE Control Protocol implementation.
//!
//! Reference specifications:
//! - Edifier M60 firmware 2.4.1 (`kralonur/edifier-speakers-ble` `docs/edifier-m60-ble.md`)
//! - Edifier M90 firmware 2.5.1 (`kralonur/edifier-speakers-ble` `docs/edifier-m90-ble.md`)
//! - Edifier MR3 firmware 1.0.7 (`docs/MR3_NOTES.md`)

use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

pub const M60_CONNEX_ADVERTISING_SERVICE_UUID_STR: &str =
    "0000f600-0000-1000-8000-00805f9b34fb";
pub const M90_CONNEX_ADVERTISING_SERVICE_UUID_STR: &str =
    "00004503-0000-1000-8000-00805f9b34fb";
pub const MR3_CONNEX_ADVERTISING_SERVICE_UUID_STR: &str =
    "0000f300-0000-1000-8000-00805f9b34fb";
pub const M60_GATT_SERVICE_UUID_STR: &str = "4809f601-1a48-11e9-ab14-d663bd873d93";
pub const M90_GATT_SERVICE_UUID_STR: &str = "48094503-1a48-11e9-ab14-d663bd873d93";
pub const MR3_GATT_SERVICE_UUID_STR: &str = "4809f301-1a48-11e9-ab14-d663bd873d93";
pub const EDIFIER_NOTIFY_CHAR_UUID_STR: &str = "48090001-1a48-11e9-ab14-d663bd873d93";
pub const EDIFIER_WRITE_CHAR_UUID_STR: &str = "48090002-1a48-11e9-ab14-d663bd873d93";

pub fn m60_adv_uuid() -> Uuid {
    Uuid::parse_str(M60_CONNEX_ADVERTISING_SERVICE_UUID_STR).unwrap()
}

pub fn m90_adv_uuid() -> Uuid {
    Uuid::parse_str(M90_CONNEX_ADVERTISING_SERVICE_UUID_STR).unwrap()
}

pub fn mr3_adv_uuid() -> Uuid {
    Uuid::parse_str(MR3_CONNEX_ADVERTISING_SERVICE_UUID_STR).unwrap()
}

pub fn m60_service_uuid() -> Uuid {
    Uuid::parse_str(M60_GATT_SERVICE_UUID_STR).unwrap()
}

pub fn m90_service_uuid() -> Uuid {
    Uuid::parse_str(M90_GATT_SERVICE_UUID_STR).unwrap()
}

pub fn mr3_service_uuid() -> Uuid {
    Uuid::parse_str(MR3_GATT_SERVICE_UUID_STR).unwrap()
}

pub fn notify_char_uuid() -> Uuid {
    Uuid::parse_str(EDIFIER_NOTIFY_CHAR_UUID_STR).unwrap()
}

pub fn write_char_uuid() -> Uuid {
    Uuid::parse_str(EDIFIER_WRITE_CHAR_UUID_STR).unwrap()
}

pub const HEADER_HOST_REQUEST: u8 = 0xAA;
pub const HEADER_SPEAKER_REPLY: u8 = 0xBB;
pub const HEADER_SETTER_ALT_ACK: u8 = 0xCC;
pub const HEADER_MAGIC: u8 = 0xEC;
pub const HEADER_MAGIC_ED: u8 = 0xED;

pub const M60_MAX_VOLUME: u8 = 16;
pub const M90_MAX_VOLUME: u8 = 50;
pub const MR3_MAX_VOLUME: u8 = 30;
pub const M60_INPUT_GROUP: u8 = 0x0F;
pub const M90_INPUT_GROUP: u8 = 0x1D;
/// MR3 replies to the input query (0x61) with group 0x04; 0x01 (Bluetooth) is verified on hardware.
pub const MR3_INPUT_GROUP: u8 = 0x04;
pub const MR3_CUSTOM_EQ_FORMAT: u8 = 0x0C;
/// MR3 "Acoustic Tuning" (room compensation) rides along with the EQ mode in 0xD5 / 0xC4.
pub const MR3_CALIBRATION_LEN: usize = 6;
pub const MR3_CUTOFF_MIN_HZ: u8 = 20;
pub const MR3_CUTOFF_MAX_HZ: u8 = 100;
pub const MR3_SLOPES_DB: [u8; 4] = [6, 12, 18, 24];
pub const MR3_ACOUSTIC_SPACE_MAX_DB: i32 = 4;
pub const MAX_DEVICE_NAME_BYTES: usize = 35;
pub const EDIFIER_MFR_COMPANY_ID: u16 = 0x07E0;
pub const PAYLOAD_XOR_KEY: u8 = 0xA5;
pub const ADV_ENCRYPTION_XOR: u8 = 0x10;
pub const CHANNEL_GROUP_MASTER: u8 = 0x04;
pub const POWER_ON_VOLUME_GROUP: u8 = 0x00;

pub const DEFAULT_BAND_FREQS: [u16; 6] = [62, 250, 1000, 4000, 8000, 16000];
pub const M90_DEFAULT_BAND_FREQS: [u16; 9] =
    [62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
pub const MIN_EQ_GAIN_CODE: u8 = 0x00; // -3.0 dB
pub const ZERO_EQ_GAIN_CODE: u8 = 0x06; // 0.0 dB
pub const MAX_EQ_GAIN_CODE: u8 = 0x0C; // +3.0 dB
pub const DEFAULT_Q_RAW: u8 = 0x07;

#[derive(Debug, Error)]
pub enum ProtocolError {
    #[error("{0}")]
    Invalid(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SpeakerModel {
    M60,
    M90,
    Mr3,
}

impl SpeakerModel {
    pub fn as_str(self) -> &'static str {
        match self {
            SpeakerModel::M60 => "m60",
            SpeakerModel::M90 => "m90",
            SpeakerModel::Mr3 => "mr3",
        }
    }

    pub fn from_str(value: &str) -> Result<Self, ProtocolError> {
        match value.trim().to_ascii_lowercase().as_str() {
            "m60" | "edifier m60" | "" => Ok(SpeakerModel::M60),
            "m90" | "edifier m90" => Ok(SpeakerModel::M90),
            "mr3" | "edifier mr3" => Ok(SpeakerModel::Mr3),
            _ => Err(ProtocolError::Invalid(format!(
                "Unsupported speaker model: {value:?}"
            ))),
        }
    }

    pub fn max_volume(self) -> u8 {
        match self {
            SpeakerModel::M60 => M60_MAX_VOLUME,
            SpeakerModel::M90 => M90_MAX_VOLUME,
            SpeakerModel::Mr3 => MR3_MAX_VOLUME,
        }
    }

    pub fn input_group(self) -> u8 {
        match self {
            SpeakerModel::M60 => M60_INPUT_GROUP,
            SpeakerModel::M90 => M90_INPUT_GROUP,
            SpeakerModel::Mr3 => MR3_INPUT_GROUP,
        }
    }

    pub fn uses_nine_band_eq(self) -> bool {
        matches!(self, SpeakerModel::M90 | SpeakerModel::Mr3)
    }

    pub fn custom_eq_format_byte(self) -> u8 {
        match self {
            SpeakerModel::M60 => 0x03,
            SpeakerModel::M90 => 0x10,
            SpeakerModel::Mr3 => MR3_CUSTOM_EQ_FORMAT,
        }
    }

    pub fn default_device_name(self) -> &'static str {
        match self {
            SpeakerModel::M60 => "EDIFIER M60",
            SpeakerModel::M90 => "EDIFIER M90",
            SpeakerModel::Mr3 => "EDIFIER MR3",
        }
    }

    pub fn default_eq_preset_label(self) -> &'static str {
        match self {
            SpeakerModel::M90 => "classic",
            SpeakerModel::M60 | SpeakerModel::Mr3 => "music",
        }
    }
}

pub mod opcode {
    pub const QUERY_SUB_OUT: u8 = 0x13;
    pub const SET_SUB_OUT: u8 = 0x14;
    pub const QUERY_POWER_ON_VOLUME: u8 = 0x1B;
    pub const SET_POWER_ON_VOLUME: u8 = 0x1C;
    pub const QUERY_CUSTOM_EQ: u8 = 0x43;
    pub const SET_CUSTOM_EQ_BAND: u8 = 0x44;
    pub const SET_CUSTOM_EQ_META: u8 = 0x47;
    pub const QUERY_LDAC: u8 = 0x48;
    pub const SET_LDAC: u8 = 0x49;
    pub const QUERY_INPUT: u8 = 0x61;
    pub const SET_INPUT: u8 = 0x62;
    pub const QUERY_VOLUME: u8 = 0x66;
    pub const SET_VOLUME: u8 = 0x67;
    pub const QUERY_AUDIO_DECODING: u8 = 0x68;
    pub const QUERY_MULTIPOINT: u8 = 0x7C;
    pub const SET_MULTIPOINT: u8 = 0x7D;
    pub const QUERY_SMART_LIGHT: u8 = 0x84;
    pub const SET_SMART_LIGHT: u8 = 0x85;
    pub const QUERY_PROMPT_TONE: u8 = 0x86;
    pub const SET_PROMPT_TONE: u8 = 0x87;
    pub const QUERY_CODEC_M90: u8 = 0x91;
    pub const SET_CODEC_M90: u8 = 0x92;
    pub const QUERY_PAIRING_RECORD: u8 = 0xAD;
    pub const CONNECT_PAIRED_DEVICE: u8 = 0xAE;
    pub const DISCONNECT_PAIRED_DEVICE: u8 = 0xAF;
    pub const FORGET_PAIRED_DEVICE: u8 = 0xB0;
    pub const QUERY_POWER_SAVE: u8 = 0xB1;
    pub const SET_POWER_SAVE: u8 = 0xB2;
    pub const QUERY_CHANNEL: u8 = 0xBB;
    pub const SET_CHANNEL: u8 = 0xBC;
    pub const MEDIA_PLAYBACK: u8 = 0xC2;
    pub const QUERY_A2DP_STATE: u8 = 0xC3;
    pub const SET_EQ_PRESET: u8 = 0xC4;
    pub const QUERY_FIRMWARE: u8 = 0xC6;
    pub const QUERY_CLASSIC_MAC: u8 = 0xC8;
    pub const QUERY_NAME: u8 = 0xC9;
    pub const SET_NAME: u8 = 0xCA;
    pub const DISCONNECT_BT_AUDIO: u8 = 0xCD;
    pub const POWER_OFF_DEVICE: u8 = 0xCE;
    pub const SET_TIMED_OFF: u8 = 0xD1;
    pub const CANCEL_TIMED_OFF: u8 = 0xD2;
    pub const QUERY_TIMED_OFF: u8 = 0xD3;
    pub const QUERY_EQ_PRESET: u8 = 0xD5;
    pub const QUERY_CAPABILITIES: u8 = 0xD8;

    pub fn name(op: u8) -> &'static str {
        match op {
            QUERY_SUB_OUT => "QUERY_SUB_OUT",
            SET_SUB_OUT => "SET_SUB_OUT",
            QUERY_POWER_ON_VOLUME => "QUERY_POWER_ON_VOLUME",
            SET_POWER_ON_VOLUME => "SET_POWER_ON_VOLUME",
            QUERY_CUSTOM_EQ => "QUERY_CUSTOM_EQ",
            SET_CUSTOM_EQ_BAND => "SET_CUSTOM_EQ_BAND",
            SET_CUSTOM_EQ_META => "SET_CUSTOM_EQ_META",
            QUERY_LDAC => "QUERY_LDAC",
            SET_LDAC => "SET_LDAC",
            QUERY_INPUT => "QUERY_INPUT",
            SET_INPUT => "SET_INPUT",
            QUERY_VOLUME => "QUERY_VOLUME",
            SET_VOLUME => "SET_VOLUME",
            QUERY_AUDIO_DECODING => "QUERY_AUDIO_DECODING",
            QUERY_MULTIPOINT => "QUERY_MULTIPOINT",
            SET_MULTIPOINT => "SET_MULTIPOINT",
            QUERY_SMART_LIGHT => "QUERY_SMART_LIGHT",
            SET_SMART_LIGHT => "SET_SMART_LIGHT",
            QUERY_PROMPT_TONE => "QUERY_PROMPT_TONE",
            SET_PROMPT_TONE => "SET_PROMPT_TONE",
            QUERY_CODEC_M90 => "QUERY_CODEC_M90",
            SET_CODEC_M90 => "SET_CODEC_M90",
            QUERY_PAIRING_RECORD => "QUERY_PAIRING_RECORD",
            CONNECT_PAIRED_DEVICE => "CONNECT_PAIRED_DEVICE",
            DISCONNECT_PAIRED_DEVICE => "DISCONNECT_PAIRED_DEVICE",
            FORGET_PAIRED_DEVICE => "FORGET_PAIRED_DEVICE",
            QUERY_POWER_SAVE => "QUERY_POWER_SAVE",
            SET_POWER_SAVE => "SET_POWER_SAVE",
            QUERY_CHANNEL => "QUERY_CHANNEL",
            SET_CHANNEL => "SET_CHANNEL",
            MEDIA_PLAYBACK => "MEDIA_PLAYBACK",
            QUERY_A2DP_STATE => "QUERY_A2DP_STATE",
            SET_EQ_PRESET => "SET_EQ_PRESET",
            QUERY_FIRMWARE => "QUERY_FIRMWARE",
            QUERY_CLASSIC_MAC => "QUERY_CLASSIC_MAC",
            QUERY_NAME => "QUERY_NAME",
            SET_NAME => "SET_NAME",
            DISCONNECT_BT_AUDIO => "DISCONNECT_BT_AUDIO",
            POWER_OFF_DEVICE => "POWER_OFF_DEVICE",
            SET_TIMED_OFF => "SET_TIMED_OFF",
            CANCEL_TIMED_OFF => "CANCEL_TIMED_OFF",
            QUERY_TIMED_OFF => "QUERY_TIMED_OFF",
            QUERY_EQ_PRESET => "QUERY_EQ_PRESET",
            QUERY_CAPABILITIES => "QUERY_CAPABILITIES",
            _ => "UNKNOWN",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum InputSource {
    Bluetooth = 0x01,
    Usb = 0x02,
    Aux = 0x03,
}

impl InputSource {
    pub fn label(self) -> &'static str {
        match self {
            InputSource::Bluetooth => "bluetooth",
            InputSource::Usb => "usb",
            InputSource::Aux => "aux",
        }
    }

    pub fn from_u8(v: u8) -> Result<Self, ProtocolError> {
        match v {
            0x01 => Ok(Self::Bluetooth),
            0x02 => Ok(Self::Usb),
            0x03 => Ok(Self::Aux),
            _ => Err(ProtocolError::Invalid(format!(
                "Invalid M60 input byte: 0x{v:02X}"
            ))),
        }
    }

    pub fn from_str(value: &str) -> Result<Self, ProtocolError> {
        match value.trim().to_ascii_lowercase().as_str() {
            "bluetooth" | "bt" => Ok(Self::Bluetooth),
            "usb" | "usb-c" | "usbc" => Ok(Self::Usb),
            "aux" => Ok(Self::Aux),
            _ => Err(ProtocolError::Invalid(format!(
                "Unsupported input source: {value:?}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum M90InputSource {
    Bluetooth = 0x01,
    Usb = 0x02,
    Hdmi = 0x03,
    Optical = 0x04,
    Aux = 0x05,
}

impl M90InputSource {
    pub fn label(self) -> &'static str {
        match self {
            M90InputSource::Bluetooth => "bluetooth",
            M90InputSource::Usb => "usb",
            M90InputSource::Hdmi => "hdmi",
            M90InputSource::Optical => "optical",
            M90InputSource::Aux => "aux",
        }
    }

    pub fn from_u8(v: u8) -> Result<Self, ProtocolError> {
        match v {
            0x01 => Ok(Self::Bluetooth),
            0x02 => Ok(Self::Usb),
            0x03 => Ok(Self::Hdmi),
            0x04 => Ok(Self::Optical),
            0x05 => Ok(Self::Aux),
            _ => Err(ProtocolError::Invalid(format!(
                "Invalid M90 input byte: 0x{v:02X}"
            ))),
        }
    }

    pub fn from_str(value: &str) -> Result<Self, ProtocolError> {
        match value.trim().to_ascii_lowercase().as_str() {
            "bluetooth" | "bt" => Ok(Self::Bluetooth),
            "usb" | "usb-c" | "usbc" => Ok(Self::Usb),
            "hdmi" | "hdmi-arc" | "arc" => Ok(Self::Hdmi),
            "optical" | "opt" | "toslink" => Ok(Self::Optical),
            "aux" => Ok(Self::Aux),
            _ => Err(ProtocolError::Invalid(format!(
                "Unsupported M90 input source: {value:?}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum EqPreset {
    Music = 0x00,
    Monitor = 0x01,
    Game = 0x02,
    Movie = 0x03,
    Customized = 0x04,
}

impl EqPreset {
    pub fn label(self) -> &'static str {
        match self {
            Self::Music => "music",
            Self::Monitor => "monitor",
            Self::Game => "game",
            Self::Movie => "movie",
            Self::Customized => "customized",
        }
    }

    pub fn from_u8(v: u8) -> Result<Self, ProtocolError> {
        match v {
            0x00 => Ok(Self::Music),
            0x01 => Ok(Self::Monitor),
            0x02 => Ok(Self::Game),
            0x03 => Ok(Self::Movie),
            0x04 => Ok(Self::Customized),
            _ => Err(ProtocolError::Invalid(format!(
                "Invalid M60 EQ preset byte: 0x{v:02X}"
            ))),
        }
    }

    pub fn from_str(value: &str) -> Result<Self, ProtocolError> {
        match value.trim().to_ascii_lowercase().as_str() {
            "music" => Ok(Self::Music),
            "monitor" => Ok(Self::Monitor),
            "game" | "gaming" => Ok(Self::Game),
            "movie" => Ok(Self::Movie),
            "customized" | "custom" => Ok(Self::Customized),
            _ => Err(ProtocolError::Invalid(format!(
                "Unsupported EQ preset: {value:?}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum M90EqPreset {
    Classic = 0x00,
    Monitor = 0x01,
    Dynamic = 0x02,
    Custom = 0x03,
}

impl M90EqPreset {
    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Monitor => "monitor",
            Self::Dynamic => "dynamic",
            Self::Custom => "custom",
        }
    }

    pub fn from_u8(v: u8) -> Result<Self, ProtocolError> {
        match v {
            0x00 => Ok(Self::Classic),
            0x01 => Ok(Self::Monitor),
            0x02 => Ok(Self::Dynamic),
            0x03 => Ok(Self::Custom),
            _ => Err(ProtocolError::Invalid(format!(
                "Invalid M90 EQ preset byte: 0x{v:02X}"
            ))),
        }
    }

    pub fn from_str(value: &str) -> Result<Self, ProtocolError> {
        match value.trim().to_ascii_lowercase().as_str() {
            "classic" | "music" => Ok(Self::Classic),
            "monitor" => Ok(Self::Monitor),
            "dynamic" => Ok(Self::Dynamic),
            "custom" | "customized" => Ok(Self::Custom),
            _ => Err(ProtocolError::Invalid(format!(
                "Unsupported M90 EQ preset: {value:?}"
            ))),
        }
    }
}

/// MR3 sound modes: Music (green LED), Monitor (red LED), Custom (white LED).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Mr3EqPreset {
    Music = 0x00,
    Monitor = 0x01,
    Custom = 0x02,
}

impl Mr3EqPreset {
    pub fn label(self) -> &'static str {
        match self {
            Self::Music => "music",
            Self::Monitor => "monitor",
            Self::Custom => "custom",
        }
    }

    pub fn from_u8(v: u8) -> Result<Self, ProtocolError> {
        match v {
            0x00 => Ok(Self::Music),
            0x01 => Ok(Self::Monitor),
            0x02 => Ok(Self::Custom),
            _ => Err(ProtocolError::Invalid(format!(
                "Invalid MR3 EQ preset byte: 0x{v:02X}"
            ))),
        }
    }

    pub fn from_str(value: &str) -> Result<Self, ProtocolError> {
        match value.trim().to_ascii_lowercase().as_str() {
            "music" => Ok(Self::Music),
            "monitor" => Ok(Self::Monitor),
            "custom" | "customized" => Ok(Self::Custom),
            _ => Err(ProtocolError::Invalid(format!(
                "Unsupported MR3 EQ preset: {value:?}"
            ))),
        }
    }
}

/// MR3 room compensation ("Acoustic Tuning" in the ConneX app).
///
/// Six bytes following the mode byte in `0xD5` replies. Every `0xC4` mode write must echo
/// them: a bare mode byte zeroes them and makes the speaker buzz until power-cycled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mr3Calibration {
    pub group: u8,
    pub flag: u8,
    pub low_cutoff_hz: u8,
    pub slope_step: u8,
    pub acoustic_space_step: u8,
    pub desktop_control: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mr3CalibrationDto {
    pub low_cutoff_hz: u8,
    pub low_cutoff_min_hz: u8,
    pub low_cutoff_max_hz: u8,
    pub low_cutoff_step_hz: u8,
    pub slope_db: u8,
    pub acoustic_space_db: i32,
    pub desktop_control: bool,
}

impl Mr3Calibration {
    pub fn from_bytes(data: &[u8]) -> Result<Self, ProtocolError> {
        if data.len() != MR3_CALIBRATION_LEN {
            return Err(ProtocolError::Invalid(format!(
                "MR3 calibration must be {MR3_CALIBRATION_LEN} bytes, got {}",
                data.len()
            )));
        }
        Ok(Self {
            group: data[0],
            flag: data[1],
            low_cutoff_hz: data[2],
            slope_step: data[3],
            acoustic_space_step: data[4],
            desktop_control: data[5],
        })
    }

    pub fn to_bytes(self) -> [u8; MR3_CALIBRATION_LEN] {
        [
            self.group,
            self.flag,
            self.low_cutoff_hz.clamp(MR3_CUTOFF_MIN_HZ, MR3_CUTOFF_MAX_HZ),
            self.slope_step.min((MR3_SLOPES_DB.len() - 1) as u8),
            self.acoustic_space_step.min(MR3_ACOUSTIC_SPACE_MAX_DB as u8),
            self.desktop_control,
        ]
    }

    pub fn low_cutoff_step_hz(self) -> u8 {
        if self.group == 2 {
            10
        } else {
            5
        }
    }

    pub fn slope_db(self) -> u8 {
        MR3_SLOPES_DB[(self.slope_step as usize).min(MR3_SLOPES_DB.len() - 1)]
    }

    pub fn acoustic_space_db(self) -> i32 {
        -(self.acoustic_space_step.min(MR3_ACOUSTIC_SPACE_MAX_DB as u8) as i32)
    }

    pub fn updated(
        self,
        low_cutoff_hz: Option<i32>,
        slope_db: Option<i32>,
        acoustic_space_db: Option<i32>,
        desktop_control: Option<bool>,
        reset_low_cutoff: bool,
    ) -> Result<Self, ProtocolError> {
        let mut next = self;
        next.flag = if reset_low_cutoff { 1 } else { 0 };
        if let Some(hz) = low_cutoff_hz {
            let step = self.low_cutoff_step_hz() as i32;
            let min_hz = MR3_CUTOFF_MIN_HZ as i32;
            let max_hz = MR3_CUTOFF_MAX_HZ as i32;
            if hz < min_hz || hz > max_hz || (hz - min_hz) % step != 0 {
                return Err(ProtocolError::Invalid(format!(
                    "Low cutoff must be {min_hz}..{max_hz} Hz in {step} Hz steps"
                )));
            }
            next.low_cutoff_hz = hz as u8;
        }
        if let Some(slope) = slope_db {
            let Some(pos) = MR3_SLOPES_DB.iter().position(|&s| s as i32 == slope) else {
                return Err(ProtocolError::Invalid(format!(
                    "Slope must be one of {:?} dB/octave",
                    MR3_SLOPES_DB
                )));
            };
            next.slope_step = pos as u8;
        }
        if let Some(space) = acoustic_space_db {
            if space < -MR3_ACOUSTIC_SPACE_MAX_DB || space > 0 {
                return Err(ProtocolError::Invalid(format!(
                    "Acoustic space must be 0..-{MR3_ACOUSTIC_SPACE_MAX_DB} dB"
                )));
            }
            next.acoustic_space_step = (-space) as u8;
        }
        if let Some(dc) = desktop_control {
            next.desktop_control = if dc { 1 } else { 0 };
        }
        Ok(next)
    }

    pub fn to_dto(self) -> Mr3CalibrationDto {
        Mr3CalibrationDto {
            low_cutoff_hz: self.low_cutoff_hz,
            low_cutoff_min_hz: MR3_CUTOFF_MIN_HZ,
            low_cutoff_max_hz: MR3_CUTOFF_MAX_HZ,
            low_cutoff_step_hz: self.low_cutoff_step_hz(),
            slope_db: self.slope_db(),
            acoustic_space_db: self.acoustic_space_db(),
            desktop_control: self.desktop_control == 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum SubOutLevel {
    Low = 0x00,
    Medium = 0x01,
    High = 0x02,
}

impl SubOutLevel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }

    pub fn from_u8(v: u8) -> Result<Self, ProtocolError> {
        match v {
            0x00 => Ok(Self::Low),
            0x01 => Ok(Self::Medium),
            0x02 => Ok(Self::High),
            _ => Err(ProtocolError::Invalid(format!(
                "Invalid Sub Out byte: 0x{v:02X}"
            ))),
        }
    }

    pub fn from_str(value: &str) -> Result<Self, ProtocolError> {
        match value.trim().to_ascii_lowercase().as_str() {
            "low" => Ok(Self::Low),
            "medium" | "med" | "mid" => Ok(Self::Medium),
            "high" => Ok(Self::High),
            _ => Err(ProtocolError::Invalid(format!(
                "Unsupported Sub Out level: {value:?}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum LdacMode {
    Disabled = 0x00,
    Khz48 = 0x01,
    Khz96 = 0x02,
}

impl LdacMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Khz48 => "48khz",
            Self::Khz96 => "96khz",
        }
    }

    pub fn from_u8(v: u8) -> Result<Self, ProtocolError> {
        match v {
            0x00 => Ok(Self::Disabled),
            0x01 => Ok(Self::Khz48),
            0x02 => Ok(Self::Khz96),
            _ => Err(ProtocolError::Invalid(format!(
                "Invalid LDAC byte: 0x{v:02X}"
            ))),
        }
    }

    pub fn from_str(value: &str) -> Result<Self, ProtocolError> {
        match value.trim().to_ascii_lowercase().as_str() {
            "disabled" | "default" | "off" => Ok(Self::Disabled),
            "48khz" | "44.1/48" => Ok(Self::Khz48),
            "96khz" => Ok(Self::Khz96),
            _ => Err(ProtocolError::Invalid(format!(
                "Unsupported LDAC mode: {value:?}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum SmartLightTimer {
    Sec5 = 0x00,
    Sec10 = 0x01,
    Sec20 = 0x02,
    AlwaysOn = 0x03,
}

impl SmartLightTimer {
    pub fn label(self) -> &'static str {
        match self {
            Self::Sec5 => "5s",
            Self::Sec10 => "10s",
            Self::Sec20 => "20s",
            Self::AlwaysOn => "always_on",
        }
    }

    pub fn from_u8(v: u8) -> Result<Self, ProtocolError> {
        match v {
            0x00 => Ok(Self::Sec5),
            0x01 => Ok(Self::Sec10),
            0x02 => Ok(Self::Sec20),
            0x03 => Ok(Self::AlwaysOn),
            _ => Err(ProtocolError::Invalid(format!(
                "Invalid smart light timer: 0x{v:02X}"
            ))),
        }
    }

    pub fn from_str(value: &str) -> Result<Self, ProtocolError> {
        match value.trim().to_ascii_lowercase().as_str() {
            "5s" | "5" => Ok(Self::Sec5),
            "10s" | "10" => Ok(Self::Sec10),
            "20s" | "20" => Ok(Self::Sec20),
            "always_on" | "always" | "on" => Ok(Self::AlwaysOn),
            _ => Err(ProtocolError::Invalid(format!(
                "Unsupported smart light timer: {value:?}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum SmartLightSensitivity {
    High = 0x00,
    General = 0x01,
    Low = 0x02,
}

impl SmartLightSensitivity {
    pub fn label(self) -> &'static str {
        match self {
            Self::High => "high",
            Self::General => "general",
            Self::Low => "low",
        }
    }

    pub fn from_u8(v: u8) -> Result<Self, ProtocolError> {
        match v {
            0x00 => Ok(Self::High),
            0x01 => Ok(Self::General),
            0x02 => Ok(Self::Low),
            _ => Err(ProtocolError::Invalid(format!(
                "Invalid smart light sensitivity: 0x{v:02X}"
            ))),
        }
    }

    pub fn from_str(value: &str) -> Result<Self, ProtocolError> {
        match value.trim().to_ascii_lowercase().as_str() {
            "high" => Ok(Self::High),
            "general" | "medium" => Ok(Self::General),
            "low" => Ok(Self::Low),
            _ => Err(ProtocolError::Invalid(format!(
                "Unsupported smart light sensitivity: {value:?}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum PlaybackAction {
    Play = 0x00,
    Pause = 0x01,
    Next = 0x04,
    Previous = 0x05,
}

impl PlaybackAction {
    pub fn from_str(value: &str) -> Result<Self, ProtocolError> {
        match value.trim().to_ascii_lowercase().as_str() {
            "play" => Ok(Self::Play),
            "pause" => Ok(Self::Pause),
            "next" => Ok(Self::Next),
            "previous" | "prev" => Ok(Self::Previous),
            _ => Err(ProtocolError::Invalid(format!(
                "Unsupported playback action: {value:?}"
            ))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub direction: u8,
    pub magic: u8,
    pub opcode: u8,
    pub payload: Vec<u8>,
    pub raw: Vec<u8>,
}

impl Frame {
    pub fn hex_str(&self) -> String {
        to_hex_upper(&self.raw)
    }
}

pub fn to_hex_upper(data: &[u8]) -> String {
    data.iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EqBand {
    pub index: u8,
    pub freq: u16,
    pub gain_code: u8,
    pub gain_db: f64,
    pub q_raw: u8,
    pub filter_raw: u8,
}

impl EqBand {
    pub fn new(index: u8, freq: u16, gain_code: u8, q_raw: u8, filter_raw: u8) -> Self {
        Self {
            index,
            freq,
            gain_code,
            gain_db: gain_code_to_db(gain_code),
            q_raw,
            filter_raw,
        }
    }

    pub fn from_db(
        index: u8,
        freq: u16,
        gain_db: f64,
        q_raw: u8,
        filter_raw: u8,
    ) -> Self {
        let code = db_to_gain_code(gain_db);
        Self {
            index,
            freq,
            gain_code: code,
            gain_db: gain_code_to_db(code),
            q_raw,
            filter_raw,
        }
    }

    pub fn to_m60_bytes(&self) -> Result<[u8; 6], ProtocolError> {
        if self.index > 5 {
            return Err(ProtocolError::Invalid(format!(
                "M60 band index must be 0..5, got {}",
                self.index
            )));
        }
        let gain_code = self.gain_code.clamp(MIN_EQ_GAIN_CODE, MAX_EQ_GAIN_CODE);
        Ok([
            self.index,
            self.filter_raw,
            (self.freq >> 8) as u8,
            (self.freq & 0xFF) as u8,
            gain_code,
            self.q_raw,
        ])
    }

    pub fn to_m90_bytes(&self) -> Result<[u8; 4], ProtocolError> {
        if self.index > 8 {
            return Err(ProtocolError::Invalid(format!(
                "M90 band index must be 0..8, got {}",
                self.index
            )));
        }
        let gain_code = self.gain_code.clamp(MIN_EQ_GAIN_CODE, MAX_EQ_GAIN_CODE);
        Ok([
            self.index,
            (self.freq >> 8) as u8,
            (self.freq & 0xFF) as u8,
            gain_code,
        ])
    }

    /// MR3 write record: [flag=0, band index, freq hi, freq lo, gain code].
    pub fn to_mr3_bytes(&self) -> Result<[u8; 5], ProtocolError> {
        if self.index > 8 {
            return Err(ProtocolError::Invalid(format!(
                "MR3 band index must be 0..8, got {}",
                self.index
            )));
        }
        let gain_code = self.gain_code.clamp(MIN_EQ_GAIN_CODE, MAX_EQ_GAIN_CODE);
        Ok([
            0x00,
            self.index,
            (self.freq >> 8) as u8,
            (self.freq & 0xFF) as u8,
            gain_code,
        ])
    }

    pub fn from_m60_bytes(data: &[u8]) -> Result<Self, ProtocolError> {
        if data.len() != 6 {
            return Err(ProtocolError::Invalid(format!(
                "Expected 6-byte M60 EQ record, got {}",
                data.len()
            )));
        }
        Ok(Self::new(
            data[0],
            u16::from_be_bytes([data[2], data[3]]),
            data[4],
            data[5],
            data[1],
        ))
    }

    pub fn from_m90_bytes(data: &[u8]) -> Result<Self, ProtocolError> {
        if data.len() != 4 {
            return Err(ProtocolError::Invalid(format!(
                "Expected 4-byte M90 EQ record, got {}",
                data.len()
            )));
        }
        Ok(Self::new(
            data[0],
            u16::from_be_bytes([data[1], data[2]]),
            data[3],
            DEFAULT_Q_RAW,
            0x00,
        ))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomEqState {
    #[serde(rename = "format")]
    pub format_byte: u8,
    pub bands: Vec<EqBand>,
    pub timestamp: Option<u32>,
    pub name: String,
}

impl Default for CustomEqState {
    fn default() -> Self {
        Self {
            format_byte: 0x03,
            bands: default_custom_eq_bands(SpeakerModel::M60),
            timestamp: None,
            name: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capabilities {
    pub raw_hex: String,
    pub eq_profile: Option<u8>,
    pub ldac_flag: Option<u8>,
    pub length: usize,
    #[serde(default)]
    pub a2dp_disconnect: bool,
    #[serde(default)]
    pub timed_power_off: bool,
    #[serde(default)]
    pub power_off: bool,
    #[serde(default)]
    pub multipoint: bool,
    #[serde(default)]
    pub smart_light: bool,
    #[serde(default)]
    pub pairing_record: bool,
    #[serde(default)]
    pub power_saving: bool,
    #[serde(default)]
    pub channel_setting: bool,
    #[serde(default)]
    pub power_on_volume_memory: bool,
    #[serde(default)]
    pub sub_out: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedBtDevice {
    pub name: String,
    pub mac: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingRecord {
    pub max_connections: u8,
    pub connected_count: u8,
    pub devices: Vec<PairedBtDevice>,
}

pub fn default_custom_eq_bands(model: SpeakerModel) -> Vec<EqBand> {
    let freqs: &[u16] = if model.uses_nine_band_eq() {
        &M90_DEFAULT_BAND_FREQS
    } else {
        &DEFAULT_BAND_FREQS
    };
    freqs
        .iter()
        .enumerate()
        .map(|(i, &freq)| EqBand::new(i as u8, freq, ZERO_EQ_GAIN_CODE, DEFAULT_Q_RAW, 0x00))
        .collect()
}

pub fn gain_code_to_db(code: u8) -> f64 {
    let raw = (code as i32 - ZERO_EQ_GAIN_CODE as i32) as f64 * 0.5;
    (raw * 10.0).round() / 10.0
}

pub fn db_to_gain_code(db: f64) -> u8 {
    let code = (db * 2.0).round() as i32 + ZERO_EQ_GAIN_CODE as i32;
    code.clamp(MIN_EQ_GAIN_CODE as i32, MAX_EQ_GAIN_CODE as i32) as u8
}

pub fn compute_checksum(data: &[u8]) -> u8 {
    data.iter().fold(0u8, |acc, &b| acc.wrapping_add(b))
}

fn is_valid_header(b: u8) -> bool {
    matches!(
        b,
        HEADER_HOST_REQUEST | HEADER_SPEAKER_REPLY | HEADER_SETTER_ALT_ACK
    )
}

fn is_valid_magic(b: u8) -> bool {
    matches!(b, HEADER_MAGIC | HEADER_MAGIC_ED)
}

pub fn extract_xor_key_from_mfr_data(data: &[u8]) -> Option<u8> {
    if data.len() >= 2 && data[data.len() - 1] == ADV_ENCRYPTION_XOR {
        Some(PAYLOAD_XOR_KEY)
    } else {
        None
    }
}

pub fn build_frame(opcode: u8, payload: &[u8], direction: u8, magic: u8) -> Result<Vec<u8>, ProtocolError> {
    build_frame_with_xor(opcode, payload, direction, magic, None)
}

pub fn build_frame_with_xor(
    opcode: u8,
    payload: &[u8],
    direction: u8,
    magic: u8,
    xor_key: Option<u8>,
) -> Result<Vec<u8>, ProtocolError> {
    if !is_valid_header(direction) {
        return Err(ProtocolError::Invalid(format!(
            "Invalid frame header byte: 0x{direction:02X}"
        )));
    }
    if !is_valid_magic(magic) {
        return Err(ProtocolError::Invalid(format!(
            "Invalid frame magic byte: 0x{magic:02X}"
        )));
    }
    let len = payload.len();
    let mut out = Vec::with_capacity(6 + len);
    out.push(direction);
    out.push(magic);
    out.push(opcode);
    out.push(((len >> 8) & 0xFF) as u8);
    out.push((len & 0xFF) as u8);
    if let Some(key) = xor_key {
        out.extend(payload.iter().map(|b| b ^ key));
    } else {
        out.extend_from_slice(payload);
    }
    let cs = compute_checksum(&out);
    out.push(cs);
    Ok(out)
}

pub fn parse_frame(raw: &[u8]) -> Result<Frame, ProtocolError> {
    parse_frame_with_xor(raw, None)
}

pub fn parse_frame_with_xor(raw: &[u8], xor_key: Option<u8>) -> Result<Frame, ProtocolError> {
    if raw.len() < 6 {
        return Err(ProtocolError::Invalid(format!(
            "Frame too short ({} bytes)",
            raw.len()
        )));
    }
    let direction = raw[0];
    let magic = raw[1];
    let opcode = raw[2];
    if !is_valid_header(direction) || !is_valid_magic(magic) {
        return Err(ProtocolError::Invalid(format!(
            "Invalid header: {}",
            to_hex_upper(&raw[..2])
        )));
    }
    let payload_len = u16::from_be_bytes([raw[3], raw[4]]) as usize;
    let expected_len = 5 + payload_len + 1;
    if raw.len() != expected_len {
        return Err(ProtocolError::Invalid(format!(
            "Length mismatch: expected {expected_len} bytes, got {}",
            raw.len()
        )));
    }
    let expected_cs = compute_checksum(&raw[..raw.len() - 1]);
    let actual_cs = raw[raw.len() - 1];
    if actual_cs != expected_cs {
        return Err(ProtocolError::Invalid(format!(
            "Checksum mismatch: expected 0x{expected_cs:02X}, got 0x{actual_cs:02X}"
        )));
    }
    let wire_payload = &raw[5..raw.len() - 1];
    let payload = if let Some(key) = xor_key {
        wire_payload.iter().map(|b| b ^ key).collect()
    } else {
        wire_payload.to_vec()
    };
    Ok(Frame {
        direction,
        magic,
        opcode,
        payload,
        raw: raw.to_vec(),
    })
}

pub struct FrameReassembler {
    buf: Vec<u8>,
    allow_requests: bool,
    xor_key: Option<u8>,
}

impl FrameReassembler {
    pub fn new(allow_requests: bool) -> Self {
        Self {
            buf: Vec::new(),
            allow_requests,
            xor_key: None,
        }
    }

    pub fn set_xor_key(&mut self, xor_key: Option<u8>) {
        self.xor_key = xor_key;
    }

    pub fn clear(&mut self) {
        self.buf.clear();
    }

    fn header_allowed(&self, b: u8) -> bool {
        b == HEADER_SPEAKER_REPLY
            || b == HEADER_SETTER_ALT_ACK
            || (self.allow_requests && b == HEADER_HOST_REQUEST)
    }

    fn find_header_index(&self) -> Option<usize> {
        for i in 0..self.buf.len().saturating_sub(1) {
            if self.header_allowed(self.buf[i]) && is_valid_magic(self.buf[i + 1]) {
                return Some(i);
            }
        }
        None
    }

    pub fn feed(&mut self, chunk: &[u8]) -> Vec<Frame> {
        if !chunk.is_empty() {
            self.buf.extend_from_slice(chunk);
        }
        let mut frames = Vec::new();
        while self.buf.len() >= 2 {
            let Some(idx) = self.find_header_index() else {
                if let Some(&last) = self.buf.last() {
                    if self.header_allowed(last) {
                        self.buf = vec![last];
                    } else {
                        self.buf.clear();
                    }
                }
                break;
            };
            if idx > 0 {
                self.buf.drain(..idx);
            }
            if self.buf.len() < 6 {
                break;
            }
            let payload_len = u16::from_be_bytes([self.buf[3], self.buf[4]]) as usize;
            let total_len = 5 + payload_len + 1;
            if total_len > 1024 {
                self.buf.remove(0);
                continue;
            }
            if self.buf.len() < total_len {
                break;
            }
            let candidate = &self.buf[..total_len];
            match parse_frame_with_xor(candidate, self.xor_key) {
                Ok(frame) => {
                    self.buf.drain(..total_len);
                    frames.push(frame);
                }
                Err(_) => {
                    self.buf.remove(0);
                }
            }
        }
        frames
    }
}

// ---------------------------------------------------------------------------
// Command Builders
// ---------------------------------------------------------------------------

pub fn cmd_query(op: u8) -> Vec<u8> {
    build_frame(op, &[], HEADER_HOST_REQUEST, HEADER_MAGIC).unwrap()
}

pub fn cmd_query_capabilities() -> Vec<u8> {
    cmd_query(opcode::QUERY_CAPABILITIES)
}
pub fn cmd_query_name() -> Vec<u8> {
    cmd_query(opcode::QUERY_NAME)
}
pub fn cmd_set_name(name: &str) -> Result<Vec<u8>, ProtocolError> {
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes.len() > MAX_DEVICE_NAME_BYTES {
        return Err(ProtocolError::Invalid(format!(
            "Device name must be 1..{MAX_DEVICE_NAME_BYTES} UTF-8 bytes, got {}",
            bytes.len()
        )));
    }
    build_frame(opcode::SET_NAME, bytes, HEADER_HOST_REQUEST, HEADER_MAGIC)
}
pub fn cmd_query_firmware() -> Vec<u8> {
    cmd_query(opcode::QUERY_FIRMWARE)
}
pub fn cmd_query_classic_mac() -> Vec<u8> {
    cmd_query(opcode::QUERY_CLASSIC_MAC)
}
pub fn cmd_query_input() -> Vec<u8> {
    cmd_query(opcode::QUERY_INPUT)
}
pub fn cmd_set_input_code(code: u8, model: SpeakerModel) -> Vec<u8> {
    build_frame(
        opcode::SET_INPUT,
        &[model.input_group(), code],
        HEADER_HOST_REQUEST,
        HEADER_MAGIC,
    )
    .unwrap()
}
pub fn cmd_query_volume() -> Vec<u8> {
    cmd_query(opcode::QUERY_VOLUME)
}
pub fn cmd_set_volume(level: u8, max_volume: u8) -> Result<Vec<u8>, ProtocolError> {
    if level > max_volume {
        return Err(ProtocolError::Invalid(format!(
            "Volume must be 0..{max_volume}, got {level}"
        )));
    }
    build_frame(opcode::SET_VOLUME, &[level], HEADER_HOST_REQUEST, HEADER_MAGIC)
}
pub fn cmd_playback(action: PlaybackAction) -> Vec<u8> {
    build_frame(
        opcode::MEDIA_PLAYBACK,
        &[action as u8],
        HEADER_HOST_REQUEST,
        HEADER_MAGIC,
    )
    .unwrap()
}
pub fn cmd_query_eq_preset() -> Vec<u8> {
    cmd_query(opcode::QUERY_EQ_PRESET)
}
pub fn cmd_set_eq_preset_code(code: u8) -> Vec<u8> {
    build_frame(opcode::SET_EQ_PRESET, &[code], HEADER_HOST_REQUEST, HEADER_MAGIC).unwrap()
}
/// Build an MR3 `0xC4` EQ mode write carrying all 6 Acoustic Tuning calibration bytes.
pub fn cmd_set_mr3_eq_preset(
    preset: Mr3EqPreset,
    calibration: &[u8],
) -> Result<Vec<u8>, ProtocolError> {
    if calibration.len() != MR3_CALIBRATION_LEN {
        return Err(ProtocolError::Invalid(format!(
            "MR3 EQ mode writes need {MR3_CALIBRATION_LEN} calibration bytes, got {}",
            calibration.len()
        )));
    }
    let mut payload = Vec::with_capacity(1 + MR3_CALIBRATION_LEN);
    payload.push(preset as u8);
    payload.extend_from_slice(calibration);
    build_frame(opcode::SET_EQ_PRESET, &payload, HEADER_HOST_REQUEST, HEADER_MAGIC)
}
pub fn cmd_query_custom_eq() -> Vec<u8> {
    cmd_query(opcode::QUERY_CUSTOM_EQ)
}
pub fn cmd_set_custom_eq_band(band: &EqBand, model: SpeakerModel) -> Result<Vec<u8>, ProtocolError> {
    match model {
        SpeakerModel::M60 => {
            let b = band.to_m60_bytes()?;
            build_frame(opcode::SET_CUSTOM_EQ_BAND, &b, HEADER_HOST_REQUEST, HEADER_MAGIC)
        }
        SpeakerModel::M90 => {
            let b = band.to_m90_bytes()?;
            build_frame(opcode::SET_CUSTOM_EQ_BAND, &b, HEADER_HOST_REQUEST, HEADER_MAGIC)
        }
        SpeakerModel::Mr3 => {
            let b = band.to_mr3_bytes()?;
            build_frame(opcode::SET_CUSTOM_EQ_BAND, &b, HEADER_HOST_REQUEST, HEADER_MAGIC)
        }
    }
}
pub fn cmd_set_custom_eq_meta(name: &str, timestamp: u32) -> Vec<u8> {
    let mut payload = Vec::with_capacity(4 + name.len());
    payload.extend_from_slice(&timestamp.to_le_bytes());
    payload.extend_from_slice(name.as_bytes());
    build_frame(
        opcode::SET_CUSTOM_EQ_META,
        &payload,
        HEADER_HOST_REQUEST,
        HEADER_MAGIC,
    )
    .unwrap()
}
pub fn cmd_query_ldac() -> Vec<u8> {
    cmd_query(opcode::QUERY_LDAC)
}
pub fn cmd_set_ldac(mode: LdacMode) -> Vec<u8> {
    build_frame(opcode::SET_LDAC, &[mode as u8], HEADER_HOST_REQUEST, HEADER_MAGIC).unwrap()
}
pub fn cmd_query_prompt_tone() -> Vec<u8> {
    cmd_query(opcode::QUERY_PROMPT_TONE)
}
pub fn cmd_set_prompt_tone(enabled: bool) -> Vec<u8> {
    build_frame(
        opcode::SET_PROMPT_TONE,
        &[0x02, 0x01, if enabled { 0x01 } else { 0x00 }],
        HEADER_HOST_REQUEST,
        HEADER_MAGIC,
    )
    .unwrap()
}
pub fn cmd_query_smart_light() -> Vec<u8> {
    cmd_query(opcode::QUERY_SMART_LIGHT)
}
pub fn cmd_set_smart_light(timer: SmartLightTimer, sens: SmartLightSensitivity) -> Vec<u8> {
    build_frame(
        opcode::SET_SMART_LIGHT,
        &[0x03, timer as u8, sens as u8],
        HEADER_HOST_REQUEST,
        HEADER_MAGIC,
    )
    .unwrap()
}
pub fn cmd_query_a2dp_state() -> Vec<u8> {
    cmd_query(opcode::QUERY_A2DP_STATE)
}
pub fn cmd_query_audio_decoding() -> Vec<u8> {
    cmd_query(opcode::QUERY_AUDIO_DECODING)
}
pub fn cmd_disconnect_bt_audio() -> Vec<u8> {
    cmd_query(opcode::DISCONNECT_BT_AUDIO)
}
pub fn cmd_query_codec_m90() -> Vec<u8> {
    cmd_query(opcode::QUERY_CODEC_M90)
}
pub fn cmd_set_codec_m90(mode: LdacMode, lhdc: u8) -> Vec<u8> {
    build_frame(
        opcode::SET_CODEC_M90,
        &[0x0E, mode as u8, lhdc],
        HEADER_HOST_REQUEST,
        HEADER_MAGIC,
    )
    .unwrap()
}
pub fn cmd_query_sub_out() -> Vec<u8> {
    build_frame(opcode::QUERY_SUB_OUT, &[], HEADER_HOST_REQUEST, HEADER_MAGIC_ED).unwrap()
}
pub fn cmd_set_sub_out(level: SubOutLevel) -> Vec<u8> {
    build_frame(
        opcode::SET_SUB_OUT,
        &[0x00, level as u8],
        HEADER_HOST_REQUEST,
        HEADER_MAGIC_ED,
    )
    .unwrap()
}
pub fn cmd_query_multipoint() -> Vec<u8> {
    cmd_query(opcode::QUERY_MULTIPOINT)
}
pub fn cmd_set_multipoint(enabled: bool) -> Vec<u8> {
    build_frame(
        opcode::SET_MULTIPOINT,
        &[0x00, if enabled { 0x01 } else { 0x00 }],
        HEADER_HOST_REQUEST,
        HEADER_MAGIC,
    )
    .unwrap()
}
pub fn cmd_query_power_save() -> Vec<u8> {
    cmd_query(opcode::QUERY_POWER_SAVE)
}
pub fn cmd_set_power_save(enabled: bool) -> Vec<u8> {
    build_frame(
        opcode::SET_POWER_SAVE,
        &[if enabled { 0x01 } else { 0x00 }],
        HEADER_HOST_REQUEST,
        HEADER_MAGIC,
    )
    .unwrap()
}
pub fn cmd_query_timed_off() -> Vec<u8> {
    cmd_query(opcode::QUERY_TIMED_OFF)
}
pub fn cmd_set_timed_off(minutes: u16) -> Vec<u8> {
    if minutes == 0 {
        return cmd_cancel_timed_off();
    }
    build_frame(
        opcode::SET_TIMED_OFF,
        &minutes.to_be_bytes(),
        HEADER_HOST_REQUEST,
        HEADER_MAGIC,
    )
    .unwrap()
}
pub fn cmd_cancel_timed_off() -> Vec<u8> {
    cmd_query(opcode::CANCEL_TIMED_OFF)
}
pub fn cmd_power_off_device() -> Vec<u8> {
    cmd_query(opcode::POWER_OFF_DEVICE)
}
pub fn cmd_query_channel() -> Vec<u8> {
    cmd_query(opcode::QUERY_CHANNEL)
}
pub fn cmd_set_channel(side: &str) -> Result<Vec<u8>, ProtocolError> {
    let code = match side.trim().to_ascii_lowercase().as_str() {
        "right" => 0x01,
        "left" => 0x02,
        _ => {
            return Err(ProtocolError::Invalid(format!(
                "Invalid channel master side {side:?} (expected 'right' or 'left')"
            )))
        }
    };
    build_frame(
        opcode::SET_CHANNEL,
        &[CHANNEL_GROUP_MASTER, code],
        HEADER_HOST_REQUEST,
        HEADER_MAGIC,
    )
}
pub fn cmd_query_power_on_volume() -> Vec<u8> {
    cmd_query(opcode::QUERY_POWER_ON_VOLUME)
}
pub fn cmd_set_power_on_volume(mode: &str) -> Result<Vec<u8>, ProtocolError> {
    let code = match mode.trim().to_ascii_lowercase().as_str() {
        "range" => 0x00,
        "restore" => 0x01,
        _ => {
            return Err(ProtocolError::Invalid(format!(
                "Invalid power-on volume mode {mode:?} (expected 'range' or 'restore')"
            )))
        }
    };
    build_frame(
        opcode::SET_POWER_ON_VOLUME,
        &[POWER_ON_VOLUME_GROUP, code],
        HEADER_HOST_REQUEST,
        HEADER_MAGIC,
    )
}
pub fn parse_mac_bytes(mac: &str) -> Result<[u8; 6], ProtocolError> {
    let cleaned: String = mac
        .chars()
        .filter(|c| *c != ':' && *c != '-' && !c.is_whitespace())
        .collect();
    if cleaned.len() != 12 {
        return Err(ProtocolError::Invalid(format!(
            "Invalid MAC address {mac:?} (expected 6 hex bytes)"
        )));
    }
    let mut out = [0u8; 6];
    for i in 0..6 {
        let byte_str = &cleaned[i * 2..i * 2 + 2];
        out[i] = u8::from_str_radix(byte_str, 16)
            .map_err(|_| ProtocolError::Invalid(format!("Invalid hex byte in MAC {mac:?}")))?;
    }
    Ok(out)
}
pub fn cmd_query_pairing_record() -> Vec<u8> {
    cmd_query(opcode::QUERY_PAIRING_RECORD)
}
pub fn cmd_connect_paired_device(mac: &str) -> Result<Vec<u8>, ProtocolError> {
    let bytes = parse_mac_bytes(mac)?;
    build_frame(
        opcode::CONNECT_PAIRED_DEVICE,
        &bytes,
        HEADER_HOST_REQUEST,
        HEADER_MAGIC,
    )
}
pub fn cmd_disconnect_paired_device(mac: &str) -> Result<Vec<u8>, ProtocolError> {
    let bytes = parse_mac_bytes(mac)?;
    build_frame(
        opcode::DISCONNECT_PAIRED_DEVICE,
        &bytes,
        HEADER_HOST_REQUEST,
        HEADER_MAGIC,
    )
}
pub fn cmd_forget_paired_device(mac: &str) -> Result<Vec<u8>, ProtocolError> {
    let bytes = parse_mac_bytes(mac)?;
    build_frame(
        opcode::FORGET_PAIRED_DEVICE,
        &bytes,
        HEADER_HOST_REQUEST,
        HEADER_MAGIC,
    )
}

// ---------------------------------------------------------------------------
// Decoders
// ---------------------------------------------------------------------------

pub fn decode_name(payload: &[u8]) -> String {
    String::from_utf8_lossy(payload)
        .trim_end_matches('\0')
        .to_string()
}

pub fn decode_firmware(payload: &[u8]) -> String {
    if payload.len() < 3 {
        return payload
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<Vec<_>>()
            .join(".");
    }
    format!("{}.{}.{}", payload[0], payload[1], payload[2])
}

pub fn decode_classic_mac(payload: &[u8]) -> String {
    payload
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

pub fn decode_capabilities(payload: &[u8]) -> Capabilities {
    let byte = |idx: usize| -> u8 { payload.get(idx).copied().unwrap_or(0) };
    let bit = |idx: usize, b: u8| -> bool { ((byte(idx) >> b) & 1) == 1 };
    Capabilities {
        raw_hex: to_hex_upper(payload),
        eq_profile: payload.get(13).copied(),
        ldac_flag: payload.get(18).copied(),
        length: payload.len(),
        a2dp_disconnect: byte(6) == 1,
        timed_power_off: byte(9) > 0,
        power_off: byte(10) == 1,
        multipoint: bit(20, 7),
        smart_light: bit(21, 4),
        pairing_record: bit(22, 6),
        power_saving: bit(23, 0),
        channel_setting: bit(23, 7),
        power_on_volume_memory: bit(26, 5),
        sub_out: bit(28, 4),
    }
}

pub fn decode_input_label(payload: &[u8], model: SpeakerModel) -> Result<&'static str, ProtocolError> {
    if payload.len() >= 2 && payload[0] == M90_INPUT_GROUP {
        return Ok(M90InputSource::from_u8(payload[1])?.label());
    }
    if payload.len() >= 2 && (payload[0] == M60_INPUT_GROUP || payload[0] == MR3_INPUT_GROUP) {
        return Ok(InputSource::from_u8(payload[1])?.label());
    }
    if payload.len() == 1 {
        return match model {
            SpeakerModel::M90 => Ok(M90InputSource::from_u8(payload[0])?.label()),
            SpeakerModel::M60 | SpeakerModel::Mr3 => Ok(InputSource::from_u8(payload[0])?.label()),
        };
    }
    Err(ProtocolError::Invalid(format!(
        "Unexpected input payload: {}",
        to_hex_upper(payload)
    )))
}

pub fn decode_volume(payload: &[u8]) -> Result<(u8, u8), ProtocolError> {
    if payload.len() < 2 {
        return Err(ProtocolError::Invalid(format!(
            "Expected 2-byte volume payload, got {}",
            to_hex_upper(payload)
        )));
    }
    Ok((payload[0], payload[1]))
}

pub fn decode_eq_preset_label(payload: &[u8], model: SpeakerModel) -> Result<&'static str, ProtocolError> {
    if payload.is_empty() {
        return Err(ProtocolError::Invalid("Empty EQ preset payload".into()));
    }
    match model {
        SpeakerModel::M90 => Ok(M90EqPreset::from_u8(payload[0])?.label()),
        SpeakerModel::M60 => Ok(EqPreset::from_u8(payload[0])?.label()),
        SpeakerModel::Mr3 => Ok(Mr3EqPreset::from_u8(payload[0])?.label()),
    }
}

pub fn decode_custom_eq(payload: &[u8]) -> Result<CustomEqState, ProtocolError> {
    if payload.len() < 2 {
        return Err(ProtocolError::Invalid(format!(
            "Custom EQ payload too short: {} bytes",
            payload.len()
        )));
    }
    let fmt = payload[0];
    let band_count = payload[1] as usize;
    if fmt == MR3_CUSTOM_EQ_FORMAT && payload.len() >= 3 + band_count * 4 {
        // MR3: [format=0x0C, count, flag] + count x [index, freq hi, freq lo, gain code]
        let mut bands = Vec::with_capacity(band_count);
        for i in 0..band_count {
            let off = 3 + i * 4;
            bands.push(EqBand::from_m90_bytes(&payload[off..off + 4])?);
        }
        return Ok(CustomEqState {
            format_byte: fmt,
            bands,
            timestamp: None,
            name: String::new(),
        });
    }
    let is_m90 = fmt == 0x10
        || (band_count == 9
            && payload.len() >= 2 + band_count * 4
            && payload.len() < 2 + band_count * 6);
    let record_size = if is_m90 { 4 } else { 6 };
    let bands_end = 2 + band_count * record_size;
    if payload.len() < bands_end {
        return Err(ProtocolError::Invalid(format!(
            "Truncated custom EQ bands: expected {bands_end} bytes, got {}",
            payload.len()
        )));
    }
    let mut bands = Vec::with_capacity(band_count);
    for i in 0..band_count {
        let off = 2 + i * record_size;
        let chunk = &payload[off..off + record_size];
        bands.push(if is_m90 {
            EqBand::from_m90_bytes(chunk)?
        } else {
            EqBand::from_m60_bytes(chunk)?
        });
    }
    let mut timestamp = None;
    let mut name = String::new();
    let tail = &payload[bands_end..];
    if tail.len() >= 4 {
        timestamp = Some(u32::from_le_bytes([tail[0], tail[1], tail[2], tail[3]]));
        if tail.len() > 4 {
            name = String::from_utf8_lossy(&tail[4..])
                .trim_end_matches('\0')
                .to_string();
        }
    }
    Ok(CustomEqState {
        format_byte: fmt,
        bands,
        timestamp,
        name,
    })
}

pub fn decode_ldac(payload: &[u8]) -> Result<LdacMode, ProtocolError> {
    let &b = payload
        .first()
        .ok_or_else(|| ProtocolError::Invalid("Empty LDAC payload".into()))?;
    LdacMode::from_u8(b)
}

pub fn decode_codec_m90(payload: &[u8]) -> Result<LdacMode, ProtocolError> {
    if payload.len() >= 2 && payload[0] == 0x0E {
        return LdacMode::from_u8(payload[1]);
    }
    if payload.len() == 1 {
        return LdacMode::from_u8(payload[0]);
    }
    Err(ProtocolError::Invalid(format!(
        "Unexpected M90 codec payload: {}",
        to_hex_upper(payload)
    )))
}

pub fn decode_prompt_tone(payload: &[u8]) -> Result<bool, ProtocolError> {
    if payload.len() >= 2 {
        return Ok(payload[1] != 0);
    }
    if payload.len() == 1 {
        return Ok(payload[0] != 0);
    }
    Err(ProtocolError::Invalid("Empty prompt tone payload".into()))
}

pub fn decode_smart_light(payload: &[u8]) -> Result<(SmartLightTimer, SmartLightSensitivity), ProtocolError> {
    if payload.len() < 3 {
        return Err(ProtocolError::Invalid(format!(
            "Expected 3-byte smart light payload, got {}",
            to_hex_upper(payload)
        )));
    }
    Ok((
        SmartLightTimer::from_u8(payload[1])?,
        SmartLightSensitivity::from_u8(payload[2])?,
    ))
}

pub fn decode_sub_out(payload: &[u8]) -> Result<SubOutLevel, ProtocolError> {
    if payload.len() >= 2 {
        return SubOutLevel::from_u8(payload[1]);
    }
    if payload.len() == 1 {
        return SubOutLevel::from_u8(payload[0]);
    }
    Err(ProtocolError::Invalid("Empty Sub Out payload".into()))
}

pub fn decode_multipoint(payload: &[u8]) -> Result<bool, ProtocolError> {
    if payload.len() >= 2 {
        return Ok(payload[1] != 0);
    }
    if payload.len() == 1 {
        return Ok(payload[0] != 0);
    }
    Err(ProtocolError::Invalid("Empty multipoint payload".into()))
}

pub fn decode_power_save(payload: &[u8]) -> Result<bool, ProtocolError> {
    if payload.len() >= 2 {
        return Ok(payload[1] != 0);
    }
    if payload.len() == 1 {
        return Ok(payload[0] != 0);
    }
    Err(ProtocolError::Invalid("Empty power save payload".into()))
}

pub fn decode_timed_off(payload: &[u8]) -> Result<u16, ProtocolError> {
    if payload.len() < 2 {
        return Err(ProtocolError::Invalid(format!(
            "Expected 2-byte timed-off payload, got {}",
            to_hex_upper(payload)
        )));
    }
    Ok(u16::from_be_bytes([payload[0], payload[1]]))
}

pub fn decode_a2dp_state(payload: &[u8]) -> Result<(u8, String), ProtocolError> {
    let &code = payload
        .first()
        .ok_or_else(|| ProtocolError::Invalid("Empty A2DP state payload".into()))?;
    let label = match code {
        0x03 => "closed".to_string(),
        0x0D => "streaming".to_string(),
        _ => format!("unknown (0x{code:02X})"),
    };
    Ok((code, label))
}

pub fn decode_audio_decoding(payload: &[u8]) -> Result<(u8, String), ProtocolError> {
    let &code = payload
        .first()
        .ok_or_else(|| ProtocolError::Invalid("Empty audio decoding payload".into()))?;
    let label = match code {
        0x00 => "Standard / 48 kHz".to_string(),
        0x04 => "Wireless Hi-Res (LDAC)".to_string(),
        0x05 => "Wired Hi-Res (USB 96 kHz / AUX)".to_string(),
        0x09 => "Hi-Res 192 kHz".to_string(),
        _ => format!("Code 0x{code:02X}"),
    };
    Ok((code, label))
}

pub fn decode_channel(payload: &[u8]) -> Result<&'static str, ProtocolError> {
    let code = if payload.len() >= 2 {
        payload[1]
    } else if let Some(&c) = payload.first() {
        c
    } else {
        return Err(ProtocolError::Invalid("Empty channel setting payload".into()));
    };
    match code {
        0x01 => Ok("right"),
        0x02 => Ok("left"),
        _ => Err(ProtocolError::Invalid(format!(
            "Unknown channel master code: 0x{code:02X}"
        ))),
    }
}

pub fn decode_power_on_volume(payload: &[u8]) -> Result<&'static str, ProtocolError> {
    let code = if payload.len() >= 2 {
        payload[1]
    } else if let Some(&c) = payload.first() {
        c
    } else {
        return Err(ProtocolError::Invalid("Empty power-on volume payload".into()));
    };
    match code {
        0x00 => Ok("range"),
        0x01 => Ok("restore"),
        _ => Err(ProtocolError::Invalid(format!(
            "Unknown power-on volume mode code: 0x{code:02X}"
        ))),
    }
}

pub fn decode_pairing_record(payload: &[u8]) -> Result<PairingRecord, ProtocolError> {
    if payload.len() < 2 {
        return Err(ProtocolError::Invalid(format!(
            "Expected >=2-byte pairing record payload, got {}",
            to_hex_upper(payload)
        )));
    }
    let max_connections = payload[0];
    let connected_count = payload[1];
    let mut devices = Vec::new();
    let mut offset = 2usize;
    while offset < payload.len() {
        let entry_len = payload[offset] as usize;
        offset += 1;
        if entry_len < 6 || offset + entry_len > payload.len() {
            return Err(ProtocolError::Invalid(format!(
                "Malformed pairing record entry at byte {} (len={}, total={})",
                offset - 1,
                entry_len,
                payload.len()
            )));
        }
        let entry = &payload[offset..offset + entry_len];
        offset += entry_len;
        let name_bytes = &entry[..entry.len() - 6];
        let mac_bytes = &entry[entry.len() - 6..];
        let raw_name = String::from_utf8_lossy(name_bytes)
            .trim_end_matches('\0')
            .to_string();
        let name = if raw_name.is_empty() {
            "Bluetooth Device".to_string()
        } else {
            raw_name
        };
        let mac = mac_bytes
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(":");
        devices.push(PairedBtDevice { name, mac });
    }
    Ok(PairingRecord {
        max_connections,
        connected_count,
        devices,
    })
}

pub fn decode_paired_action_status(payload: &[u8]) -> Result<(u8, &'static str), ProtocolError> {
    let &code = payload
        .first()
        .ok_or_else(|| ProtocolError::Invalid("Empty paired device action status payload".into()))?;
    let label = match code {
        0x00 => "failed",
        0x01 => "connected",
        0x02 => "in_progress",
        0x03 => "disable_hd_codec",
        0x04 => "enable_multipoint",
        _ => "unknown",
    };
    Ok((code, label))
}

pub fn describe_frame(frame: &Frame) -> String {
    let dir = if frame.direction == HEADER_HOST_REQUEST {
        "TX"
    } else {
        "RX"
    };
    let op = opcode::name(frame.opcode);
    if op == "UNKNOWN" {
        format!("{dir} 0x{:02X} ({}B)", frame.opcode, frame.payload.len())
    } else {
        format!("{dir} {op} ({}B)", frame.payload.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hx(s: &str) -> Vec<u8> {
        s.split_whitespace()
            .map(|p| u8::from_str_radix(p, 16).unwrap())
            .collect()
    }

    #[test]
    fn exact_query_vectors() {
        assert_eq!(cmd_query_capabilities(), hx("AA EC D8 00 00 6E"));
        assert_eq!(cmd_query_name(), hx("AA EC C9 00 00 5F"));
        assert_eq!(cmd_query_firmware(), hx("AA EC C6 00 00 5C"));
        assert_eq!(cmd_query_classic_mac(), hx("AA EC C8 00 00 5E"));
        assert_eq!(cmd_query_input(), hx("AA EC 61 00 00 F7"));
        assert_eq!(cmd_query_volume(), hx("AA EC 66 00 00 FC"));
        assert_eq!(cmd_query_eq_preset(), hx("AA EC D5 00 00 6B"));
        assert_eq!(cmd_query_custom_eq(), hx("AA EC 43 00 00 D9"));
        assert_eq!(cmd_query_ldac(), hx("AA EC 48 00 00 DE"));
        assert_eq!(cmd_query_prompt_tone(), hx("AA EC 86 00 00 1C"));
        assert_eq!(cmd_query_smart_light(), hx("AA EC 84 00 00 1A"));
        assert_eq!(cmd_query_a2dp_state(), hx("AA EC C3 00 00 59"));
        assert_eq!(cmd_query_audio_decoding(), hx("AA EC 68 00 00 FE"));
        assert_eq!(cmd_disconnect_bt_audio(), hx("AA EC CD 00 00 63"));
    }

    #[test]
    fn exact_m60_setter_vectors() {
        assert_eq!(
            cmd_set_input_code(InputSource::Bluetooth as u8, SpeakerModel::M60),
            hx("AA EC 62 00 02 0F 01 0A")
        );
        assert_eq!(
            cmd_set_input_code(InputSource::Usb as u8, SpeakerModel::M60),
            hx("AA EC 62 00 02 0F 02 0B")
        );
        assert_eq!(
            cmd_set_input_code(InputSource::Aux as u8, SpeakerModel::M60),
            hx("AA EC 62 00 02 0F 03 0C")
        );

        assert_eq!(cmd_set_volume(0, 16).unwrap(), hx("AA EC 67 00 01 00 FE"));
        assert_eq!(cmd_set_volume(16, 16).unwrap(), hx("AA EC 67 00 01 10 0E"));
        assert!(cmd_set_volume(17, 16).is_err());

        assert_eq!(cmd_playback(PlaybackAction::Play), hx("AA EC C2 00 01 00 59"));
        assert_eq!(cmd_playback(PlaybackAction::Pause), hx("AA EC C2 00 01 01 5A"));
        assert_eq!(cmd_playback(PlaybackAction::Next), hx("AA EC C2 00 01 04 5D"));
        assert_eq!(cmd_playback(PlaybackAction::Previous), hx("AA EC C2 00 01 05 5E"));

        assert_eq!(cmd_set_eq_preset_code(EqPreset::Music as u8), hx("AA EC C4 00 01 00 5B"));
        assert_eq!(cmd_set_eq_preset_code(EqPreset::Monitor as u8), hx("AA EC C4 00 01 01 5C"));
        assert_eq!(cmd_set_eq_preset_code(EqPreset::Game as u8), hx("AA EC C4 00 01 02 5D"));
        assert_eq!(cmd_set_eq_preset_code(EqPreset::Movie as u8), hx("AA EC C4 00 01 03 5E"));
        assert_eq!(cmd_set_eq_preset_code(EqPreset::Customized as u8), hx("AA EC C4 00 01 04 5F"));

        let b0 = EqBand::from_db(0, 62, 0.5, 0x07, 0x00);
        assert_eq!(
            cmd_set_custom_eq_band(&b0, SpeakerModel::M60).unwrap(),
            hx("AA EC 44 00 06 00 00 00 3E 07 07 2C")
        );
        let b0_zero = EqBand::from_db(0, 62, 0.0, 0x07, 0x00);
        assert_eq!(
            cmd_set_custom_eq_band(&b0_zero, SpeakerModel::M60).unwrap(),
            hx("AA EC 44 00 06 00 00 00 3E 06 07 2B")
        );

        assert_eq!(cmd_set_ldac(LdacMode::Disabled), hx("AA EC 49 00 01 00 E0"));
        assert_eq!(cmd_set_ldac(LdacMode::Khz48), hx("AA EC 49 00 01 01 E1"));
        assert_eq!(cmd_set_ldac(LdacMode::Khz96), hx("AA EC 49 00 01 02 E2"));

        assert_eq!(cmd_set_prompt_tone(false), hx("AA EC 87 00 03 02 01 00 23"));
        assert_eq!(cmd_set_prompt_tone(true), hx("AA EC 87 00 03 02 01 01 24"));
        assert_eq!(
            cmd_set_smart_light(SmartLightTimer::Sec10, SmartLightSensitivity::General),
            hx("AA EC 85 00 03 03 01 01 23")
        );
    }

    #[test]
    fn rename_validation_and_alt_ack() {
        assert!(cmd_set_name("").is_err());
        assert!(cmd_set_name(&"A".repeat(36)).is_err());
        assert!(cmd_set_name(&"é".repeat(18)).is_err());

        let ack = parse_frame(&hx("CC EC CA 00 01 01 84")).unwrap();
        assert_eq!(ack.direction, HEADER_SETTER_ALT_ACK);
        assert_eq!(ack.opcode, opcode::SET_NAME);
        assert_eq!(ack.payload, vec![0x01]);
    }

    #[test]
    fn reply_decoders_and_fragmentation() {
        let name = parse_frame(&hx("BB EC C9 00 0B 45 44 49 46 49 45 52 20 4D 36 30 46")).unwrap();
        assert_eq!(decode_name(&name.payload), "EDIFIER M60");
        let fw = parse_frame(&hx("BB EC C6 00 03 02 04 01 77")).unwrap();
        assert_eq!(decode_firmware(&fw.payload), "2.4.1");

        let bands = [
            EqBand::from_db(0, 62, -3.0, 0x07, 0x00),
            EqBand::from_db(1, 250, -1.5, 0x07, 0x00),
            EqBand::from_db(2, 1000, 0.0, 0x07, 0x00),
            EqBand::from_db(3, 4000, 1.5, 0x07, 0x00),
            EqBand::from_db(4, 8000, 2.5, 0x07, 0x00),
            EqBand::from_db(5, 16000, 3.0, 0x07, 0x00),
        ];
        let mut payload = vec![0x03, 0x06];
        for b in &bands {
            payload.extend_from_slice(&b.to_m60_bytes().unwrap());
        }
        payload.extend_from_slice(&1700000000u32.to_le_bytes());
        payload.extend_from_slice(b"Studio");

        let full = build_frame(opcode::QUERY_CUSTOM_EQ, &payload, HEADER_SPEAKER_REPLY, HEADER_MAGIC).unwrap();
        let second = hx("BB EC 66 00 02 10 08 27");
        let mut stream = vec![0xFF, 0x00, 0xBB, 0x99];
        stream.extend_from_slice(&full);
        stream.extend_from_slice(&second);

        let mut reassembler = FrameReassembler::new(false);
        let mut collected = Vec::new();
        for chunk in stream.chunks(20) {
            collected.extend(reassembler.feed(chunk));
        }
        assert_eq!(collected.len(), 2);
        let eq = decode_custom_eq(&collected[0].payload).unwrap();
        assert_eq!(eq.bands.len(), 6);
        assert_eq!(
            eq.bands.iter().map(|b| b.gain_db).collect::<Vec<_>>(),
            vec![-3.0, -1.5, 0.0, 1.5, 2.5, 3.0]
        );
        assert_eq!(eq.timestamp, Some(1700000000));
        assert_eq!(eq.name, "Studio");
        assert_eq!(decode_volume(&collected[1].payload).unwrap(), (16, 8));
    }

    #[test]
    fn exact_m90_vectors_and_ed_magic() {
        assert_eq!(
            cmd_set_input_code(M90InputSource::Bluetooth as u8, SpeakerModel::M90),
            hx("AA EC 62 00 02 1D 01 18")
        );
        assert_eq!(
            cmd_set_input_code(M90InputSource::Usb as u8, SpeakerModel::M90),
            hx("AA EC 62 00 02 1D 02 19")
        );
        assert_eq!(
            cmd_set_input_code(M90InputSource::Hdmi as u8, SpeakerModel::M90),
            hx("AA EC 62 00 02 1D 03 1A")
        );
        assert_eq!(
            cmd_set_input_code(M90InputSource::Optical as u8, SpeakerModel::M90),
            hx("AA EC 62 00 02 1D 04 1B")
        );
        assert_eq!(
            cmd_set_input_code(M90InputSource::Aux as u8, SpeakerModel::M90),
            hx("AA EC 62 00 02 1D 05 1C")
        );

        assert_eq!(
            decode_input_label(&parse_frame(&hx("BB EC 61 00 02 1D 03 2A")).unwrap().payload, SpeakerModel::M90).unwrap(),
            "hdmi"
        );
        assert_eq!(cmd_set_volume(8, M90_MAX_VOLUME).unwrap(), hx("AA EC 67 00 01 08 06"));
        assert!(cmd_set_volume(51, M90_MAX_VOLUME).is_err());
        assert_eq!(
            decode_volume(&parse_frame(&hx("BB EC 66 00 02 32 08 49")).unwrap().payload).unwrap(),
            (50, 8)
        );

        let b0 = EqBand::from_db(0, 62, 0.5, DEFAULT_Q_RAW, 0);
        assert_eq!(
            cmd_set_custom_eq_band(&b0, SpeakerModel::M90).unwrap(),
            hx("AA EC 44 00 04 00 00 3E 07 23")
        );

        assert_eq!(cmd_query_codec_m90(), hx("AA EC 91 00 00 27"));
        assert_eq!(cmd_set_codec_m90(LdacMode::Khz48, 0xFF), hx("AA EC 92 00 03 0E 01 FF 39"));
        assert_eq!(
            decode_codec_m90(&parse_frame(&hx("BB EC 91 00 02 0E 01 49")).unwrap().payload).unwrap(),
            LdacMode::Khz48
        );

        assert_eq!(cmd_query_sub_out(), hx("AA ED 13 00 00 AA"));
        assert_eq!(cmd_set_sub_out(SubOutLevel::Low), hx("AA ED 14 00 02 00 00 AD"));
        assert_eq!(cmd_set_sub_out(SubOutLevel::Medium), hx("AA ED 14 00 02 00 01 AE"));
        assert_eq!(cmd_set_sub_out(SubOutLevel::High), hx("AA ED 14 00 02 00 02 AF"));
        let sub = parse_frame(&hx("BB ED 13 00 02 00 02 BF")).unwrap();
        assert_eq!(sub.magic, HEADER_MAGIC_ED);
        assert_eq!(decode_sub_out(&sub.payload).unwrap(), SubOutLevel::High);

        assert_eq!(cmd_query_multipoint(), hx("AA EC 7C 00 00 12"));
        assert_eq!(cmd_set_multipoint(true), hx("AA EC 7D 00 02 00 01 16"));
        assert!(!decode_multipoint(&parse_frame(&hx("BB EC 7C 00 02 00 00 25")).unwrap().payload).unwrap());

        assert_eq!(cmd_query_power_save(), hx("AA EC B1 00 00 47"));
        assert_eq!(cmd_set_power_save(false), hx("AA EC B2 00 01 00 49"));
        assert!(decode_power_save(&parse_frame(&hx("BB EC B1 00 01 01 5A")).unwrap().payload).unwrap());

        assert_eq!(cmd_query_timed_off(), hx("AA EC D3 00 00 69"));
        assert_eq!(cmd_set_timed_off(15), hx("AA EC D1 00 02 00 0F 78"));
        assert_eq!(cmd_cancel_timed_off(), hx("AA EC D2 00 00 68"));
        assert_eq!(cmd_power_off_device(), hx("AA EC CE 00 00 64"));

        let mut reassembler = FrameReassembler::new(false);
        let mut two = hx("CC EC D1 00 01 01 8B");
        two.extend_from_slice(&hx("BB ED 13 00 02 00 01 BE"));
        let frames = reassembler.feed(&two);
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].direction, HEADER_SETTER_ALT_ACK);
        assert_eq!(frames[1].magic, HEADER_MAGIC_ED);
        assert_eq!(decode_sub_out(&frames[1].payload).unwrap(), SubOutLevel::Medium);
    }

    #[test]
    fn mr3_captured_replies_and_calibration() {
        assert_eq!(SpeakerModel::from_str("MR3").unwrap(), SpeakerModel::Mr3);
        assert_eq!(
            SpeakerModel::from_str("Edifier MR3").unwrap(),
            SpeakerModel::Mr3
        );
        assert_eq!(SpeakerModel::Mr3.max_volume(), 30);
        assert!(SpeakerModel::Mr3.uses_nine_band_eq());

        assert_eq!(
            decode_name(&parse_frame(&hx("BB EC C9 00 0B 45 44 49 46 49 45 52 20 4D 52 33 65")).unwrap().payload),
            "EDIFIER MR3"
        );
        assert_eq!(
            decode_classic_mac(&parse_frame(&hx("BB EC C8 00 06 A4 77 58 30 12 34 5E")).unwrap().payload),
            "A4:77:58:30:12:34"
        );
        assert_eq!(
            decode_volume(&parse_frame(&hx("BB EC 66 00 02 1E 0E 3B")).unwrap().payload).unwrap(),
            (30, 14)
        );
        assert_eq!(
            decode_input_label(&parse_frame(&hx("BB EC 61 00 02 04 01 0F")).unwrap().payload, SpeakerModel::Mr3).unwrap(),
            "bluetooth"
        );
        assert!(
            decode_prompt_tone(&parse_frame(&hx("BB EC 86 00 02 02 01 32")).unwrap().payload).unwrap()
        );

        let caps = decode_capabilities(
            &parse_frame(&hx("BB EC D8 00 1A 00 00 01 05 01 01 01 00 00 00 01 01 0A 1E 01 00 00 20 00 02 04 20 00 10 00 04 27")).unwrap().payload
        );
        assert!(caps.a2dp_disconnect);
        assert!(caps.power_off);
        assert!(!caps.timed_power_off);
        assert!(!caps.multipoint);
        assert!(!caps.smart_light);
        assert!(!caps.pairing_record);
        assert!(!caps.power_saving);
        assert!(!caps.channel_setting);
        assert!(!caps.power_on_volume_memory);
        assert!(!caps.sub_out);

        assert_eq!(
            parse_frame(&cmd_set_input_code(InputSource::Bluetooth as u8, SpeakerModel::Mr3)).unwrap().payload[0],
            0x04
        );

        let eq = decode_custom_eq(
            &parse_frame(&hx("BB EC 43 00 27 0C 09 00 00 00 3E 0C 01 00 7D 06 02 00 FA 06 03 01 F4 06 04 03 E8 06 05 07 D0 06 06 0F A0 06 07 1F 40 06 08 3E 80 06 BE")).unwrap().payload
        ).unwrap();
        assert_eq!(
            eq.bands.iter().map(|b| b.freq).collect::<Vec<_>>(),
            vec![62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000]
        );
        assert_eq!(
            eq.bands.iter().map(|b| b.gain_db).collect::<Vec<_>>(),
            vec![3.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]
        );

        let b0 = EqBand::from_db(0, 62, 3.0, DEFAULT_Q_RAW, 0);
        assert_eq!(
            parse_frame(&cmd_set_custom_eq_band(&b0, SpeakerModel::Mr3).unwrap()).unwrap().payload,
            hx("00 00 00 3E 0C")
        );

        let cal_bytes = hx("01 00 23 03 00 00");
        let mode_payload = parse_frame(&cmd_set_mr3_eq_preset(Mr3EqPreset::Custom, &cal_bytes).unwrap()).unwrap().payload;
        assert_eq!(mode_payload, hx("02 01 00 23 03 00 00"));
        assert_eq!(decode_eq_preset_label(&mode_payload, SpeakerModel::Mr3).unwrap(), "custom");
        assert!(cmd_set_mr3_eq_preset(Mr3EqPreset::Monitor, &[]).is_err());

        let base = Mr3Calibration::from_bytes(&cal_bytes).unwrap();
        assert_eq!(
            base.to_dto(),
            Mr3CalibrationDto {
                low_cutoff_hz: 35,
                low_cutoff_min_hz: 20,
                low_cutoff_max_hz: 100,
                low_cutoff_step_hz: 5,
                slope_db: 24,
                acoustic_space_db: 0,
                desktop_control: false,
            }
        );
        assert_eq!(
            base.updated(Some(50), Some(12), Some(-2), Some(true), false).unwrap().to_bytes(),
            [0x01, 0x00, 0x32, 0x01, 0x02, 0x01]
        );
        assert_eq!(
            base.updated(None, None, None, None, true).unwrap().to_bytes(),
            [0x01, 0x01, 0x23, 0x03, 0x00, 0x00]
        );
        assert!(base.updated(Some(22), None, None, None, false).is_err());
        assert!(base.updated(None, Some(7), None, None, false).is_err());
        assert!(base.updated(None, None, Some(1), None, false).is_err());

        let odd = Mr3Calibration::from_bytes(&hx("01 01 00 03 00 00")).unwrap();
        assert_eq!(
            odd.updated(None, None, None, None, false).unwrap().to_bytes(),
            [0x01, 0x00, 0x14, 0x03, 0x00, 0x00]
        );
    }
}
