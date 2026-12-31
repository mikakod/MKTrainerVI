//! Stereo 10-band Audio EQ Cookbook biquad equalizer for Custom Radio.
//!
//! Pure-Rust, zero-dependency, audio-thread safe DSP:
//! - Standard ISO 10-band center frequencies:
//!   `31 Hz, 62 Hz, 125 Hz, 250 Hz, 500 Hz, 1 kHz, 2 kHz, 4 kHz, 8 kHz, 16 kHz`
//!   (low-shelf on 31 Hz, 1-octave peaking EQ on 62 Hz..8 kHz, high-shelf on 16 kHz).
//! - Gain range `-12..=+12 dB` in integer dB steps.
//! - Lock-free seqlock-style atomic parameter sync so the audio thread never locks,
//!   never allocates, and only recomputes coefficients when gains or sample rate change.
//! - Double-precision (`f64`) Transposed Direct Form II biquads eliminate low-frequency
//!   coefficient quantization noise at 31 Hz / 62 Hz.
//! - Exact bit-for-bit bypass when flat (all bands 0 dB); denormal flushing, NaN/Inf
//!   state recovery, and C1-continuous `tanh` soft output limiting when active.

use crate::lang::tr;
use std::f64::consts::{SQRT_2, TAU};
use std::sync::Mutex;
use std::sync::atomic::{AtomicI8, AtomicU8, AtomicU32, Ordering, fence};

pub const NUM_BANDS: usize = 10;
pub const MIN_GAIN_DB: i8 = -12;
pub const MAX_GAIN_DB: i8 = 12;

/// Standard ISO 10-band center frequencies in Hz.
pub const BAND_FREQS_HZ: [f32; NUM_BANDS] = [
    31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];

/// Human-readable band labels for menu rows.
pub const BAND_LABELS: [&str; NUM_BANDS] = [
    "31 Hz", "62 Hz", "125 Hz", "250 Hz", "500 Hz", "1 kHz", "2 kHz", "4 kHz", "8 kHz", "16 kHz",
];

/// Soft limiter parameters: linear below `SOFT_LIMIT_KNEE`, smooth `tanh` ceiling at `SOFT_LIMIT_CEILING`.
const SOFT_LIMIT_KNEE: f32 = 0.85;
const SOFT_LIMIT_CEILING: f32 = 0.98;
const SOFT_LIMIT_HEADROOM: f32 = SOFT_LIMIT_CEILING - SOFT_LIMIT_KNEE;

/// Curated equalizer presets.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EqPreset {
    Flat = 0,
    BassBoost = 1,
    Club = 2,
    Vocal = 3,
    NightDrive = 4,
    Treble = 5,
    Custom = 6,
}

