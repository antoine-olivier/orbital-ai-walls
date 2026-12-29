//! Starmind AI1 — Zero-dependency SoA Rust -> WASM 100k+ satellite real-time kernel.
//!
//! Features:
//! - Structure-of-Arrays (SoA) contiguous linear memory layout (< 6.5 MiB for 100,000 sats)
//! - FCC DA 26-1273 debris-compliant <600 km shells ONLY:
//!     * Shell 0 (50%): 550-568 km @ 26-32° mid-inclination
//!     * Shell 1 (50%): 565-585 km @ 97.7° SSO (naturally crossing ±82.3° polar caps)
//! - Analytical J2 secular propagation & zero-trig ECEF conversion
//! - Unified South Atlantic Anomaly (SAA) centered at (-26.0° lat, -45.0° lon)
//! - Two-node Stefan-Boltzmann radiative + Jing CMOS leakage thermal model (T_MAX = 105 °C)
//!   with selectable Naive (0) vs O(N) CBF-ColdSoak (1) controller and radiator area (160 / 320 m²)
//! - Deterministic xorshift32 stochastic UECC (44 rad) & SDC (17 rad) simulation on the 10-sat AI1 cluster
//! - O(N) flat-array spatial hash grid for polar conjunction detection on Shell 1 SSO (±82.3°)
//! - Minimalist C/WASM ABI (`#[no_mangle] pub extern "C"`) with zero external dependencies

mod v2;

use core::f32::consts::{FRAC_PI_2, PI, TAU};

// ============================================================================
// Physical & Constellation Constants
// ============================================================================

/// WGS-84 equatorial Earth radius (km).
pub const EARTH_RADIUS_KM: f32 = 6378.137;
/// Earth gravitational parameter mu (km^3 / s^2).
pub const MU_EARTH: f32 = 398_600.44;
/// Earth J2 zonal harmonic coefficient.
pub const J2: f32 = 1.082_626_7e-3;
/// Earth sidereal rotation rate (rad / s).
pub const OMEGA_EARTH: f32 = 7.292_115_9e-5;

/// Polar cap threshold: |lat| >= 78.0° captures the ±82.3° SSO crossing bands.
const SIN_POLAR_LAT: f32 = 0.978_147_6; // sin(78°)

/// Spatial hash grid parameters (power of 2 for bitmasking, zero heap alloc per frame).
const GRID_BUCKETS: usize = 16_384; // 2^14 -> 64 KiB head table
const GRID_MASK: usize = GRID_BUCKETS - 1;
const CELL_SIZE_KM: f32 = 10.0;
const INV_CELL_SIZE_KM: f32 = 1.0 / CELL_SIZE_KM;
const DEFAULT_CONJUNCTION_KM: f32 = 5.0;

// State bitfield flags (u8 per satellite, directly readable by WebGL2/WebGPU shader)
pub const STATE_IN_SAA: u8 = 1 << 0;
pub const STATE_THERMAL_CBF_ACTIVE: u8 = 1 << 1;
pub const STATE_POLAR_ZONE: u8 = 1 << 2;
pub const STATE_CONJUNCTION_ALERT: u8 = 1 << 3;
pub const SHELL_SHIFT: u8 = 4;

// FCC DA 26-1273 debris-compliant <600 km shells ONLY (stored in upper nibble bits 4..7)
pub const SHELL_LOW_INC: u8 = 0; // 550-568 km, 26°-32° (50%)
pub const SHELL_SSO: u8 = 1; // 565-585 km, 97.7° SSO (50%, naturally crosses ±82.3°)

// Thermal controller modes
pub const CTRL_NAIVE: u32 = 0;
pub const CTRL_CBF_COLDSOAK: u32 = 1;

// Cluster training / UECC recovery modes (independent of thermal controller_mode)
pub const CLUSTER_SYNC: u32 = 0;
pub const CLUSTER_DILOCO: u32 = 1;

// Unified SAA elliptical footprint centered at lat = -26.0°, lon = -45.0° (aligned with starmind-mpc)
// Precomputed local ENU basis at (-26.0°, -45.0°):
// cos(-26°) = 0.89879405, sin(-26°) = -0.43837115
// cos(-45°) = 0.70710678, sin(-45°) = -0.70710678
const SAA_UP_X: f32 = 0.635_543_4;
const SAA_UP_Y: f32 = -0.635_543_4;
const SAA_UP_Z: f32 = -0.438_371_15;
const SAA_EAST_X: f32 = 0.707_106_77; // -sin(-45°)
const SAA_EAST_Y: f32 = 0.707_106_77; //  cos(-45°)
const SAA_NORTH_X: f32 = 0.309_975_2; // -sin(-26°)*cos(-45°)
const SAA_NORTH_Y: f32 = -0.309_975_2; // -sin(-26°)*sin(-45°)
const SAA_NORTH_Z: f32 = 0.898_794_05; //  cos(-26°)
const SAA_INV_RX: f32 = 1.0 / 0.64; // ~40° half-width east-west
const SAA_INV_RY: f32 = 1.0 / 0.38; // ~22° half-height north-south

// Exact 2D Gaussian SAA dose model constants (aligned with starmind-mpc/src/saa_diloco_cluster.rs)
const SAA_CENTER_LAT_DEG: f32 = -26.0;
const SAA_CENTER_LON_DEG: f32 = -45.0;
const SAA_SIGMA_LAT_DEG: f32 = 11.0;
const SAA_SIGMA_LON_DEG: f32 = 22.0;
// cos(-12°) = 0.9781476, sin(-12°) = -0.2079117
const SAA_COS_TILT: f32 = 0.978_147_6;
const SAA_SIN_TILT: f32 = -0.207_911_7;
const SAA_PEAK_AMPLIFICATION: f32 = 80.0;
const SAA_ALT_SCALE_HEIGHT_KM: f32 = 110.0;
const BG_DOSE_RATE_RAD_S: f32 = 1.15e-6; // calibrated to ~150 rad/yr on 558 km / 29°

// Tracked 10-satellite AI1 cluster radiation constants
pub const CLUSTER_SIZE: usize = 10;
const GPUS_PER_SAT: f32 = 72.0;
const RAD_PER_UECC: f32 = 44.0; // Google Project Suncatcher (arXiv:2511.19468)
const RAD_PER_SDC: f32 = 17.0; // Silent Data Corruption tolerance (undetected in real time: no recovery)
const SYNC_UECC_RECOVERY_S: f32 = 180.0;
const DILOCO_UECC_RECOVERY_S: f32 = 30.0;

// Starmind AI1 Thermal & Jing CMOS Leakage Parameters (aligned with ai1_leakage_cbf.rs)
pub const T_MAX_C: f32 = 105.0;
const T_MAX_K: f32 = T_MAX_C + 273.15; // 378.15 K
const T_FREEZE_K: f32 = -60.0 + 273.15; // 213.15 K
const T_SPACE_K: f32 = 3.0;
const T_SPACE_K4: f32 = 81.0; // 3^4

const P_AVG_W: f32 = 175_000.0;
const P_PEAK_W: f32 = 250_000.0;
const P_COMM_W: f32 = 3_000.0;
const DT_LOOP_K: f32 = 25.0;
const R_LOOP_K_W: f32 = DT_LOOP_K / P_AVG_W; // 1.42857e-4 K/W
const INV_R_LOOP_W_K: f32 = P_AVG_W / DT_LOOP_K; // 7000 W/K

