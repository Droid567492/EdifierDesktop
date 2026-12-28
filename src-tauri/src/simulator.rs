//! In-memory Edifier M60 / M90 / MR3 BLE device simulator for Demo Mode & tests.

use crate::protocol::{
    build_frame, db_to_gain_code, default_custom_eq_bands, opcode, parse_frame, CustomEqState,
    EqBand, EqPreset, InputSource, LdacMode, M90EqPreset, M90InputSource, Mr3EqPreset,
    PairedBtDevice, SmartLightSensitivity, SmartLightTimer, SpeakerModel, SubOutLevel,
    DEFAULT_Q_RAW, HEADER_MAGIC, HEADER_MAGIC_ED, HEADER_SETTER_ALT_ACK, HEADER_SPEAKER_REPLY,
    M60_INPUT_GROUP, M60_MAX_VOLUME, M90_INPUT_GROUP, M90_MAX_VOLUME, MAX_DEVICE_NAME_BYTES,
    MR3_CALIBRATION_LEN, MR3_CUSTOM_EQ_FORMAT, MR3_INPUT_GROUP, MR3_MAX_VOLUME,
};

const M60_CAPABILITIES: [u8; 22] = [
    0x00, 0x00, 0x01, 0x04, 0x01, 0x01, 0x01, 0x00, 0x00, 0x00, 0x01, 0x01, 0x0A, 0x13, 0x01, 0x00,
    0x00, 0x20, 0x04, 0x03, 0x04, 0x30,
];

const M90_CAPABILITIES: [u8; 29] = [
    0x00, 0x00, 0x01, 0x04, 0x01, 0x01, 0x00, 0x00, 0x00, 0x02, 0x01, 0x01, 0x0A, 0x48, 0x00, 0x00,
    0x00, 0x20, 0x00, 0x03, 0x84, 0x20, 0x41, 0x91, 0x00, 0x00, 0x20, 0x00, 0x10,
];

/// Captured from a real Edifier MR3 (firmware 1.0.7).
const MR3_CAPABILITIES: [u8; 26] = [
    0x00, 0x00, 0x01, 0x05, 0x01, 0x01, 0x01, 0x00, 0x00, 0x00, 0x01, 0x01, 0x0A, 0x1E, 0x01, 0x00,
    0x00, 0x20, 0x00, 0x02, 0x04, 0x20, 0x00, 0x10, 0x00, 0x04,
];

/// Default room-compensation bytes observed on real MR3: [group, flag, 35 Hz, 24 dB/oct, 0 dB, off].
pub const MR3_DEFAULT_CALIBRATION: [u8; MR3_CALIBRATION_LEN] = [0x01, 0x00, 0x23, 0x03, 0x00, 0x00];

const MR3_SILENT_OPCODES: [u8; 9] = [
    opcode::QUERY_LDAC,
    opcode::QUERY_CODEC_M90,
    opcode::QUERY_SMART_LIGHT,
    opcode::QUERY_MULTIPOINT,
    opcode::QUERY_POWER_SAVE,
    opcode::QUERY_TIMED_OFF,
    opcode::QUERY_CHANNEL,
    opcode::QUERY_POWER_ON_VOLUME,
    opcode::QUERY_PAIRING_RECORD,
];

pub struct SimulatedEdifierDevice {
    pub model: SpeakerModel,
    pub name: String,
    pub firmware: [u8; 3],
    pub classic_mac: [u8; 6],
    pub input_group: u8,
    pub max_volume: u8,
    pub input_code: u8,
    pub volume: u8,
    pub eq_preset_code: u8,
    pub eq_calibration: [u8; MR3_CALIBRATION_LEN],
    pub custom_eq: CustomEqState,
    pub ldac_mode: LdacMode,
    pub prompt_tone: bool,
    pub light_timer: SmartLightTimer,
    pub light_sensitivity: SmartLightSensitivity,
    pub sub_out_level: SubOutLevel,
    pub multipoint: bool,
    pub power_save: bool,
    pub timed_off_minutes: u16,
    pub powered_off: bool,
    pub a2dp_state: u8,
    pub audio_decoding: u8,
    pub channel_master: String,
    pub power_on_volume: String,
    pub paired_devices_max: u8,
    pub paired_devices_connected: u8,
    pub paired_devices: Vec<PairedBtDevice>,
}