impl EqPreset {
    pub const COUNT: usize = 7;
    pub const ALL: [Self; Self::COUNT] = [
        Self::Flat,
        Self::BassBoost,
        Self::Club,
        Self::Vocal,
        Self::NightDrive,
        Self::Treble,
        Self::Custom,
    ];

    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Flat,
            1 => Self::BassBoost,
            2 => Self::Club,
            3 => Self::Vocal,
            4 => Self::NightDrive,
            5 => Self::Treble,
            6 => Self::Custom,
            _ => Self::Flat,
        }
    }

    pub fn from_usize(v: usize) -> Self {
        Self::from_u8(v.min(Self::COUNT - 1) as u8)
    }

    /// Parses either a numeric index (`"0"`..`"6"`), machine key (`"bass_boost"`),
    /// or display label (`"Bass Boost"`), case-insensitively.
    pub fn parse(raw: &str) -> Option<Self> {
        let s = raw.trim();
        if let Ok(n) = s.parse::<u8>()
            && (n as usize) < Self::COUNT
        {
            return Some(Self::from_u8(n));
        }
        Self::ALL.into_iter().find(|p| {
            p.key().eq_ignore_ascii_case(s) || p.label().eq_ignore_ascii_case(s)
        })
    }

    /// Display label (translation key in `translations/en.toml`).
    pub fn label(self) -> &'static str {
        match self {
            Self::Flat => "Flat",
            Self::BassBoost => "Bass Boost",
            Self::Club => "Club",
            Self::Vocal => "Vocal",
            Self::NightDrive => "Night Drive",
            Self::Treble => "Treble",
            Self::Custom => "Custom",
        }
    }

    /// Stable machine key.
    pub fn key(self) -> &'static str {
        match self {
            Self::Flat => "flat",
            Self::BassBoost => "bass_boost",
            Self::Club => "club",
            Self::Vocal => "vocal",
            Self::NightDrive => "night_drive",
            Self::Treble => "treble",
            Self::Custom => "custom",
        }
    }

    /// Returns the fixed 10-band gain curve (in dB) for built-in presets, or `None` for `Custom`.
    pub const fn gains(self) -> Option<[i8; NUM_BANDS]> {
        match self {
            //              31  62 125 250 500  1k  2k  4k  8k 16k
            Self::Flat => Some([0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
            Self::BassBoost => Some([6, 5, 4, 2, 0, 0, 0, 1, 1, 2]),
            Self::Club => Some([5, 4, 2, 0, -1, 1, 3, 4, 3, 2]),
            Self::Vocal => Some([-2, -2, -1, 1, 3, 4, 4, 2, 0, -1]),
            Self::NightDrive => Some([4, 3, 2, 1, -1, -1, 0, 1, 2, 3]),
            Self::Treble => Some([-1, -1, 0, 0, 0, 1, 2, 4, 5, 6]),
            Self::Custom => None,
        }
    }
}

// ---------------------------------------------------------------------------
// Global lock-free-readable EQ state (seqlock writer mutex + atomic payload)
// ---------------------------------------------------------------------------

static WRITE_LOCK: Mutex<()> = Mutex::new(());
/// Even generation = stable snapshot; odd = update in progress.
static EQ_GEN: AtomicU32 = AtomicU32::new(2);
static EQ_PRESET: AtomicU8 = AtomicU8::new(EqPreset::Flat as u8);
static EQ_BANDS: [AtomicI8; NUM_BANDS] = [const { AtomicI8::new(0) }; NUM_BANDS];
static CUSTOM_BANDS: [AtomicI8; NUM_BANDS] = [const { AtomicI8::new(0) }; NUM_BANDS];

#[inline]
fn clamp_db(db: i8) -> i8 {
    db.clamp(MIN_GAIN_DB, MAX_GAIN_DB)
}

fn commit_state(preset: EqPreset, gains: [i8; NUM_BANDS], save_as_custom: bool) {
    let _guard = WRITE_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    // Mark generation odd while updating multiple atomics.
    EQ_GEN.fetch_add(1, Ordering::Release);
    EQ_PRESET.store(preset as u8, Ordering::Relaxed);
    for i in 0..NUM_BANDS {
        let g = clamp_db(gains[i]);
        EQ_BANDS[i].store(g, Ordering::Relaxed);
        if save_as_custom {
            CUSTOM_BANDS[i].store(g, Ordering::Relaxed);
        }
    }
    // Publish even generation so audio threads can take a consistent snapshot lock-free.
    EQ_GEN.fetch_add(1, Ordering::Release);
}

/// Lock-free snapshot read for audio threads. Returns `Some((generation, gains))` when
/// `EQ_GEN` differs from `last_gen` and a consistent even snapshot was observed.
#[inline]
fn try_read_global_if_changed(last_gen: u32) -> Option<(u32, [i8; NUM_BANDS])> {
    let g1 = EQ_GEN.load(Ordering::Acquire);
    if g1 == last_gen || (g1 & 1) != 0 {
        return None;
    }
    let mut gains = [0i8; NUM_BANDS];
    for (i, slot) in gains.iter_mut().enumerate() {
        *slot = EQ_BANDS[i].load(Ordering::Relaxed);
    }
    fence(Ordering::Acquire);
    let g2 = EQ_GEN.load(Ordering::Relaxed);
    if g1 == g2 {
        Some((g1, gains))
    } else {
        None
    }
}

/// Current equalizer preset.
pub fn eq_preset() -> EqPreset {
    EqPreset::from_u8(EQ_PRESET.load(Ordering::Relaxed))
}

/// Current equalizer preset index (`0..EqPreset::COUNT`).
pub fn eq_preset_idx() -> usize {
    eq_preset() as usize
}

fn custom_bands() -> [i8; NUM_BANDS] {
    std::array::from_fn(|i| CUSTOM_BANDS[i].load(Ordering::Relaxed))
}

/// Selects a preset and loads its 10 band gains (`Custom` restores the saved custom curve).
pub fn set_eq_preset(preset: EqPreset) {
    let gains = preset.gains().unwrap_or_else(custom_bands);
    commit_state(preset, gains, false);
}

/// Selects a preset by index (`0..EqPreset::COUNT`).
pub fn set_eq_preset_idx(idx: usize) {
    set_eq_preset(EqPreset::from_usize(idx % EqPreset::COUNT));
}

/// Cycles equalizer preset forward/backward, persists settings, and returns the updated menu line.
pub fn step_eq_preset(fwd: bool) -> String {
    let cur = eq_preset_idx();
    let next = if fwd {
        (cur + 1) % EqPreset::COUNT
    } else {
        (cur + EqPreset::COUNT - 1) % EqPreset::COUNT
    };
    set_eq_preset(EqPreset::from_usize(next));
    crate::settings::save();
    eq_preset_line()
}

/// Returns the current gain in dB (`-12..=+12`) for band `i` (`0..10`), or `0` if out of range.
pub fn eq_band_db(i: usize) -> i8 {
    EQ_BANDS
        .get(i)
        .map_or(0, |a| clamp_db(a.load(Ordering::Relaxed)))
}

/// Returns all 10 current band gains in dB.
pub fn eq_bands() -> [i8; NUM_BANDS] {
    std::array::from_fn(eq_band_db)
}

/// Sets a single band gain (clamped to `-12..=+12 dB`), marks preset `Custom`, and updates custom curve.
pub fn set_eq_band_db(i: usize, db: i8) {
    if i >= NUM_BANDS {
        return;
    }
    let mut gains = eq_bands();
    gains[i] = clamp_db(db);
    commit_state(EqPreset::Custom, gains, true);
}

/// Sets all 10 band gains directly and marks preset `Custom`.
pub fn set_eq_bands_custom(gains: [i8; NUM_BANDS]) {
    commit_state(EqPreset::Custom, gains, true);
}

/// Steps band `i` by `delta` dB (clamped to `-12..=+12`), switches preset to `Custom`,
/// persists settings, and returns the updated band menu line.
pub fn step_eq_band(i: usize, delta: i8) -> String {
    if i >= NUM_BANDS {
        return String::new();
    }
    let next = clamp_db(eq_band_db(i).saturating_add(delta));
    set_eq_band_db(i, next);
    crate::settings::save();
    eq_band_line(i)
}

/// Resets equalizer to `Flat` (all 10 bands and saved custom curve zeroed) and persists settings.
pub fn reset_eq() -> String {
    commit_state(EqPreset::Flat, [0; NUM_BANDS], true);
    crate::settings::save();
    eq_preset_line()
}

/// Returns `true` if all 10 bands are `0 dB` (exact passthrough).
pub fn eq_is_flat() -> bool {
    eq_bands().iter().all(|&g| g == 0)
}

/// Returns `true` if any EQ band has a non-zero boost or cut.
pub fn eq_is_active() -> bool {
    !eq_is_flat()
}

/// Menu slider `(index, count)` for band `i` (`0..=24` across `25` integer dB steps `-12..=+12`).
pub fn eq_band_slider(i: usize) -> (usize, usize) {
    let steps = (MAX_GAIN_DB - MIN_GAIN_DB + 1) as usize;
    let idx = (eq_band_db(i) - MIN_GAIN_DB).clamp(0, (steps - 1) as i8) as usize;
    (idx, steps)
}

/// Formatted menu row for the EQ preset selector.
pub fn eq_preset_line() -> String {
    format!("{}: {}", tr("EQ Preset"), tr(eq_preset().label()))
}

/// Formatted menu row for band `i` (e.g., `"62 Hz: +4 dB"`, `"1 kHz: 0 dB"`, `"4 kHz: -2 dB"`).
pub fn eq_band_line(i: usize) -> String {
    let Some(&label) = BAND_LABELS.get(i) else {
        return String::new();
    };
    let db = eq_band_db(i);
    if db > 0 {
        format!("{label}: +{db} dB")
    } else {
        format!("{label}: {db} dB")
    }
}

/// Concise label for Active Effects aside display.
pub fn eq_summary() -> String {
    tr(eq_preset().label()).to_string()
}

// ---------------------------------------------------------------------------
// Settings persistence helpers
// ---------------------------------------------------------------------------

/// Formats 10 band gains as a compact comma-separated string (`"6,5,4,2,0,0,0,1,1,2"`).
pub fn format_bands_csv(gains: &[i8; NUM_BANDS]) -> String {
    let mut out = String::with_capacity(32);
    for (i, &g) in gains.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        use std::fmt::Write;
        let _ = write!(out, "{}", clamp_db(g));
    }
    out
}