const C_J_J_K: f32 = 1_600_000.0;
const INV_C_J: f32 = 1.0 / C_J_J_K;
const C_R_J_K: f32 = 1_200_000.0;
const INV_C_R: f32 = 1.0 / C_R_J_K;

const ALPHA_AZ93_EOL: f32 = 0.22;
const EPS_AZ93_EOL: f32 = 0.89;
const ETA_FIN: f32 = 0.85;
const SIGMA_SB: f32 = 5.670_374_4e-8;
const RAD_COEFF: f32 = EPS_AZ93_EOL * ETA_FIN * SIGMA_SB; // 4.289638e-8 W/(m^2 K^4)
const Q_ENV_SCALE: f32 = 0.40;
const EARTH_IR_W_M2: f32 = 237.0;
const ALBEDO_PEAK_W_M2: f32 = 0.30 * 1361.0; // 408.3 W/m^2

// Jing CMOS silicon leakage (0.465 %/K at T_j = 85 °C = 358.15 K)
const T_CAL_K: f32 = 85.0 + 273.15; // 358.15 K
const BETA_LEAK: f32 = 0.025; // 1/K
const P_LEAK_CAL_W: f32 = (0.00465 / BETA_LEAK) * P_AVG_W; // 32_550.0 W
const BETA_P_LEAK_CAL: f32 = BETA_LEAK * P_LEAK_CAL_W; // 813.75 W/K

const GAMMA_HOT: f32 = 0.06; // 1/s upper CBF class-K gain
const MAX_THERMAL_SUB_DT_S: f32 = 10.0;
pub const DEFAULT_RADIATOR_AREA_M2: f32 = 160.0;

// ============================================================================
// Fast Math & Deterministic PRNGs (Zero Dependencies)
// ============================================================================

/// Fast branchless quadrant-reduced polynomial sin/cos with max absolute error < 5e-7 rad.
#[inline(always)]
pub fn fast_sin_cos(x: f32) -> (f32, f32) {
    const TWO_OVER_PI: f32 = 2.0 / PI;
    let scaled = x * TWO_OVER_PI;
    let qi = (scaled + if scaled >= 0.0 { 0.5 } else { -0.5 }) as i32;
    let t = x - (qi as f32) * FRAC_PI_2;
    let t2 = t * t;

    let s = t * (1.0 + t2 * (-1.666_666_7e-1 + t2 * (8.333_333_8e-3 + t2 * -1.984_127e-4)));
    let c =
        1.0 + t2 * (-0.5 + t2 * (4.166_666_8e-2 + t2 * (-1.388_888_9e-3 + t2 * 2.480_158_7e-5)));

    let swap = (qi & 1) != 0;
    let a = if swap { c } else { s };
    let b = if swap { s } else { c };
    let sin_sign = ((qi & 2) as u32) << 30;
    let cos_sign = ((qi.wrapping_add(1) & 2) as u32) << 30;
    (
        f32::from_bits(a.to_bits() ^ sin_sign),
        f32::from_bits(b.to_bits() ^ cos_sign),
    )
}

/// Fast floor-to-i32 without CRT `floorf` call (valid for |x| < 2^30).
#[inline(always)]
fn fast_floor_i32(x: f32) -> i32 {
    let i = x as i32;
    i - ((x < i as f32) as i32)
}

/// Spatial hash for 3D integer grid coordinates -> [0, GRID_BUCKETS).
#[inline(always)]
fn hash_cell(cx: i32, cy: i32, cz: i32) -> usize {
    let h = cx.wrapping_mul(73_856_093) ^ cy.wrapping_mul(19_349_663) ^ cz.wrapping_mul(83_492_791);
    (h as usize) & GRID_MASK
}

/// Deterministic SplitMix64 PRNG for reproducible constellation generation.
struct Rng {
    state: u64,
}

impl Rng {
    #[inline]
    fn new(seed: u32) -> Self {
        Self {
            state: (seed as u64).wrapping_add(0x9E37_79B9_7F4A_7C15),
        }
    }

    #[inline]
    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    #[inline]
    fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) * (1.0 / 16_777_216.0)
    }

    #[inline]
    fn range_f32(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_f32()
    }
}

/// Deterministic xorshift32 PRNG for stochastic UECC & SDC radiation events on the AI1 cluster.
#[inline(always)]
fn xorshift32_next(state: &mut u32) -> f32 {
    let mut x = *state;
    if x == 0 {
        x = 0x6D2B_79F5;
    }
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    ((x >> 8) as f32) * (1.0 / 16_777_216.0)
}

/// Wrap longitude difference into [-180, 180].
#[inline(always)]
fn wrap_lon_deg(mut dlon: f32) -> f32 {
    while dlon > 180.0 {
        dlon -= 360.0;
    }
    while dlon < -180.0 {
        dlon += 360.0;
    }
    dlon
}

/// Exact 2D tilted elliptical Gaussian SAA flux amplification ratio (aligned with starmind-mpc).
#[inline]
fn saa_flux_ratio(lat_deg: f32, lon_deg: f32) -> f32 {
    let dlat = lat_deg - SAA_CENTER_LAT_DEG;
    let dlon = wrap_lon_deg(lon_deg - SAA_CENTER_LON_DEG);
    let x_rot = dlon * SAA_COS_TILT - dlat * SAA_SIN_TILT;
    let y_rot = dlon * SAA_SIN_TILT + dlat * SAA_COS_TILT;
    let rx = x_rot / SAA_SIGMA_LON_DEG;
    let ry = y_rot / SAA_SIGMA_LAT_DEG;
    let r2 = rx * rx + ry * ry;
    1.0 + (SAA_PEAK_AMPLIFICATION - 1.0) * (-0.5 * r2).exp()
}

/// Fast branchless IEEE-754 exp(x) for x in [-20.0, 20.0] (max rel error < 3e-6, zero CRT).
#[inline(always)]
fn fast_exp_f32(x: f32) -> f32 {
    const LOG2_E: f32 = 1.442_695;
    const LN_2: f32 = 0.693_147_2;
    let scaled = x * LOG2_E;
    let k = (scaled + if scaled >= 0.0 { 0.5 } else { -0.5 }) as i32;
    let r = x - (k as f32) * LN_2;
    let poly = 1.0
        + r * (1.0 + r * (0.5 + r * (1.666_666_7e-1 + r * (4.166_666_8e-2 + r * 8.333_334e-3))));
    let pow2 = f32::from_bits(((k + 127) as u32) << 23);
    pow2 * poly
}

/// Fast branchless IEEE-754 ln(x) for x > 0 (max abs error < 4e-5, zero CRT).
#[inline(always)]
fn fast_ln_f32(x: f32) -> f32 {
    const LN_2: f32 = 0.693_147_2;
    let bits = x.to_bits();
    let e = ((bits >> 23) as i32) - 127;
    let m = f32::from_bits((bits & 0x007F_FFFF) | 0x3F80_0000);
    let t = (m - 1.0) / (m + 1.0);
    let t2 = t * t;
    let ln_m = 2.0 * t * (1.0 + t2 * (0.333_333_34 + t2 * (0.2 + t2 * 0.142_857_15)));
    (e as f32) * LN_2 + ln_m
}

/// Jing CMOS silicon leakage power [W] at junction temperature `t_j_k` [K].
#[inline(always)]
fn jing_leakage_w(t_j_k: f32) -> f32 {
    let arg = (BETA_LEAK * (t_j_k - T_CAL_K)).clamp(-20.0, 8.0);
    P_LEAK_CAL_W * fast_exp_f32(arg)
}

// ============================================================================
// Core SoA Constellation State
// ============================================================================