impl SimulatedEdifierDevice {
    pub fn new(model: SpeakerModel) -> Self {
        let now = chrono::Utc::now().timestamp() as u32;
        match model {
            SpeakerModel::Mr3 => Self {
                model,
                name: "EDIFIER MR3".into(),
                firmware: [1, 0, 7],
                classic_mac: [0xA4, 0x77, 0x58, 0x30, 0x12, 0x34],
                input_group: MR3_INPUT_GROUP,
                max_volume: MR3_MAX_VOLUME,
                input_code: InputSource::Bluetooth as u8,
                volume: 12,
                eq_preset_code: Mr3EqPreset::Custom as u8,
                eq_calibration: MR3_DEFAULT_CALIBRATION,
                custom_eq: CustomEqState {
                    format_byte: MR3_CUSTOM_EQ_FORMAT,
                    bands: vec![
                        EqBand::new(0, 62, db_to_gain_code(1.0), DEFAULT_Q_RAW, 0),
                        EqBand::new(1, 125, db_to_gain_code(0.5), DEFAULT_Q_RAW, 0),
                        EqBand::new(2, 250, db_to_gain_code(0.0), DEFAULT_Q_RAW, 0),
                        EqBand::new(3, 500, db_to_gain_code(0.0), DEFAULT_Q_RAW, 0),
                        EqBand::new(4, 1000, db_to_gain_code(0.0), DEFAULT_Q_RAW, 0),
                        EqBand::new(5, 2000, db_to_gain_code(0.0), DEFAULT_Q_RAW, 0),
                        EqBand::new(6, 4000, db_to_gain_code(0.5), DEFAULT_Q_RAW, 0),
                        EqBand::new(7, 8000, db_to_gain_code(1.0), DEFAULT_Q_RAW, 0),
                        EqBand::new(8, 16000, db_to_gain_code(0.5), DEFAULT_Q_RAW, 0),
                    ],
                    timestamp: None,
                    name: String::new(),
                },
                ldac_mode: LdacMode::Disabled,
                prompt_tone: true,
                light_timer: SmartLightTimer::Sec10,
                light_sensitivity: SmartLightSensitivity::General,
                sub_out_level: SubOutLevel::Medium,
                multipoint: false,
                power_save: false,
                timed_off_minutes: 0,
                powered_off: false,
                a2dp_state: 0x0D,
                audio_decoding: 0x00,
                channel_master: "right".into(),
                power_on_volume: "range".into(),
                paired_devices_max: 0,
                paired_devices_connected: 0,
                paired_devices: Vec::new(),
            },
            SpeakerModel::M90 => Self {
                model,
                name: "EDIFIER M90".into(),
                firmware: [2, 5, 1],
                classic_mac: [0xA4, 0x77, 0x58, 0x90, 0x56, 0x78],
                input_group: M90_INPUT_GROUP,
                max_volume: M90_MAX_VOLUME,
                input_code: M90InputSource::Usb as u8,
                volume: 18,
                eq_preset_code: M90EqPreset::Monitor as u8,
                eq_calibration: [0u8; MR3_CALIBRATION_LEN],
                custom_eq: CustomEqState {
                    format_byte: 0x10,
                    bands: vec![
                        EqBand::new(0, 62, db_to_gain_code(0.5), DEFAULT_Q_RAW, 0),
                        EqBand::new(1, 125, db_to_gain_code(0.5), DEFAULT_Q_RAW, 0),
                        EqBand::new(2, 250, db_to_gain_code(0.0), DEFAULT_Q_RAW, 0),
                        EqBand::new(3, 500, db_to_gain_code(0.0), DEFAULT_Q_RAW, 0),
                        EqBand::new(4, 1000, db_to_gain_code(0.0), DEFAULT_Q_RAW, 0),
                        EqBand::new(5, 2000, db_to_gain_code(0.5), DEFAULT_Q_RAW, 0),
                        EqBand::new(6, 4000, db_to_gain_code(1.0), DEFAULT_Q_RAW, 0),
                        EqBand::new(7, 8000, db_to_gain_code(0.5), DEFAULT_Q_RAW, 0),
                        EqBand::new(8, 16000, db_to_gain_code(0.0), DEFAULT_Q_RAW, 0),
                    ],
                    timestamp: Some(now),
                    name: "M90 Studio".into(),
                },
                ldac_mode: LdacMode::Khz48,
                prompt_tone: true,
                light_timer: SmartLightTimer::Sec10,
                light_sensitivity: SmartLightSensitivity::General,
                sub_out_level: SubOutLevel::Medium,
                multipoint: false,
                power_save: true,
                timed_off_minutes: 0,
                powered_off: false,
                a2dp_state: 0x03,
                audio_decoding: 0x05,
                channel_master: "right".into(),
                power_on_volume: "range".into(),
                paired_devices_max: 2,
                paired_devices_connected: 1,
                paired_devices: vec![
                    PairedBtDevice {
                        name: "Pixel 9".into(),
                        mac: "66:55:44:33:22:11".into(),
                    },
                    PairedBtDevice {
                        name: "MacBook Pro".into(),
                        mac: "77:66:55:44:33:22".into(),
                    },
                ],
            },
            SpeakerModel::M60 => Self {
                model,
                name: "EDIFIER M60".into(),
                firmware: [2, 4, 1],
                classic_mac: [0xA4, 0x77, 0x58, 0x60, 0x12, 0x34],
                input_group: M60_INPUT_GROUP,
                max_volume: M60_MAX_VOLUME,
                input_code: InputSource::Usb as u8,
                volume: 8,
                eq_preset_code: EqPreset::Monitor as u8,
                eq_calibration: [0u8; MR3_CALIBRATION_LEN],
                custom_eq: CustomEqState {
                    format_byte: 0x03,
                    bands: vec![
                        EqBand::new(0, 62, db_to_gain_code(0.5), DEFAULT_Q_RAW, 0),
                        EqBand::new(1, 250, db_to_gain_code(0.0), DEFAULT_Q_RAW, 0),
                        EqBand::new(2, 1000, db_to_gain_code(0.0), DEFAULT_Q_RAW, 0),
                        EqBand::new(3, 4000, db_to_gain_code(1.0), DEFAULT_Q_RAW, 0),
                        EqBand::new(4, 8000, db_to_gain_code(0.5), DEFAULT_Q_RAW, 0),
                        EqBand::new(5, 16000, db_to_gain_code(0.0), DEFAULT_Q_RAW, 0),
                    ],
                    timestamp: Some(now),
                    name: "Studio Desk".into(),
                },
                ldac_mode: LdacMode::Khz96,
                prompt_tone: true,
                light_timer: SmartLightTimer::Sec10,
                light_sensitivity: SmartLightSensitivity::General,
                sub_out_level: SubOutLevel::Medium,
                multipoint: false,
                power_save: false,
                timed_off_minutes: 0,
                powered_off: false,
                a2dp_state: 0x03,
                audio_decoding: 0x05,
                channel_master: "right".into(),
                power_on_volume: "range".into(),
                paired_devices_max: 0,
                paired_devices_connected: 0,
                paired_devices: Vec::new(),
            },
        }
    }