/// Parses a comma-separated list of 10 integer dB gains (clamping each to `-12..=+12`).
pub fn parse_bands_csv(raw: &str) -> Option<[i8; NUM_BANDS]> {
    let mut out = [0i8; NUM_BANDS];
    let mut count = 0usize;
    for part in raw.split(',') {
        if count >= NUM_BANDS {
            return None;
        }
        let v: i16 = part.trim().parse().ok()?;
        out[count] = v.clamp(i16::from(MIN_GAIN_DB), i16::from(MAX_GAIN_DB)) as i8;
        count += 1;
    }
    (count == NUM_BANDS).then_some(out)
}

/// Built-in gains come from the preset ID. Always persist the user's Custom bank.
pub fn eq_bands_csv() -> String {
    let bands = {
        let _guard = WRITE_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        custom_bands()
    };
    format_bands_csv(&bands)
}

/// Restores EQ state from `settings.txt` values without triggering a save.
pub fn apply_eq_settings(preset_raw: Option<&str>, bands_raw: Option<&str>) {
    let parsed_bands = bands_raw.and_then(parse_bands_csv);
    match preset_raw.and_then(EqPreset::parse) {
        Some(EqPreset::Custom) => {
            if let Some(bands) = parsed_bands {
                commit_state(EqPreset::Custom, bands, true);
            } else {
                commit_state(EqPreset::Flat, [0; NUM_BANDS], true);
            }
        }
        Some(preset) => {
            let gains = preset.gains().unwrap_or([0; NUM_BANDS]);
            commit_state(preset, gains, false);
            if let Some(bands) = parsed_bands {
                let _guard = WRITE_LOCK.lock().unwrap_or_else(|p| p.into_inner());
                for (i, &g) in bands.iter().enumerate() {
                    CUSTOM_BANDS[i].store(clamp_db(g), Ordering::Relaxed);
                }
            }
        }
        None => {
            if let Some(bands) = parsed_bands {
                if bands.iter().all(|&g| g == 0) {
                    commit_state(EqPreset::Flat, [0; NUM_BANDS], true);
                } else {
                    commit_state(EqPreset::Custom, bands, true);
                }
            } else {
                commit_state(EqPreset::Flat, [0; NUM_BANDS], true);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Stereo 10-band biquad DSP (Audio EQ Cookbook, TDF-II in f64)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
enum FilterKind {
    LowShelf,
    Peaking,
    HighShelf,
}

#[derive(Clone, Copy, Debug)]
struct BiquadBand {
    active: bool,
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    // Transposed Direct Form II delay lines (left & right channels).
    z1_l: f64,
    z2_l: f64,
    z1_r: f64,
    z2_r: f64,
}

impl Default for BiquadBand {
    fn default() -> Self {
        Self {
            active: false,
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1_l: 0.0,
            z2_l: 0.0,
            z1_r: 0.0,
            z2_r: 0.0,
        }
    }
}

impl BiquadBand {
    fn reset(&mut self) {
        self.z1_l = 0.0;
        self.z2_l = 0.0;
        self.z1_r = 0.0;
        self.z2_r = 0.0;
    }

    /// Computes normalized RBJ Audio EQ Cookbook coefficients for `kind` at `freq_hz`
    /// and `gain_db` under `sample_rate_hz`.
    fn configure(&mut self, kind: FilterKind, freq_hz: f64, gain_db: i8, sample_rate_hz: f64) {
        let gain_db = clamp_db(gain_db);
        if gain_db == 0 {
            self.active = false;
            self.b0 = 1.0;
            self.b1 = 0.0;
            self.b2 = 0.0;
            self.a1 = 0.0;
            self.a2 = 0.0;
            self.reset();
            return;
        }

        let fs = sample_rate_hz.clamp(8_000.0, 384_000.0);
        // Keep center frequency strictly below Nyquist so poles remain inside unit circle.
        let f0 = freq_hz.clamp(10.0, 0.45 * fs);
        let w0 = TAU * f0 / fs;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let a = 10.0_f64.powf(f64::from(gain_db) / 40.0);

        let (b0, b1, b2, a0, a1, a2) = match kind {
            FilterKind::Peaking => {
                // 1-octave bandwidth graphic EQ: Q = 1 / (2 * sinh(ln(2)/2)) = sqrt(2).
                let alpha = sin_w0 / (2.0 * SQRT_2);
                (
                    1.0 + alpha * a,
                    -2.0 * cos_w0,
                    1.0 - alpha * a,
                    1.0 + alpha / a,
                    -2.0 * cos_w0,
                    1.0 - alpha / a,
                )
            }
            FilterKind::LowShelf => {
                // Shelf slope S = 1.0 -> alpha = sin(w0) / sqrt(2).
                let alpha = sin_w0 / SQRT_2;
                let beta = 2.0 * a.sqrt() * alpha;
                let a_plus = a + 1.0;
                let a_minus = a - 1.0;
                (
                    a * (a_plus - a_minus * cos_w0 + beta),
                    2.0 * a * (a_minus - a_plus * cos_w0),
                    a * (a_plus - a_minus * cos_w0 - beta),
                    a_plus + a_minus * cos_w0 + beta,
                    -2.0 * (a_minus + a_plus * cos_w0),
                    a_plus + a_minus * cos_w0 - beta,
                )
            }
            FilterKind::HighShelf => {
                // Shelf slope S = 1.0 -> alpha = sin(w0) / sqrt(2).
                let alpha = sin_w0 / SQRT_2;
                let beta = 2.0 * a.sqrt() * alpha;
                let a_plus = a + 1.0;
                let a_minus = a - 1.0;
                (
                    a * (a_plus + a_minus * cos_w0 + beta),
                    -2.0 * a * (a_minus + a_plus * cos_w0),
                    a * (a_plus + a_minus * cos_w0 - beta),
                    a_plus - a_minus * cos_w0 + beta,
                    2.0 * (a_minus - a_plus * cos_w0),
                    a_plus - a_minus * cos_w0 - beta,
                )
            }
        };

        if a0.abs() > 1e-12 && a0.is_finite() {
            let inv_a0 = 1.0 / a0;
            self.b0 = b0 * inv_a0;
            self.b1 = b1 * inv_a0;
            self.b2 = b2 * inv_a0;
            self.a1 = a1 * inv_a0;
            self.a2 = a2 * inv_a0;
            self.active = true;
        } else {
            self.active = false;
            self.b0 = 1.0;
            self.b1 = 0.0;
            self.b2 = 0.0;
            self.a1 = 0.0;
            self.a2 = 0.0;
            self.reset();
        }
    }

    #[inline]
    fn process_stereo(&mut self, mut l: f64, mut r: f64) -> (f64, f64) {
        if !self.active {
            return (l, r);
        }
        if !l.is_finite() {
            l = 0.0;
        }
        if !r.is_finite() {
            r = 0.0;
        }

        let yl = self.b0 * l + self.z1_l;
        let nz1_l = self.b1 * l - self.a1 * yl + self.z2_l;
        let nz2_l = self.b2 * l - self.a2 * yl;

        let yr = self.b0 * r + self.z1_r;
        let nz1_r = self.b1 * r - self.a1 * yr + self.z2_r;
        let nz2_r = self.b2 * r - self.a2 * yr;

        let out_l = if yl.is_finite() {
            self.z1_l = flush_denormal(nz1_l);
            self.z2_l = flush_denormal(nz2_l);
            yl
        } else {
            self.z1_l = 0.0;
            self.z2_l = 0.0;
            0.0
        };

        let out_r = if yr.is_finite() {
            self.z1_r = flush_denormal(nz1_r);
            self.z2_r = flush_denormal(nz2_r);
            yr
        } else {
            self.z1_r = 0.0;
            self.z2_r = 0.0;
            0.0
        };

        (out_l, out_r)
    }
}

#[inline]
fn flush_denormal(v: f64) -> f64 {
    if !v.is_finite() || v.abs() < 1e-24 {
        0.0
    } else {
        v
    }
}

/// C1-continuous soft limiter: transparent below `SOFT_LIMIT_KNEE` (`0.85`),
/// smoothly saturating toward `±SOFT_LIMIT_CEILING` (`±0.98`) above it.
#[inline]
pub fn soft_limit(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    let ax = x.abs();
    if ax <= SOFT_LIMIT_KNEE {
        x
    } else {
        let excess = (ax - SOFT_LIMIT_KNEE) / SOFT_LIMIT_HEADROOM;
        x.signum() * (SOFT_LIMIT_KNEE + SOFT_LIMIT_HEADROOM * excess.tanh())
    }
}

fn band_kind(index: usize) -> FilterKind {
    match index {
        0 => FilterKind::LowShelf,
        idx if idx + 1 == NUM_BANDS => FilterKind::HighShelf,
        _ => FilterKind::Peaking,
    }
}

/// Zero-allocation, audio-thread safe stereo 10-band biquad equalizer.
pub struct Equalizer {
    sample_rate_hz: f32,
    gains_db: [i8; NUM_BANDS],
    bands: [BiquadBand; NUM_BANDS],
    bypass: bool,
    applied_gen: u32,
}

impl Equalizer {
    pub fn new(sample_rate_hz: f32) -> Self {
        let fs = sanitize_sample_rate(sample_rate_hz);
        Self {
            sample_rate_hz: fs,
            gains_db: [0; NUM_BANDS],
            bands: [BiquadBand::default(); NUM_BANDS],
            bypass: true,
            applied_gen: 0,
        }
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate_hz
    }

    pub fn gains_db(&self) -> [i8; NUM_BANDS] {
        self.gains_db
    }

    /// Returns `true` when all 10 bands are 0 dB (exact bit-for-bit identity passthrough).
    #[inline]
    pub fn is_bypass(&self) -> bool {
        self.bypass
    }

    /// Updates sample rate and recomputes active biquad coefficients only if it changed.
    pub fn set_sample_rate(&mut self, sample_rate_hz: f32) {
        let fs = sanitize_sample_rate(sample_rate_hz);
        if (fs - self.sample_rate_hz).abs() < 0.5 {
            return;
        }
        self.sample_rate_hz = fs;
        self.recompute_all();
    }

    /// Updates band gains and recomputes coefficients only for bands whose gain changed.
    pub fn set_gains(&mut self, gains_db: [i8; NUM_BANDS]) {
        let mut any_active = false;
        let fs = f64::from(self.sample_rate_hz);
        for i in 0..NUM_BANDS {
            let clamped = clamp_db(gains_db[i]);
            if clamped != 0 {
                any_active = true;
            }
            if clamped != self.gains_db[i] {
                self.gains_db[i] = clamped;
                self.bands[i].configure(band_kind(i), f64::from(BAND_FREQS_HZ[i]), clamped, fs);
            }
        }
        self.bypass = !any_active;
    }

    /// Lock-free pull from the global atomic EQ state. Recomputes coefficients only
    /// when a parameter change occurred since the previous sync.
    #[inline]
    pub fn sync_from_global(&mut self) {
        if let Some((generation, gains)) = try_read_global_if_changed(self.applied_gen) {
            self.set_gains(gains);
            self.applied_gen = generation;
        }
    }

    /// Clears all biquad delay lines (call on pause, seek, or underrun).
    pub fn reset(&mut self) {
        for band in &mut self.bands {
            band.reset();
        }
    }

    /// Processes a single stereo `f32` frame in place. Zero heap allocations.
    #[inline]
    pub fn process_sample(&mut self, left: f32, right: f32) -> (f32, f32) {
        if self.bypass {
            return (left, right);
        }
        let mut l = f64::from(left);
        let mut r = f64::from(right);
        for band in &mut self.bands {
            if band.active {
                (l, r) = band.process_stereo(l, r);
            }
        }
        (soft_limit(l as f32), soft_limit(r as f32))
    }

    /// Processes an interleaved stereo `f32` buffer (`[L0, R0, L1, R1, ...]`) in place.
    pub fn process_interleaved(&mut self, samples: &mut [f32]) {
        if self.bypass {
            return;
        }
        for frame in samples.chunks_exact_mut(2) {
            let (l, r) = self.process_sample(frame[0], frame[1]);
            frame[0] = l;
            frame[1] = r;
        }
    }

    fn recompute_all(&mut self) {
        let fs = f64::from(self.sample_rate_hz);
        let mut any_active = false;
        for i in 0..NUM_BANDS {
            let g = self.gains_db[i];
            if g != 0 {
                any_active = true;
            }
            self.bands[i].configure(band_kind(i), f64::from(BAND_FREQS_HZ[i]), g, fs);
        }
        self.bypass = !any_active;
    }
}

#[inline]
fn sanitize_sample_rate(hz: f32) -> f32 {
    if hz.is_finite() {
        hz.clamp(8_000.0, 384_000.0)
    } else {
        44_100.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Measures steady-state gain in dB of `eq` at `freq_hz` using a small-signal
    /// sine wave (well below the soft-limiter knee so pure filter response is measured).
    fn measure_gain_db(eq: &mut Equalizer, freq_hz: f64) -> f64 {
        eq.reset();
        let fs = f64::from(eq.sample_rate());
        let amp = 0.05_f64; // -26 dBFS -> even +12 dB (~0.20) stays far below 0.85 knee
        let settle = (fs * 0.35) as usize;
        // Measure over an exact integer number of cycles to eliminate phase-windowing error.
        let cycles = (freq_hz * 0.25).round().max(8.0);
        let measure = ((cycles * fs) / freq_hz).round() as usize;

        for n in 0..settle {
            let s = (amp * (TAU * freq_hz * n as f64 / fs).sin()) as f32;
            let _ = eq.process_sample(s, -s);
        }

        let mut in_sq = 0.0_f64;
        let mut out_l_sq = 0.0_f64;
        let mut out_r_sq = 0.0_f64;
        for n in settle..(settle + measure) {
            let s = (amp * (TAU * freq_hz * n as f64 / fs).sin()) as f32;
            let (ol, or) = eq.process_sample(s, -s);
            in_sq += f64::from(s) * f64::from(s);
            out_l_sq += f64::from(ol) * f64::from(ol);
            out_r_sq += f64::from(or) * f64::from(or);
        }
        // Left and right channels must track identically.
        assert!((out_l_sq - out_r_sq).abs() < 1e-6 * out_l_sq.max(1e-12));
        10.0 * (out_l_sq / in_sq).log10()
    }

    #[test]
    fn flat_passthrough_is_bit_exact_identity() {
        for fs in [44_100.0_f32, 48_000.0_f32] {
            let mut eq = Equalizer::new(fs);
            assert!(eq.is_bypass());
            let mut buf = Vec::with_capacity(2048);
            for i in 0..1024 {
                let l = ((i as f32 * 0.13).sin() * 0.99).clamp(-1.0, 1.0);
                let r = ((i as f32 * 0.27).cos() * 0.99).clamp(-1.0, 1.0);
                buf.push(l);
                buf.push(r);
            }
            let expected = buf.clone();
            eq.process_interleaved(&mut buf);
            assert_eq!(buf, expected, "flat EQ altered samples at {fs} Hz");
        }
    }

    #[test]
    fn dc_nyquist_and_center_band_frequency_responses_match_cookbook() {
        for fs in [44_100.0_f32, 48_000.0_f32] {
            // 1. Low-shelf at 31 Hz (+6 dB): DC boosted by ~+6 dB, 31 Hz ~+3 dB, 4 kHz ~0 dB.
            let mut eq = Equalizer::new(fs);
            let mut gains = [0i8; NUM_BANDS];
            gains[0] = 6;
            eq.set_gains(gains);
            // Measure DC step response after settling.
            let mut dc_out = 0.0_f32;
            for _ in 0..48_000 {
                dc_out = eq.process_sample(0.05, 0.05).0;
            }
            let dc_db = 20.0 * (f64::from(dc_out) / 0.05).log10();
            assert!((dc_db - 6.0).abs() < 0.15, "low-shelf DC gain={dc_db:.2} dB at {fs} Hz");
            let mid_31 = measure_gain_db(&mut eq, 31.0);
            assert!((mid_31 - 3.0).abs() < 0.35, "low-shelf 31 Hz gain={mid_31:.2} dB at {fs} Hz");
            let far_hi = measure_gain_db(&mut eq, 4_000.0);
            assert!(far_hi.abs() < 0.15, "low-shelf 4 kHz leakage={far_hi:.2} dB at {fs} Hz");

            // 2. Peaking bands (62 Hz..8 kHz): +6 dB / -6 dB at center, ~0 dB far away.
            for band in 1..(NUM_BANDS - 1) {
                let fc = f64::from(BAND_FREQS_HZ[band]);
                for target_db in [6i8, -6i8] {
                    let mut g = [0i8; NUM_BANDS];
                    g[band] = target_db;
                    eq.set_gains(g);
                    let got = measure_gain_db(&mut eq, fc);
                    assert!(
                        (got - f64::from(target_db)).abs() < 0.25,
                        "band {band} ({fc} Hz) expected {target_db} dB, got {got:.2} dB at {fs} Hz"
                    );
                }
            }
            // Check 1 kHz peaking leaves DC and near-Nyquist untouched.
            let mut g1k = [0i8; NUM_BANDS];
            g1k[5] = 6;
            eq.set_gains(g1k);
            let mut dc_1k = 0.0_f32;
            for _ in 0..8_000 {
                dc_1k = eq.process_sample(0.05, 0.05).0;
            }
            let dc_1k_db = 20.0 * (f64::from(dc_1k) / 0.05).log10();
            assert!(dc_1k_db.abs() < 0.15, "1 kHz peaking DC leakage={dc_1k_db:.2} dB");
            // Alternating +0.05/-0.05 is exact Nyquist (fs / 2).
            eq.reset();
            let mut nyq_out = 0.0_f32;
            for n in 0..2_000 {
                let s = if n % 2 == 0 { 0.05 } else { -0.05 };
                nyq_out = eq.process_sample(s, s).0;
            }
            let nyq_db = 20.0 * (f64::from(nyq_out.abs()) / 0.05).log10();
            assert!(nyq_db.abs() < 0.15, "1 kHz peaking Nyquist leakage={nyq_db:.2} dB");

            // 3. High-shelf at 16 kHz (+6 dB): DC ~0 dB, 16 kHz ~+3 dB, exact Nyquist ~+6 dB.
            let mut ghi = [0i8; NUM_BANDS];
            ghi[9] = 6;
            eq.set_gains(ghi);
            let low_ref = measure_gain_db(&mut eq, 250.0);
            assert!(low_ref.abs() < 0.15, "high-shelf 250 Hz leakage={low_ref:.2} dB at {fs} Hz");
            let mid_16k = measure_gain_db(&mut eq, 16_000.0);
            assert!((mid_16k - 3.0).abs() < 0.35, "high-shelf 16 kHz gain={mid_16k:.2} dB at {fs} Hz");
            eq.reset();
            let mut hi_nyq = 0.0_f32;
            for n in 0..2_000 {
                let s = if n % 2 == 0 { 0.05 } else { -0.05 };
                hi_nyq = eq.process_sample(s, s).0;
            }
            let hi_nyq_db = 20.0 * (f64::from(hi_nyq.abs()) / 0.05).log10();
            assert!(
                (hi_nyq_db - 6.0).abs() < 0.15,
                "high-shelf Nyquist gain={hi_nyq_db:.2} dB at {fs} Hz"
            );
        }
    }

    #[test]
    fn extreme_12db_settings_stay_finite_and_bounded_over_10k_samples() {
        let extremes = [
            [12i8; NUM_BANDS],
            [-12i8; NUM_BANDS],
            [12, -12, 12, -12, 12, -12, 12, -12, 12, -12],
        ];
        for fs in [44_100.0_f32, 48_000.0_f32] {
            for gains in extremes {
                let mut eq = Equalizer::new(fs);
                eq.set_gains(gains);
                let mut rng = 0x1234_5678_9abc_def1_u64;
                let mut max_abs = 0.0_f32;
                for n in 0..12_000 {
                    // Deterministic pseudo-random full-scale signal + periodic square impulses.
                    rng ^= rng << 13;
                    rng ^= rng >> 7;
                    rng ^= rng << 17;
                    let noise = ((rng as u32) as f32 / (u32::MAX as f32)) * 2.0 - 1.0;
                    let l = if n % 128 < 64 { 1.0 } else { -1.0 };
                    let r = noise;
                    let (ol, or) = eq.process_sample(l, r);
                    assert!(ol.is_finite() && or.is_finite(), "non-finite output at sample {n}");
                    assert!(
                        ol.abs() <= SOFT_LIMIT_CEILING && or.abs() <= SOFT_LIMIT_CEILING,
                        "output exceeded limiter ceiling: ({ol}, {or})"
                    );
                    max_abs = max_abs.max(ol.abs()).max(or.abs());
                }
                assert!(max_abs > 0.05);

                // Inject NaN / Inf and verify clean self-recovery.
                let (nl, nr) = eq.process_sample(f32::NAN, f32::INFINITY);
                assert!(nl.is_finite() && nr.is_finite());
                let (rec_l, rec_r) = eq.process_sample(0.25, -0.25);
                assert!(rec_l.is_finite() && rec_r.is_finite());
            }
        }
    }

    #[test]
    fn denormals_flush_cleanly_to_zero() {
        let mut eq = Equalizer::new(44_100.0);
        eq.set_gains([6, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let _ = eq.process_sample(1e-12, -1e-12);
        for _ in 0..20_000 {
            let (l, r) = eq.process_sample(0.0, 0.0);
            assert!(l.is_finite() && r.is_finite());
        }
        assert_eq!(eq.process_sample(0.0, 0.0), (0.0, 0.0));
    }

    #[test]
    fn preset_round_trips_custom_switching_and_reset() {
        let _lock = crate::active_effects::TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let _ = reset_eq();
        assert_eq!(eq_preset(), EqPreset::Flat);
        assert!(eq_is_flat());
        assert!(!eq_is_active());

        for preset in EqPreset::ALL {
            if let Some(expected) = preset.gains() {
                set_eq_preset(preset);
                assert_eq!(eq_preset(), preset);
                assert_eq!(eq_preset_idx(), preset as usize);
                assert_eq!(eq_bands(), expected);
                assert_eq!(EqPreset::parse(preset.key()), Some(preset));
                assert_eq!(EqPreset::parse(preset.label()), Some(preset));
                assert_eq!(EqPreset::parse(&(preset as u8).to_string()), Some(preset));
            }
        }

        // Modifying any band from a built-in preset switches to Custom and preserves other bands.
        set_eq_preset(EqPreset::BassBoost);
        let mut expected = EqPreset::BassBoost.gains().unwrap();
        let line = step_eq_band(5, 3);
        expected[5] = 3;
        assert_eq!(eq_preset(), EqPreset::Custom);
        assert_eq!(eq_bands(), expected);
        assert_eq!(line, "1 kHz: +3 dB");
        assert!(eq_is_active());

        // Switching away and back to Custom restores the user's custom gains.
        set_eq_preset(EqPreset::Vocal);
        assert_eq!(eq_bands(), EqPreset::Vocal.gains().unwrap());
        set_eq_preset(EqPreset::Custom);
        assert_eq!(eq_bands(), expected);

        // Step clamps strictly to [-12, +12].
        let _ = step_eq_band(0, 50);
        assert_eq!(eq_band_db(0), MAX_GAIN_DB);
        let _ = step_eq_band(0, -100);
        assert_eq!(eq_band_db(0), MIN_GAIN_DB);

        // Global sync updates an Equalizer instance lock-free.
        let mut dsp = Equalizer::new(48_000.0);
        dsp.sync_from_global();
        assert_eq!(dsp.gains_db(), eq_bands());
        assert!(!dsp.is_bypass());

        let _ = reset_eq();
        assert_eq!(eq_preset(), EqPreset::Flat);
        assert!(eq_is_flat());
        dsp.sync_from_global();
        assert!(dsp.is_bypass());
    }

    #[test]
    fn csv_parse_format_and_settings_restore() {
        let _lock = crate::active_effects::TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let gains = [12, 6, 3, 0, -1, -2, 0, 4, 8, -12];
        let csv = format_bands_csv(&gains);
        assert_eq!(csv, "12,6,3,0,-1,-2,0,4,8,-12");
        assert_eq!(parse_bands_csv(&csv), Some(gains));

        // Whitespace and out-of-range clamping.
        assert_eq!(
            parse_bands_csv(" 99, -99, 0, 1, 2, 3, 4, 5, 6, 7 "),
            Some([12, -12, 0, 1, 2, 3, 4, 5, 6, 7])
        );
        // Invalid counts or non-numeric entries rejected.
        assert_eq!(parse_bands_csv("1,2,3"), None);
        assert_eq!(parse_bands_csv("1,2,3,4,5,6,7,8,9,10,11"), None);
        assert_eq!(parse_bands_csv("1,2,bad,4,5,6,7,8,9,10"), None);

        // Settings apply for Custom preset.
        apply_eq_settings(Some("6"), Some(&csv));
        assert_eq!(eq_preset(), EqPreset::Custom);
        assert_eq!(eq_bands(), gains);

        // Settings apply for named preset.
        apply_eq_settings(Some("Night Drive"), Some(&csv));
        assert_eq!(eq_preset(), EqPreset::NightDrive);
        assert_eq!(eq_bands(), EqPreset::NightDrive.gains().unwrap());

        // Restore clean default for other tests.
        let _ = reset_eq();
    }
}