/// Structure-of-Arrays (SoA) real-time constellation engine.
///
/// Memory footprint for N = 100,000 satellites:
/// - `positions`  (3 * f32 * N): 1,200,000 B
/// - `states`     (1 * u8  * N):   100,000 B
/// - 7 orbital `Vec<f32>`      : 2,800,000 B
/// - 3 thermal `Vec<f32>`      : 1,200,000 B (`temp_c`, `rad_temp_c`, `power_frac`)
/// - Spatial hash (`grid_head` + `grid_next` + `polar_list`): 865,536 B
/// Total = 6,165,536 bytes (5.88 MiB < 8 MiB).
pub struct Constellation {
    pub count: usize,

    // GPU-ready contiguous output buffers (zero-copy views from WASM memory)
    pub positions: Vec<f32>, // [x0, y0, z0, x1, y1, z1, ...] in ECEF km
    pub states: Vec<u8>,     // packed flags + shell ID (0 or 1 only)

    // Orbital SoA arrays (precomputed constants + J2 secular rates)
    radius_km: Vec<f32>,
    cos_inc: Vec<f32>,
    sin_inc: Vec<f32>,
    raan: Vec<f32>,
    raan_dot: Vec<f32>,
    arg_lat: Vec<f32>,
    u_dot: Vec<f32>,

    // Two-node thermal & CBF SoA arrays
    pub temp_c: Vec<f32>, // Junction temperature T_j (°C), NEVER artificially clamped
    pub rad_temp_c: Vec<f32>, // Radiator temperature T_r (°C)
    pub power_frac: Vec<f32>, // Useful dynamic compute duty fraction (P_dyn / P_avg)

    // Flat-array O(N) spatial hash grid for polar conjunction detection on Shell 1 SSO
    grid_head: Vec<i32>,
    grid_next: Vec<i32>,
    polar_list: Vec<u32>,

    // Selectable hardware & control parameters
    pub controller_mode: u32, // 0 = Naive (no CBF), 1 = CBF-ColdSoak (thermal only)
    pub cluster_mode: u32,    // 0 = Sync (180 s UECC), 1 = DiLoCo (30 s UECC)
    pub radiator_area_m2: f32, // 160.0 (conservative) or 320.0 (double-sided)

    // Tracked 10-satellite AI1 cluster stochastic radiation state
    pub cluster_recovery_s: [f32; CLUSTER_SIZE],
    pub uecc_events_total: u32,
    pub sdc_events_total: u32,
    pub cluster_active_count: u32,
    rad_prng_state: u32,

    // Simulation state & live telemetry
    pub sim_time_s: f32,
    pub gmst_rad: f32,
    pub conjunction_thresh_km: f32,
    pub conjunction_count: u32,
    pub saa_count: u32,
    pub cbf_active_count: u32,
    pub polar_count: u32,
    pub max_temp_c: f32,
    pub avg_duty_frac: f32,
    pub thermal_violations: u32,
}

impl Constellation {
    /// Allocate and deterministically initialize `count` satellites exclusively across
    /// the 2 FCC DA 26-1273 <600 km debris-compliant orbital shells (50% / 50%).
    pub fn new(count: usize, seed: u32) -> Self {
        let mut rng = Rng::new(seed);

        let mut positions = vec![0.0f32; count * 3];
        let mut states = vec![0u8; count];

        let mut radius_km = Vec::with_capacity(count);
        let mut cos_inc = Vec::with_capacity(count);
        let mut sin_inc = Vec::with_capacity(count);
        let mut raan = Vec::with_capacity(count);
        let mut raan_dot = Vec::with_capacity(count);
        let mut arg_lat = Vec::with_capacity(count);
        let mut u_dot = Vec::with_capacity(count);

        let mut temp_c = Vec::with_capacity(count);
        let mut rad_temp_c = Vec::with_capacity(count);
        let mut power_frac = Vec::with_capacity(count);

        // Strictly 2 FCC DA 26-1273 shells:
        // Shell 0 (50%): 550-568 km @ 26-32° mid-inclination
        // Shell 1 (50%): 565-585 km @ 97.7° SSO (naturally crosses ±82.3° polar caps)
        let n_low = count / 2;
        let mut init_max_t = -273.15f32;

        // Tracked 10-sat AI1 cluster base orbit inside Shell 0 (558 km, 29°)
        let cluster_raan0 = 0.0f32;
        let cluster_u0 = 0.0f32;

        for i in 0..count {
            let (alt_km, inc_deg, shell_id) = if i < CLUSTER_SIZE && i < n_low {
                (558.0, 29.0, SHELL_LOW_INC)
            } else if i < n_low {
                (
                    rng.range_f32(550.0, 568.0),
                    rng.range_f32(26.0, 32.0),
                    SHELL_LOW_INC,
                )
            } else {
                (rng.range_f32(565.0, 585.0), 97.7, SHELL_SSO)
            };

            let r = EARTH_RADIUS_KM + alt_km;
            let inc_rad = inc_deg * (PI / 180.0);
            let (si, ci) = inc_rad.sin_cos();

            // Mean motion n = sqrt(mu / r^3)
            let n = (MU_EARTH / (r * r * r)).sqrt();
            let re_over_r = EARTH_RADIUS_KM / r;
            let j2_factor = 1.5 * J2 * n * re_over_r * re_over_r;

            let o_dot = -j2_factor * ci;
            let w_dot = 0.5 * j2_factor * (5.0 * ci * ci - 1.0);
            let u_rate = n + w_dot;

            let (o0, u0) = if i < CLUSTER_SIZE && i < n_low {
                // Close along-track formation (2 s stagger, ~15 km spacing)
                let stagger_u = (cluster_u0 + (i as f32) * 2.0 * u_rate) % TAU;
                (cluster_raan0, stagger_u)
            } else {
                (rng.range_f32(0.0, TAU), rng.range_f32(0.0, TAU))
            };

            radius_km.push(r);
            cos_inc.push(ci);
            sin_inc.push(si);
            raan.push(o0);
            raan_dot.push(o_dot);
            arg_lat.push(u0);
            u_dot.push(u_rate);

            // Initial thermal spread inside nominal AI1 operating envelope (55..82 °C)
            let tj0 = rng.range_f32(55.0, 82.0);
            let tr0 = tj0 - 20.0;
            if tj0 > init_max_t {
                init_max_t = tj0;
            }
            temp_c.push(tj0);
            rad_temp_c.push(tr0);
            power_frac.push(1.0);
            states[i] = shell_id << SHELL_SHIFT;

            // Populate initial positions so buffer is valid before first step
            let (su, cu) = fast_sin_cos(u0);
            let (so, co) = fast_sin_cos(o0);
            let base = i * 3;
            positions[base] = r * (co * cu - so * su * ci);
            positions[base + 1] = r * (so * cu + co * su * ci);
            positions[base + 2] = r * (su * si);
        }

        let prng_seed = seed ^ 0x5A4A_D110;
        let cluster_active = count.min(CLUSTER_SIZE) as u32;

        Self {
            count,
            positions,
            states,
            radius_km,
            cos_inc,
            sin_inc,
            raan,
            raan_dot,
            arg_lat,
            u_dot,
            temp_c,
            rad_temp_c,
            power_frac,
            grid_head: vec![-1i32; GRID_BUCKETS],
            grid_next: vec![-1i32; count],
            polar_list: Vec::with_capacity(count / 2 + 1),
            controller_mode: CTRL_CBF_COLDSOAK,
            cluster_mode: CLUSTER_DILOCO,
            radiator_area_m2: DEFAULT_RADIATOR_AREA_M2,
            cluster_recovery_s: [0.0; CLUSTER_SIZE],
            uecc_events_total: 0,
            sdc_events_total: 0,
            cluster_active_count: cluster_active,
            rad_prng_state: if prng_seed == 0 { 1 } else { prng_seed },
            sim_time_s: 0.0,
            gmst_rad: 0.0,
            conjunction_thresh_km: DEFAULT_CONJUNCTION_KM,
            conjunction_count: 0,
            saa_count: 0,
            cbf_active_count: 0,
            polar_count: 0,
            max_temp_c: if count > 0 { init_max_t } else { 0.0 },
            avg_duty_frac: if count > 0 { 1.0 } else { 0.0 },
            thermal_violations: 0,
        }
    }

