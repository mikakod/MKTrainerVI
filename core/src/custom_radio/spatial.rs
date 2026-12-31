//! Spatial audio DSP for Custom Radio.
//!
//! Models direct stereo (car cabin, earbuds/headphones, frontend emitters) vs.
//! exterior 3D sources (world stereos, boomboxes, nearby vehicles) with physical
//! inverse-distance rolloff, near-field softening, elevation damping, rear
//! pinna/head-shadow cues, dynamic 2-pole air-absorption & wall-occlusion LPF,
//! near-field stereo width, multi-emitter power-summing, smooth crossfading,
//! RMS normalization, and soft peak limiting.

use crate::custom_radio::eq::Equalizer;

pub const MODE_INTERIOR: u32 = 1 << 0;
pub const MODE_DIALOGUE: u32 = 1 << 1;
pub const MODE_CINEMATIC: u32 = 1 << 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StereoGain {
    pub left: f32,
    pub right: f32,
}

impl StereoGain {
    pub const ZERO: Self = Self { left: 0.0, right: 0.0 };
    pub const UNITY: Self = Self { left: 1.0, right: 1.0 };

    #[inline]
    pub fn is_quiet(self) -> bool {
        self.left < 0.0001 && self.right < 0.0001
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmitterProfile {
    /// World stereos and boomboxes outside the static registry.
    OpenAir,
    StaticRadio,
    /// Exterior vehicles with open doors, motorcycles, cycles, boats.
    VehicleOpen,
    /// Exterior vehicles with doors closed.
    VehicleClosed,
}

impl EmitterProfile {
    fn params(self) -> (f32, f32, f32, f32, f32) {
        // (ref_dist, base_cutoff, far_cutoff, volume_scale, near_stereo_width)
        match self {
            // Small fixed speaker: soften the top end and trim ~1.3 dB up close.
            // Keep the original gain at range (1.85 * 0.36 ~= 1.6 * 0.42).
            Self::StaticRadio => (1.85, 5_200.0, 1_600.0, 0.36, 0.08),
            Self::OpenAir => (1.6, 7_500.0, 1_600.0, 0.42, 0.08),
            Self::VehicleOpen => (2.0, 6_500.0, 1_200.0, 0.74, 0.25),
            Self::VehicleClosed => (2.2, 1_350.0, 650.0, 0.48, 0.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpatialParams {
    pub gain: StereoGain,
    pub mode: u32,
    pub cutoff_hz: f32,
    pub stereo_width: f32,
    /// Fraction of each channel's low end removed for small world speakers.
    pub bass_cut: StereoGain,
}

impl SpatialParams {
    pub const SILENT: Self = Self {
        gain: StereoGain::ZERO,
        mode: 0,
        cutoff_hz: 1800.0,
        stereo_width: 0.0,
        bass_cut: StereoGain::ZERO,
    };
    pub const DIRECT: Self = Self {
        gain: StereoGain::UNITY,
        mode: MODE_INTERIOR,
        cutoff_hz: 18000.0,
        stereo_width: 1.0,
        bass_cut: StereoGain::ZERO,
    };
}

#[derive(Clone, Copy, Debug)]
pub struct SpatialSettings {
    pub interior_volume: f32,
    pub exterior_volume: f32,
    pub max_distance: f32,
    pub exterior_cutoff_hz: f32,
    pub radio_volume: f32,
    pub dialogue_volume: f32,
    pub cinematic_volume: f32,
    pub target_rms: f32,
    pub transition_ms: f32,
}

impl Default for SpatialSettings {
    fn default() -> Self {
        Self {
            interior_volume: 0.55,
            exterior_volume: 0.92,
            max_distance: 35.0,
            exterior_cutoff_hz: 1800.0,
            radio_volume: 1.0,
            dialogue_volume: 0.48,
            cinematic_volume: 0.35,
            target_rms: 0.0,
            transition_ms: 140.0,
        }
    }
}

#[inline]
fn normalize3(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len > 1e-4 && len.is_finite() {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        fallback
    }
}

// Share the exact distance cutoff with callers that can skip expensive source queries.
#[inline]
fn emitter_offset(
    listener_pos: [f32; 3],
    source_pos: [f32; 3],
    max_distance: f32,
) -> Option<([f32; 3], f32)> {
    let dx = source_pos[0] - listener_pos[0];
    let dy = source_pos[1] - listener_pos[1];
    let dz = source_pos[2] - listener_pos[2];
    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
    if max_distance <= 0.0 || dist >= max_distance {
        return None;
    }
    Some(([dx, dy, dz], dist))
}

#[inline]
pub(crate) fn emitter_in_range(listener_pos: [f32; 3], source_pos: [f32; 3], max_distance: f32) -> bool {
    emitter_offset(listener_pos, source_pos, max_distance).is_some()
}

/// Computes full 3D spatial parameters for an exterior sound source relative to the listener.
///
/// `listener_pos` and `source_pos` are world `(x, y, z)` coordinates;
/// `listener_fwd` and `listener_right` are the listener's 3D forward and right basis vectors.
pub fn compute_emitter_spatial(
    listener_pos: [f32; 3],
    listener_fwd: [f32; 3],
    listener_right: [f32; 3],
    source_pos: [f32; 3],
    max_distance: f32,
    profile: EmitterProfile,
    occluded: bool,
) -> SpatialParams {
    let Some(([dx, dy, dz], dist)) = emitter_offset(listener_pos, source_pos, max_distance) else {
        return SpatialParams::SILENT;
    };

    let (ref_dist, base_cutoff, far_cutoff, volume_scale, near_stereo_width) = profile.params();

    // Inverse-distance rolloff + smooth Hermite tail over the last 28% of max_distance
    let inv = ref_dist / (ref_dist + (dist - ref_dist).max(0.0));
    let tail_t = ((max_distance - dist) / (max_distance * 0.28)).clamp(0.0, 1.0);
    let tail = tail_t * tail_t * (3.0 - 2.0 * tail_t);
    let mut atten = (inv * tail * volume_scale).clamp(0.0, 1.0);

    let [fx, fy, fz] = normalize3(listener_fwd, [0.0, 1.0, 0.0]);
    let [rx, ry, rz] = normalize3(listener_right, [1.0, 0.0, 0.0]);

    let dir = if dist > 0.05 {
        [dx / dist, dy / dist, dz / dist]
    } else {
        [0.0, 0.0, 0.0]
    };
    let near_blend = (dist / (dist + 0.65)).clamp(0.0, 1.0);
    let pan_raw = (dir[0] * rx + dir[1] * ry + dir[2] * rz).clamp(-1.0, 1.0);
    let pan = (pan_raw * near_blend).clamp(-1.0, 1.0);

    // Front/back pinna cue
    let front_dot = if dist > 0.05 {
        (dir[0] * fx + dir[1] * fy + dir[2] * fz).clamp(-1.0, 1.0)
    } else {
        1.0
    };
    let rear = (-front_dot).max(0.0) * near_blend;
    atten *= 1.0 - 0.14 * rear;

    // Distance air absorption + rear head-shadow
    let dist_frac = (dist / max_distance).clamp(0.0, 1.0).powf(0.7);
    let mut cutoff = base_cutoff + (far_cutoff - base_cutoff) * dist_frac;
    cutoff *= 1.0 - 0.28 * rear;

    // Near-field stereo width
    let mut stereo_width = near_stereo_width * (1.0 - (dist / 4.5).clamp(0.0, 1.0));

    // Indoor/outdoor wall occlusion
    if occluded {
        atten *= 0.42;
        cutoff *= 0.45;
        stereo_width = 0.0;
    }

    // Constant-power stereo pan with gentle 82/18 crossfeed
    let raw_l = (0.5 * (1.0 - pan)).sqrt();
    let raw_r = (0.5 * (1.0 + pan)).sqrt();
    let left = (atten * (0.82 * raw_l + 0.18 * raw_r) * std::f32::consts::SQRT_2).clamp(0.0, 1.0);
    let right = (atten * (0.82 * raw_r + 0.18 * raw_l) * std::f32::consts::SQRT_2).clamp(0.0, 1.0);

    SpatialParams {
        gain: StereoGain { left, right },
        mode: 0,
        cutoff_hz: cutoff.clamp(250.0, 18000.0),
        stereo_width,
        bass_cut: if matches!(profile, EmitterProfile::OpenAir | EmitterProfile::StaticRadio) { StereoGain::UNITY } else { StereoGain::ZERO },
    }
}

/// Computes stereo gain for an exterior sound source relative to the listener.
pub fn compute_exterior_gain(
    listener_pos: [f32; 3],
    listener_fwd: [f32; 2],
    source_pos: [f32; 3],
    max_distance: f32,
) -> StereoGain {
    let fwd = [listener_fwd[0], listener_fwd[1], 0.0];
    let right = [listener_fwd[1], -listener_fwd[0], 0.0];
    compute_emitter_spatial(
        listener_pos,
        fwd,
        right,
        source_pos,
        max_distance,
        EmitterProfile::VehicleClosed,
        false,
    )
    .gain
}

/// Combines multiple active spatial emitters using power-summing for stereo gains
/// and energy-weighted averaging for filter cutoff and stereo width.
pub fn combine_spatial(items: &[SpatialParams]) -> SpatialParams {
    if items.is_empty() {
        return SpatialParams::SILENT;
    }
    if items.iter().any(|p| (p.mode & MODE_INTERIOR) != 0) {
        return SpatialParams::DIRECT;
    }
    let mut sum_l2 = 0.0f32;
    let mut sum_r2 = 0.0f32;
    let mut weight_sum = 0.0f32;
    let mut cutoff_acc = 0.0f32;
    let mut bass_power = StereoGain::ZERO;
    let mut width_acc = 0.0f32;
    for p in items {
        let l2 = p.gain.left * p.gain.left;
        let r2 = p.gain.right * p.gain.right;
        let w = l2 + r2;
        // Preserve the unfiltered vehicle contribution in the shared stream.
        bass_power.left += l2 * (1.0 - p.bass_cut.left).powi(2);
        bass_power.right += r2 * (1.0 - p.bass_cut.right).powi(2);
        sum_l2 += l2;
        sum_r2 += r2;
        weight_sum += w;
        cutoff_acc += p.cutoff_hz * w;
        width_acc += p.stereo_width * w;
    }
    if weight_sum <= 1e-8 {
        return SpatialParams::SILENT;
    }
    let cut = |power: f32, full: f32| {
        if full <= 0.0 { return 0.0; }
        1.0 - power.sqrt().min(1.0) / full.sqrt().min(1.0)
    };
    SpatialParams {
        bass_cut: StereoGain {
            left: cut(bass_power.left, sum_l2),
            right: cut(bass_power.right, sum_r2),
        },
        gain: StereoGain {
            left: sum_l2.sqrt().min(1.0),
            right: sum_r2.sqrt().min(1.0),
        },
        mode: 0,
        cutoff_hz: (cutoff_acc / weight_sum).clamp(250.0, 18000.0),
        stereo_width: (width_acc / weight_sum).clamp(0.0, 1.0),
    }
}

pub struct SpatialProcessor {
    settings: SpatialSettings,
    sample_rate_hz: f32,
    eq: Equalizer,
    use_global_eq: bool,
    lp1_l: f32,
    lp2_l: f32,
    lp1_r: f32,
    lp2_r: f32,
    current_cutoff_hz: f32,
    current_width: f32,
    power: f32,
    cabin: f32,
    bass: StereoGain,
    bass_cut: StereoGain,
    previous: StereoGain,
}

impl SpatialProcessor {
    pub fn new(settings: SpatialSettings) -> Self {
        Self::with_sample_rate(settings, 44_100.0)
    }

    pub fn with_sample_rate(settings: SpatialSettings, sample_rate_hz: f32) -> Self {
        let fs = if sample_rate_hz.is_finite() {
            sample_rate_hz.clamp(8_000.0, 384_000.0)
        } else {
            44_100.0
        };
        let init_cutoff = settings.exterior_cutoff_hz.clamp(250.0, 18000.0);
        Self {
            settings,
            sample_rate_hz: fs,
            eq: Equalizer::new(fs),
            use_global_eq: false,
            lp1_l: 0.0,
            lp2_l: 0.0,
            lp1_r: 0.0,
            lp2_r: 0.0,
            current_cutoff_hz: init_cutoff,
            current_width: 0.0,
            power: 0.0,
            cabin: 0.0,
            bass: StereoGain::ZERO,
            bass_cut: StereoGain::ZERO,
            previous: StereoGain::ZERO,
        }
    }

    /// Creates a `SpatialProcessor` wired to the live lock-free global Custom Radio EQ.
    pub fn with_global_eq(settings: SpatialSettings, sample_rate_hz: f32) -> Self {
        let mut proc = Self::with_sample_rate(settings, sample_rate_hz);
        proc.use_global_eq = true;
        proc.eq.sync_from_global();
        proc
    }

    pub fn set_sample_rate(&mut self, sample_rate_hz: f32) {
        let fs = if sample_rate_hz.is_finite() {
            sample_rate_hz.clamp(8_000.0, 384_000.0)
        } else {
            44_100.0
        };
        self.sample_rate_hz = fs;
        self.eq.set_sample_rate(fs);
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate_hz
    }

    pub fn enable_global_eq(&mut self, enabled: bool) {
        self.use_global_eq = enabled;
        if enabled {
            self.eq.sync_from_global();
        }
    }

    pub fn eq_mut(&mut self) -> &mut Equalizer {
        &mut self.eq
    }

    pub fn set_radio_volume(&mut self, volume: f32) {
        self.settings.radio_volume = volume.clamp(0.0, 2.0);
    }

    pub fn settings(&self) -> SpatialSettings {
        self.settings
    }

    /// Resets smoothed gain, filter state, EQ delay lines, and cabin blend to zero so
    /// resuming after pause/underrun ramps cleanly from silence without clicks.
    pub fn reset_ramp(&mut self) {
        self.bass = StereoGain::ZERO;
        self.bass_cut = StereoGain::ZERO;
        self.previous = StereoGain::ZERO;
        self.lp1_l = 0.0;
        self.lp2_l = 0.0;
        self.lp1_r = 0.0;
        self.lp2_r = 0.0;
        self.cabin = 0.0;
        self.eq.reset();
    }

    /// Processes `frames` stereo frames (2 * frames `i16` samples) at 44.1 kHz
    /// using full [`SpatialParams`]. Returns `true` if audible output was written.
    pub fn render_params(
        &mut self,
        input: Option<&[i16]>,
        output: &mut [i16],
        frames: usize,
        params: SpatialParams,
    ) -> bool {
        if frames == 0 || output.len() < frames * 2 {
            return false;
        }
        let interior = (params.mode & MODE_INTERIOR) != 0;
        let volume = if interior {
            self.settings.interior_volume
        } else {
            self.settings.exterior_volume
        } * self.settings.radio_volume;

        let duck = if (params.mode & MODE_CINEMATIC) != 0 {
            self.settings.cinematic_volume
        } else if (params.mode & MODE_DIALOGUE) != 0 {
            self.settings.dialogue_volume
        } else {
            1.0
        };

        let gain = StereoGain {
            left: params.gain.left * volume * duck,
            right: params.gain.right * volume * duck,
        };

        if gain.is_quiet() && self.previous.is_quiet() {
            self.bass = StereoGain::ZERO;
            self.bass_cut = StereoGain::ZERO;
            self.lp1_l = 0.0;
            self.lp2_l = 0.0;
            self.lp1_r = 0.0;
            self.lp2_r = 0.0;
            self.eq.reset();
            output[..frames * 2].fill(0);
            return false;
        }

        if self.use_global_eq {
            self.eq.sync_from_global();
        }
        let sample_rate = self.sample_rate_hz;

        let mut peak = 0.0f32;
        let mut energy = 0.0f64;
        if let Some(inp) = input {
            let n = (frames * 2).min(inp.len());
            for &s in &inp[..n] {
                let sample = s as f32 / 32768.0;
                peak = peak.max(sample.abs());
                energy += (sample as f64) * (sample as f64);
            }
        }

        let seconds = frames as f32 / sample_rate;
        let block_power = (energy / (2 * frames) as f64) as f32;
        if block_power > 0.0001 {
            if self.power <= 0.0 {
                self.power = block_power;
            }
            self.power += (1.0 - (-seconds / 4.0).exp()) * (block_power - self.power);
        }

        let norm = if self.settings.target_rms > 0.0 && self.power > 0.0 {
            (self.settings.target_rms / self.power.sqrt()).clamp(0.55, 1.45)
        } else {
            1.0
        };

        let blend = 1.0 - (-seconds * 1000.0 / self.settings.transition_ms.max(1.0)).exp();
        let next = StereoGain {
            left: self.previous.left + (gain.left - self.previous.left) * blend,
            right: self.previous.right + (gain.right - self.previous.right) * blend,
        };
        let target_cabin = if interior { 1.0 } else { 0.0 };
        let next_cabin = self.cabin + (target_cabin - self.cabin) * blend;

        let target_cutoff = params.cutoff_hz.clamp(250.0, 18000.0);
        let target_width = params.stereo_width.clamp(0.0, 1.0);
        self.current_cutoff_hz += (target_cutoff - self.current_cutoff_hz) * blend;
        self.current_width += (target_width - self.current_width) * blend;
        let lp_coeff = 1.0 - (-std::f32::consts::TAU * self.current_cutoff_hz / sample_rate).exp();
        let w = self.current_width;
        // One-pole 160 Hz high-pass by subtracting the low band.
        // Ramp only on source changes. Pure car/Clef blocks skip the filter.
        let cut = params.bass_cut;
        let filter = cut != StereoGain::ZERO || self.bass_cut != StereoGain::ZERO;
        let bass_coeff = 1.0 - (-std::f32::consts::TAU * 160.0 / sample_rate).exp();

        let gain_peak = self
            .previous
            .left
            .max(self.previous.right)
            .max(next.left)
            .max(next.right);
        let mixed_peak = peak.max(self.lp2_l.abs()).max(self.lp2_r.abs());
        let scale = if mixed_peak * gain_peak * norm > 0.94 && mixed_peak * gain_peak > 0.0 {
            0.94 / (mixed_peak * gain_peak)
        } else {
            norm
        };

        for i in 0..frames {
            let (raw_left, raw_right) = if let Some(inp) = input {
                let idx = i * 2;
                if idx + 1 < inp.len() {
                    (inp[idx] as f32 / 32768.0, inp[idx + 1] as f32 / 32768.0)
                } else {
                    (0.0, 0.0)
                }
            } else {
                (0.0, 0.0)
            };
            let (left, right) = self.eq.process_sample(raw_left, raw_right);
            let mono = (left + right) * 0.5;
            let src_l = mono + (left - mono) * w;
            let src_r = mono + (right - mono) * w;

            // 2-pole cascaded LPF (12 dB/oct) for natural exterior air absorption / muffling
            self.lp1_l += (src_l - self.lp1_l) * lp_coeff;
            self.lp2_l += (self.lp1_l - self.lp2_l) * lp_coeff;
            self.lp1_r += (src_r - self.lp1_r) * lp_coeff;
            self.lp2_r += (self.lp1_r - self.lp2_r) * lp_coeff;

            let t = (i + 1) as f32 / frames as f32;
            let dry = self.cabin + (next_cabin - self.cabin) * t;
            let gl = self.previous.left + (next.left - self.previous.left) * t;
            let gr = self.previous.right + (next.right - self.previous.right) * t;
            let (mut l, mut r) = (self.lp2_l, self.lp2_r);
            if filter {
                self.bass.left += (l - self.bass.left) * bass_coeff;
                self.bass.right += (r - self.bass.right) * bass_coeff;
                l -= self.bass.left * (self.bass_cut.left + (cut.left - self.bass_cut.left) * t);
                r -= self.bass.right * (self.bass_cut.right + (cut.right - self.bass_cut.right) * t);
            }
            output[i * 2] = pcm((l + (left - l) * dry) * gl * scale);
            output[i * 2 + 1] = pcm((r + (right - r) * dry) * gr * scale);
        }

        self.bass_cut = cut;
        if !filter { self.bass = StereoGain::ZERO; }
        self.previous = next;
        self.cabin = next_cabin;
        true
    }

    /// Processes `frames` stereo frames (2 * frames `i16` samples) at 44.1 kHz.
    /// Returns `true` if audible output was written to `output`.
    pub fn render(
        &mut self,
        input: Option<&[i16]>,
        output: &mut [i16],
        frames: usize,
        gain: StereoGain,
        mode: u32,
    ) -> bool {
        self.render_params(
            input,
            output,
            frames,
            SpatialParams {
                gain,
                mode,
                cutoff_hz: self.settings.exterior_cutoff_hz,
                stereo_width: 0.0,
                bass_cut: StereoGain::ZERO,
            },
        )
    }
}

#[inline]
fn pcm(value: f32) -> i16 {
    (value.clamp(-0.98, 0.98) * 32767.0) as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_returns_false_and_zeros_output() {
        let mut dsp = SpatialProcessor::new(SpatialSettings::default());
        let input = vec![12000i16; 1024];
        let mut out = vec![99i16; 1024];
        assert!(!dsp.render(Some(&input), &mut out, 512, StereoGain::ZERO, MODE_INTERIOR));
        assert!(out.iter().all(|&s| s == 0));
    }

    #[test]
    fn interior_renders_audible_stereo() {
        let mut dsp = SpatialProcessor::new(SpatialSettings::default());
        let mut input = vec![0i16; 2048];
        for i in 0..1024 {
            let v = ((i as f32 * 0.1).sin() * 10000.0) as i16;
            input[i * 2] = v;
            input[i * 2 + 1] = -v;
        }
        let mut out = vec![0i16; 2048];
        assert!(dsp.render(Some(&input), &mut out, 1024, StereoGain::UNITY, MODE_INTERIOR));
        assert!(out.iter().any(|&s| s != 0));
    }

    #[test]
    fn exterior_range_check_rejects_only_silent_sources_at_the_cutoff() {
        let listener = [0.0; 3];
        let fwd = [0.0, 1.0, 0.0];
        let right = [1.0, 0.0, 0.0];
        for limit in [8.0f32, 34.0, 65.0] {
            let just_inside = f32::from_bits(limit.to_bits() - 1);
            assert!(emitter_in_range(listener, [0.0, 0.0, just_inside], limit));
            for pos in [[0.0, 0.0, limit], [limit, 1.0, 0.0]] {
                assert!(!emitter_in_range(listener, pos, limit));
                let p = compute_emitter_spatial(listener, fwd, right, pos, limit, EmitterProfile::VehicleOpen, false);
                assert_eq!(p, SpatialParams::SILENT);
                assert_eq!(combine_spatial(&[p]), combine_spatial(&[]));
            }
        }
        assert!(!emitter_in_range(listener, listener, 0.0));
    }

    #[test]
    fn exterior_distance_attenuates_to_zero_at_max() {
        let g_near = compute_exterior_gain([0.0, 0.0, 0.0], [0.0, 1.0], [2.0, 0.0, 0.0], 35.0);
        let g_far = compute_exterior_gain([0.0, 0.0, 0.0], [0.0, 1.0], [40.0, 0.0, 0.0], 35.0);
        assert!(g_near.right > g_near.left); // source is to the right
        assert!(g_far.is_quiet());
    }

    #[test]
    fn inverse_distance_rolloff_drops_naturally_and_reaches_zero() {
        let fwd = [0.0, 1.0, 0.0];
        let right = [1.0, 0.0, 0.0];
        let p2 = compute_emitter_spatial([0.0, 0.0, 0.0], fwd, right, [0.0, 2.0, 0.0], 30.0, EmitterProfile::OpenAir, false);
        let p10 = compute_emitter_spatial([0.0, 0.0, 0.0], fwd, right, [0.0, 10.0, 0.0], 30.0, EmitterProfile::OpenAir, false);
        let p25 = compute_emitter_spatial([0.0, 0.0, 0.0], fwd, right, [0.0, 25.0, 0.0], 30.0, EmitterProfile::OpenAir, false);
        let p31 = compute_emitter_spatial([0.0, 0.0, 0.0], fwd, right, [0.0, 31.0, 0.0], 30.0, EmitterProfile::OpenAir, false);
        assert!(p2.gain.left > p10.gain.left);
        assert!(p10.gain.left > p25.gain.left);
        assert!(p25.gain.left > 0.0);
        assert!(p31.gain.is_quiet());
    }

    #[test]
    fn near_field_pan_softens_close_to_source() {
        let fwd = [0.0, 1.0, 0.0];
        let right = [1.0, 0.0, 0.0];
        let very_close = compute_emitter_spatial([0.0, 0.0, 0.0], fwd, right, [0.1, 0.0, 0.0], 30.0, EmitterProfile::OpenAir, false);
        let mid_right = compute_emitter_spatial([0.0, 0.0, 0.0], fwd, right, [4.0, 0.0, 0.0], 30.0, EmitterProfile::OpenAir, false);
        let close_ratio = very_close.gain.left / very_close.gain.right.max(1e-5);
        let mid_ratio = mid_right.gain.left / mid_right.gain.right.max(1e-5);
        assert!(close_ratio > mid_ratio);
    }

    #[test]
    fn rear_source_is_darker_and_softer_than_front() {
        let fwd = [0.0, 1.0, 0.0];
        let right = [1.0, 0.0, 0.0];
        let front = compute_emitter_spatial([0.0, 0.0, 0.0], fwd, right, [0.0, 5.0, 0.0], 30.0, EmitterProfile::OpenAir, false);
        let rear = compute_emitter_spatial([0.0, 0.0, 0.0], fwd, right, [0.0, -5.0, 0.0], 30.0, EmitterProfile::OpenAir, false);
        assert!(rear.gain.left < front.gain.left);
        assert!(rear.cutoff_hz < front.cutoff_hz);
    }

    #[test]
    fn occlusion_attenuates_and_muffles() {
        let fwd = [0.0, 1.0, 0.0];
        let right = [1.0, 0.0, 0.0];
        let clear = compute_emitter_spatial([0.0, 0.0, 0.0], fwd, right, [0.0, 3.0, 0.0], 30.0, EmitterProfile::OpenAir, false);
        let occ = compute_emitter_spatial([0.0, 0.0, 0.0], fwd, right, [0.0, 3.0, 0.0], 30.0, EmitterProfile::OpenAir, true);
        assert!(occ.gain.left < clear.gain.left * 0.6);
        assert!(occ.cutoff_hz < clear.cutoff_hz * 0.6);
        assert_eq!(occ.stereo_width, 0.0);
    }

    #[test]
    fn open_air_brighter_than_closed_car() {
        let fwd = [0.0, 1.0, 0.0];
        let right = [1.0, 0.0, 0.0];
        let open = compute_emitter_spatial([0.0, 0.0, 0.0], fwd, right, [0.0, 4.0, 0.0], 30.0, EmitterProfile::OpenAir, false);
        let closed = compute_emitter_spatial([0.0, 0.0, 0.0], fwd, right, [0.0, 4.0, 0.0], 30.0, EmitterProfile::VehicleClosed, false);
        assert!(open.cutoff_hz > closed.cutoff_hz * 2.0);
        // At 4 m both sources are in inverse-distance rolloff, with identical panning.
        let expected_ratio = (0.42 * 1.6) / (0.48 * 2.2);
        assert!((open.gain.left / closed.gain.left - expected_ratio).abs() < 1e-5);
    }

    #[test]
    fn right_and_left_basis_pan_consistently_across_rotations() {
        // Looking +Y (right = +X): source at +X is right ear
        let r0 = compute_emitter_spatial([0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [5.0, 0.0, 0.0], 30.0, EmitterProfile::OpenAir, false);
        assert!(r0.gain.right > r0.gain.left * 1.8);
        // Rotated 90 deg right (looking +X, right = -Y): source at -Y is right ear, +Y is left ear
        let r90 = compute_emitter_spatial([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, -5.0, 0.0], 30.0, EmitterProfile::OpenAir, false);
        let l90 = compute_emitter_spatial([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 5.0, 0.0], 30.0, EmitterProfile::OpenAir, false);
        assert!(r90.gain.right > r90.gain.left * 1.8);
        assert!(l90.gain.left > l90.gain.right * 1.8);
        // Rotated 180 deg (looking -Y, right = -X): source at +X is now left ear
        let r180 = compute_emitter_spatial([0.0, 0.0, 0.0], [0.0, -1.0, 0.0], [-1.0, 0.0, 0.0], [5.0, 0.0, 0.0], 30.0, EmitterProfile::OpenAir, false);
        assert!(r180.gain.left > r180.gain.right * 1.8);
    }

    #[test]
    fn world_bass_cut_preserves_vehicle_and_direct_audio() {
        let source = |profile| compute_emitter_spatial(
            [0.0; 3], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 30.0, profile, false,
        );
        let fixed = source(EmitterProfile::StaticRadio);
        let world = source(EmitterProfile::OpenAir);
        assert_eq!(fixed.bass_cut, StereoGain::UNITY);
        assert!(fixed.cutoff_hz < world.cutoff_hz);
        assert!((fixed.gain.left - 0.36).abs() < 1e-5);
        assert!((world.gain.left - 0.42).abs() < 1e-5);
        assert_eq!(combine_spatial(&[world]).bass_cut, StereoGain::UNITY);
        assert_eq!(combine_spatial(&[world, SpatialParams::DIRECT]).bass_cut, StereoGain::ZERO);
        for vehicle in [source(EmitterProfile::VehicleOpen), source(EmitterProfile::VehicleClosed)] {
            assert_eq!(combine_spatial(&[vehicle]).bass_cut, StereoGain::ZERO);
            let mix = combine_spatial(&[world, vehicle]);
            assert!((mix.gain.left * (1.0 - mix.bass_cut.left) - vehicle.gain.left).abs() < 1e-5);
        }
    }

    #[test]
    fn small_speaker_rolls_off_bass_and_preserves_midrange() {
        let tone = |hz: f32, cut: StereoGain| {
            let mut dsp = SpatialProcessor::new(SpatialSettings::default());
            let params = SpatialParams {
                gain: StereoGain::UNITY, bass_cut: cut, cutoff_hz: 7500.0, ..SpatialParams::SILENT
            };
            let input: Vec<i16> = (0..8820).map(|i| {
                let phase = std::f32::consts::TAU * hz * (i / 2) as f32 / 44100.0;
                (phase.sin() * 8000.0) as i16
            }).collect();
            let mut out = vec![0; input.len()];
            for _ in 0..5 {
                assert!(dsp.render_params(Some(&input), &mut out, 4410, params));
            }
            out.iter().map(|&v| (v as f32).powi(2)).sum::<f32>().sqrt()
        };
        let ratio = |hz| tone(hz, StereoGain::UNITY) / tone(hz, StereoGain::ZERO);
        assert!(ratio(40.0) < 0.27);
        assert!((0.68..0.73).contains(&ratio(160.0)));
        assert!(ratio(1000.0) > 0.96);
    }

    #[test]
    fn combine_spatial_power_sums_multiple_emitters() {
        let a = SpatialParams {
            gain: StereoGain { left: 0.4, right: 0.2 },
            mode: 0,
            cutoff_hz: 6000.0,
            stereo_width: 0.3,
            bass_cut: StereoGain::ZERO,
        };
        let b = SpatialParams {
            gain: StereoGain { left: 0.3, right: 0.4 },
            mode: 0,
            cutoff_hz: 2000.0,
            stereo_width: 0.1,
            bass_cut: StereoGain::ZERO,
        };
        let c = combine_spatial(&[a, b]);
        assert!((c.gain.left - 0.5).abs() < 1e-4);
        assert!(c.gain.right > 0.44);
        assert!(c.cutoff_hz > 2000.0 && c.cutoff_hz < 6000.0);

        let direct = combine_spatial(&[a, SpatialParams::DIRECT]);
        assert_eq!(direct.mode, MODE_INTERIOR);
        assert_eq!(direct.gain, StereoGain::UNITY);
    }

    #[test]
    fn two_pole_dynamic_cutoff_renders_cleanly() {
        let mut dsp = SpatialProcessor::new(SpatialSettings::default());
        let mut input = vec![0i16; 4096];
        for i in 0..2048 {
            // High-frequency signal (~11 kHz) so low-pass attenuation is clearly visible
            let v = if i % 4 < 2 { 14000 } else { -14000 };
            input[i * 2] = v;
            input[i * 2 + 1] = v;
        }
        let mut out_bright = vec![0i16; 4096];
        let mut out_dark = vec![0i16; 4096];

        let bright_params = SpatialParams {
            gain: StereoGain::UNITY,
            mode: 0,
            cutoff_hz: 15000.0,
            stereo_width: 0.2,
            bass_cut: StereoGain::ZERO,
        };
        let dark_params = SpatialParams {
            gain: StereoGain::UNITY,
            mode: 0,
            cutoff_hz: 500.0,
            stereo_width: 0.0,
            bass_cut: StereoGain::ZERO,
        };

        let mut dsp_dark = SpatialProcessor::new(SpatialSettings::default());
        assert!(dsp.render_params(Some(&input), &mut out_bright, 2048, bright_params));
        assert!(dsp_dark.render_params(Some(&input), &mut out_dark, 2048, dark_params));

        let energy_bright: f64 = out_bright[2048..].iter().map(|&s| f64::from(s) * f64::from(s)).sum();
        let energy_dark: f64 = out_dark[2048..].iter().map(|&s| f64::from(s) * f64::from(s)).sum();
        assert!(energy_bright > energy_dark * 4.0);
    }

    #[test]
    fn reset_ramp_clears_gain_and_filter_state() {
        let mut dsp = SpatialProcessor::new(SpatialSettings::default());
        let input = vec![16000i16; 2048];
        let mut out = vec![0i16; 2048];
        assert!(dsp.render_params(Some(&input), &mut out, 1024, SpatialParams::DIRECT));
        assert!(out[2046].abs() > 1000);

        dsp.reset_ramp();
        let mut resumed = vec![0i16; 2048];
        assert!(dsp.render_params(Some(&input), &mut resumed, 1024, SpatialParams::DIRECT));
        // Very first sample starts near zero and ramps up cleanly rather than jumping to full scale
        assert!(resumed[0].abs() < resumed[2046].abs() / 4);
    }

    #[test]
    fn spatial_processor_applies_eq_and_supports_48khz() {
        let rms_at = |sample_rate: f32, band_1k_db: i8| {
            let mut dsp = SpatialProcessor::with_sample_rate(SpatialSettings::default(), sample_rate);
            let mut gains = [0i8; crate::custom_radio::eq::NUM_BANDS];
            gains[5] = band_1k_db; // 1 kHz
            dsp.eq_mut().set_gains(gains);
            let frames = 2048usize;
            let mut input = vec![0i16; frames * 2];
            for i in 0..frames {
                let phase = std::f32::consts::TAU * 1000.0 * i as f32 / sample_rate;
                let v = (phase.sin() * 4000.0) as i16;
                input[i * 2] = v;
                input[i * 2 + 1] = v;
            }
            let mut out = vec![0i16; frames * 2];
            for _ in 0..6 {
                assert!(dsp.render_params(Some(&input), &mut out, frames, SpatialParams::DIRECT));
            }
            let sum_sq: f64 = out.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
            (sum_sq / out.len() as f64).sqrt()
        };

        for fs in [44_100.0_f32, 48_000.0_f32] {
            let flat = rms_at(fs, 0);
            let boost = rms_at(fs, 6);
            let cut = rms_at(fs, -6);
            let boost_db = 20.0 * (boost / flat).log10();
            let cut_db = 20.0 * (cut / flat).log10();
            assert!((boost_db - 6.0).abs() < 0.4, "1 kHz +6 dB via SpatialProcessor at {fs} Hz: {boost_db:.2} dB");
            assert!((cut_db + 6.0).abs() < 0.4, "1 kHz -6 dB via SpatialProcessor at {fs} Hz: {cut_db:.2} dB");
        }
    }
}