    pub fn handle_request(&mut self, raw_request: &[u8]) -> Vec<Vec<u8>> {
        let Ok(req) = parse_frame(raw_request) else {
            return vec![];
        };
        let op = req.opcode;
        let p = &req.payload;

        if req.magic == HEADER_MAGIC_ED {
            if self.model != SpeakerModel::M90 {
                return vec![];
            }
            return match op {
                opcode::QUERY_SUB_OUT => vec![build_frame(
                    op,
                    &[0x00, self.sub_out_level as u8],
                    HEADER_SPEAKER_REPLY,
                    HEADER_MAGIC_ED,
                )
                .unwrap()],
                opcode::SET_SUB_OUT => {
                    if p.len() >= 2 {
                        if let Ok(lvl) = SubOutLevel::from_u8(p[1]) {
                            self.sub_out_level = lvl;
                        }
                    }
                    vec![build_frame(
                        op,
                        &[0x00, self.sub_out_level as u8],
                        HEADER_SPEAKER_REPLY,
                        HEADER_MAGIC_ED,
                    )
                    .unwrap()]
                }
                _ => vec![],
            };
        }

        if self.model == SpeakerModel::Mr3 && MR3_SILENT_OPCODES.contains(&op) {
            return vec![];
        }

        let reply = |bytes: &[u8]| {
            vec![build_frame(op, bytes, HEADER_SPEAKER_REPLY, HEADER_MAGIC).unwrap()]
        };
        let alt_ack = |bytes: &[u8]| {
            vec![build_frame(op, bytes, HEADER_SETTER_ALT_ACK, HEADER_MAGIC).unwrap()]
        };

        match op {
            opcode::QUERY_CAPABILITIES => match self.model {
                SpeakerModel::M90 => reply(&M90_CAPABILITIES),
                SpeakerModel::Mr3 => reply(&MR3_CAPABILITIES),
                SpeakerModel::M60 => reply(&M60_CAPABILITIES),
            },
            opcode::QUERY_NAME => reply(self.name.as_bytes()),
            opcode::SET_NAME => {
                if !p.is_empty() && p.len() <= MAX_DEVICE_NAME_BYTES {
                    self.name = String::from_utf8_lossy(p).to_string();
                    alt_ack(&[0x01])
                } else {
                    alt_ack(&[0x00])
                }
            }
            opcode::QUERY_FIRMWARE => reply(&self.firmware),
            opcode::QUERY_CLASSIC_MAC => reply(&self.classic_mac),
            opcode::QUERY_INPUT => reply(&[self.input_group, self.input_code]),
            opcode::SET_INPUT => {
                if p.len() >= 2 && p[0] == self.input_group {
                    self.input_code = p[1];
                    if self.input_code == 0x01 {
                        self.a2dp_state = 0x0D;
                        self.audio_decoding = match self.ldac_mode {
                            LdacMode::Khz96 => 0x04,
                            LdacMode::Khz48 if self.model == SpeakerModel::M90 => 0x04,
                            _ => 0x00,
                        };
                    } else {
                        self.a2dp_state = 0x03;
                        self.audio_decoding = 0x05;
                    }
                }
                reply(&[0x01])
            }
            opcode::QUERY_VOLUME => reply(&[self.max_volume, self.volume]),
            opcode::SET_VOLUME => {
                if let Some(&lvl) = p.first() {
                    self.volume = lvl.min(self.max_volume);
                }
                if self.model == SpeakerModel::M90 {
                    alt_ack(&[0x01])
                } else {
                    reply(&[self.max_volume, self.volume])
                }
            }
            opcode::MEDIA_PLAYBACK => vec![],
            opcode::QUERY_EQ_PRESET => {
                if self.model == SpeakerModel::Mr3 {
                    let mut payload = Vec::with_capacity(1 + MR3_CALIBRATION_LEN);
                    payload.push(self.eq_preset_code);
                    payload.extend_from_slice(&self.eq_calibration);
                    reply(&payload)
                } else {
                    reply(&[self.eq_preset_code])
                }
            }
            opcode::SET_EQ_PRESET => {
                if self.model == SpeakerModel::Mr3 {
                    if let Some(&code) = p.first() {
                        self.eq_preset_code = code;
                        // Like the real MR3, omitting the 6 calibration bytes zeroes them.
                        let mut cal = [0u8; MR3_CALIBRATION_LEN];
                        let copy_len = (p.len() - 1).min(MR3_CALIBRATION_LEN);
                        cal[..copy_len].copy_from_slice(&p[1..1 + copy_len]);
                        if cal[1] == 1 {
                            cal[1..4].copy_from_slice(&MR3_DEFAULT_CALIBRATION[1..4]);
                        }
                        self.eq_calibration = cal;
                    }
                } else if let Some(&code) = p.first() {
                    self.eq_preset_code = code;
                }
                reply(&[0x01])
            }
            opcode::QUERY_CUSTOM_EQ => {
                if self.custom_eq.bands.is_empty() {
                    self.custom_eq.bands = default_custom_eq_bands(self.model);
                }
                let mut payload = vec![
                    self.custom_eq.format_byte,
                    self.custom_eq.bands.len() as u8,
                ];
                if self.model == SpeakerModel::Mr3 {
                    payload.push(0x00);
                }
                for band in &self.custom_eq.bands {
                    if self.model.uses_nine_band_eq() {
                        if let Ok(b) = band.to_m90_bytes() {
                            payload.extend_from_slice(&b);
                        }
                    } else if let Ok(b) = band.to_m60_bytes() {
                        payload.extend_from_slice(&b);
                    }
                }
                if self.model != SpeakerModel::Mr3 {
                    if let Some(ts) = self.custom_eq.timestamp {
                        payload.extend_from_slice(&ts.to_le_bytes());
                        if !self.custom_eq.name.is_empty() {
                            payload.extend_from_slice(self.custom_eq.name.as_bytes());
                        }
                    }
                }
                reply(&payload)
            }
            opcode::SET_CUSTOM_EQ_BAND => {
                let parsed = if self.model == SpeakerModel::Mr3 && p.len() == 5 {
                    EqBand::from_m90_bytes(&p[1..]).ok()
                } else if self.model == SpeakerModel::M90 && p.len() == 4 {
                    EqBand::from_m90_bytes(p).ok()
                } else if p.len() == 6 {
                    EqBand::from_m60_bytes(p).ok()
                } else {
                    None
                };
                if let Some(mut b) = parsed {
                    if self.model == SpeakerModel::M60 {
                        // M60 FW 2.4.1 reverts raw Q to 0x07 on 0x43 readback across all bands.
                        b.q_raw = 0x07;
                    } else if self.model == SpeakerModel::Mr3 {
                        b = EqBand::new(
                            b.index,
                            b.freq,
                            b.gain_code.clamp(0x00, 0x0C),
                            DEFAULT_Q_RAW,
                            0x00,
                        );
                    }
                    let idx = b.index as usize;
                    if idx < self.custom_eq.bands.len() {
                        self.custom_eq.bands[idx] = b;
                    }
                }
                reply(&[0x01])
            }
            opcode::SET_CUSTOM_EQ_META => {
                if p.len() >= 4 {
                    self.custom_eq.timestamp = Some(u32::from_le_bytes([p[0], p[1], p[2], p[3]]));
                    self.custom_eq.name = String::from_utf8_lossy(&p[4..]).to_string();
                }
                reply(&[0x01])
            }
            opcode::QUERY_LDAC => reply(&[self.ldac_mode as u8]),
            opcode::SET_LDAC => {
                if let Some(&m) = p.first() {
                    if let Ok(mode) = LdacMode::from_u8(m) {
                        self.ldac_mode = mode;
                        self.light_sensitivity = SmartLightSensitivity::High;
                        if self.input_code == 0x01 {
                            self.audio_decoding =
                                if mode == LdacMode::Khz96 { 0x04 } else { 0x00 };
                        }
                    }
                }
                reply(&[0x01])
            }
            opcode::QUERY_CODEC_M90 => reply(&[0x0E, self.ldac_mode as u8]),
            opcode::SET_CODEC_M90 => {
                if p.len() >= 2 {
                    if let Ok(mode) = LdacMode::from_u8(p[1]) {
                        self.ldac_mode = mode;
                        if self.input_code == 0x01 {
                            self.audio_decoding = match mode {
                                LdacMode::Khz48 | LdacMode::Khz96 => 0x04,
                                _ => 0x00,
                            };
                        }
                    }
                }
                reply(&[0x0F, self.ldac_mode as u8])
            }
            opcode::QUERY_PROMPT_TONE => reply(&[0x02, if self.prompt_tone { 0x01 } else { 0x00 }]),
            opcode::SET_PROMPT_TONE => {
                if p.len() >= 3 {
                    self.prompt_tone = p[2] != 0;
                }
                reply(&[0x01])
            }
            opcode::QUERY_SMART_LIGHT => reply(&[
                0x03,
                self.light_timer as u8,
                self.light_sensitivity as u8,
            ]),
            opcode::SET_SMART_LIGHT => {
                if p.len() >= 3 {
                    if let (Ok(t), Ok(s)) = (
                        SmartLightTimer::from_u8(p[1]),
                        SmartLightSensitivity::from_u8(p[2]),
                    ) {
                        self.light_timer = t;
                        self.light_sensitivity = s;
                    }
                    reply(&p[..3])
                } else {
                    reply(&[0x01])
                }
            }
            opcode::QUERY_MULTIPOINT => reply(&[0x00, if self.multipoint { 0x01 } else { 0x00 }]),
            opcode::SET_MULTIPOINT => {
                if p.len() >= 2 {
                    self.multipoint = p[1] != 0;
                } else if let Some(&v) = p.first() {
                    self.multipoint = v != 0;
                }
                alt_ack(&[0x01])
            }
            opcode::QUERY_POWER_SAVE => reply(&[if self.power_save { 0x01 } else { 0x00 }]),
            opcode::SET_POWER_SAVE => {
                if let Some(&v) = p.first() {
                    self.power_save = v != 0;
                }
                alt_ack(&[0x01])
            }
            opcode::QUERY_TIMED_OFF => reply(&self.timed_off_minutes.to_be_bytes()),
            opcode::SET_TIMED_OFF => {
                if p.len() >= 2 {
                    self.timed_off_minutes = u16::from_be_bytes([p[0], p[1]]);
                }
                alt_ack(&[0x01])
            }
            opcode::CANCEL_TIMED_OFF => {
                self.timed_off_minutes = 0;
                alt_ack(&[0x01])
            }
            opcode::POWER_OFF_DEVICE => {
                self.powered_off = true;
                vec![]
            }
            opcode::QUERY_A2DP_STATE => reply(&[self.a2dp_state]),
            opcode::QUERY_AUDIO_DECODING => reply(&[self.audio_decoding]),
            opcode::DISCONNECT_BT_AUDIO => {
                self.a2dp_state = 0x03;
                vec![]
            }
            opcode::QUERY_CHANNEL => {
                let code = if self.channel_master == "left" {
                    0x02
                } else {
                    0x01
                };
                reply(&[0x04, code])
            }
            opcode::SET_CHANNEL => {
                if p.len() >= 2 {
                    self.channel_master = if p[1] == 0x02 { "left" } else { "right" }.into();
                }
                reply(&[0x01])
            }
            opcode::QUERY_POWER_ON_VOLUME => {
                let code = if self.power_on_volume == "restore" {
                    0x01
                } else {
                    0x00
                };
                reply(&[0x00, code])
            }
            opcode::SET_POWER_ON_VOLUME => {
                if p.len() >= 2 {
                    self.power_on_volume =
                        if p[1] == 0x01 { "restore" } else { "range" }.into();
                    reply(&[p[0], p[1]])
                } else {
                    reply(&[0x00, 0x00])
                }
            }
            opcode::QUERY_PAIRING_RECORD => {
                let mut payload = vec![self.paired_devices_max, self.paired_devices_connected];
                for dev in &self.paired_devices {
                    let name_b = dev.name.as_bytes();
                    if let Ok(mac_b) = crate::protocol::parse_mac_bytes(&dev.mac) {
                        payload.push((name_b.len() + 6) as u8);
                        payload.extend_from_slice(name_b);
                        payload.extend_from_slice(&mac_b);
                    }
                }
                reply(&payload)
            }
            opcode::CONNECT_PAIRED_DEVICE => {
                if self.paired_devices_connected > 0 && !self.multipoint {
                    reply(&[0x04])
                } else {
                    let next = (self.paired_devices_connected + 1).max(1);
                    self.paired_devices_connected = next.min(self.paired_devices_max.max(1));
                    reply(&[0x01])
                }
            }
            opcode::DISCONNECT_PAIRED_DEVICE => {
                self.paired_devices_connected = self.paired_devices_connected.saturating_sub(1);
                reply(&[0x01])
            }
            opcode::FORGET_PAIRED_DEVICE => {
                if p.len() >= 6 {
                    let target = format!(
                        "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
                        p[0], p[1], p[2], p[3], p[4], p[5]
                    );
                    self.paired_devices
                        .retain(|d| !d.mac.eq_ignore_ascii_case(&target));
                    self.paired_devices_connected =
                        self.paired_devices_connected.min(self.paired_devices.len() as u8);
                }
                reply(&[0x01])
            }
            _ => vec![],
        }
    }
}