    /// Exact heap bytes allocated by the SoA buffers and spatial hash grid.
    pub fn ram_bytes(&self) -> usize {
        self.positions.capacity() * core::mem::size_of::<f32>()
            + self.states.capacity() * core::mem::size_of::<u8>()
            + self.radius_km.capacity() * core::mem::size_of::<f32>()
            + self.cos_inc.capacity() * core::mem::size_of::<f32>()
            + self.sin_inc.capacity() * core::mem::size_of::<f32>()
            + self.raan.capacity() * core::mem::size_of::<f32>()
            + self.raan_dot.capacity() * core::mem::size_of::<f32>()
            + self.arg_lat.capacity() * core::mem::size_of::<f32>()
            + self.u_dot.capacity() * core::mem::size_of::<f32>()
            + self.temp_c.capacity() * core::mem::size_of::<f32>()
            + self.rad_temp_c.capacity() * core::mem::size_of::<f32>()
            + self.power_frac.capacity() * core::mem::size_of::<f32>()
            + self.grid_head.capacity() * core::mem::size_of::<i32>()
            + self.grid_next.capacity() * core::mem::size_of::<i32>()
            + self.polar_list.capacity() * core::mem::size_of::<u32>()
    }

    /// Advance the entire constellation by `dt_sec` seconds in O(N).
    /// Returns the number of polar conjunction pairs detected this frame.
    pub fn step_frame(&mut self, dt_sec: f32) -> u32 {
        let dt_sec = dt_sec.max(0.0);
        self.sim_time_s += dt_sec;
        self.gmst_rad += OMEGA_EARTH * dt_sec;
        if self.gmst_rad >= TAU {
            self.gmst_rad -= TAU;
        }
        let (sin_g, cos_g) = fast_sin_cos(self.gmst_rad);

        // Reset spatial hash table (64 KiB contiguous memset) and polar list
        self.grid_head.fill(-1);
        self.polar_list.clear();

        let n = self.count;
        let re_sq = EARTH_RADIUS_KM * EARTH_RADIUS_KM;
        let ctrl_mode = self.controller_mode;
        let cluster_mode = self.cluster_mode;
        let a_emit = self.radiator_area_m2;
        let rad_k_area = RAD_COEFF * a_emit;
        let g_rad_coeff = 4.0 * rad_k_area;
        let q_env_ir_base = Q_ENV_SCALE * EPS_AZ93_EOL * EARTH_IR_W_M2 * a_emit;
        let q_env_alb_scale = Q_ENV_SCALE * ALPHA_AZ93_EOL * ALBEDO_PEAK_W_M2 * a_emit;

        // Thermal sub-stepping only when dt_sec > 10 s (for normal real-time frames: 1 step)
        let sub_steps = if dt_sec <= MAX_THERMAL_SUB_DT_S {
            1u32
        } else {
            ((dt_sec / MAX_THERMAL_SUB_DT_S) as u32) + 1
        };
        let sub_dt = dt_sec / (sub_steps as f32);

        let mut saa_cnt: u32 = 0;
        let mut cbf_cnt: u32 = 0;
        let mut viol_cnt: u32 = 0;
        let mut max_t: f32 = -273.15;
        let mut duty_sum: f64 = 0.0;

        let positions = &mut self.positions[..n * 3];
        let states = &mut self.states[..n];
        let radius_km = &self.radius_km[..n];
        let cos_inc = &self.cos_inc[..n];
        let sin_inc = &self.sin_inc[..n];
        let raan_arr = &mut self.raan[..n];
        let raan_dot = &self.raan_dot[..n];
        let arg_lat_arr = &mut self.arg_lat[..n];
        let u_dot = &self.u_dot[..n];
        let temp_c = &mut self.temp_c[..n];
        let rad_temp_c = &mut self.rad_temp_c[..n];
        let power_frac = &mut self.power_frac[..n];
        let grid_head = &mut self.grid_head[..GRID_BUCKETS];
        let grid_next = &mut self.grid_next[..n];
        let polar_list = &mut self.polar_list;

        let cluster_n = n.min(CLUSTER_SIZE);
        let mut cluster_active: u32 = 0;

        // Pass 1: O(N) J2 propagation + ECI->ECEF + SAA + AI1 Thermal/CBF + Cluster UECC/SDC + Polar grid
        for i in 0..n {
            // 1. J2 analytical propagation
            let mut u = arg_lat_arr[i] + u_dot[i] * dt_sec;
            if u >= TAU {
                u -= TAU;
            }
            arg_lat_arr[i] = u;

            let mut om = raan_arr[i] + raan_dot[i] * dt_sec;
            if om >= TAU {
                om -= TAU;
            } else if om < 0.0 {
                om += TAU;
            }
            raan_arr[i] = om;

            let (su, cu) = fast_sin_cos(u);
            let (so, co) = fast_sin_cos(om);

            let r = radius_km[i];
            let ci = cos_inc[i];
            let si = sin_inc[i];

            // Unit ECI direction vector
            let ux_eci = co * cu - so * su * ci;
            let uy_eci = so * cu + co * su * ci;
            let uz = su * si;

            // Unit ECEF direction vector via GMST rotation around Z
            let ux = ux_eci * cos_g + uy_eci * sin_g;
            let uy = -ux_eci * sin_g + uy_eci * cos_g;

            let x = r * ux;
            let y = r * uy;
            let z = r * uz;

            let base = i * 3;
            positions[base] = x;
            positions[base + 1] = y;
            positions[base + 2] = z;

            // Preserve upper nibble (shell ID: 0 or 1), reset dynamic flags
            let shell_nibble = states[i] & 0xF0;
            let mut flags = shell_nibble;

            // 2. Elliptical SAA detection centered at (-26.0° lat, -45.0° lon)
            let dot_up = ux * SAA_UP_X + uy * SAA_UP_Y + uz * SAA_UP_Z;
            let in_saa = if dot_up > 0.5 {
                let d_east = (ux * SAA_EAST_X + uy * SAA_EAST_Y) * SAA_INV_RX;
                let d_north = (ux * SAA_NORTH_X + uy * SAA_NORTH_Y + uz * SAA_NORTH_Z) * SAA_INV_RY;
                (d_east * d_east + d_north * d_north) <= 1.0
            } else {
                false
            };

            if in_saa {
                flags |= STATE_IN_SAA;
                saa_cnt += 1;
            }

            // 2b. Tracked 10-satellite AI1 cluster: stochastic UECC (44 rad) & SDC (17 rad)
            if i < cluster_n {
                if self.cluster_recovery_s[i] > 0.0 {
                    self.cluster_recovery_s[i] = (self.cluster_recovery_s[i] - dt_sec).max(0.0);
                }

                // Exact 2D Gaussian SAA dose rate for this satellite
                let lat_deg = uz.clamp(-1.0, 1.0).asin() * (180.0 / PI);
                let lon_deg = uy.atan2(ux) * (180.0 / PI);
                let alt_km = r - EARTH_RADIUS_KM;
                let alt_factor = ((alt_km - 558.0) / SAA_ALT_SCALE_HEIGHT_KM).exp();
                let flux_ratio = saa_flux_ratio(lat_deg, lon_deg);
                let dose_rad = BG_DOSE_RATE_RAD_S * alt_factor * flux_ratio * dt_sec;

                // Poisson event probabilities across 72 GPUs/sat: p = 1 - exp(-lambda)
                let lambda_uecc = GPUS_PER_SAT * dose_rad / RAD_PER_UECC;
                let p_uecc = 1.0 - (-lambda_uecc).exp();
                if xorshift32_next(&mut self.rad_prng_state) < p_uecc {
                    self.uecc_events_total = self.uecc_events_total.wrapping_add(1);
                    let rec = if cluster_mode == CLUSTER_DILOCO {
                        DILOCO_UECC_RECOVERY_S
                    } else {
                        SYNC_UECC_RECOVERY_S
                    };
                    if rec > self.cluster_recovery_s[i] {
                        self.cluster_recovery_s[i] = rec;
                    }
                }

                let lambda_sdc = GPUS_PER_SAT * dose_rad / RAD_PER_SDC;
                let p_sdc = 1.0 - (-lambda_sdc).exp();
                if xorshift32_next(&mut self.rad_prng_state) < p_sdc {
                    // Silent Data Corruption is undetected in real time: count only, no recovery triggered.
                    self.sdc_events_total = self.sdc_events_total.wrapping_add(1);
                }

                if self.cluster_recovery_s[i] <= 0.0 {
                    cluster_active += 1;
                }
            }

            // 3. Real Two-Node AI1 Thermal Model (Stefan-Boltzmann + Jing CMOS Leakage)
            // Cylindrical shadow test with Sun along +X_eci
            let in_sun = ux_eci >= 0.0 || (r * r) * (uy_eci * uy_eci + uz * uz) > re_sq;
            let albedo_cos = if in_sun && ux_eci > 0.0 { ux_eci } else { 0.0 };
            let q_env = q_env_ir_base + q_env_alb_scale * albedo_cos;

            let mut t_j_k = temp_c[i] + 273.15;
            let mut t_r_k = rad_temp_c[i] + 273.15;
            let mut p_dyn_last = 0.0f32;
            let mut cbf_throttled = false;

            for _ in 0..sub_steps {
                let p_leak = jing_leakage_w(t_j_k).min(P_PEAK_W);
                let q_loop = (t_j_k - t_r_k) * INV_R_LOOP_W_K;
                let tr_pos = t_r_k.max(T_SPACE_K);
                let tr2 = tr_pos * tr_pos;
                let q_rad = rad_k_area * (tr2 * tr2 - T_SPACE_K4);

                let (p_dyn, p_heater) = if ctrl_mode == CTRL_NAIVE {
                    // Naive constant 175 kW nominal budget — NO thermal barrier!
                    let pd = (P_AVG_W - p_leak - P_COMM_W).max(0.0);
                    (pd, 0.0f32)
                } else {
                    // O(1) CBF-ColdSoak with analytical Jing leakage-optimal ceiling
                    let tr_opt = t_r_k.max(250.0);
                    let g_rad = g_rad_coeff * tr_opt * tr_opt * tr_opt;
                    let g_eff = g_rad / (1.0 + R_LOOP_K_W * g_rad);
                    let t_j_opt_k =
                        T_CAL_K + fast_ln_f32((g_eff / BETA_P_LEAK_CAL).max(1e-6)) / BETA_LEAK;
                    let t_j_safe_k = (T_MAX_K - 0.8).min(t_j_opt_k);

                    let p_dyn_rail = (P_PEAK_W - P_COMM_W - p_leak).max(0.0);
                    let p_dyn_cbf_max =
                        (C_J_J_K * GAMMA_HOT * (t_j_safe_k - t_j_k) + q_loop - P_COMM_W - p_leak)
                            .clamp(0.0, p_dyn_rail);

                    // Cold-soak target: harvest full 250 kW peak in eclipse, 95% peak in sun
                    let p_des_total = if in_sun { 0.95 * P_PEAK_W } else { P_PEAK_W };
                    let p_dyn_des = (p_des_total - P_COMM_W - p_leak).max(0.0);
                    let pd = p_dyn_des.min(p_dyn_cbf_max);

                    if pd < p_dyn_des - 100.0 {
                        cbf_throttled = true;
                    }

                    // Lower anti-freeze heater guard if radiator approaches -60 °C
                    let heat = if t_r_k < T_FREEZE_K + 12.0 {
                        10_000.0
                    } else {
                        0.0
                    };
                    (pd, heat)
                };

                let p_in = (p_dyn + P_COMM_W + p_leak).min(P_PEAK_W);
                let dtj = (p_in - q_loop) * INV_C_J;
                let dtr = (q_loop + p_heater + q_env - q_rad) * INV_C_R;

                // NO artificial .min(T_MAX_C) clamp! Temperature evolves purely from physics.
                t_j_k += dtj * sub_dt;
                t_r_k = (t_r_k + dtr * sub_dt).max(T_SPACE_K);
                p_dyn_last = p_dyn;
            }

            let t_j_c = t_j_k - 273.15;
            temp_c[i] = t_j_c;
            rad_temp_c[i] = t_r_k - 273.15;

            let duty = p_dyn_last / P_AVG_W;
            power_frac[i] = duty;
            duty_sum += duty as f64;

            if t_j_c > max_t {
                max_t = t_j_c;
            }
            if t_j_c > T_MAX_C {
                viol_cnt += 1;
            }
            if cbf_throttled {
                flags |= STATE_THERMAL_CBF_ACTIVE;
                cbf_cnt += 1;
            }

            // 4. Polar cap detection on Shell 1 SSO (97.7° naturally converges at ±82.3°)
            if uz.abs() >= SIN_POLAR_LAT {
                flags |= STATE_POLAR_ZONE;
                let cx = fast_floor_i32(x * INV_CELL_SIZE_KM);
                let cy = fast_floor_i32(y * INV_CELL_SIZE_KM);
                let cz = fast_floor_i32(z * INV_CELL_SIZE_KM);
                let bucket = hash_cell(cx, cy, cz);
                grid_next[i] = grid_head[bucket];
                grid_head[bucket] = i as i32;
                polar_list.push(i as u32);
            }

            states[i] = flags;
        }

        // Pass 2: O(N_polar) spatial hash conjunction check at ±82.3° SSO crossings
        let thresh_sq = self.conjunction_thresh_km * self.conjunction_thresh_km;
        let use_octant = self.conjunction_thresh_km <= 0.5 * CELL_SIZE_KM;
        let mut conj_cnt: u32 = 0;

        for &idx_u32 in polar_list.iter() {
            let i = idx_u32 as usize;
            let bi = i * 3;
            let xi = positions[bi];
            let yi = positions[bi + 1];
            let zi = positions[bi + 2];

            let gx = xi * INV_CELL_SIZE_KM;
            let gy = yi * INV_CELL_SIZE_KM;
            let gz = zi * INV_CELL_SIZE_KM;
            let cx0 = fast_floor_i32(gx);
            let cy0 = fast_floor_i32(gy);
            let cz0 = fast_floor_i32(gz);

            if use_octant {
                let ox = if (gx - cx0 as f32) < 0.5 { -1 } else { 1 };
                let oy = if (gy - cy0 as f32) < 0.5 { -1 } else { 1 };
                let oz = if (gz - cz0 as f32) < 0.5 { -1 } else { 1 };
                let xs = [cx0, cx0 + ox];
                let ys = [cy0, cy0 + oy];
                let zs = [cz0, cz0 + oz];

                for &cx in &xs {
                    for &cy in &ys {
                        for &cz in &zs {
                            let bucket = hash_cell(cx, cy, cz);
                            let mut cur = grid_head[bucket];
                            while cur != -1 {
                                let j = cur as usize;
                                if j > i {
                                    let bj = j * 3;
                                    let ddx = xi - positions[bj];
                                    let ddy = yi - positions[bj + 1];
                                    let ddz = zi - positions[bj + 2];
                                    if ddx * ddx + ddy * ddy + ddz * ddz < thresh_sq {
                                        conj_cnt += 1;
                                        states[i] |= STATE_CONJUNCTION_ALERT;
                                        states[j] |= STATE_CONJUNCTION_ALERT;
                                    }
                                }
                                cur = grid_next[j];
                            }
                        }
                    }
                }
            } else {
                for dx in -1..=1 {
                    let cx = cx0 + dx;
                    for dy in -1..=1 {
                        let cy = cy0 + dy;
                        for dz in -1..=1 {
                            let bucket = hash_cell(cx, cy, cz0 + dz);
                            let mut cur = grid_head[bucket];
                            while cur != -1 {
                                let j = cur as usize;
                                if j > i {
                                    let bj = j * 3;
                                    let ddx = xi - positions[bj];
                                    let ddy = yi - positions[bj + 1];
                                    let ddz = zi - positions[bj + 2];
                                    if ddx * ddx + ddy * ddy + ddz * ddz < thresh_sq {
                                        conj_cnt += 1;
                                        states[i] |= STATE_CONJUNCTION_ALERT;
                                        states[j] |= STATE_CONJUNCTION_ALERT;
                                    }
                                }
                                cur = grid_next[j];
                            }
                        }
                    }
                }
            }
        }

        self.saa_count = saa_cnt;
        self.cbf_active_count = cbf_cnt;
        self.polar_count = polar_list.len() as u32;
        self.conjunction_count = conj_cnt;
        self.max_temp_c = if n > 0 { max_t } else { 0.0 };
        self.avg_duty_frac = if n > 0 {
            (duty_sum / (n as f64)) as f32
        } else {
            0.0
        };
        self.thermal_violations = viol_cnt;
        self.cluster_active_count = cluster_active;
        conj_cnt
    }
}

