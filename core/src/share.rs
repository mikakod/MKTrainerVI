//! Compact, versioned, checksummed clipboard share codes for MKTrainerVI.
//!
//! Codes carry only model/item hashes, numeric appearance IDs, transforms, and
//! sanitized short display names (never local file paths, Windows usernames, or
//! game text tables).

use std::ffi::c_void;
use std::fmt;
use windows_sys::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows_sys::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows_sys::core::BOOL;

pub const FORMAT_VERSION: u8 = 1;

pub const PREFIX_VEHICLE: &str = "MKVEH1-";
pub const PREFIX_OUTFIT: &str = "MKOUTFIT1-";
pub const PREFIX_SCENE: &str = "MKSCENE1-";
pub const PREFIX_THEME: &str = "MKTHEME1-";

pub const MAX_NAME_CHARS: usize = 24;
const MAX_NAME_WIRE_BYTES: usize = 128;

pub const MAX_VEHICLE_PARTS: usize = 512;
pub const MAX_OUTFIT_ITEMS: usize = 256;
pub const MAX_SCENE_OBJECTS: usize = 64;
pub const MAX_WORLD_COORD: f32 = 100_000.0;

pub const MAX_VEHICLE_BYTES: usize = 4 * 1024;
pub const MAX_OUTFIT_BYTES: usize = 4 * 1024;
pub const MAX_THEME_BYTES: usize = 4 * 1024;
pub const MAX_SCENE_BYTES: usize = 16 * 1024;
pub const MAX_CLIPBOARD_BYTES: usize = 32 * 1024;

pub const THEME_COUNT: u8 = 7;
pub const CORNER_COUNT: u8 = 4;
pub const VALID_SCALES: [u8; 7] = [80, 90, 100, 110, 120, 130, 140];
pub const VALID_OPACITIES: [u8; 9] = [60, 65, 70, 75, 80, 85, 90, 95, 100];
pub const BUTTON_ICON_MODES: [&str; 4] = ["Auto", "PC", "PlayStation", "Xbox"];

const PAINT_FLAG_COLOUR: u8 = 0x01;
const PAINT_FLAG_FINISH: u8 = 0x02;
const PAINT_FLAGS_MASK: u8 = PAINT_FLAG_COLOUR | PAINT_FLAG_FINISH;

const MIN_FRAME_BYTES: usize = 1 + 4; // version byte + 4-byte CRC-32

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShareKind {
    Vehicle,
    Outfit,
    Scene,
    Theme,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SharedVehicle {
    pub name: String,
    pub model: u64,
    pub parts: Vec<u32>,
    pub colour: Option<u32>,
    pub finish: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SharedOutfit {
    pub name: String,
    pub model: u64,
    pub items: Vec<(u32, u32)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SharedSceneObject {
    pub model: u64,
    pub pos: [f32; 3],
    pub rot: [f32; 3],
    pub frozen: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SharedScene {
    pub name: String,
    pub objects: Vec<SharedSceneObject>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SharedTheme {
    pub theme: u8,
    pub corner: u8,
    pub scale_pct: u8,
    pub opacity_pct: u8,
    pub button_icons: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShareError {
    WrongPrefix,
    InvalidBase64,
    PayloadTooLarge,
    Truncated,
    TrailingBytes,
    ChecksumMismatch,
    UnsupportedVersion(u8),
    InvalidUtf8,
    InvalidModel,
    InvalidPart,
    EmptyCollection,
    TooManyItems,
    InvalidTransform,
    InvalidData,
    ClipboardUnavailable,
    ClipboardEmpty,
    ClipboardTooLarge,
    ClipboardError,
}

pub const ERRORS: [&str; 18] = [
    "Clipboard does not contain a matching code",
    "Share code is malformed",
    "Share code is too large",
    "Share code is incomplete",
    "Share code has unexpected extra data",
    "Share code checksum failed",
    "Share code version is not supported",
    "Share code contains invalid text",
    "Share code has an invalid model",
    "Share code contains an invalid item",
    "Share code contains no items",
    "Share code exceeds item limit",
    "Share code has an invalid object transform",
    "Share code contains invalid settings",
    "Could not access clipboard",
    "Clipboard has no text",
    "Clipboard text is too large",
    "Clipboard operation failed",
];

impl ShareError {
    pub fn message_key(self) -> &'static str {
        match self {
            Self::WrongPrefix => ERRORS[0],
            Self::InvalidBase64 => ERRORS[1],
            Self::PayloadTooLarge => ERRORS[2],
            Self::Truncated => ERRORS[3],
            Self::TrailingBytes => ERRORS[4],
            Self::ChecksumMismatch => ERRORS[5],
            Self::UnsupportedVersion(_) => ERRORS[6],
            Self::InvalidUtf8 => ERRORS[7],
            Self::InvalidModel => ERRORS[8],
            Self::InvalidPart => ERRORS[9],
            Self::EmptyCollection => ERRORS[10],
            Self::TooManyItems => ERRORS[11],
            Self::InvalidTransform => ERRORS[12],
            Self::InvalidData => ERRORS[13],
            Self::ClipboardUnavailable => ERRORS[14],
            Self::ClipboardEmpty => ERRORS[15],
            Self::ClipboardTooLarge => ERRORS[16],
            Self::ClipboardError => ERRORS[17],
        }
    }

    pub fn message(self) -> &'static str {
        crate::lang::tr(self.message_key())
    }
}

impl fmt::Display for ShareError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message_key())
    }
}

impl std::error::Error for ShareError {}

pub fn detect_kind(code: &str) -> Option<ShareKind> {
    let s = code.trim();
    if s.starts_with(PREFIX_VEHICLE) {
        Some(ShareKind::Vehicle)
    } else if s.starts_with(PREFIX_OUTFIT) {
        Some(ShareKind::Outfit)
    } else if s.starts_with(PREFIX_SCENE) {
        Some(ShareKind::Scene)
    } else if s.starts_with(PREFIX_THEME) {
        Some(ShareKind::Theme)
    } else {
        None
    }
}

pub fn button_icons_from_name(name: &str) -> u8 {
    BUTTON_ICON_MODES
        .iter()
        .position(|mode| mode.eq_ignore_ascii_case(name))
        .unwrap_or(0) as u8
}

pub fn button_icons_name(mode: u8) -> &'static str {
    BUTTON_ICON_MODES
        .get(usize::from(mode))
        .copied()
        .unwrap_or(BUTTON_ICON_MODES[0])
}

fn is_safe_name_char(c: char) -> bool {
    !c.is_control()
        && !matches!(
            c,
            '\u{200E}'
                | '\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2066}'..='\u{2069}'
                | '\u{FEFF}'
        )
}

/// Sanitize a display name to printable non-control UTF-8 capped at 24 characters.
pub fn sanitize_name(raw: &str) -> String {
    let cleaned: String = raw.chars().filter(|&c| is_safe_name_char(c)).collect();
    let capped: String = cleaned.trim().chars().take(MAX_NAME_CHARS).collect();
    capped.trim_end().to_string()
}