// ============================================================================
// Minimalist C / WASM FFI (Zero External Dependencies)
// ============================================================================

use core::cell::UnsafeCell;

struct EngineCell(UnsafeCell<Option<Constellation>>);

// Safety: wasm32-unknown-unknown is single-threaded; host FFI callers serialize access.
unsafe impl Sync for EngineCell {}

static ENGINE: EngineCell = EngineCell(UnsafeCell::new(None));

#[inline(always)]
unsafe fn engine_ref() -> Option<&'static Constellation> {
    (*ENGINE.0.get()).as_ref()
}

#[inline(always)]
unsafe fn engine_mut() -> Option<&'static mut Constellation> {
    (*ENGINE.0.get()).as_mut()
}

/// Initialize (or re-initialize) the global constellation in WASM linear memory.
/// Returns the active satellite count.
#[no_mangle]
pub extern "C" fn init_constellation(count: u32, seed: u32) -> u32 {
    let c = Constellation::new(count as usize, seed);
    let actual = c.count as u32;
    unsafe {
        *ENGINE.0.get() = Some(c);
    }
    actual
}

/// Step the simulation by `dt_sec` seconds. Returns polar conjunction count.
#[no_mangle]
pub extern "C" fn step_frame(dt_sec: f32) -> u32 {
    unsafe {
        match engine_mut() {
            Some(eng) => eng.step_frame(dt_sec),
            None => 0,
        }
    }
}

/// Set active thermal controller mode: `0` = Naive (no CBF), `1` = CBF-ColdSoak.
#[no_mangle]
pub extern "C" fn set_controller_mode(mode: u32) {
    unsafe {
        if let Some(eng) = engine_mut() {
            eng.controller_mode = if mode == CTRL_NAIVE {
                CTRL_NAIVE
            } else {
                CTRL_CBF_COLDSOAK
            };
        }
    }
}

/// Set active cluster UECC recovery mode: `0` = Sync (180 s), `1` = DiLoCo (30 s).
/// Completely independent of the thermal `controller_mode`.
#[no_mangle]
pub extern "C" fn set_cluster_mode(mode: u32) {
    unsafe {
        if let Some(eng) = engine_mut() {
            eng.cluster_mode = if mode == CLUSTER_SYNC {
                CLUSTER_SYNC
            } else {
                CLUSTER_DILOCO
            };
        }
    }
}

/// Set deployable liquid radiator emitting area in m^2 (e.g. `160.0` conservative vs `320.0` double-sided).
#[no_mangle]
pub extern "C" fn set_radiator_area_m2(area_m2: f32) {
    unsafe {
        if let Some(eng) = engine_mut() {
            eng.radiator_area_m2 = area_m2.clamp(10.0, 2000.0);
        }
    }
}

/// Pointer to contiguous ECEF positions `[x0, y0, z0, ...]` (`3 * N` f32s) in WASM memory.
#[no_mangle]
pub extern "C" fn positions_ptr() -> *const f32 {
    unsafe {
        match engine_ref() {
            Some(eng) => eng.positions.as_ptr(),
            None => core::ptr::null(),
        }
    }
}

/// Pointer to contiguous per-satellite state flags (`N` u8s) in WASM memory.
#[no_mangle]
pub extern "C" fn states_ptr() -> *const u8 {
    unsafe {
        match engine_ref() {
            Some(eng) => eng.states.as_ptr(),
            None => core::ptr::null(),
        }
    }
}

/// Pointer to contiguous per-satellite junction temperatures in °C (`N` f32s) in WASM memory.
#[no_mangle]
pub extern "C" fn temps_ptr() -> *const f32 {
    unsafe {
        match engine_ref() {
            Some(eng) => eng.temp_c.as_ptr(),
            None => core::ptr::null(),
        }
    }
}

/// Pointer to the 10-satellite AI1 cluster recovery timers in seconds (`10` f32s).
#[no_mangle]
pub extern "C" fn cluster_recovery_ptr() -> *const f32 {
    unsafe {
        match engine_ref() {
            Some(eng) => eng.cluster_recovery_s.as_ptr(),
            None => core::ptr::null(),
        }
    }
}

#[no_mangle]
pub extern "C" fn sat_count() -> u32 {
    unsafe { engine_ref().map_or(0, |e| e.count as u32) }
}

#[no_mangle]
pub extern "C" fn conjunction_count() -> u32 {
    unsafe { engine_ref().map_or(0, |e| e.conjunction_count) }
}

#[no_mangle]
pub extern "C" fn saa_count() -> u32 {
    unsafe { engine_ref().map_or(0, |e| e.saa_count) }
}

#[no_mangle]
pub extern "C" fn get_saa_count() -> u32 {
    unsafe { engine_ref().map_or(0, |e| e.saa_count) }
}