// IEEE 802.3 reflected CRC-32 (polynomial 0xEDB8_8320).
fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if (crc & 1) != 0 {
                0xEDB8_8320 ^ (crc >> 1)
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

const B64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn b64url_encode(input: &[u8]) -> String {
    let out_len = (input.len() / 3) * 4
        + match input.len() % 3 {
            0 => 0,
            1 => 2,
            _ => 3,
        };
    let mut out = String::with_capacity(out_len);
    let mut chunks = input.chunks_exact(3);
    for c in &mut chunks {
        let n = (u32::from(c[0]) << 16) | (u32::from(c[1]) << 8) | u32::from(c[2]);
        out.push(B64_ALPHABET[((n >> 18) & 0x3F) as usize] as char);
        out.push(B64_ALPHABET[((n >> 12) & 0x3F) as usize] as char);
        out.push(B64_ALPHABET[((n >> 6) & 0x3F) as usize] as char);
        out.push(B64_ALPHABET[(n & 0x3F) as usize] as char);
    }
    match chunks.remainder() {
        [a] => {
            let n = u32::from(*a) << 16;
            out.push(B64_ALPHABET[((n >> 18) & 0x3F) as usize] as char);
            out.push(B64_ALPHABET[((n >> 12) & 0x3F) as usize] as char);
        }
        [a, b] => {
            let n = (u32::from(*a) << 16) | (u32::from(*b) << 8);
            out.push(B64_ALPHABET[((n >> 18) & 0x3F) as usize] as char);
            out.push(B64_ALPHABET[((n >> 12) & 0x3F) as usize] as char);
            out.push(B64_ALPHABET[((n >> 6) & 0x3F) as usize] as char);
        }
        _ => {}
    }
    out
}

fn b64url_val(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'-' => Some(62),
        b'_' => Some(63),
        _ => None,
    }
}

fn b64url_decode(s: &str, max_bytes: usize) -> Result<Vec<u8>, ShareError> {
    let bytes = s.as_bytes();
    if bytes.is_empty() {
        return Err(ShareError::Truncated);
    }
    let rem = bytes.len() % 4;
    if rem == 1 {
        return Err(ShareError::InvalidBase64);
    }
    let decoded_len = (bytes.len() / 4) * 3
        + match rem {
            0 => 0,
            2 => 1,
            3 => 2,
            _ => unreachable!(),
        };
    if decoded_len > max_bytes {
        return Err(ShareError::PayloadTooLarge);
    }

    let mut out = Vec::with_capacity(decoded_len);
    let mut chunks = bytes.chunks_exact(4);
    for c in &mut chunks {
        let a = b64url_val(c[0]).ok_or(ShareError::InvalidBase64)?;
        let b = b64url_val(c[1]).ok_or(ShareError::InvalidBase64)?;
        let d = b64url_val(c[2]).ok_or(ShareError::InvalidBase64)?;
        let e = b64url_val(c[3]).ok_or(ShareError::InvalidBase64)?;
        let n = (u32::from(a) << 18) | (u32::from(b) << 12) | (u32::from(d) << 6) | u32::from(e);
        out.push((n >> 16) as u8);
        out.push((n >> 8) as u8);
        out.push(n as u8);
    }
    match chunks.remainder() {
        [] => {}
        [c0, c1] => {
            let a = b64url_val(*c0).ok_or(ShareError::InvalidBase64)?;
            let b = b64url_val(*c1).ok_or(ShareError::InvalidBase64)?;
            if (b & 0x0F) != 0 {
                return Err(ShareError::InvalidBase64);
            }
            out.push((a << 2) | (b >> 4));
        }
        [c0, c1, c2] => {
            let a = b64url_val(*c0).ok_or(ShareError::InvalidBase64)?;
            let b = b64url_val(*c1).ok_or(ShareError::InvalidBase64)?;
            let d = b64url_val(*c2).ok_or(ShareError::InvalidBase64)?;
            if (d & 0x03) != 0 {
                return Err(ShareError::InvalidBase64);
            }
            let n = (u32::from(a) << 18) | (u32::from(b) << 12) | (u32::from(d) << 6);
            out.push((n >> 16) as u8);
            out.push((n >> 8) as u8);
        }
        _ => unreachable!(),
    }
    Ok(out)
}

fn wrap_frame(prefix: &str, payload: &[u8], max_bytes: usize) -> Result<String, ShareError> {
    let total = payload
        .len()
        .checked_add(MIN_FRAME_BYTES)
        .ok_or(ShareError::PayloadTooLarge)?;
    if total > max_bytes {
        return Err(ShareError::PayloadTooLarge);
    }
    let mut frame = Vec::with_capacity(total);
    frame.push(FORMAT_VERSION);
    frame.extend_from_slice(payload);
    let crc = crc32_ieee(&frame);
    frame.extend_from_slice(&crc.to_le_bytes());
    Ok(format!("{prefix}{}", b64url_encode(&frame)))
}