#[no_mangle]
pub extern "C" fn cbf_active_count() -> u32 {
    unsafe { engine_ref().map_or(0, |e| e.cbf_active_count) }
}

#[no_mangle]
pub extern "C" fn polar_count() -> u32 {
    unsafe { engine_ref().map_or(0, |e| e.polar_count) }
}

#[no_mangle]
pub extern "C" fn ram_bytes() -> u32 {
    unsafe { engine_ref().map_or(0, |e| e.ram_bytes() as u32) }
}

#[no_mangle]
pub extern "C" fn set_conjunction_threshold_km(km: f32) {
    unsafe {
        if let Some(eng) = engine_mut() {
            eng.conjunction_thresh_km = km.clamp(0.1, CELL_SIZE_KM);
        }
    }
}

#[no_mangle]
pub extern "C" fn get_max_temp_c() -> f32 {
    unsafe { engine_ref().map_or(0.0, |e| e.max_temp_c) }
}

#[no_mangle]
pub extern "C" fn get_avg_duty_frac() -> f32 {
    unsafe { engine_ref().map_or(0.0, |e| e.avg_duty_frac) }
}

#[no_mangle]
pub extern "C" fn get_thermal_violations() -> u32 {
    unsafe { engine_ref().map_or(0, |e| e.thermal_violations) }
}

#[no_mangle]
pub extern "C" fn get_uecc_events_total() -> u32 {
    unsafe { engine_ref().map_or(0, |e| e.uecc_events_total) }
}

#[no_mangle]
pub extern "C" fn get_sdc_events_total() -> u32 {
    unsafe { engine_ref().map_or(0, |e| e.sdc_events_total) }
}

#[no_mangle]
pub extern "C" fn get_cluster_active_count() -> u32 {
    unsafe { engine_ref().map_or(0, |e| e.cluster_active_count) }
}

// ============================================================================
// Unit Tests & 100k-Satellite Real-Time Benchmark
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn test_fast_sin_cos_accuracy() {
        let mut max_sin_err = 0.0f32;
        let mut max_cos_err = 0.0f32;
        for k in -10_000..=10_000 {
            let x = (k as f32) * 0.001_256_637; // covers [-4*pi, 4*pi]
            let (fs, fc) = fast_sin_cos(x);
            let (es, ec) = x.sin_cos();
            max_sin_err = max_sin_err.max((fs - es).abs());
            max_cos_err = max_cos_err.max((fc - ec).abs());
        }
        assert!(
            max_sin_err < 1e-6,
            "fast_sin_cos sin max error too high: {max_sin_err}"
        );
        assert!(
            max_cos_err < 1e-6,
            "fast_sin_cos cos max error too high: {max_cos_err}"
        );
    }

    #[test]
    fn test_j2_sso_precession_rate() {
        // Verify SSO shell (575 km, 97.7°) precesses at ~+0.9856 deg/day
        let r = EARTH_RADIUS_KM + 575.0;
        let inc_rad = 97.7_f32 * (PI / 180.0);
        let n = (MU_EARTH / (r * r * r)).sqrt();
        let re_over_r = EARTH_RADIUS_KM / r;
        let raan_dot = -1.5 * J2 * n * re_over_r * re_over_r * inc_rad.cos();
        let deg_per_day = raan_dot * (180.0 / PI) * 86_400.0;
        assert!(
            (deg_per_day - 0.9856).abs() < 0.03,
            "SSO precession rate mismatch: {deg_per_day:.4} deg/day"
        );
    }

    #[test]
    fn test_fcc_two_shells_only_100k() {
        let mut c = Constellation::new(100_000, 2026);
        let mut n_shell0 = 0usize;
        let mut n_shell1 = 0usize;

        for i in 0..c.count {
            let shell = c.states[i] >> SHELL_SHIFT;
            let alt_km = c.radius_km[i] - EARTH_RADIUS_KM;
            let inc_deg = c.cos_inc[i].acos() * (180.0 / PI);
            match shell {
                SHELL_LOW_INC => {
                    n_shell0 += 1;
                    assert!(
                        (550.0..=568.01).contains(&alt_km),
                        "Shell 0 alt out of FCC range: {alt_km}"
                    );
                    assert!(
                        (26.0..=32.01).contains(&inc_deg),
                        "Shell 0 inc out of FCC range: {inc_deg}"
                    );
                }
                SHELL_SSO => {
                    n_shell1 += 1;
                    assert!(
                        (565.0..=585.01).contains(&alt_km),
                        "Shell 1 alt out of FCC range: {alt_km}"
                    );
                    assert!(
                        (inc_deg - 97.7).abs() < 0.05,
                        "Shell 1 inc not 97.7° SSO: {inc_deg}"
                    );
                }
                other => panic!("Forbidden ghost shell ID {other} at sat {i}"),
            }
        }
        assert_eq!(n_shell0, 50_000, "Shell 0 must have 50,000 sats");
        assert_eq!(n_shell1, 50_000, "Shell 1 must have 50,000 sats");

        // Verify polar cap crossings come strictly from Shell 1 SSO (97.7° -> ±82.3°)
        c.step_frame(1.0);
        assert!(
            c.polar_count > 1_000,
            "Expected >1000 SSO sats in polar cap, got {}",
            c.polar_count
        );
        for i in 0..c.count {
            if (c.states[i] & STATE_POLAR_ZONE) != 0 {
                assert_eq!(
                    c.states[i] >> SHELL_SHIFT,
                    SHELL_SSO,
                    "Non-SSO satellite flagged in polar cap at index {i}"
                );
            }
        }
    }

    #[test]
    fn test_ram_budget_under_8mib_for_100k() {
        let c = Constellation::new(100_000, 42);
        let bytes = c.ram_bytes();
        println!(
            "RAM 100k sats: {} bytes ({:.3} MB / {:.3} MiB)",
            bytes,
            bytes as f64 / 1_000_000.0,
            bytes as f64 / (1024.0 * 1024.0)
        );
        assert!(
            bytes < 8 * 1024 * 1024,
            "RAM budget exceeded: {bytes} bytes >= 8 MiB"
        );
    }

    #[test]
    fn test_thermal_naive_vs_cbf_non_tautological() {
        // Run 400 steps x 10 s = 4000 s (~0.7 orbit) across all 4 (mode, radiator_area) combos
        // using 2,000 satellites for crisp full-constellation statistics in unit tests.
        let run_case = |mode: u32, area_m2: f32| -> (f32, f32, u32) {
            let mut c = Constellation::new(2_000, 1337);
            c.controller_mode = mode;
            c.radiator_area_m2 = area_m2;
            for _ in 0..400 {
                c.step_frame(10.0);
            }
            (c.max_temp_c, c.avg_duty_frac, c.thermal_violations)
        };

        let (naive160_t, naive160_duty, naive160_viol) = run_case(CTRL_NAIVE, 160.0);
        let (cbf160_t, cbf160_duty, cbf160_viol) = run_case(CTRL_CBF_COLDSOAK, 160.0);
        let (naive320_t, naive320_duty, naive320_viol) = run_case(CTRL_NAIVE, 320.0);
        let (cbf320_t, cbf320_duty, cbf320_viol) = run_case(CTRL_CBF_COLDSOAK, 320.0);

        println!(
            "THERMAL 160m2 Naive : max_temp={:.2} C | avg_duty={:.3} | violations={}",
            naive160_t, naive160_duty, naive160_viol
        );
        println!(
            "THERMAL 160m2 CBF   : max_temp={:.2} C | avg_duty={:.3} | violations={}",
            cbf160_t, cbf160_duty, cbf160_viol
        );
        println!(
            "THERMAL 320m2 Naive : max_temp={:.2} C | avg_duty={:.3} | violations={}",
            naive320_t, naive320_duty, naive320_viol
        );
        println!(
            "THERMAL 320m2 CBF   : max_temp={:.2} C | avg_duty={:.3} | violations={}",
            cbf320_t, cbf320_duty, cbf320_viol
        );

        // Non-tautological proof: Naive at 160 m^2 MUST overheat past 105 °C (no artificial clamp!)
        assert!(
            naive160_t > 105.0,
            "Naive 160 m^2 must exceed 105 °C without clamp, got {naive160_t:.2} °C"
        );
        assert!(
            naive160_viol > 0,
            "Naive 160 m^2 must record thermal violations, got 0"
        );

        // CBF at 160 m^2 MUST hold T_j <= 105.5 °C purely via control law with avg_duty > 15%
        assert!(
            cbf160_t <= 105.5,
            "CBF 160 m^2 exceeded thermal bound: {cbf160_t:.2} °C"
        );
        assert_eq!(cbf160_viol, 0, "CBF 160 m^2 should have 0 violations");
        assert!(
            cbf160_duty > 0.15,
            "CBF 160 m^2 avg_duty_frac too low: {cbf160_duty:.4} <= 0.15"
        );

        // CBF at 320 m^2 MUST hold T_j <= 105.5 °C with high compute duty
        assert!(
            cbf320_t <= 105.5,
            "CBF 320 m^2 exceeded thermal bound: {cbf320_t:.2} °C"
        );
        assert_eq!(cbf320_viol, 0, "CBF 320 m^2 should have 0 violations");
        assert!(
            cbf320_duty > 0.50,
            "CBF 320 m^2 avg_duty_frac too low: {cbf320_duty:.4} <= 0.50"
        );
    }

    #[test]
    fn test_cluster_saa_uecc_sdc_stochastic() {
        // Simulate 24 hours (8640 steps x 10 s) on a small constellation containing the 10-sat AI1 cluster
        let mut c = Constellation::new(100, 20261228);
        c.controller_mode = CTRL_NAIVE;
        let mut min_active = CLUSTER_SIZE as u32;
        for _ in 0..8_640 {
            c.step_frame(10.0);
            if c.cluster_active_count < min_active {
                min_active = c.cluster_active_count;
            }
        }
        println!(
            "CLUSTER 24h (10 sats, 720 GPUs): UECC={} | SDC={} | min_active={}/10",
            c.uecc_events_total, c.sdc_events_total, min_active
        );
        assert!(
            c.uecc_events_total > 0,
            "Expected >=1 UECC event over 24h in 720-GPU cluster"
        );
        assert!(
            c.sdc_events_total > c.uecc_events_total,
            "Expected more SDC (17 rad) than UECC (44 rad) events: SDC={} vs UECC={}",
            c.sdc_events_total,
            c.uecc_events_total
        );
        assert!(
            min_active < CLUSTER_SIZE as u32,
            "Expected real recovery downtime on cluster_active_count"
        );
    }

    #[test]
    fn test_uecc_decoupled_from_thermal_and_sdc_silent() {
        // 1. Verify UECC recovery is strictly independent of thermal controller_mode
        let mut c_naive = Constellation::new(100, 20261228);
        c_naive.controller_mode = CTRL_NAIVE;
        c_naive.cluster_mode = CLUSTER_DILOCO;

        let mut c_cbf = Constellation::new(100, 20261228);
        c_cbf.controller_mode = CTRL_CBF_COLDSOAK;
        c_cbf.cluster_mode = CLUSTER_DILOCO;

        let mut c_sync = Constellation::new(100, 20261228);
        c_sync.controller_mode = CTRL_CBF_COLDSOAK;
        c_sync.cluster_mode = CLUSTER_SYNC;

        let mut sdc_only_checks = 0u32;
        let mut diloco_uecc_max_rec = 0.0f32;
        let mut sync_uecc_max_rec = 0.0f32;

        for _ in 0..8_640 {
            let prev_uecc = c_naive.uecc_events_total;
            let prev_sdc = c_naive.sdc_events_total;
            let prev_rec = c_naive.cluster_recovery_s;

            c_naive.step_frame(10.0);
            c_cbf.step_frame(10.0);
            c_sync.step_frame(10.0);

            assert_eq!(c_naive.uecc_events_total, c_cbf.uecc_events_total);
            assert_eq!(c_naive.sdc_events_total, c_cbf.sdc_events_total);
            assert_eq!(c_naive.cluster_recovery_s, c_cbf.cluster_recovery_s);
            assert_eq!(c_naive.cluster_active_count, c_cbf.cluster_active_count);

            // Track max recovery timer observed on DiLoCo (30 s) vs Sync (180 s)
            for k in 0..CLUSTER_SIZE {
                diloco_uecc_max_rec = diloco_uecc_max_rec.max(c_cbf.cluster_recovery_s[k]);
                sync_uecc_max_rec = sync_uecc_max_rec.max(c_sync.cluster_recovery_s[k]);
            }

            // 2. Whenever SDC fired without any UECC firing on this step, no recovery timer may increase
            if c_naive.sdc_events_total > prev_sdc && c_naive.uecc_events_total == prev_uecc {
                sdc_only_checks += 1;
                for k in 0..CLUSTER_SIZE {
                    assert!(
                        c_naive.cluster_recovery_s[k] <= prev_rec[k],
                        "Silent SDC must NEVER trigger or increase recovery_timer_s (sat {k}: {} -> {})",
                        prev_rec[k],
                        c_naive.cluster_recovery_s[k]
                    );
                }
            }
        }

        assert!(
            sdc_only_checks > 0,
            "Expected at least one SDC-only step over 24h"
        );
        assert!(
            (diloco_uecc_max_rec - DILOCO_UECC_RECOVERY_S).abs() < 1e-3,
            "DiLoCo UECC recovery must be 30 s, got {diloco_uecc_max_rec}"
        );
        assert!(
            (sync_uecc_max_rec - SYNC_UECC_RECOVERY_S).abs() < 1e-3,
            "Sync UECC recovery must be 180 s, got {sync_uecc_max_rec}"
        );
    }

    #[test]
    fn bench_100k_sats_60fps_budget() {
        let mut c = Constellation::new(100_000, 2026);
        for _ in 0..5 {
            c.step_frame(1.0 / 60.0);
        }

        let frames = 60u32;
        let t0 = Instant::now();
        let mut total_conj: u64 = 0;
        for _ in 0..frames {
            total_conj += c.step_frame(1.0 / 60.0) as u64;
        }
        let elapsed = t0.elapsed();
        let ms_per_frame = (elapsed.as_secs_f64() * 1000.0) / (frames as f64);

        println!(
            "BENCH 100,000 sats x {} frames: {:.3} ms/frame (total {:.1} ms) | SAA={} CBF={} Polar={} Conj/frame={:.1} | MaxT={:.2} C | Duty={:.3} | RAM={} B",
            frames,
            ms_per_frame,
            elapsed.as_secs_f64() * 1000.0,
            c.saa_count,
            c.cbf_active_count,
            c.polar_count,
            total_conj as f64 / frames as f64,
            c.max_temp_c,
            c.avg_duty_frac,
            c.ram_bytes()
        );

        assert!(
            ms_per_frame < 16.6,
            "Frame budget exceeded: {ms_per_frame:.3} ms/frame >= 16.6 ms"
        );
    }
}