fn unwrap_frame(code: &str, prefix: &str, max_bytes: usize) -> Result<Vec<u8>, ShareError> {
    let trimmed = code.trim();
    let body = trimmed.strip_prefix(prefix).ok_or(ShareError::WrongPrefix)?;
    let frame = b64url_decode(body, max_bytes)?;
    if frame.len() < MIN_FRAME_BYTES {
        return Err(ShareError::Truncated);
    }
    let split = frame.len() - 4;
    let body_bytes = &frame[..split];
    let stored_crc = u32::from_le_bytes([
        frame[split],
        frame[split + 1],
        frame[split + 2],
        frame[split + 3],
    ]);
    if crc32_ieee(body_bytes) != stored_crc {
        return Err(ShareError::ChecksumMismatch);
    }
    let version = body_bytes[0];
    if version != FORMAT_VERSION {
        return Err(ShareError::UnsupportedVersion(version));
    }
    Ok(body_bytes[1..].to_vec())
}

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    fn read_bytes(&mut self, len: usize) -> Result<&'a [u8], ShareError> {
        let end = self.pos.checked_add(len).ok_or(ShareError::Truncated)?;
        if end > self.buf.len() {
            return Err(ShareError::Truncated);
        }
        let slice = &self.buf[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn read_u8(&mut self) -> Result<u8, ShareError> {
        Ok(self.read_bytes(1)?[0])
    }

    fn read_u16(&mut self) -> Result<u16, ShareError> {
        let b = self.read_bytes(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn read_u32(&mut self) -> Result<u32, ShareError> {
        let b = self.read_bytes(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_u64(&mut self) -> Result<u64, ShareError> {
        let b = self.read_bytes(8)?;
        Ok(u64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn read_f32(&mut self) -> Result<f32, ShareError> {
        Ok(f32::from_bits(self.read_u32()?))
    }

    fn read_name(&mut self) -> Result<String, ShareError> {
        let len = usize::from(self.read_u8()?);
        if len > MAX_NAME_WIRE_BYTES {
            return Err(ShareError::InvalidData);
        }
        let raw = self.read_bytes(len)?;
        let text = std::str::from_utf8(raw).map_err(|_| ShareError::InvalidUtf8)?;
        Ok(sanitize_name(text))
    }

    fn finish(&self) -> Result<(), ShareError> {
        if self.pos != self.buf.len() {
            return Err(ShareError::TrailingBytes);
        }
        Ok(())
    }
}

fn write_name(out: &mut Vec<u8>, raw: &str) {
    let clean = sanitize_name(raw);
    let bytes = clean.as_bytes();
    debug_assert!(bytes.len() <= MAX_NAME_WIRE_BYTES);
    out.push(bytes.len() as u8);
    out.extend_from_slice(bytes);
}

fn validate_scene_object(obj: &SharedSceneObject) -> Result<(), ShareError> {
    if obj.model == 0 {
        return Err(ShareError::InvalidModel);
    }
    if !obj
        .pos
        .iter()
        .all(|&x| x.is_finite() && x.abs() < MAX_WORLD_COORD)
    {
        return Err(ShareError::InvalidTransform);
    }
    if !obj
        .rot
        .iter()
        .all(|&a| a.is_finite() && (-180.0..=180.0).contains(&a))
    {
        return Err(ShareError::InvalidTransform);
    }
    Ok(())
}

fn validate_theme(t: &SharedTheme) -> Result<(), ShareError> {
    if t.theme >= THEME_COUNT
        || t.corner >= CORNER_COUNT
        || !VALID_SCALES.contains(&t.scale_pct)
        || !VALID_OPACITIES.contains(&t.opacity_pct)
        || usize::from(t.button_icons) >= BUTTON_ICON_MODES.len()
    {
        return Err(ShareError::InvalidData);
    }
    Ok(())
}

pub fn encode_vehicle(v: &SharedVehicle) -> Result<String, ShareError> {
    if v.model == 0 {
        return Err(ShareError::InvalidModel);
    }
    if v.parts.is_empty() {
        return Err(ShareError::EmptyCollection);
    }
    if v.parts.len() > MAX_VEHICLE_PARTS {
        return Err(ShareError::TooManyItems);
    }
    if v.parts.iter().any(|&h| h == 0) {
        return Err(ShareError::InvalidPart);
    }
    if v.colour == Some(0) || v.finish == Some(0) {
        return Err(ShareError::InvalidData);
    }

    let mut payload = Vec::with_capacity(32 + v.parts.len() * 4);
    write_name(&mut payload, &v.name);
    payload.extend_from_slice(&v.model.to_le_bytes());

    let mut flags = 0u8;
    if v.colour.is_some() {
        flags |= PAINT_FLAG_COLOUR;
    }
    if v.finish.is_some() {
        flags |= PAINT_FLAG_FINISH;
    }
    payload.push(flags);
    if let Some(c) = v.colour {
        payload.extend_from_slice(&c.to_le_bytes());
    }
    if let Some(f) = v.finish {
        payload.extend_from_slice(&f.to_le_bytes());
    }
    payload.extend_from_slice(&(v.parts.len() as u16).to_le_bytes());
    for &part in &v.parts {
        payload.extend_from_slice(&part.to_le_bytes());
    }

    wrap_frame(PREFIX_VEHICLE, &payload, MAX_VEHICLE_BYTES)
}

pub fn decode_vehicle(code: &str) -> Result<SharedVehicle, ShareError> {
    let payload = unwrap_frame(code, PREFIX_VEHICLE, MAX_VEHICLE_BYTES)?;
    let mut r = Reader::new(&payload);

    let name = r.read_name()?;
    let model = r.read_u64()?;
    if model == 0 {
        return Err(ShareError::InvalidModel);
    }

    let flags = r.read_u8()?;
    if (flags & !PAINT_FLAGS_MASK) != 0 {
        return Err(ShareError::InvalidData);
    }
    let colour = if (flags & PAINT_FLAG_COLOUR) != 0 {
        let c = r.read_u32()?;
        if c == 0 {
            return Err(ShareError::InvalidData);
        }
        Some(c)
    } else {
        None
    };
    let finish = if (flags & PAINT_FLAG_FINISH) != 0 {
        let f = r.read_u32()?;
        if f == 0 {
            return Err(ShareError::InvalidData);
        }
        Some(f)
    } else {
        None
    };

    let count = usize::from(r.read_u16()?);
    if count == 0 {
        return Err(ShareError::EmptyCollection);
    }
    if count > MAX_VEHICLE_PARTS {
        return Err(ShareError::TooManyItems);
    }
    if r.remaining() < count * 4 {
        return Err(ShareError::Truncated);
    }

    let mut parts = Vec::with_capacity(count);
    for _ in 0..count {
        let h = r.read_u32()?;
        if h == 0 {
            return Err(ShareError::InvalidPart);
        }
        parts.push(h);
    }
    r.finish()?;

    Ok(SharedVehicle {
        name,
        model,
        parts,
        colour,
        finish,
    })
}

pub fn encode_outfit(o: &SharedOutfit) -> Result<String, ShareError> {
    if o.model == 0 {
        return Err(ShareError::InvalidModel);
    }
    if o.items.is_empty() {
        return Err(ShareError::EmptyCollection);
    }
    if o.items.len() > MAX_OUTFIT_ITEMS {
        return Err(ShareError::TooManyItems);
    }
    if o.items.iter().any(|&(kit, _)| kit == 0) {
        return Err(ShareError::InvalidPart);
    }

    let mut payload = Vec::with_capacity(32 + o.items.len() * 8);
    write_name(&mut payload, &o.name);
    payload.extend_from_slice(&o.model.to_le_bytes());
    payload.extend_from_slice(&(o.items.len() as u16).to_le_bytes());
    for &(kit, var) in &o.items {
        payload.extend_from_slice(&kit.to_le_bytes());
        payload.extend_from_slice(&var.to_le_bytes());
    }

    wrap_frame(PREFIX_OUTFIT, &payload, MAX_OUTFIT_BYTES)
}

pub fn decode_outfit(code: &str) -> Result<SharedOutfit, ShareError> {
    let payload = unwrap_frame(code, PREFIX_OUTFIT, MAX_OUTFIT_BYTES)?;
    let mut r = Reader::new(&payload);

    let name = r.read_name()?;
    let model = r.read_u64()?;
    if model == 0 {
        return Err(ShareError::InvalidModel);
    }

    let count = usize::from(r.read_u16()?);
    if count == 0 {
        return Err(ShareError::EmptyCollection);
    }
    if count > MAX_OUTFIT_ITEMS {
        return Err(ShareError::TooManyItems);
    }
    if r.remaining() < count * 8 {
        return Err(ShareError::Truncated);
    }

    let mut items = Vec::with_capacity(count);
    for _ in 0..count {
        let kit = r.read_u32()?;
        let var = r.read_u32()?;
        if kit == 0 {
            return Err(ShareError::InvalidPart);
        }
        items.push((kit, var));
    }
    r.finish()?;

    Ok(SharedOutfit { name, model, items })
}

pub fn encode_scene(s: &SharedScene) -> Result<String, ShareError> {
    if s.objects.is_empty() {
        return Err(ShareError::EmptyCollection);
    }
    if s.objects.len() > MAX_SCENE_OBJECTS {
        return Err(ShareError::TooManyItems);
    }
    for obj in &s.objects {
        validate_scene_object(obj)?;
    }

    let mut payload = Vec::with_capacity(32 + s.objects.len() * 33);
    write_name(&mut payload, &s.name);
    payload.extend_from_slice(&(s.objects.len() as u16).to_le_bytes());
    for obj in &s.objects {
        payload.extend_from_slice(&obj.model.to_le_bytes());
        for &c in &obj.pos {
            payload.extend_from_slice(&c.to_bits().to_le_bytes());
        }
        for &a in &obj.rot {
            payload.extend_from_slice(&a.to_bits().to_le_bytes());
        }
        payload.push(u8::from(obj.frozen));
    }

    wrap_frame(PREFIX_SCENE, &payload, MAX_SCENE_BYTES)
}

pub fn decode_scene(code: &str) -> Result<SharedScene, ShareError> {
    let payload = unwrap_frame(code, PREFIX_SCENE, MAX_SCENE_BYTES)?;
    let mut r = Reader::new(&payload);

    let name = r.read_name()?;
    let count = usize::from(r.read_u16()?);
    if count == 0 {
        return Err(ShareError::EmptyCollection);
    }
    if count > MAX_SCENE_OBJECTS {
        return Err(ShareError::TooManyItems);
    }
    if r.remaining() < count * 33 {
        return Err(ShareError::Truncated);
    }

    let mut objects = Vec::with_capacity(count);
    for _ in 0..count {
        let model = r.read_u64()?;
        let pos = [r.read_f32()?, r.read_f32()?, r.read_f32()?];
        let rot = [r.read_f32()?, r.read_f32()?, r.read_f32()?];
        let frozen = match r.read_u8()? {
            0 => false,
            1 => true,
            _ => return Err(ShareError::InvalidData),
        };
        let obj = SharedSceneObject {
            model,
            pos,
            rot,
            frozen,
        };
        validate_scene_object(&obj)?;
        objects.push(obj);
    }
    r.finish()?;

    Ok(SharedScene { name, objects })
}

pub fn encode_theme(t: &SharedTheme) -> Result<String, ShareError> {
    validate_theme(t)?;
    let payload = [
        t.theme,
        t.corner,
        t.scale_pct,
        t.opacity_pct,
        t.button_icons,
    ];
    wrap_frame(PREFIX_THEME, &payload, MAX_THEME_BYTES)
}

pub fn decode_theme(code: &str) -> Result<SharedTheme, ShareError> {
    let payload = unwrap_frame(code, PREFIX_THEME, MAX_THEME_BYTES)?;
    let mut r = Reader::new(&payload);

    let t = SharedTheme {
        theme: r.read_u8()?,
        corner: r.read_u8()?,
        scale_pct: r.read_u8()?,
        opacity_pct: r.read_u8()?,
        button_icons: r.read_u8()?,
    };
    r.finish()?;
    validate_theme(&t)?;
    Ok(t)
}

// ---------------------------------------------------------------------------
// Win32 Unicode Clipboard Helpers
// ---------------------------------------------------------------------------

const CF_UNICODETEXT: u32 = 13;

#[link(name = "user32")]
unsafe extern "system" {
    fn OpenClipboard(h_wnd_new_owner: HWND) -> BOOL;
    fn CloseClipboard() -> BOOL;
    fn EmptyClipboard() -> BOOL;
    fn GetClipboardData(u_format: u32) -> HANDLE;
    fn SetClipboardData(u_format: u32, h_mem: HANDLE) -> HANDLE;
}

struct ClipboardGuard;

impl ClipboardGuard {
    fn open(owner: HWND) -> Result<Self, ShareError> {
        for attempt in 0..5 {
            if unsafe { OpenClipboard(owner) } != 0 {
                return Ok(Self);
            }
            if attempt < 4 {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
        Err(ShareError::ClipboardUnavailable)
    }
}

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

struct GlobalLockGuard {
    handle: HGLOBAL,
    ptr: *mut c_void,
}

impl GlobalLockGuard {
    unsafe fn lock(handle: HGLOBAL) -> Option<Self> {
        let ptr = unsafe { GlobalLock(handle) };
        if ptr.is_null() {
            None
        } else {
            Some(Self { handle, ptr })
        }
    }
}

impl Drop for GlobalLockGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = GlobalUnlock(self.handle);
        }
    }
}

struct OwnedGlobalMem(HGLOBAL);

impl OwnedGlobalMem {
    fn alloc(bytes: usize) -> Result<Self, ShareError> {
        let handle = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes) };
        if handle.is_null() {
            Err(ShareError::ClipboardError)
        } else {
            Ok(Self(handle))
        }
    }

    fn into_raw(self) -> HGLOBAL {
        let handle = self.0;
        std::mem::forget(self);
        handle
    }
}

impl Drop for OwnedGlobalMem {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = GlobalFree(self.0);
            }
        }
    }
}

#[derive(Clone)]
struct RawUtf16Iter {
    ptr: *const u16,
    len: usize,
    idx: usize,
}

impl Iterator for RawUtf16Iter {
    type Item = u16;

    fn next(&mut self) -> Option<u16> {
        if self.idx >= self.len {
            return None;
        }
        let unit = unsafe { std::ptr::read_unaligned(self.ptr.add(self.idx)) };
        self.idx += 1;
        Some(unit)
    }
}

fn decode_clipboard_utf16<I>(units: I) -> Result<String, ShareError>
where
    I: Iterator<Item = u16> + Clone,
{
    // Pass 1: measure exact UTF-8 byte length while enforcing the 32 KB cap
    // before performing any heap allocation.
    let mut utf8_len = 0usize;
    let mut unit_count = 0usize;
    for res in char::decode_utf16(
        units
            .clone()
            .take_while(|&u| u != 0)
            .take(MAX_CLIPBOARD_BYTES + 2),
    ) {
        let ch = res.map_err(|_| ShareError::InvalidUtf8)?;
        utf8_len = utf8_len.saturating_add(ch.len_utf8());
        if utf8_len > MAX_CLIPBOARD_BYTES {
            return Err(ShareError::ClipboardTooLarge);
        }
        unit_count += ch.len_utf16();
    }
    if utf8_len == 0 {
        return Err(ShareError::ClipboardEmpty);
    }

    // Pass 2: decode into an exact-sized UTF-8 String.
    let mut out = String::with_capacity(utf8_len);
    for res in char::decode_utf16(units.take_while(|&u| u != 0).take(unit_count)) {
        let ch = res.map_err(|_| ShareError::InvalidUtf8)?;
        out.push(ch);
    }
    Ok(out)
}

// EmptyClipboard transfers ownership to the HWND passed to OpenClipboard.
// Without a window the write can fail after erasing the previous contents.
fn write_owner(window: Option<HWND>) -> Result<HWND, ShareError> {
    window.filter(|h| !h.is_null()).ok_or(ShareError::ClipboardUnavailable)
}

pub fn copy_to_clipboard(text: &str) -> Result<(), ShareError> {
    if text.len() > MAX_CLIPBOARD_BYTES {
        return Err(ShareError::ClipboardTooLarge);
    }
    if text.contains('\0') {
        return Err(ShareError::InvalidData);
    }

    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let byte_len = wide
        .len()
        .checked_mul(std::mem::size_of::<u16>())
        .ok_or(ShareError::ClipboardTooLarge)?;

    let mem = OwnedGlobalMem::alloc(byte_len)?;
    {
        let lock = unsafe { GlobalLockGuard::lock(mem.0) }.ok_or(ShareError::ClipboardError)?;
        unsafe {
            std::ptr::copy_nonoverlapping(
                wide.as_ptr().cast::<u8>(),
                lock.ptr.cast::<u8>(),
                byte_len,
            );
        }
    } // GlobalUnlock runs before SetClipboardData.

    let owner = write_owner(crate::shot::game_window())?;
    let _clip = ClipboardGuard::open(owner)?;
    if unsafe { EmptyClipboard() } == 0 {
        return Err(ShareError::ClipboardError);
    }
    let set = unsafe { SetClipboardData(CF_UNICODETEXT, mem.0 as HANDLE) };
    if set.is_null() {
        return Err(ShareError::ClipboardError);
    }
    // Windows now owns the global memory handle; do not call GlobalFree.
    let _ = mem.into_raw();
    Ok(())
}

pub fn read_from_clipboard() -> Result<String, ShareError> {
    let _clip = ClipboardGuard::open(std::ptr::null_mut())?;
    let handle = unsafe { GetClipboardData(CF_UNICODETEXT) };
    if handle.is_null() {
        return Err(ShareError::ClipboardEmpty);
    }
    let hmem = handle as HGLOBAL;
    let raw_bytes = unsafe { GlobalSize(hmem) };
    let total_units = raw_bytes / std::mem::size_of::<u16>();
    if total_units == 0 {
        return Err(ShareError::ClipboardEmpty);
    }
    let lock = unsafe { GlobalLockGuard::lock(hmem) }.ok_or(ShareError::ClipboardError)?;
    let iter = RawUtf16Iter {
        ptr: lock.ptr.cast::<u16>().cast_const(),
        len: total_units,
        idx: 0,
    };
    decode_clipboard_utf16(iter)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw_frame(prefix: &str, version: u8, payload: &[u8]) -> String {
        let mut frame = Vec::with_capacity(1 + payload.len() + 4);
        frame.push(version);
        frame.extend_from_slice(payload);
        let crc = crc32_ieee(&frame);
        frame.extend_from_slice(&crc.to_le_bytes());
        format!("{prefix}{}", b64url_encode(&frame))
    }

    fn flip_frame_bit(code: &str, prefix: &str, byte_idx: usize, bit: u8) -> String {
        let body = code.strip_prefix(prefix).unwrap();
        let mut raw = b64url_decode(body, MAX_SCENE_BYTES).unwrap();
        raw[byte_idx] ^= 1u8 << bit;
        format!("{prefix}{}", b64url_encode(&raw))
    }

    fn sample_vehicle() -> SharedVehicle {
        SharedVehicle {
            name: "Vice Cruiser".into(),
            model: 0xDEAD_BEEF_CAFE_0001,
            parts: vec![0x1111_2222, 0x3333_4444, 0x5555_6666],
            colour: Some(0x1A2B_3C4D),
            finish: Some(0x5E6F_7080),
        }
    }

    fn sample_outfit() -> SharedOutfit {
        SharedOutfit {
            name: "Beach Fit".into(),
            model: 0x0123_4567_89AB_CDEF,
            items: vec![(0xAAAA_0001, 0), (0xBBBB_0002, 7), (0xCCCC_0003, 42)],
        }
    }

    fn sample_scene() -> SharedScene {
        SharedScene {
            name: "Boardwalk 1".into(),
            objects: vec![
                SharedSceneObject {
                    model: 0x1000_0000_0000_0001,
                    pos: [1253.75, -138.25, 14.5],
                    rot: [0.0, -17.5, 180.0],
                    frozen: true,
                },
                SharedSceneObject {
                    model: 0x2000_0000_0000_0002,
                    pos: [-420.125, 88.0, 2.25],
                    rot: [-180.0, 90.0, -45.25],
                    frozen: false,
                },
            ],
        }
    }

    fn sample_theme() -> SharedTheme {
        SharedTheme {
            theme: 4,
            corner: 1,
            scale_pct: 120,
            opacity_pct: 85,
            button_icons: 2,
        }
    }

    #[test]
    fn crc32_ieee_matches_standard_vector() {
        assert_eq!(crc32_ieee(b""), 0x0000_0000);
        assert_eq!(crc32_ieee(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn base64url_round_trip_and_strict_rejections() {
        let cases: &[(&[u8], &str)] = &[
            (b"f", "Zg"),
            (b"fo", "Zm8"),
            (b"foo", "Zm9v"),
            (b"foob", "Zm9vYg"),
            (b"fooba", "Zm9vYmE"),
            (b"foobar", "Zm9vYmFy"),
            (b"\xFB\xFF\xFE", "-__-"),
        ];
        for &(raw, expected) in cases {
            assert_eq!(b64url_encode(raw), expected);
            assert_eq!(b64url_decode(expected, 64).unwrap(), raw);
        }
        assert_eq!(b64url_decode("", 64), Err(ShareError::Truncated));
        for bad in ["A", "Zg==", "Zm8=", "Zm+v", "Zm/v", "Zm 9v", "Zm\n9v", "Zh", "Zm9"] {
            assert_eq!(b64url_decode(bad, 64), Err(ShareError::InvalidBase64), "{bad:?}");
        }
        assert_eq!(b64url_decode("Zm9vYmFy", 5), Err(ShareError::PayloadTooLarge));
    }

    #[test]
    fn vehicle_round_trip_and_validation() {
        let variants = [
            sample_vehicle(),
            SharedVehicle { colour: None, ..sample_vehicle() },
            SharedVehicle { finish: None, ..sample_vehicle() },
            SharedVehicle { colour: None, finish: None, name: String::new(), ..sample_vehicle() },
            SharedVehicle {
                name: "Max Parts".into(),
                model: 0x42,
                parts: (1..=MAX_VEHICLE_PARTS as u32).collect(),
                colour: Some(0x99),
                finish: None,
            },
        ];
        for v in variants {
            let code = encode_vehicle(&v).unwrap();
            assert!(code.starts_with(PREFIX_VEHICLE));
            assert!(!code.contains(['=', '+', '/']));
            assert_eq!(decode_vehicle(&code).unwrap(), v);
        }

        assert_eq!(
            encode_vehicle(&SharedVehicle { model: 0, ..sample_vehicle() }),
            Err(ShareError::InvalidModel)
        );
        assert_eq!(
            encode_vehicle(&SharedVehicle { parts: vec![], ..sample_vehicle() }),
            Err(ShareError::EmptyCollection)
        );
        assert_eq!(
            encode_vehicle(&SharedVehicle {
                parts: (1..=(MAX_VEHICLE_PARTS as u32 + 1)).collect(),
                ..sample_vehicle()
            }),
            Err(ShareError::TooManyItems)
        );
        assert_eq!(
            encode_vehicle(&SharedVehicle { parts: vec![1, 0, 2], ..sample_vehicle() }),
            Err(ShareError::InvalidPart)
        );
        assert_eq!(
            encode_vehicle(&SharedVehicle { colour: Some(0), ..sample_vehicle() }),
            Err(ShareError::InvalidData)
        );
        assert_eq!(
            encode_vehicle(&SharedVehicle { finish: Some(0), ..sample_vehicle() }),
            Err(ShareError::InvalidData)
        );
    }

    #[test]
    fn outfit_round_trip_and_validation() {
        let o = sample_outfit();
        let code = encode_outfit(&o).unwrap();
        assert!(code.starts_with(PREFIX_OUTFIT));
        assert_eq!(decode_outfit(&code).unwrap(), o);

        let max_o = SharedOutfit {
            name: "Full Wardrobe".into(),
            model: 0xBEEF,
            items: (1..=MAX_OUTFIT_ITEMS as u32).map(|k| (k, k % 5)).collect(),
        };
        let max_code = encode_outfit(&max_o).unwrap();
        assert_eq!(decode_outfit(&max_code).unwrap(), max_o);

        assert_eq!(
            encode_outfit(&SharedOutfit { model: 0, ..sample_outfit() }),
            Err(ShareError::InvalidModel)
        );
        assert_eq!(
            encode_outfit(&SharedOutfit { items: vec![], ..sample_outfit() }),
            Err(ShareError::EmptyCollection)
        );
        assert_eq!(
            encode_outfit(&SharedOutfit {
                items: (1..=(MAX_OUTFIT_ITEMS as u32 + 1)).map(|k| (k, 0)).collect(),
                ..sample_outfit()
            }),
            Err(ShareError::TooManyItems)
        );
        assert_eq!(
            encode_outfit(&SharedOutfit { items: vec![(0, 3)], ..sample_outfit() }),
            Err(ShareError::InvalidPart)
        );
    }

    #[test]
    fn scene_round_trip_and_max_capacity() {
        let s = sample_scene();
        let code = encode_scene(&s).unwrap();
        assert!(code.starts_with(PREFIX_SCENE));
        assert_eq!(decode_scene(&code).unwrap(), s);

        let max_s = SharedScene {
            name: String::new(),
            objects: (0..MAX_SCENE_OBJECTS)
                .map(|i| SharedSceneObject {
                    model: (i as u64) + 1,
                    pos: [i as f32 * 1.5, -(i as f32), 10.0],
                    rot: [0.0, 0.0, ((i * 5) % 180) as f32],
                    frozen: i % 2 == 0,
                })
                .collect(),
        };
        let max_code = encode_scene(&max_s).unwrap();
        assert_eq!(decode_scene(&max_code).unwrap(), max_s);
    }

    #[test]
    fn theme_round_trip_and_validation() {
        for theme in 0..THEME_COUNT {
            for corner in 0..CORNER_COUNT {
                let t = SharedTheme {
                    theme,
                    corner,
                    scale_pct: VALID_SCALES[(usize::from(theme) + usize::from(corner)) % VALID_SCALES.len()],
                    opacity_pct: VALID_OPACITIES[usize::from(theme) % VALID_OPACITIES.len()],
                    button_icons: (theme + corner) % (BUTTON_ICON_MODES.len() as u8),
                };
                let code = encode_theme(&t).unwrap();
                assert!(code.starts_with(PREFIX_THEME));
                assert_eq!(decode_theme(&code).unwrap(), t);
            }
        }
        for (idx, name) in BUTTON_ICON_MODES.iter().enumerate() {
            assert_eq!(button_icons_from_name(name), idx as u8);
            assert_eq!(button_icons_from_name(&name.to_lowercase()), idx as u8);
            assert_eq!(button_icons_name(idx as u8), *name);
        }
        assert_eq!(button_icons_from_name("unknown"), 0);
        assert_eq!(button_icons_name(99), "Auto");

        for bad in [
            SharedTheme { theme: THEME_COUNT, ..sample_theme() },
            SharedTheme { corner: CORNER_COUNT, ..sample_theme() },
            SharedTheme { scale_pct: 85, ..sample_theme() },
            SharedTheme { opacity_pct: 55, ..sample_theme() },
            SharedTheme { button_icons: 4, ..sample_theme() },
        ] {
            assert_eq!(encode_theme(&bad), Err(ShareError::InvalidData));
            let raw = raw_frame(
                PREFIX_THEME,
                FORMAT_VERSION,
                &[bad.theme, bad.corner, bad.scale_pct, bad.opacity_pct, bad.button_icons],
            );
            assert_eq!(decode_theme(&raw), Err(ShareError::InvalidData));
        }
    }

    #[test]
    fn bit_flips_rejected_by_crc32_for_all_code_types() {
        let veh = encode_vehicle(&sample_vehicle()).unwrap();
        let out = encode_outfit(&sample_outfit()).unwrap();
        let scn = encode_scene(&sample_scene()).unwrap();
        let thm = encode_theme(&sample_theme()).unwrap();

        let veh_len = b64url_decode(veh.strip_prefix(PREFIX_VEHICLE).unwrap(), MAX_VEHICLE_BYTES).unwrap().len();
        for pos in [0, 1, veh_len / 2, veh_len - 5, veh_len - 1] {
            assert_eq!(
                decode_vehicle(&flip_frame_bit(&veh, PREFIX_VEHICLE, pos, 3)),
                Err(ShareError::ChecksumMismatch)
            );
        }
        let out_len = b64url_decode(out.strip_prefix(PREFIX_OUTFIT).unwrap(), MAX_OUTFIT_BYTES).unwrap().len();
        for pos in [0, 2, out_len / 2, out_len - 1] {
            assert_eq!(
                decode_outfit(&flip_frame_bit(&out, PREFIX_OUTFIT, pos, 1)),
                Err(ShareError::ChecksumMismatch)
            );
        }
        let scn_len = b64url_decode(scn.strip_prefix(PREFIX_SCENE).unwrap(), MAX_SCENE_BYTES).unwrap().len();
        for pos in [0, 1, scn_len / 2, scn_len - 1] {
            assert_eq!(
                decode_scene(&flip_frame_bit(&scn, PREFIX_SCENE, pos, 5)),
                Err(ShareError::ChecksumMismatch)
            );
        }
        let thm_len = b64url_decode(thm.strip_prefix(PREFIX_THEME).unwrap(), MAX_THEME_BYTES).unwrap().len();
        for pos in [0, 1, 3, thm_len - 1] {
            assert_eq!(
                decode_theme(&flip_frame_bit(&thm, PREFIX_THEME, pos, 0)),
                Err(ShareError::ChecksumMismatch)
            );
        }
    }

    #[test]
    fn wrong_prefix_and_kind_detection() {
        let veh = encode_vehicle(&sample_vehicle()).unwrap();
        let out = encode_outfit(&sample_outfit()).unwrap();
        let scn = encode_scene(&sample_scene()).unwrap();
        let thm = encode_theme(&sample_theme()).unwrap();

        assert_eq!(detect_kind(&veh), Some(ShareKind::Vehicle));
        assert_eq!(detect_kind(&format!("  \n{out}\r\n ")), Some(ShareKind::Outfit));
        assert_eq!(detect_kind(&scn), Some(ShareKind::Scene));
        assert_eq!(detect_kind(&thm), Some(ShareKind::Theme));
        assert_eq!(detect_kind("MKUNKNOWN1-AAAA"), None);
        assert_eq!(detect_kind(""), None);

        assert_eq!(decode_vehicle(&out), Err(ShareError::WrongPrefix));
        assert_eq!(decode_outfit(&scn), Err(ShareError::WrongPrefix));
        assert_eq!(decode_scene(&thm), Err(ShareError::WrongPrefix));
        assert_eq!(decode_theme(&veh), Err(ShareError::WrongPrefix));
        assert_eq!(decode_vehicle(&veh.to_lowercase()), Err(ShareError::WrongPrefix));
        assert_eq!(decode_vehicle(""), Err(ShareError::WrongPrefix));
    }

    #[test]
    fn truncated_trailing_version_and_oversized_payloads_rejected() {
        assert_eq!(decode_vehicle(PREFIX_VEHICLE), Err(ShareError::Truncated));
        assert_eq!(decode_theme(&format!("{PREFIX_THEME}AAAA")), Err(ShareError::Truncated));

        // Truncated theme (only 4 payload bytes instead of 5), with valid CRC.
        let short_theme = raw_frame(PREFIX_THEME, FORMAT_VERSION, &[0, 0, 100, 90]);
        assert_eq!(decode_theme(&short_theme), Err(ShareError::Truncated));

        // Valid theme + 1 trailing byte, with valid CRC.
        let extra_theme = raw_frame(PREFIX_THEME, FORMAT_VERSION, &[0, 0, 100, 90, 0, 0xFF]);
        assert_eq!(decode_theme(&extra_theme), Err(ShareError::TrailingBytes));

        // Unsupported version byte with valid CRC.
        let future_theme = raw_frame(PREFIX_THEME, 2, &[0, 0, 100, 90, 0]);
        assert_eq!(decode_theme(&future_theme), Err(ShareError::UnsupportedVersion(2)));

        // Reserved paint flags set in vehicle payload.
        let mut bad_veh = vec![0u8]; // empty name
        bad_veh.extend_from_slice(&1u64.to_le_bytes());
        bad_veh.push(0x04); // reserved flag bit
        bad_veh.extend_from_slice(&1u16.to_le_bytes());
        bad_veh.extend_from_slice(&1u32.to_le_bytes());
        let bad_veh_code = raw_frame(PREFIX_VEHICLE, FORMAT_VERSION, &bad_veh);
        assert_eq!(decode_vehicle(&bad_veh_code), Err(ShareError::InvalidData));

        // Oversized payloads exceeding 4 KB (small types) and 16 KB (scene).
        let over_small = format!("{PREFIX_VEHICLE}{}", "A".repeat((MAX_VEHICLE_BYTES / 3 + 1) * 4));
        assert_eq!(decode_vehicle(&over_small), Err(ShareError::PayloadTooLarge));
        let over_theme = format!("{PREFIX_THEME}{}", "A".repeat((MAX_THEME_BYTES / 3 + 1) * 4));
        assert_eq!(decode_theme(&over_theme), Err(ShareError::PayloadTooLarge));
        let over_scene = format!("{PREFIX_SCENE}{}", "A".repeat((MAX_SCENE_BYTES / 3 + 1) * 4));
        assert_eq!(decode_scene(&over_scene), Err(ShareError::PayloadTooLarge));
    }

    #[test]
    fn scene_rejects_non_finite_and_out_of_world_transforms() {
        let bad_objects = [
            SharedSceneObject { model: 1, pos: [f32::NAN, 0.0, 0.0], rot: [0.0; 3], frozen: true },
            SharedSceneObject { model: 1, pos: [0.0, f32::INFINITY, 0.0], rot: [0.0; 3], frozen: true },
            SharedSceneObject { model: 1, pos: [0.0, 0.0, f32::NEG_INFINITY], rot: [0.0; 3], frozen: true },
            SharedSceneObject { model: 1, pos: [MAX_WORLD_COORD, 0.0, 0.0], rot: [0.0; 3], frozen: true },
            SharedSceneObject { model: 1, pos: [-150_000.0, 0.0, 0.0], rot: [0.0; 3], frozen: true },
            SharedSceneObject { model: 1, pos: [0.0; 3], rot: [f32::NAN, 0.0, 0.0], frozen: true },
            SharedSceneObject { model: 1, pos: [0.0; 3], rot: [0.0, f32::INFINITY, 0.0], frozen: true },
            SharedSceneObject { model: 1, pos: [0.0; 3], rot: [0.0, 0.0, 180.5], frozen: true },
            SharedSceneObject { model: 1, pos: [0.0; 3], rot: [-181.0, 0.0, 0.0], frozen: true },
        ];
        for obj in bad_objects {
            let scene = SharedScene { name: "Bad".into(), objects: vec![obj] };
            assert_eq!(encode_scene(&scene), Err(ShareError::InvalidTransform));

            let mut payload = vec![0u8]; // empty name
            payload.extend_from_slice(&1u16.to_le_bytes());
            payload.extend_from_slice(&obj.model.to_le_bytes());
            for &c in &obj.pos {
                payload.extend_from_slice(&c.to_bits().to_le_bytes());
            }
            for &a in &obj.rot {
                payload.extend_from_slice(&a.to_bits().to_le_bytes());
            }
            payload.push(u8::from(obj.frozen));
            let code = raw_frame(PREFIX_SCENE, FORMAT_VERSION, &payload);
            assert_eq!(decode_scene(&code), Err(ShareError::InvalidTransform));
        }

        // Invalid frozen flag byte (2 instead of 0/1) on the wire.
        let mut payload = vec![0u8];
        payload.extend_from_slice(&1u16.to_le_bytes());
        payload.extend_from_slice(&1u64.to_le_bytes());
        payload.extend_from_slice(&[0u8; 24]);
        payload.push(2u8);
        let code = raw_frame(PREFIX_SCENE, FORMAT_VERSION, &payload);
        assert_eq!(decode_scene(&code), Err(ShareError::InvalidData));
    }

    #[test]
    fn scene_rejects_empty_and_over_64_objects() {
        let empty = SharedScene { name: "Empty".into(), objects: vec![] };
        assert_eq!(encode_scene(&empty), Err(ShareError::EmptyCollection));
        let raw_empty = raw_frame(PREFIX_SCENE, FORMAT_VERSION, &[0, 0, 0]);
        assert_eq!(decode_scene(&raw_empty), Err(ShareError::EmptyCollection));

        let too_many = SharedScene {
            name: "Too Big".into(),
            objects: (0..=MAX_SCENE_OBJECTS)
                .map(|i| SharedSceneObject {
                    model: (i as u64) + 1,
                    pos: [0.0; 3],
                    rot: [0.0; 3],
                    frozen: true,
                })
                .collect(),
        };
        assert_eq!(encode_scene(&too_many), Err(ShareError::TooManyItems));

        // Forged header claiming 65 objects without even carrying them must fail
        // with TooManyItems before allocating.
        let mut raw_header = vec![0u8];
        raw_header.extend_from_slice(&((MAX_SCENE_OBJECTS + 1) as u16).to_le_bytes());
        let forged = raw_frame(PREFIX_SCENE, FORMAT_VERSION, &raw_header);
        assert_eq!(decode_scene(&forged), Err(ShareError::TooManyItems));
    }

    #[test]
    fn control_char_name_sanitization_and_utf8_checks() {
        assert_eq!(sanitize_name("  \x00Vice\x1B\n\r\t City\u{007F}\u{202E}  "), "Vice City");
        assert_eq!(
            sanitize_name("123456789012345678901234567890"),
            "123456789012345678901234"
        );
        assert_eq!(sanitize_name("  Café 東京  "), "Café 東京");

        let mut v = sample_vehicle();
        v.name = "  \x07Drift\nKing\x1B01234567890123456789  ".into();
        let code = encode_vehicle(&v).unwrap();
        let decoded = decode_vehicle(&code).unwrap();
        assert_eq!(decoded.name, "DriftKing012345678901234");
        assert!(decoded.name.chars().count() <= MAX_NAME_CHARS);
        assert!(!decoded.name.chars().any(char::is_control));

        // Untrusted wire payload with embedded control chars and >24 chars.
        let dirty = b"\x00\x1B  Untrusted\r\nName_123456789012345  ";
        let mut payload = Vec::new();
        payload.push(dirty.len() as u8);
        payload.extend_from_slice(dirty);
        payload.extend_from_slice(&0x99u64.to_le_bytes());
        payload.push(0); // no paint
        payload.extend_from_slice(&1u16.to_le_bytes());
        payload.extend_from_slice(&0x55u32.to_le_bytes());
        let wire_code = raw_frame(PREFIX_VEHICLE, FORMAT_VERSION, &payload);
        let wire_veh = decode_vehicle(&wire_code).unwrap();
        assert_eq!(wire_veh.name, "UntrustedName_1234567890");

        // Invalid UTF-8 in wire name field.
        let mut bad_utf8 = vec![2u8, 0xFF, 0xFE];
        bad_utf8.extend_from_slice(&1u64.to_le_bytes());
        bad_utf8.push(0);
        bad_utf8.extend_from_slice(&1u16.to_le_bytes());
        bad_utf8.extend_from_slice(&1u32.to_le_bytes());
        let bad_utf8_code = raw_frame(PREFIX_VEHICLE, FORMAT_VERSION, &bad_utf8);
        assert_eq!(decode_vehicle(&bad_utf8_code), Err(ShareError::InvalidUtf8));

        // Oversized wire name length (> 128 bytes).
        let mut long_name = vec![(MAX_NAME_WIRE_BYTES + 1) as u8];
        long_name.extend(std::iter::repeat_n(b'a', MAX_NAME_WIRE_BYTES + 1));
        long_name.extend_from_slice(&1u64.to_le_bytes());
        long_name.push(0);
        long_name.extend_from_slice(&1u16.to_le_bytes());
        long_name.extend_from_slice(&1u32.to_le_bytes());
        let long_name_code = raw_frame(PREFIX_VEHICLE, FORMAT_VERSION, &long_name);
        assert_eq!(decode_vehicle(&long_name_code), Err(ShareError::InvalidData));
    }

    #[test]
    fn whitespace_wrapped_paste_accepted_but_internal_whitespace_rejected() {
        let veh = sample_vehicle();
        let out = sample_outfit();
        let scn = sample_scene();
        let thm = sample_theme();

        let veh_code = encode_vehicle(&veh).unwrap();
        let out_code = encode_outfit(&out).unwrap();
        let scn_code = encode_scene(&scn).unwrap();
        let thm_code = encode_theme(&thm).unwrap();

        assert_eq!(decode_vehicle(&format!("  \r\n\t{veh_code}\n  ")).unwrap(), veh);
        assert_eq!(decode_outfit(&format!("\n{out_code}\r\n")).unwrap(), out);
        assert_eq!(decode_scene(&format!("\t {scn_code} \t")).unwrap(), scn);
        assert_eq!(decode_theme(&format!("   {thm_code}\n")).unwrap(), thm);

        let split_pos = PREFIX_VEHICLE.len() + 2;
        let broken = format!("{} {}", &veh_code[..split_pos], &veh_code[split_pos..]);
        assert_eq!(decode_vehicle(&broken), Err(ShareError::InvalidBase64));
    }

    #[test]
    fn clipboard_write_requires_a_game_window_before_emptying() {
        assert_eq!(write_owner(None), Err(ShareError::ClipboardUnavailable));
        assert_eq!(write_owner(Some(std::ptr::null_mut())), Err(ShareError::ClipboardUnavailable));
        let window = std::ptr::dangling_mut::<u8>().cast();
        assert_eq!(write_owner(Some(window)), Ok(window));
    }

    #[test]
    fn clipboard_utf16_decoding_respects_nul_limits_and_surrogates() {
        let with_tail: Vec<u16> = "MKTHEME1-test\0IGNORED".encode_utf16().collect();
        assert_eq!(decode_clipboard_utf16(with_tail.into_iter()).unwrap(), "MKTHEME1-test");

        let no_nul: Vec<u16> = "MKVEH1-abc".encode_utf16().collect();
        assert_eq!(decode_clipboard_utf16(no_nul.into_iter()).unwrap(), "MKVEH1-abc");

        assert_eq!(decode_clipboard_utf16(std::iter::empty()), Err(ShareError::ClipboardEmpty));
        assert_eq!(decode_clipboard_utf16([0u16, b'x' as u16].into_iter()), Err(ShareError::ClipboardEmpty));

        let exact_cap: Vec<u16> = std::iter::repeat_n(b'A' as u16, MAX_CLIPBOARD_BYTES)
            .chain(std::iter::once(0))
            .collect();
        assert_eq!(decode_clipboard_utf16(exact_cap.into_iter()).unwrap().len(), MAX_CLIPBOARD_BYTES);

        let over_cap: Vec<u16> = std::iter::repeat_n(b'A' as u16, MAX_CLIPBOARD_BYTES + 1).collect();
        assert_eq!(decode_clipboard_utf16(over_cap.into_iter()), Err(ShareError::ClipboardTooLarge));

        // Surrogate pair sitting right past the 32 KB ASCII boundary reports ClipboardTooLarge, not InvalidUtf8.
        let boundary_surrogate: Vec<u16> = std::iter::repeat_n(b'A' as u16, MAX_CLIPBOARD_BYTES)
            .chain("😀".encode_utf16())
            .chain(std::iter::once(0))
            .collect();
        assert_eq!(
            decode_clipboard_utf16(boundary_surrogate.into_iter()),
            Err(ShareError::ClipboardTooLarge)
        );

        // 3-byte UTF-8 characters exceed 32 KB well before 32,768 UTF-16 units.
        let over_utf8: Vec<u16> = std::iter::repeat_n(0x6771u16, (MAX_CLIPBOARD_BYTES / 3) + 2).collect();
        assert_eq!(decode_clipboard_utf16(over_utf8.into_iter()), Err(ShareError::ClipboardTooLarge));

        // Valid surrogate pair (non-BMP character) decodes; lone surrogate fails.
        let pair: Vec<u16> = "A😀B\0".encode_utf16().collect();
        assert_eq!(decode_clipboard_utf16(pair.into_iter()).unwrap(), "A😀B");
        assert_eq!(decode_clipboard_utf16([0xD800u16, 0].into_iter()), Err(ShareError::InvalidUtf8));
    }

    #[test]
    fn all_error_variants_match_localization_table() {
        let all = [
            ShareError::WrongPrefix,
            ShareError::InvalidBase64,
            ShareError::PayloadTooLarge,
            ShareError::Truncated,
            ShareError::TrailingBytes,
            ShareError::ChecksumMismatch,
            ShareError::UnsupportedVersion(9),
            ShareError::InvalidUtf8,
            ShareError::InvalidModel,
            ShareError::InvalidPart,
            ShareError::EmptyCollection,
            ShareError::TooManyItems,
            ShareError::InvalidTransform,
            ShareError::InvalidData,
            ShareError::ClipboardUnavailable,
            ShareError::ClipboardEmpty,
            ShareError::ClipboardTooLarge,
            ShareError::ClipboardError,
        ];
        assert_eq!(all.len(), ERRORS.len());
        for err in all {
            assert!(ERRORS.contains(&err.message_key()));
            assert_eq!(err.to_string(), err.message_key());
        }
    }
}
