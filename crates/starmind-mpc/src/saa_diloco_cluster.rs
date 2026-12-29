//! Pure-Rust (zero external dependencies) orbital SAA radiation, SDC, & DiLoCo
//! distributed training Monte Carlo simulator for the Starmind AI1 cluster.
//!
//! Primary-source constants & epistemic status:
//! - Google *Project Suncatcher* (arXiv:2511.19468):
//!   - Orbital TID anchor (p. 5): **~150 rad(Si)/yr** for **SSO 650 km** with 10 mm Al shielding.
//!   - HBM UECC tolerance (Section 4.3): **~44 rad(Si)/UECC** (TPU/HBM verified; HBM4/Vera Rubin extrapolation NON PROUVEE).
//!   - Silent Data Corruption (SDC) rate (p. 6): **~17 rad(Si)/SDC** (~2.59x more frequent than UECC).
//! - FCC DA 26-1273 target shells (< 600 km):
//!   - **Shell 2 SSO (`575 km / 97.7 deg`)**: primary anchor calibrated to `150 rad(Si)/yr`
//!     (conservative proxy for Suncatcher 650 km SSO 10 mm Al); supports both Nominal (1x)
//!     and Polar Solar Particle Event SPE (10x mean orbital dose added ONLY at `|lat| >= 60 deg`,
//!     leaving the SAA Gaussian unchanged).
//!   - **Shell 1 Mid-Inc (`558 km / 29.0 deg`)**: exact dose is **PARAMETRIC / UNKNOWN**
//!     (not measured in Suncatcher); anchored to `150 rad(Si)/yr` for apples-to-apples
//!     comparison only. No arbitrary SPE 10x applied on Shell 1.
//!
//! Strategies compared under strict Common Random Numbers (CRN) on identical
//! per-satellite UECC/SDC tapes across Walker-distributed constellations (`N in {10, 100, 1000}`):
//! 1. `Naive-Sync-30m`: single unified synchronous cluster rollback (30 min ckpt, 180 s recovery).
//! 2. `Elastic-HotSpare-Opt`: realistic strong elastic baseline with 2% hot-spare pool
//!    (min 1 sat, 60 s failover preserving synced weights; checkpoint interval `T_opt` grid-optimized
//!    over `[60, 120, 300, 600, 1200, 1800, 3600] s` for maximum real goodput on the hot-spare model;
//!    fallback to checkpoint rollback + 180 s recovery when pool exhausted).
//! 3. `DiLoCo-Periodic`: decisive ablation with ZERO SAA awareness, `H = 30 min` outer sync
//!    barrier (`10 s + 2 s * log2(N/10)` comm overhead, 95% quorum with straggler wait).
//! 4. `SAA-Predictive-DiLoCo`: ephemeris-driven pre-SAA checkpoint (30 s lead, 20 s write),
//!    in-SAA micro-checkpoints every `180 s` (10 s write), fast warm resume (`30 s`) inside SAA,
//!    and the exact same `H = 30 min` `O(log2 N)` outer sync barrier + 95% quorum.
//!
//! Accounting invariants:
//! - Exact time conservation per satellite: `useful + ckpt + recovery + sync + lost == 86400 s`.
//! - Uncommitted work remaining at `t = 24 h` is NEVER credited as useful (counted in `lost`).
//! - Reported strategy goodputs are **UECC-only goodput (excl. unmitigated SDC; ~1.5% checksum overhead not deducted)**.
//! - Exact thermal-to-compute coupling from `ai1_leakage_cbf.rs`:
//!   Shell 1 (`0.2785` @ 160 m^2, `0.7081` @ 320 m^2), Shell 2 SSO (`0.2845` @ 160 m^2, `0.7190` @ 320 m^2).

use std::f64::consts::PI;

// ---------------------------------------------------------------------------
// Physical & Orbital Constants
// ---------------------------------------------------------------------------

/// WGS84 Earth equatorial radius [km].
pub const EARTH_RADIUS_KM: f64 = 6378.137;
/// Earth standard gravitational parameter [km^3 / s^2].
pub const MU_EARTH_KM3_S2: f64 = 398_600.4418;
/// Earth J2 zonal harmonic [-].
pub const J2_EARTH: f64 = 1.082_626_68e-3;
/// Earth sidereal rotation rate [rad / s].
pub const OMEGA_EARTH_RAD_S: f64 = 7.292_115_9e-5;
/// Julian year in seconds.
pub const SECONDS_PER_YEAR: f64 = 365.25 * 86_400.0;

// ---------------------------------------------------------------------------
// Cluster & Simulation Constants
// ---------------------------------------------------------------------------

/// Default reference cluster size for single-cluster report.
pub const NUM_SATELLITES: usize = 10;
/// GPUs per satellite (Starmind AI1).
pub const GPUS_PER_SAT: usize = 72;
/// Total GPUs in default 10-satellite cluster.
pub const TOTAL_GPUS: usize = NUM_SATELLITES * GPUS_PER_SAT;

/// Simulation time step [s].
pub const DT_S: f64 = 10.0;
/// Simulation horizon: 24 hours [s].
pub const HORIZON_S: f64 = 86_400.0;
/// Number of discrete steps per 24 h run.
pub const NUM_STEPS: usize = 8_640;

/// Default number of Monte Carlo seeds for the 10-sat detailed report.
pub const DEFAULT_MC_SEEDS: usize = 20;
/// Default number of Monte Carlo seeds for the full N={10,100,1000} matrix.
pub const MATRIX_MC_SEEDS: usize = 10;
/// Deterministic base seed for SplitMix64.
pub const BASE_SEED: u64 = 0x5A4A_D110_C020_2602;

// ---------------------------------------------------------------------------
// SAA Model Constants (Unified Center: -45.0 deg lon, -26.0 deg lat)
// ---------------------------------------------------------------------------

/// Unified SAA center latitude [deg].
pub const SAA_CENTER_LAT_DEG: f64 = -26.0;
/// Unified SAA center longitude [deg].
pub const SAA_CENTER_LON_DEG: f64 = -45.0;
/// SAA Gaussian semi-axis in latitude [deg] (AP-8 LEO ~550-580 km core).
pub const SAA_SIGMA_LAT_DEG: f64 = 11.0;
/// SAA Gaussian semi-axis in longitude [deg] (AP-8 LEO ~550-580 km core).
pub const SAA_SIGMA_LON_DEG: f64 = 22.0;
/// SAA ellipse tilt angle [deg].
pub const SAA_TILT_DEG: f64 = -12.0;
/// Peak-to-background trapped proton flux amplification at SAA core.
pub const SAA_PEAK_AMPLIFICATION: f64 = 80.0;
/// Primary Suncatcher p. 5 annual TID anchor (SSO 650 km, 10 mm Al) [rad(Si)/yr].
pub const SUNCATCHER_SSO_DOSE_RAD_YR: f64 = 150.0;
/// Threshold on flux amplification ratio defining "inside SAA".
pub const SAA_ENTRY_FLUX_RATIO: f64 = 8.0;
/// High-latitude polar cap threshold [deg] where Solar Particle Event (SPE) solar protons penetrate.
pub const SPE_POLAR_LAT_DEG: f64 = 60.0;

// ---------------------------------------------------------------------------
// Radiation / UECC / SDC Constants (Google Project Suncatcher, arXiv:2511.19468)
// ---------------------------------------------------------------------------

/// Primary-source verified HBM UECC tolerance [rad(Si)/UECC] (arXiv:2511.19468 Section 4.3).
pub const SUNCATCHER_RAD_PER_UECC: f64 = 44.0;
/// Primary-source verified Silent Data Corruption tolerance [rad(Si)/SDC] (arXiv:2511.19468 p. 6).
pub const SUNCATCHER_RAD_PER_SDC: f64 = 17.0;
/// Parametric sensitivity sweep [rad(Si)/UECC] for 10-sat detailed report.
pub const RAD_PER_UECC_SWEEP: [f64; 3] = [22.0, 44.0, 88.0];
/// Epistemic status label for HBM4 / Vera Rubin extrapolation.
pub const HBM4_EXTRAPOLATION_STATUS: &str =
    "NON PROUVEE (extrapolation Google Project Suncatcher arXiv:2511.19468 Sec 4.3 44 rad/UECC & p.6 17 rad/SDC -> HBM4/Vera Rubin)";

// ---------------------------------------------------------------------------
// Training Strategy Timing Parameters
// ---------------------------------------------------------------------------

/// Periodic checkpoint interval for Naive-Sync-30m [s] (30 min).
pub const PERIODIC_CKPT_INTERVAL_S: f64 = 1_800.0;
/// Full checkpoint write overhead [s].
pub const FULL_CKPT_OVERHEAD_S: f64 = 20.0;
/// Unplanned crash recovery / HBM scrub / restart time [s] (3 min).
pub const UNPLANNED_RECOVERY_S: f64 = 180.0;

/// Elastic-HotSpare-Opt: hot-spare pool fraction (2%, min 1 sat).
pub const ELASTIC_HOT_SPARE_FRAC: f64 = 0.02;
/// Elastic-HotSpare-Opt: cluster failover pause when a ready hot-spare is available [s].
pub const ELASTIC_FAILOVER_S: f64 = 60.0;
/// Elastic-HotSpare-Opt: candidate checkpoint intervals [s] swept to pick the true maximum goodput.
pub const ELASTIC_CKPT_CANDIDATES_S: [f64; 7] =
    [60.0, 120.0, 300.0, 600.0, 1_200.0, 1_800.0, 3_600.0];

/// DiLoCo outer pseudo-gradient synchronization barrier interval [s] (30 min).
pub const DILOCO_OUTER_SYNC_INTERVAL_S: f64 = 1_800.0;
/// DiLoCo outer sync base communication overhead at N=10 [s].
pub const DILOCO_SYNC_BASE_S: f64 = 10.0;
/// DiLoCo outer sync log2(N/10) scaling coefficient [s].
pub const DILOCO_SYNC_LOG2_COEFF_S: f64 = 2.0;
/// DiLoCo outer sync quorum fraction (95% of satellites must participate).
pub const DILOCO_QUORUM_FRAC: f64 = 0.95;

/// SAA-Predictive-DiLoCo: proactive pre-checkpoint lead time before predicted SAA entry [s].
pub const SAA_PRE_CKPT_LEAD_S: f64 = 30.0;
/// SAA-Predictive-DiLoCo: incremental micro-checkpoint interval while inside SAA [s] (3 min).
pub const SAA_MICRO_CKPT_INTERVAL_S: f64 = 180.0;
/// SAA-Predictive-DiLoCo: incremental micro-checkpoint write overhead [s].
pub const SAA_MICRO_CKPT_OVERHEAD_S: f64 = 10.0;
/// SAA-Predictive-DiLoCo: fast warm resume after clean pre-staged checkpoint inside SAA [s].
pub const SAA_FAST_RESUME_S: f64 = 30.0;

/// Exact thermal duty fractions from `ai1_leakage_cbf.rs` (`compute_honest_thermal_summary`).
pub const THERMAL_DUTY_IDEAL: f64 = 1.00;
/// Exact Shell 1 (558 km / 29 deg / beta=20 deg) CBF-ColdSoak thermal duty @ 160 m^2.
pub const THERMAL_DUTY_SHELL1_160M2: f64 = 0.2785;
/// Exact Shell 1 (558 km / 29 deg / beta=20 deg) CBF-ColdSoak thermal duty @ 320 m^2.
pub const THERMAL_DUTY_SHELL1_320M2: f64 = 0.7081;
/// Exact Shell 2 SSO (575 km / 97.7 deg / beta=75 deg) CBF-ColdSoak thermal duty @ 160 m^2.
pub const THERMAL_DUTY_SHELL2_SSO_160M2: f64 = 0.2845;
/// Exact Shell 2 SSO (575 km / 97.7 deg / beta=75 deg) CBF-ColdSoak thermal duty @ 320 m^2.
pub const THERMAL_DUTY_SHELL2_SSO_320M2: f64 = 0.7190;
/// Default aliases pointing to exact Shell 1 values.
pub const THERMAL_DUTY_RAD_160M2: f64 = THERMAL_DUTY_SHELL1_160M2;
pub const THERMAL_DUTY_RAD_320M2: f64 = THERMAL_DUTY_SHELL1_320M2;

/// Returns exact `(duty_160m2, duty_320m2)` from `ai1_leakage_cbf.rs` for the given shell inclination.
#[inline]
pub fn thermal_duty_for_shell(inc_deg: f64) -> (f64, f64) {
    if inc_deg > 50.0 {
        (THERMAL_DUTY_SHELL2_SSO_160M2, THERMAL_DUTY_SHELL2_SSO_320M2)
    } else {
        (THERMAL_DUTY_SHELL1_160M2, THERMAL_DUTY_SHELL1_320M2)
    }
}

/// Estimated checksum / ABFT detection overhead fraction when SDC mitigation is enabled (1.5%).
pub const SDC_CHECKSUM_OVERHEAD_FRAC: f64 = 0.015;

// ---------------------------------------------------------------------------
// Pure-Rust Deterministic PRNG (SplitMix64) & Poisson Sampler
// ---------------------------------------------------------------------------

/// Deterministic 64-bit SplitMix64 PRNG (zero external dependencies).
#[derive(Clone, Debug)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    #[inline]
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform floating-point sample in `[0.0, 1.0)` with 53-bit mantissa precision.
    #[inline]
    pub fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
    }
}

/// Exact Knuth Poisson sampler for small/moderate lambda (with normal fallback for lambda > 30).
#[inline]
fn sample_poisson(rng: &mut SplitMix64, lambda: f64) -> u32 {
    if lambda <= 0.0 {
        return 0;
    }
    if lambda > 30.0 {
        let u1 = rng.next_f64().max(1e-15);
        let u2 = rng.next_f64();
        let z = (-2.0 * u1.ln()).sqrt() * (2.0 * PI * u2).cos();
        return (lambda + lambda.sqrt() * z).round().max(0.0) as u32;
    }
    let threshold = (-lambda).exp();
    let mut k = 0u32;
    let mut p = 1.0_f64;
    loop {
        k += 1;
        p *= rng.next_f64();
        if p <= threshold {
            return k - 1;
        }
    }
}

// ---------------------------------------------------------------------------
// Scaling & Optimal Checkpoint Helper Functions
// ---------------------------------------------------------------------------

/// DiLoCo outer synchronization communication overhead [s]:
/// `10 s + 2 s * log2(N / 10)` for `N >= 10`.
#[inline]
pub fn diloco_sync_overhead_s(n_sats: usize) -> f64 {
    let ratio = (n_sats.max(10) as f64) / 10.0;
    DILOCO_SYNC_BASE_S + DILOCO_SYNC_LOG2_COEFF_S * ratio.log2()
}

/// Hot-spare pool size for `Elastic-YoungDaly-HotSpare`: `max(1, ceil(0.02 * N))`.
#[inline]
pub fn elastic_hot_spare_count(n_sats: usize) -> usize {
    ((n_sats as f64) * ELASTIC_HOT_SPARE_FRAC).ceil().max(1.0) as usize
}

/// Young/Daly optimal checkpoint interval [s]: `T_opt = sqrt(2 * C_ckpt * MTBF_cluster)`.
#[inline]
pub fn young_daly_optimal_ckpt_s(c_ckpt_s: f64, mtbf_cluster_s: f64) -> f64 {
    if !mtbf_cluster_s.is_finite() || mtbf_cluster_s <= 0.0 {
        return HORIZON_S;
    }
    (2.0 * c_ckpt_s * mtbf_cluster_s)
        .sqrt()
        .clamp(DT_S, HORIZON_S)
}

/// Walker-like orbital plane count for `N` satellites (clean factor near `sqrt(N)`).
pub fn walker_num_planes(n_sats: usize) -> usize {
    match n_sats {
        0 | 1 => 1,
        10 => 2,
        100 => 10,
        1_000 => 25,
        n => {
            let root = (n as f64).sqrt().round() as usize;
            for d in (1..=root).rev() {
                if n % d == 0 {
                    return d;
                }
            }
            1
        }
    }
}

// ---------------------------------------------------------------------------
// Orbital Shell & Propagation
// ---------------------------------------------------------------------------

/// Circular LEO orbital shell specification (FCC DA 26-1273 < 600 km).
#[derive(Clone, Debug)]
pub struct OrbitalShell {
    pub name: String,
    pub alt_km: f64,
    pub inc_deg: f64,
    pub raan0_deg: f64,
    pub u0_deg: f64,
    pub dose_epistemic_label: String,
}

impl OrbitalShell {
    /// FCC DA 26-1273 Shell 2: 575 km, 97.7 deg SSO (primary Suncatcher 150 rad/yr anchor).
    pub fn fcc_shell2_sso() -> Self {
        Self {
            name: "FCC-Shell2-SSO-575km-97.7deg".to_string(),
            alt_km: 575.0,
            inc_deg: 97.7,
            raan0_deg: 0.0,
            u0_deg: 0.0,
            dose_epistemic_label:
                "CITE Suncatcher p.5 (~150 rad/an SSO 650 km 10 mm Al, proxy conservateur 575 km)"
                    .to_string(),
        }
    }

    /// FCC DA 26-1273 Shell 1: 558 km, 29.0 deg mid-inclination (dose PARAMETRIC / UNKNOWN).
    pub fn fcc_shell1_mid_inc() -> Self {
        Self {
            name: "FCC-Shell1-MidInc-558km-29deg".to_string(),
            alt_km: 558.0,
            inc_deg: 29.0,
            raan0_deg: 0.0,
            u0_deg: 0.0,
            dose_epistemic_label:
                "PARAMETRIQUE / INCONNU (dose 558 km/29 deg non mesuree dans Suncatcher; ancree 150 rad/an pour comparaison)"
                    .to_string(),
        }
    }

    #[inline]
    pub fn semi_major_axis_km(&self) -> f64 {
        EARTH_RADIUS_KM + self.alt_km
    }

    #[inline]
    pub fn mean_motion_rad_s(&self) -> f64 {
        let a = self.semi_major_axis_km();
        (MU_EARTH_KM3_S2 / (a * a * a)).sqrt()
    }

    #[inline]
    pub fn period_s(&self) -> f64 {
        2.0 * PI / self.mean_motion_rad_s()
    }

    #[inline]
    pub fn j2_nodal_precession_rad_s(&self) -> f64 {
        let a = self.semi_major_axis_km();
        let n = self.mean_motion_rad_s();
        let inc = self.inc_deg.to_radians();
        let re_over_a = EARTH_RADIUS_KM / a;
        -1.5 * n * J2_EARTH * re_over_a * re_over_a * inc.cos()
    }

    /// Analytic ground-track `(lat_deg, lon_deg)` at epoch offset `t_s` [s] for given `(raan0_deg, u0_deg)`.
    #[inline]
    pub fn ground_track_deg_with_phase(&self, t_s: f64, raan0_deg: f64, u0_deg: f64) -> (f64, f64) {
        let n = self.mean_motion_rad_s();
        let inc = self.inc_deg.to_radians();
        let omega_dot = self.j2_nodal_precession_rad_s();

        let u = u0_deg.to_radians() + n * t_s;
        let raan = raan0_deg.to_radians() + omega_dot * t_s;

        let (sin_u, cos_u) = u.sin_cos();
        let (sin_i, cos_i) = inc.sin_cos();
        let (sin_o, cos_o) = raan.sin_cos();

        let x_eci = cos_o * cos_u - sin_o * sin_u * cos_i;
        let y_eci = sin_o * cos_u + cos_o * sin_u * cos_i;
        let z_eci = (sin_u * sin_i).clamp(-1.0, 1.0);

        let lat_deg = z_eci.asin().to_degrees();
        let lon_eci_deg = y_eci.atan2(x_eci).to_degrees();
        let lon_deg = wrap_lon_deg(lon_eci_deg - (OMEGA_EARTH_RAD_S * t_s).to_degrees());
        (lat_deg, lon_deg)
    }

    #[inline]
    pub fn ground_track_deg(&self, t_s: f64) -> (f64, f64) {
        self.ground_track_deg_with_phase(t_s, self.raan0_deg, self.u0_deg)
    }
}

/// Wrap longitude into `[-180.0, 180.0)`.
#[inline]
pub fn wrap_lon_deg(lon_deg: f64) -> f64 {
    let mut x = (lon_deg + 180.0).rem_euclid(360.0) - 180.0;
    if x >= 180.0 {
        x -= 360.0;
    }
    x
}

// ---------------------------------------------------------------------------
// 2D Elliptical Gaussian SAA Radiation Model (Unified center: -45 lon, -26 lat)
// ---------------------------------------------------------------------------

/// Dimensionless flux amplification ratio `f(lat, lon) = 1 + (A - 1) * exp(-0.5 * r^2)`
/// relative to off-SAA background.
#[inline]
pub fn saa_flux_ratio(lat_deg: f64, lon_deg: f64) -> f64 {
    let dlat = lat_deg - SAA_CENTER_LAT_DEG;
    let dlon = wrap_lon_deg(lon_deg - SAA_CENTER_LON_DEG);

    let (sin_t, cos_t) = SAA_TILT_DEG.to_radians().sin_cos();
    let x_rot = dlon * cos_t - dlat * sin_t;
    let y_rot = dlon * sin_t + dlat * cos_t;

    let rx = x_rot / SAA_SIGMA_LON_DEG;
    let ry = y_rot / SAA_SIGMA_LAT_DEG;
    let r2 = rx * rx + ry * ry;

    1.0 + (SAA_PEAK_AMPLIFICATION - 1.0) * (-0.5 * r2).exp()
}

/// Calibrates the off-SAA background dose rate [rad(Si)/s] for a given shell so that
/// the constellation-averaged annual dose equals `target_annual_rad_yr` (`150 rad/yr`).
pub fn calibrate_shell_bg_dose_rate_rad_s(shell: &OrbitalShell, target_annual_rad_yr: f64) -> f64 {
    // Average across a 10-sat Walker constellation over 24 h to avoid single-RAAN bias.
    let n_ref = 10usize;
    let planes = walker_num_planes(n_ref);
    let sats_per_plane = n_ref / planes;
    let mut sum_ratio = 0.0;
    for sat in 0..n_ref {
        let p = sat / sats_per_plane;
        let s = sat % sats_per_plane;
        let raan0 = shell.raan0_deg + 360.0 * (p as f64) / (planes as f64);
        let u0 = shell.u0_deg
            + 360.0 * (s as f64) / (sats_per_plane as f64)
            + 360.0 * (p as f64) / (n_ref as f64);
        for step in 0..NUM_STEPS {
            let t = step as f64 * DT_S;
            let (lat, lon) = shell.ground_track_deg_with_phase(t, raan0, u0);
            sum_ratio += saa_flux_ratio(lat, lon);
        }
    }
    let mean_ratio = sum_ratio / ((n_ref * NUM_STEPS) as f64);
    target_annual_rad_yr / (SECONDS_PER_YEAR * mean_ratio)
}

// ---------------------------------------------------------------------------
// Constellation Ephemeris (Explicit Walker-Distributed Phases for All N Sats)
// ---------------------------------------------------------------------------

/// Bitflags for per-satellite SAA & polar SPE state at each step.
pub(crate) const FLAG_IN_SAA: u8 = 1;
const FLAG_PRE_SAA_TRIGGER: u8 = 2;
const FLAG_HIGH_LAT_SPE: u8 = 4;

/// Orbital SAA passage & dose statistics averaged across all `N` satellites over 24 h.
#[derive(Clone, Debug)]
pub struct ShellSaaStats {
    pub shell_name: String,
    pub dose_epistemic_label: String,
    pub n_sats: usize,
    pub alt_km: f64,
    pub inc_deg: f64,
    pub orbital_period_min: f64,
    pub orbits_per_24h: f64,
    /// Mean number of distinct SAA crossings per satellite in 24 h.
    pub saa_crossings_per_24h: f64,
    /// Mean total minutes spent inside SAA per satellite over 24 h.
    pub saa_total_minutes_24h: f64,
    /// Fraction of 24 h spent inside SAA (constellation mean).
    pub saa_time_fraction: f64,
    /// Mean total dose accumulated per satellite in 24 h [rad(Si)].
    pub dose_total_rad_24h: f64,
    /// Fraction of total dose accumulated inside SAA.
    pub dose_saa_fraction: f64,
    /// Mean annualized dose rate [rad(Si)/yr].
    pub annualized_dose_rad_yr: f64,
    /// Peak instantaneous dose rate encountered [rad(Si)/hr].
    pub peak_dose_rate_rad_hr: f64,
}

/// Precomputed ephemeris for an explicit `N`-satellite Walker-distributed constellation.
pub struct ConstellationEphemeris {
    pub n_sats: usize,
    /// Instantaneous nominal (1x) dose rate [rad/s] indexed as `[step * n_sats + sat]`.
    pub dose_rate_rad_s: Vec<f64>,
    /// Packed `FLAG_IN_SAA | FLAG_PRE_SAA_TRIGGER | FLAG_HIGH_LAT_SPE` indexed as `[step * n_sats + sat]`.
    pub flags: Vec<u8>,
    /// Mean nominal (1x) dose rate across all `N` satellites and `NUM_STEPS` [rad/s].
    pub mean_dose_rate_rad_s: f64,
    /// Fraction of `(step, sat)` samples at high latitudes (`|lat_deg| >= SPE_POLAR_LAT_DEG`).
    pub high_lat_fraction: f64,
    /// Summary orbital/SAA statistics.
    pub saa_stats: ShellSaaStats,
}

/// Builds an explicit `N`-satellite Walker-distributed ephemeris (distinct RAAN & mean anomaly).
pub fn build_constellation_ephemeris(
    shell: &OrbitalShell,
    n_sats: usize,
    bg_dose_rate_rad_s: f64,
) -> ConstellationEphemeris {
    let total_cells = NUM_STEPS * n_sats;
    let mut dose_rate_rad_s = vec![0.0_f64; total_cells];
    let mut flags = vec![0u8; total_cells];

    let planes = walker_num_planes(n_sats);
    let sats_per_plane = (n_sats + planes - 1) / planes;

    let n_rad_s = shell.mean_motion_rad_s();
    let inc_rad = shell.inc_deg.to_radians();
    let (sin_i, cos_i) = inc_rad.sin_cos();
    let omega_dot = shell.j2_nodal_precession_rad_s();

    let mut total_crossings = 0usize;
    let mut total_saa_steps = 0usize;
    let mut total_high_lat_steps = 0usize;
    let mut total_dose_saa = 0.0_f64;
    let mut total_dose_out = 0.0_f64;
    let mut peak_rate = 0.0_f64;

    // Precompute Earth rotation angle [deg] per step.
    let mut earth_rot_deg = Vec::with_capacity(NUM_STEPS);
    for step in 0..NUM_STEPS {
        earth_rot_deg.push((OMEGA_EARTH_RAD_S * (step as f64 * DT_S)).to_degrees());
    }

    let lead_steps = (SAA_PRE_CKPT_LEAD_S / DT_S).round() as usize;

    for sat in 0..n_sats {
        let p = sat / sats_per_plane;
        let s = sat % sats_per_plane;
        let raan0_rad = (shell.raan0_deg + 360.0 * (p as f64) / (planes as f64)).to_radians();
        let u0_rad = (shell.u0_deg
            + 360.0 * (s as f64) / (sats_per_plane as f64)
            + 360.0 * (p as f64) / (n_sats as f64))
            .to_radians();

        let mut prev_in = false;
        for step in 0..NUM_STEPS {
            let t = step as f64 * DT_S;
            let u = u0_rad + n_rad_s * t;
            let raan = raan0_rad + omega_dot * t;

            let (sin_u, cos_u) = u.sin_cos();
            let (sin_o, cos_o) = raan.sin_cos();

            let x_eci = cos_o * cos_u - sin_o * sin_u * cos_i;
            let y_eci = sin_o * cos_u + cos_o * sin_u * cos_i;
            let z_eci = (sin_u * sin_i).clamp(-1.0, 1.0);

            let lat_deg = z_eci.asin().to_degrees();
            let lon_eci_deg = y_eci.atan2(x_eci).to_degrees();
            let lon_deg = wrap_lon_deg(lon_eci_deg - earth_rot_deg[step]);

            let ratio = saa_flux_ratio(lat_deg, lon_deg);
            let rate = bg_dose_rate_rad_s * ratio;
            let inside = ratio >= SAA_ENTRY_FLUX_RATIO;

            let idx = step * n_sats + sat;
            dose_rate_rad_s[idx] = rate;
            if lat_deg.abs() >= SPE_POLAR_LAT_DEG {
                flags[idx] |= FLAG_HIGH_LAT_SPE;
                total_high_lat_steps += 1;
            }
            if inside {
                flags[idx] |= FLAG_IN_SAA;
                total_saa_steps += 1;
                total_dose_saa += rate * DT_S;
                if !prev_in {
                    total_crossings += 1;
                    if step >= lead_steps {
                        let trig_idx = (step - lead_steps) * n_sats + sat;
                        if (flags[trig_idx] & FLAG_IN_SAA) == 0 {
                            flags[trig_idx] |= FLAG_PRE_SAA_TRIGGER;
                        }
                    }
                }
            } else {
                total_dose_out += rate * DT_S;
            }
            if rate > peak_rate {
                peak_rate = rate;
            }
            prev_in = inside;
        }
    }

    let n_f = n_sats as f64;
    let dose_saa_mean = total_dose_saa / n_f;
    let dose_out_mean = total_dose_out / n_f;
    let dose_total_mean = dose_saa_mean + dose_out_mean;
    let mean_dose_rate_rad_s = dose_total_mean / HORIZON_S;
    let saa_time_fraction = (total_saa_steps as f64) / ((NUM_STEPS * n_sats) as f64);
    let high_lat_fraction = (total_high_lat_steps as f64) / ((NUM_STEPS * n_sats) as f64);
    let period_s = shell.period_s();

    let saa_stats = ShellSaaStats {
        shell_name: shell.name.clone(),
        dose_epistemic_label: shell.dose_epistemic_label.clone(),
        n_sats,
        alt_km: shell.alt_km,
        inc_deg: shell.inc_deg,
        orbital_period_min: period_s / 60.0,
        orbits_per_24h: HORIZON_S / period_s,
        saa_crossings_per_24h: (total_crossings as f64) / n_f,
        saa_total_minutes_24h: saa_time_fraction * (HORIZON_S / 60.0),
        saa_time_fraction,
        dose_total_rad_24h: dose_total_mean,
        dose_saa_fraction: if dose_total_mean > 0.0 {
            dose_saa_mean / dose_total_mean
        } else {
            0.0
        },
        annualized_dose_rad_yr: dose_total_mean * 365.25,
        peak_dose_rate_rad_hr: peak_rate * 3600.0,
    };

    ConstellationEphemeris {
        n_sats,
        dose_rate_rad_s,
        flags,
        mean_dose_rate_rad_s,
        high_lat_fraction,
        saa_stats,
    }
}

// ---------------------------------------------------------------------------
// CRN Radiation Fault Tape (UECC + SDC)
// ---------------------------------------------------------------------------

/// Radiation regime applied when sampling per-satellite UECC & SDC fault tapes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RadiationRegime {
    /// Nominal 1x trapped SAA + background dose.
    Nominal,
    /// High-latitude Solar Particle Event (`|lat_deg| >= 60 deg`):
    /// adds polar solar proton flux calibrated so that the constellation-averaged SSO orbital
    /// dose equals `target_mean_mult * nominal`, while leaving the SAA Gaussian UNCHANGED.
    PolarSpe { target_mean_mult: f64 },
}

/// Computes the additive polar SPE dose rate [rad(Si)/s] applied exclusively at `|lat| >= 60 deg`
/// so that the constellation-averaged dose equals `target_mean_mult * ephem.mean_dose_rate_rad_s`.
#[inline]
pub fn polar_spe_extra_rate_rad_s(ephem: &ConstellationEphemeris, target_mean_mult: f64) -> f64 {
    if target_mean_mult <= 1.0 || ephem.high_lat_fraction <= 0.0 {
        0.0
    } else {
        ((target_mean_mult - 1.0) * ephem.mean_dose_rate_rad_s) / ephem.high_lat_fraction
    }
}

/// Shared Common Random Numbers (CRN) fault tape for one Monte Carlo trial across `N` satellites.
pub struct RadiationFaultTape {
    pub n_sats: usize,
    /// Per-satellite UECC flag `[step * n_sats + sat]`.
    pub uecc_sat: Vec<bool>,
    /// Cluster-wide count of satellites with UECC at each step `[step]`.
    pub uecc_count_per_step: Vec<usize>,
    /// Total UECC events across the constellation over 24 h.
    pub total_uecc_events: usize,
    /// Total Silent Data Corruption (SDC, 17 rad/SDC) events across the constellation over 24 h.
    pub total_sdc_events: usize,
}

/// Generates a deterministic CRN fault tape (UECC + SDC) for all `N` satellites.
pub fn generate_fault_tape(
    ephem: &ConstellationEphemeris,
    regime: RadiationRegime,
    rad_per_uecc: f64,
    seed: u64,
) -> RadiationFaultTape {
    let n_sats = ephem.n_sats;
    let total_cells = NUM_STEPS * n_sats;
    let mut uecc_sat = vec![false; total_cells];
    let mut uecc_count_per_step = vec![0usize; NUM_STEPS];
    let mut total_uecc_events = 0usize;
    let mut total_sdc_events = 0usize;

    let mut rng_uecc = SplitMix64::new(seed);
    let mut rng_sdc = SplitMix64::new(seed ^ 0x5DC0_1717_CAFE_BABE);

    let spe_extra_rad_s = match regime {
        RadiationRegime::Nominal => 0.0,
        RadiationRegime::PolarSpe { target_mean_mult } => {
            polar_spe_extra_rate_rad_s(ephem, target_mean_mult)
        }
    };

    let uecc_coeff = (GPUS_PER_SAT as f64) * DT_S / rad_per_uecc;
    let sdc_coeff = (GPUS_PER_SAT as f64) * DT_S / SUNCATCHER_RAD_PER_SDC;

    for step in 0..NUM_STEPS {
        let row = step * n_sats;
        let mut step_ueccs = 0usize;
        for sat in 0..n_sats {
            let idx = row + sat;
            let mut rate = ephem.dose_rate_rad_s[idx];
            if spe_extra_rad_s > 0.0 && (ephem.flags[idx] & FLAG_HIGH_LAT_SPE) != 0 {
                rate += spe_extra_rad_s;
            }

            let lambda_uecc = rate * uecc_coeff;
            let p_uecc = 1.0 - (-lambda_uecc).exp();
            if rng_uecc.next_f64() < p_uecc {
                uecc_sat[idx] = true;
                step_ueccs += 1;
            }

            let lambda_sdc = rate * sdc_coeff;
            let sdc_k = sample_poisson(&mut rng_sdc, lambda_sdc) as usize;
            total_sdc_events += sdc_k;
        }
        uecc_count_per_step[step] = step_ueccs;
        total_uecc_events += step_ueccs;
    }

    RadiationFaultTape {
        n_sats,
        uecc_sat,
        uecc_count_per_step,
        total_uecc_events,
        total_sdc_events,
    }
}

// ---------------------------------------------------------------------------
// Single-Run Outcome (Exact Time Conservation)
// ---------------------------------------------------------------------------

/// Per-trial outcome with exact time-budget breakdown (mean seconds per satellite over 24 h).
/// Invariant: `useful_s + ckpt_s + recovery_s + sync_s + lost_s == HORIZON_S`.
/// Note: `goodput_rad_only` is **UECC-only goodput (excl. unmitigated SDC; ~1.5% checksum overhead not deducted)**.
#[derive(Clone, Debug)]
pub struct SingleRunOutcome {
    pub useful_s: f64,
    pub ckpt_s: f64,
    pub recovery_s: f64,
    pub sync_s: f64,
    pub lost_s: f64,
    /// UECC-only goodput (excl. unmitigated SDC; ~1.5% checksum overhead not deducted).
    pub goodput_rad_only: f64,
    pub uecc_events: usize,
    pub sdc_events: usize,
}

impl SingleRunOutcome {
    /// Coupled thermal-radiation effective goodput for a given thermal duty fraction in `[0, 1]`.
    #[inline]
    pub fn effective_goodput(&self, thermal_duty_frac: f64) -> f64 {
        (self.goodput_rad_only * thermal_duty_frac.clamp(0.0, 1.0)).clamp(0.0, 1.0)
    }

    /// Total accounted time [s] (must equal `HORIZON_S` within floating-point tolerance).
    #[inline]
    pub fn total_accounted_s(&self) -> f64 {
        self.useful_s + self.ckpt_s + self.recovery_s + self.sync_s + self.lost_s
    }
}

// ---------------------------------------------------------------------------
// Strategy 1: Unified `Naive-Sync-30m`
// ---------------------------------------------------------------------------

/// Strategy 1: Unified `Naive-Sync-30m`.
/// - Synchronous training across all `N` satellites.
/// - Global periodic checkpoint every `1800 s` (`20 s` overhead).
/// - Any UECC on any satellite triggers cluster-wide rollback to last checkpoint + `180 s` recovery.
/// - Uncommitted work at `t = 24 h` is NEVER credited as useful (counted in `lost_s`).
pub fn simulate_naive_sync_30m(tape: &RadiationFaultTape) -> SingleRunOutcome {
    let mut committed_s = 0.0_f64;
    let mut uncommitted_s = 0.0_f64;
    let mut ckpt_s = 0.0_f64;
    let mut recovery_s = 0.0_f64;
    let mut lost_s = 0.0_f64;

    let mut recovery_rem_s = 0.0_f64;
    let mut ckpt_rem_s = 0.0_f64;

    for &step_ueccs in &tape.uecc_count_per_step {
        if step_ueccs > 0 {
            lost_s += uncommitted_s;
            uncommitted_s = 0.0;
            ckpt_rem_s = 0.0;
            recovery_s += DT_S;
            recovery_rem_s = (UNPLANNED_RECOVERY_S - DT_S).max(0.0);
            continue;
        }

        let mut dt_rem = DT_S;

        if recovery_rem_s > 0.0 {
            let used = recovery_rem_s.min(dt_rem);
            recovery_s += used;
            recovery_rem_s -= used;
            dt_rem -= used;
            if dt_rem <= 0.0 {
                continue;
            }
        }

        if ckpt_rem_s > 0.0 {
            let used = ckpt_rem_s.min(dt_rem);
            ckpt_s += used;
            ckpt_rem_s -= used;
            dt_rem -= used;
            if ckpt_rem_s <= 1e-12 {
                ckpt_rem_s = 0.0;
                committed_s += uncommitted_s;
                uncommitted_s = 0.0;
            }
            if dt_rem <= 0.0 {
                continue;
            }
        }

        // Productive compute
        uncommitted_s += dt_rem;
        if uncommitted_s >= PERIODIC_CKPT_INTERVAL_S {
            ckpt_rem_s = FULL_CKPT_OVERHEAD_S;
        }
    }

    // Never credit uncommitted work at t=24h!
    lost_s += uncommitted_s;

    SingleRunOutcome {
        useful_s: committed_s,
        ckpt_s,
        recovery_s,
        sync_s: 0.0,
        lost_s,
        goodput_rad_only: (committed_s / HORIZON_S).clamp(0.0, 1.0),
        uecc_events: tape.total_uecc_events,
        sdc_events: tape.total_sdc_events,
    }
}

// ---------------------------------------------------------------------------
// Strategy 2: `Elastic-YoungDaly-HotSpare` (Realistic Strong Elastic Baseline)
// ---------------------------------------------------------------------------

/// Strategy 2: `Elastic-YoungDaly-HotSpare`.
/// - Hot-spare pool: `max(1, ceil(0.02 * N))` synchronized hot-spare satellites.
/// - Optimal Young/Daly checkpoint interval: `T_opt = sqrt(2 * C_ckpt * MTBF_cluster)`.
/// - On `k >= 1` UECCs at step `t`:
///   - If `ready_spares >= k`: hot-spare failover in `ELASTIC_FAILOVER_S = 60 s` preserving
///     synchronized uncommitted weights (NO checkpoint rollback!). The `k` failed satellites
///     enter recovery (`180 s`) before rejoining the ready spare pool.
///   - If `ready_spares < k` (pool exhausted): falls back to Young/Daly checkpoint rollback
///     (`lost_s += uncommitted_s`) + `180 s` cluster recovery.
/// - Uncommitted work at `t = 24 h` is NEVER credited as useful.
pub fn simulate_elastic_young_daly_hotspare(
    tape: &RadiationFaultTape,
    t_opt_ckpt_s: f64,
) -> SingleRunOutcome {
    let total_spares = elastic_hot_spare_count(tape.n_sats);
    let mut ready_spares = total_spares;
    // Remaining recovery timers [s] of failed satellites currently scrubbing to rejoin spare pool.
    let mut recovering_spares: Vec<f64> = Vec::with_capacity(total_spares + 4);

    let mut committed_s = 0.0_f64;
    let mut uncommitted_s = 0.0_f64;
    let mut ckpt_s = 0.0_f64;
    let mut recovery_s = 0.0_f64;
    let mut lost_s = 0.0_f64;

    let mut recovery_rem_s = 0.0_f64;
    let mut ckpt_rem_s = 0.0_f64;

    for &step_ueccs in &tape.uecc_count_per_step {
        // Advance background recovery of spares that previously failed.
        let mut i = 0;
        while i < recovering_spares.len() {
            recovering_spares[i] -= DT_S;
            if recovering_spares[i] <= 1e-12 {
                recovering_spares.swap_remove(i);
                ready_spares += 1;
            } else {
                i += 1;
            }
        }

        if step_ueccs > 0 {
            if ready_spares >= step_ueccs {
                // Hot-spare failover: preserve uncommitted weights, pay 60 s failover pause.
                ready_spares -= step_ueccs;
                for _ in 0..step_ueccs {
                    recovering_spares.push(UNPLANNED_RECOVERY_S);
                }
                ckpt_rem_s = 0.0;
                recovery_s += DT_S;
                recovery_rem_s = recovery_rem_s.max(ELASTIC_FAILOVER_S - DT_S).max(0.0);
            } else {
                // Hot-spare pool exhausted: fallback to Young/Daly checkpoint rollback + 180 s recovery.
                let used_spares = ready_spares;
                ready_spares = 0;
                for _ in 0..used_spares {
                    recovering_spares.push(UNPLANNED_RECOVERY_S);
                }
                lost_s += uncommitted_s;
                uncommitted_s = 0.0;
                ckpt_rem_s = 0.0;
                recovery_s += DT_S;
                recovery_rem_s = (UNPLANNED_RECOVERY_S - DT_S).max(0.0);
            }
            continue;
        }

        let mut dt_rem = DT_S;

        if recovery_rem_s > 0.0 {
            let used = recovery_rem_s.min(dt_rem);
            recovery_s += used;
            recovery_rem_s -= used;
            dt_rem -= used;
            if dt_rem <= 0.0 {
                continue;
            }
        }

        if ckpt_rem_s > 0.0 {
            let used = ckpt_rem_s.min(dt_rem);
            ckpt_s += used;
            ckpt_rem_s -= used;
            dt_rem -= used;
            if ckpt_rem_s <= 1e-12 {
                ckpt_rem_s = 0.0;
                committed_s += uncommitted_s;
                uncommitted_s = 0.0;
            }
            if dt_rem <= 0.0 {
                continue;
            }
        }

        uncommitted_s += dt_rem;
        if uncommitted_s >= t_opt_ckpt_s {
            ckpt_rem_s = FULL_CKPT_OVERHEAD_S;
        }
    }

    // Never credit uncommitted work at t=24h!
    lost_s += uncommitted_s;

    SingleRunOutcome {
        useful_s: committed_s,
        ckpt_s,
        recovery_s,
        sync_s: 0.0,
        lost_s,
        goodput_rad_only: (committed_s / HORIZON_S).clamp(0.0, 1.0),
        uecc_events: tape.total_uecc_events,
        sdc_events: tape.total_sdc_events,
    }
}

// ---------------------------------------------------------------------------
// Strategies 3 & 4: `DiLoCo-Periodic` (Ablation) & `SAA-Predictive-DiLoCo`
// ---------------------------------------------------------------------------

/// Shared DiLoCo simulation engine with explicit `O(log2 N)` outer sync barrier + 95% quorum.
/// - `saa_predictive == false`: `DiLoCo-Periodic` (zero SAA awareness; relies on outer sync
///   every `1800 s` to commit local work; local fallback checkpoint every `1800 s` if excluded).
/// - `saa_predictive == true`: `SAA-Predictive-DiLoCo` (pre-SAA checkpoint 30 s before entry,
///   in-SAA micro-checkpoints every `180 s` with `10 s` write, fast warm resume `30 s` inside SAA).
fn simulate_diloco_engine(
    ephem: &ConstellationEphemeris,
    tape: &RadiationFaultTape,
    saa_predictive: bool,
) -> SingleRunOutcome {
    let n_sats = ephem.n_sats;
    let sync_cost_s = diloco_sync_overhead_s(n_sats);
    let quorum_needed = ((n_sats as f64) * DILOCO_QUORUM_FRAC).ceil() as usize;
    let barrier_step_interval = (DILOCO_OUTER_SYNC_INTERVAL_S / DT_S).round() as usize;

    let mut committed_total = 0.0_f64;
    let mut ckpt_total = 0.0_f64;
    let mut recovery_total = 0.0_f64;
    let mut sync_total = 0.0_f64;
    let mut lost_total = 0.0_f64;

    let mut uncommitted = vec![0.0_f64; n_sats];
    let mut recovery_rem = vec![0.0_f64; n_sats];
    let mut ckpt_rem = vec![0.0_f64; n_sats];
    let mut sync_rem = vec![0.0_f64; n_sats];
    let mut warm_staged = vec![false; n_sats];
    let mut warm_staging_pending = vec![false; n_sats];

    let mut barrier_pending = false;

    for step in 0..NUM_STEPS {
        let row = step * n_sats;

        // Trigger scheduled outer DiLoCo sync barrier every H = 1800 s.
        if step > 0 && step % barrier_step_interval == 0 {
            barrier_pending = true;
        }

        // If a barrier is pending, check whether 95% quorum of healthy satellites is met.
        if barrier_pending {
            let mut healthy = 0usize;
            for sat in 0..n_sats {
                if !tape.uecc_sat[row + sat] && recovery_rem[sat] <= 0.0 {
                    healthy += 1;
                }
            }
            if healthy >= quorum_needed {
                barrier_pending = false;
                for sat in 0..n_sats {
                    if !tape.uecc_sat[row + sat] && recovery_rem[sat] <= 0.0 {
                        // Healthy satellite enters outer sync barrier; cancel any redundant local ckpt.
                        ckpt_rem[sat] = 0.0;
                        warm_staging_pending[sat] = false;
                        sync_rem[sat] = sync_cost_s;
                    }
                    // Satellites currently recovering are excluded from this outer round.
                }
            }
        }

        for sat in 0..n_sats {
            let idx = row + sat;
            let flag = ephem.flags[idx];
            let inside_saa = (flag & FLAG_IN_SAA) != 0;
            let pre_trigger = (flag & FLAG_PRE_SAA_TRIGGER) != 0;

            if tape.uecc_sat[idx] {
                lost_total += uncommitted[sat];
                uncommitted[sat] = 0.0;
                ckpt_rem[sat] = 0.0;
                sync_rem[sat] = 0.0;
                warm_staging_pending[sat] = false;
                let rec_dur = if saa_predictive && inside_saa && warm_staged[sat] {
                    SAA_FAST_RESUME_S
                } else {
                    UNPLANNED_RECOVERY_S
                };
                // Consume warm_staged on recovery so consecutive crashes cannot reuse stale staged state.
                warm_staged[sat] = false;
                recovery_total += DT_S;
                recovery_rem[sat] = (rec_dur - DT_S).max(0.0);
                continue;
            }

            let mut dt_rem = DT_S;

            if recovery_rem[sat] > 0.0 {
                let used = recovery_rem[sat].min(dt_rem);
                recovery_total += used;
                recovery_rem[sat] -= used;
                dt_rem -= used;
                if dt_rem <= 0.0 {
                    continue;
                }
            }

            // Waiting for stragglers when barrier quorum (< 95%) is not yet met.
            if barrier_pending {
                sync_total += dt_rem;
                continue;
            }

            // Executing outer DiLoCo synchronization barrier.
            if sync_rem[sat] > 0.0 {
                let used = sync_rem[sat].min(dt_rem);
                sync_total += used;
                sync_rem[sat] -= used;
                dt_rem -= used;
                if sync_rem[sat] <= 1e-12 {
                    sync_rem[sat] = 0.0;
                    committed_total += uncommitted[sat];
                    uncommitted[sat] = 0.0;
                }
                if dt_rem <= 0.0 {
                    continue;
                }
            }

            // SAA-Predictive proactive pre-checkpoint 30 s before SAA entry.
            // Arm warm_staged ONLY once the checkpoint write actually finishes.
            if saa_predictive && pre_trigger && ckpt_rem[sat] <= 0.0 && uncommitted[sat] > 0.0 {
                ckpt_rem[sat] = FULL_CKPT_OVERHEAD_S;
                warm_staging_pending[sat] = true;
            }

            // Local checkpoint write.
            if ckpt_rem[sat] > 0.0 {
                let used = ckpt_rem[sat].min(dt_rem);
                ckpt_total += used;
                ckpt_rem[sat] -= used;
                dt_rem -= used;
                if ckpt_rem[sat] <= 1e-12 {
                    ckpt_rem[sat] = 0.0;
                    committed_total += uncommitted[sat];
                    uncommitted[sat] = 0.0;
                    if warm_staging_pending[sat] {
                        warm_staged[sat] = true;
                        warm_staging_pending[sat] = false;
                    }
                }
                if dt_rem <= 0.0 {
                    continue;
                }
            }

            // Productive decoupled local DiLoCo compute.
            uncommitted[sat] += dt_rem;

            if saa_predictive {
                if inside_saa {
                    if uncommitted[sat] >= SAA_MICRO_CKPT_INTERVAL_S {
                        ckpt_rem[sat] = SAA_MICRO_CKPT_OVERHEAD_S;
                        warm_staging_pending[sat] = true;
                    }
                } else if !pre_trigger && uncommitted[sat] > SAA_PRE_CKPT_LEAD_S {
                    // Preserve warm_staged across the 10 s gap between pre-SAA write completion
                    // (-10 s) and SAA entry (0 s), then clear once outside the pre-entry window.
                    warm_staged[sat] = false;
                }
            } else {
                // DiLoCo-Periodic: if a satellite missed an outer sync and accumulates > 1800 s,
                // take a local periodic checkpoint.
                if uncommitted[sat] >= PERIODIC_CKPT_INTERVAL_S {
                    ckpt_rem[sat] = FULL_CKPT_OVERHEAD_S;
                }
            }
        }
    }

    // Never credit uncommitted work at t=24h!
    for sat in 0..n_sats {
        lost_total += uncommitted[sat];
    }

    let n_f = n_sats as f64;
    let useful_s = committed_total / n_f;
    let ckpt_s = ckpt_total / n_f;
    let recovery_s = recovery_total / n_f;
    let sync_s = sync_total / n_f;
    let lost_s = lost_total / n_f;

    SingleRunOutcome {
        useful_s,
        ckpt_s,
        recovery_s,
        sync_s,
        lost_s,
        goodput_rad_only: (useful_s / HORIZON_S).clamp(0.0, 1.0),
        uecc_events: tape.total_uecc_events,
        sdc_events: tape.total_sdc_events,
    }
}

/// Strategy 3: `DiLoCo-Periodic` (decisive ablation — ZERO SAA awareness).
pub fn simulate_diloco_periodic(
    ephem: &ConstellationEphemeris,
    tape: &RadiationFaultTape,
) -> SingleRunOutcome {
    simulate_diloco_engine(ephem, tape, false)
}

/// Strategy 4: `SAA-Predictive-DiLoCo` (with ephemeris-driven SAA pre-ckpt & micro-ckpt).
pub fn simulate_saa_predictive_diloco(
    ephem: &ConstellationEphemeris,
    tape: &RadiationFaultTape,
) -> SingleRunOutcome {
    simulate_diloco_engine(ephem, tape, true)
}

// ---------------------------------------------------------------------------
// Public Report Structs & Aggregation
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrainingStrategy {
    NaiveSync30m,
    ElasticYoungDalyHotSpare,
    DiLoCoPeriodic,
    SaaPredictiveDiLoCo,
}

impl TrainingStrategy {
    pub fn as_str(&self) -> &'static str {
        match self {
            TrainingStrategy::NaiveSync30m => "Naive-Sync-30m",
            TrainingStrategy::ElasticYoungDalyHotSpare => "Elastic-HotSpare-Opt",
            TrainingStrategy::DiLoCoPeriodic => "DiLoCo-Periodic",
            TrainingStrategy::SaaPredictiveDiLoCo => "SAA-Predictive-DiLoCo",
        }
    }
}

/// Strategy summary statistics.
/// Note: `goodput_mean` / `p05` / `p95` are **UECC-only goodput (excl. unmitigated SDC; ~1.5% checksum overhead not deducted)**.
#[derive(Clone, Debug)]
pub struct StrategyStats {
    pub strategy: TrainingStrategy,
    /// UECC-only goodput (excl. unmitigated SDC; ~1.5% checksum overhead not deducted).
    pub goodput_mean: f64,
    pub goodput_p05: f64,
    pub goodput_p95: f64,
    pub goodput_thermal_160m2: f64,
    pub goodput_thermal_320m2: f64,
    pub useful_s_mean: f64,
    pub ckpt_s_mean: f64,
    pub recovery_s_mean: f64,
    pub sync_s_mean: f64,
    pub lost_s_mean: f64,
    pub uecc_events_mean: f64,
    pub sdc_events_mean: f64,
}

fn quantile_sorted(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let pos = q.clamp(0.0, 1.0) * ((sorted.len() - 1) as f64);
    let lo = pos.floor() as usize;
    let hi = pos.ceil() as usize;
    if lo == hi {
        sorted[lo]
    } else {
        let frac = pos - (lo as f64);
        sorted[lo] * (1.0 - frac) + sorted[hi] * frac
    }
}

fn aggregate_outcomes(
    strategy: TrainingStrategy,
    outcomes: &[SingleRunOutcome],
    duty_160m2: f64,
    duty_320m2: f64,
) -> StrategyStats {
    let n = outcomes.len().max(1) as f64;
    let mut gps: Vec<f64> = outcomes.iter().map(|o| o.goodput_rad_only).collect();
    gps.sort_by(|a, b| a.total_cmp(b));

    let goodput_mean = gps.iter().sum::<f64>() / n;
    let goodput_p05 = quantile_sorted(&gps, 0.05);
    let goodput_p95 = quantile_sorted(&gps, 0.95);

    StrategyStats {
        strategy,
        goodput_mean,
        goodput_p05,
        goodput_p95,
        goodput_thermal_160m2: goodput_mean * duty_160m2,
        goodput_thermal_320m2: goodput_mean * duty_320m2,
        useful_s_mean: outcomes.iter().map(|o| o.useful_s).sum::<f64>() / n,
        ckpt_s_mean: outcomes.iter().map(|o| o.ckpt_s).sum::<f64>() / n,
        recovery_s_mean: outcomes.iter().map(|o| o.recovery_s).sum::<f64>() / n,
        sync_s_mean: outcomes.iter().map(|o| o.sync_s).sum::<f64>() / n,
        lost_s_mean: outcomes.iter().map(|o| o.lost_s).sum::<f64>() / n,
        uecc_events_mean: outcomes.iter().map(|o| o.uecc_events as f64).sum::<f64>() / n,
        sdc_events_mean: outcomes.iter().map(|o| o.sdc_events as f64).sum::<f64>() / n,
    }
}

/// One row of the complete honest matrix comparing all 4 strategies.
/// All strategy goodput fields (`naive_sync_30m`, `elastic_yd_hotspare`, `diloco_periodic`,
/// `saa_predictive_diloco`) are **UECC-only goodput (excl. unmitigated SDC; ~1.5% checksum overhead not deducted)**.
/// `saa_net_sdc_chk` deducts the estimated 1.5% ABFT/checksum SDC mitigation overhead.
#[derive(Clone, Debug)]
pub struct HonestMatrixRow {
    pub shell_label: String,
    pub dose_epistemic_tag: String,
    pub regime_label: String,
    pub flux_mult: f64,
    pub rad_per_uecc: f64,
    pub n_sats: usize,
    pub total_gpus: usize,
    /// Grid-optimal checkpoint interval [s] from `ELASTIC_CKPT_CANDIDATES_S` maximizing `Elastic-HotSpare-Opt` goodput.
    pub young_daly_t_opt_s: f64,
    pub hot_spares: usize,
    pub diloco_sync_s: f64,
    /// UECC-only goodput (excl. unmitigated SDC; ~1.5% checksum overhead not deducted).
    pub naive_sync_30m: f64,
    /// UECC-only goodput of grid-optimal `Elastic-HotSpare-Opt` (excl. unmitigated SDC; ~1.5% checksum overhead not deducted).
    pub elastic_yd_hotspare: f64,
    /// UECC-only goodput of `DiLoCo-Periodic` (excl. unmitigated SDC; ~1.5% checksum overhead not deducted).
    pub diloco_periodic: f64,
    /// UECC-only goodput of `SAA-Predictive-DiLoCo` (excl. unmitigated SDC; ~1.5% checksum overhead not deducted).
    pub saa_predictive_diloco: f64,
    /// `SAA-Predictive-DiLoCo` net goodput after deducting estimated 1.5% SDC checksum overhead.
    pub saa_net_sdc_chk: f64,
    /// Exact net value of SAA prediction: `(SAA-Predictive-DiLoCo - DiLoCo-Periodic) * 100.0` [pp].
    pub delta_saa_vs_diloco_pp: f64,
    /// Exact gain vs optimal elastic baseline: `(SAA-Predictive-DiLoCo - Elastic-HotSpare-Opt) * 100.0` [pp].
    pub delta_saa_vs_elastic_pp: f64,
    /// Mean cluster UECC events per 24 h.
    pub uecc_per_day: f64,
    /// Mean cluster Silent Data Corruption events per 24 h (17 rad/SDC, Suncatcher p. 6).
    pub sdc_per_day: f64,
    /// Coupled thermal-radiation goodput of SAA-Predictive-DiLoCo at 160 m^2 (exact `ai1_leakage_cbf.rs` duty).
    pub saa_thermal_160m2: f64,
    /// Coupled thermal-radiation goodput of SAA-Predictive-DiLoCo at 320 m^2 (exact `ai1_leakage_cbf.rs` duty).
    pub saa_thermal_320m2: f64,
}

/// Runs the complete honest matrix:
/// `{Shell 2 SSO 97.7 deg (1x @ 44, 1x @ 88, Polar SPE 10x @ 44), Shell 1 29 deg parametric (1x @ 44, 1x @ 88)}`
/// `x {10, 100, 1000 sats}` with explicit Walker-distributed phases and strict CRN across all 4 strategies.
pub fn run_honest_full_matrix(mc_seeds: usize, base_seed: u64) -> Vec<HonestMatrixRow> {
    let shell_sso = OrbitalShell::fcc_shell2_sso();
    let shell_mid = OrbitalShell::fcc_shell1_mid_inc();

    let bg_sso = calibrate_shell_bg_dose_rate_rad_s(&shell_sso, SUNCATCHER_SSO_DOSE_RAD_YR);
    let bg_mid = calibrate_shell_bg_dose_rate_rad_s(&shell_mid, SUNCATCHER_SSO_DOSE_RAD_YR);

    struct Scenario<'a> {
        shell: &'a OrbitalShell,
        shell_short: &'static str,
        epistemic_tag: &'static str,
        regime_label: &'static str,
        regime: RadiationRegime,
        flux_mult: f64,
        rad_per_uecc: f64,
    }

    let scenarios = [
        Scenario {
            shell: &shell_sso,
            shell_short: "Shell2-SSO-97.7d",
            epistemic_tag: "CITE 150r/y",
            regime_label: "Nom 1x (44r*)",
            regime: RadiationRegime::Nominal,
            flux_mult: 1.0,
            rad_per_uecc: 44.0,
        },
        Scenario {
            shell: &shell_sso,
            shell_short: "Shell2-SSO-97.7d",
            epistemic_tag: "CITE 150r/y",
            regime_label: "Nom 1x (88r)",
            regime: RadiationRegime::Nominal,
            flux_mult: 1.0,
            rad_per_uecc: 88.0,
        },
        Scenario {
            shell: &shell_sso,
            shell_short: "Shell2-SSO-97.7d",
            epistemic_tag: "CITE 150r/y",
            regime_label: "SPE 10x (44r*)",
            regime: RadiationRegime::PolarSpe {
                target_mean_mult: 10.0,
            },
            flux_mult: 10.0,
            rad_per_uecc: 44.0,
        },
        Scenario {
            shell: &shell_mid,
            shell_short: "Shell1-Mid-29.0d",
            epistemic_tag: "PARAM 150r/y",
            regime_label: "Nom 1x (44r*)",
            regime: RadiationRegime::Nominal,
            flux_mult: 1.0,
            rad_per_uecc: 44.0,
        },
        Scenario {
            shell: &shell_mid,
            shell_short: "Shell1-Mid-29.0d",
            epistemic_tag: "PARAM 150r/y",
            regime_label: "Nom 1x (88r)",
            regime: RadiationRegime::Nominal,
            flux_mult: 1.0,
            rad_per_uecc: 88.0,
        },
    ];

    let n_sats_list: [usize; 3] = [10, 100, 1_000];
    let mut rows = Vec::with_capacity(scenarios.len() * n_sats_list.len());

    // Prebuild the 6 explicit Walker constellation ephemerides (2 shells x 3 cluster sizes).
    let ephem_sso: Vec<ConstellationEphemeris> = n_sats_list
        .iter()
        .map(|&n| build_constellation_ephemeris(&shell_sso, n, bg_sso))
        .collect();
    let ephem_mid: Vec<ConstellationEphemeris> = n_sats_list
        .iter()
        .map(|&n| build_constellation_ephemeris(&shell_mid, n, bg_mid))
        .collect();

    for (sc_idx, sc) in scenarios.iter().enumerate() {
        let ephem_list = if sc.shell.inc_deg > 50.0 {
            &ephem_sso
        } else {
            &ephem_mid
        };
        let (duty_160m2, duty_320m2) = thermal_duty_for_shell(sc.shell.inc_deg);

        for (n_idx, &n_sats) in n_sats_list.iter().enumerate() {
            let ephem = &ephem_list[n_idx];
            let total_gpus = n_sats * GPUS_PER_SAT;
            let hot_spares = elastic_hot_spare_count(n_sats);
            let diloco_sync_s = diloco_sync_overhead_s(n_sats);

            let mut naive_sum = 0.0;
            let mut elastic_cand_sums = [0.0_f64; ELASTIC_CKPT_CANDIDATES_S.len()];
            let mut diloco_per_sum = 0.0;
            let mut saa_diloco_sum = 0.0;
            let mut uecc_sum = 0.0;
            let mut sdc_sum = 0.0;

            for s in 0..mc_seeds {
                let trial_seed = base_seed
                    ^ (((sc_idx as u64) + 1).wrapping_mul(0x0100_0000_0001))
                    ^ (((n_sats as u64) + 1).wrapping_mul(0x0001_0000_0001))
                    ^ (s as u64);

                let tape = generate_fault_tape(ephem, sc.regime, sc.rad_per_uecc, trial_seed);

                let o_naive = simulate_naive_sync_30m(&tape);
                for (c_idx, &cand_t_s) in ELASTIC_CKPT_CANDIDATES_S.iter().enumerate() {
                    let o_el = simulate_elastic_young_daly_hotspare(&tape, cand_t_s);
                    elastic_cand_sums[c_idx] += o_el.goodput_rad_only;
                }
                let o_diloco = simulate_diloco_periodic(ephem, &tape);
                let o_saa = simulate_saa_predictive_diloco(ephem, &tape);

                naive_sum += o_naive.goodput_rad_only;
                diloco_per_sum += o_diloco.goodput_rad_only;
                saa_diloco_sum += o_saa.goodput_rad_only;
                uecc_sum += tape.total_uecc_events as f64;
                sdc_sum += tape.total_sdc_events as f64;
            }

            let m = mc_seeds as f64;
            let naive_gp = naive_sum / m;
            // Pick the true maximum real goodput over ELASTIC_CKPT_CANDIDATES_S for Elastic-HotSpare-Opt.
            let mut best_c = 0usize;
            for c_idx in 1..ELASTIC_CKPT_CANDIDATES_S.len() {
                if elastic_cand_sums[c_idx] > elastic_cand_sums[best_c] {
                    best_c = c_idx;
                }
            }
            let t_opt_ckpt_s = ELASTIC_CKPT_CANDIDATES_S[best_c];
            let elastic_gp = elastic_cand_sums[best_c] / m;
            let diloco_gp = diloco_per_sum / m;
            let saa_gp = saa_diloco_sum / m;

            rows.push(HonestMatrixRow {
                shell_label: sc.shell_short.to_string(),
                dose_epistemic_tag: sc.epistemic_tag.to_string(),
                regime_label: sc.regime_label.to_string(),
                flux_mult: sc.flux_mult,
                rad_per_uecc: sc.rad_per_uecc,
                n_sats,
                total_gpus,
                young_daly_t_opt_s: t_opt_ckpt_s,
                hot_spares,
                diloco_sync_s,
                naive_sync_30m: naive_gp,
                elastic_yd_hotspare: elastic_gp,
                diloco_periodic: diloco_gp,
                saa_predictive_diloco: saa_gp,
                saa_net_sdc_chk: saa_gp * (1.0 - SDC_CHECKSUM_OVERHEAD_FRAC),
                delta_saa_vs_diloco_pp: (saa_gp - diloco_gp) * 100.0,
                delta_saa_vs_elastic_pp: (saa_gp - elastic_gp) * 100.0,
                uecc_per_day: uecc_sum / m,
                sdc_per_day: sdc_sum / m,
                saa_thermal_160m2: saa_gp * duty_160m2,
                saa_thermal_320m2: saa_gp * duty_320m2,
            });
        }
    }

    rows
}

/// Prints the complete honest matrix to stdout.
pub fn print_honest_full_matrix(rows: &[HonestMatrixRow]) {
    println!("==========================================================================================================================================================================");
    println!("STARMIND AI1 — HONEST CRN RADIATION + SDC + DiLoCo MATRIX (Explicit Walker N={{10,100,1000}}, 72 GPU/sat, 24 h, uncommitted at t=24h NOT credited)");
    println!("  Metric : UECC-only goodput (excl. unmitigated SDC; ~1.5% checksum overhead not deducted) | Net(-1.5%) = SAA-DiLoCo after 1.5% SDC checksum overhead.");
    println!("  Anchors: Suncatcher p.5 ~150 rad/yr (SSO 650 km 10 mm Al) | Section 4.3 44 rad/UECC (*), p.6 17 rad/SDC (~2.59x UECC) | HBM4 extrapolation: NON PROUVEE");
    println!("  SPE 10x: Polar solar proton flux added ONLY at |lat| >= 60 deg (calibrated to 10x mean SSO orbital dose; SAA Gaussian unchanged).");
    println!("  Shell 1 (558 km / 29 deg) dose is PARAMETRIC / UNKNOWN (anchored 150 rad/yr for comparison; no arbitrary SPE 10x).");
    println!("  Elastic-HotSpare-Opt: 2% hot-spares (min 1, 60s failover) + T_opt grid-optimized over [60,120,300,600,1200,1800,3600]s for max real goodput (excl. 2% spare capex).");
    println!("  Thermal duty (exact ai1_leakage_cbf.rs): Shell 1 = {:.4}/{:.4} | Shell 2 SSO = {:.4}/{:.4} (160/320 m^2).",
        THERMAL_DUTY_SHELL1_160M2, THERMAL_DUTY_SHELL1_320M2, THERMAL_DUTY_SHELL2_SSO_160M2, THERMAL_DUTY_SHELL2_SSO_320M2);
    println!("==========================================================================================================================================================================");
    println!(
        "{:<16} | {:<12} | {:<14} | {:>4} | {:>6} | {:>7} | {:>8} | {:>11} | {:>8} | {:>8} | {:>9} | {:>9} | {:>8} | {:>8} | {:>13}",
        "Shell",
        "Dose Status",
        "Regime",
        "N",
        "T_opt",
        "Sync_s",
        "Naive30m",
        "Elastic-Opt",
        "DiLoCo-P",
        "SAA-DiL",
        "Net(-1.5%)",
        "d(SAA-DP)",
        "UECC/d",
        "SDC/d",
        "SAA*Th(160/320)"
    );
    println!("{}", "-".repeat(170));
    for r in rows {
        println!(
            "{:<16} | {:<12} | {:<14} | {:>4} | {:>5.0}s | {:>6.1}s | {:>7.2}% | {:>10.2}% | {:>7.2}% | {:>7.2}% | {:>8.2}% | {:>+8.2}pp | {:>8.1} | {:>8.1} | {:>5.1}% / {:>5.1}%",
            r.shell_label,
            r.dose_epistemic_tag,
            r.regime_label,
            r.n_sats,
            r.young_daly_t_opt_s,
            r.diloco_sync_s,
            r.naive_sync_30m * 100.0,
            r.elastic_yd_hotspare * 100.0,
            r.diloco_periodic * 100.0,
            r.saa_predictive_diloco * 100.0,
            r.saa_net_sdc_chk * 100.0,
            r.delta_saa_vs_diloco_pp,
            r.uecc_per_day,
            r.sdc_per_day,
            r.saa_thermal_160m2 * 100.0,
            r.saa_thermal_320m2 * 100.0
        );
    }
    println!("==========================================================================================================================================================================");
}

// ---------------------------------------------------------------------------
// Compatibility Entry Points for main.rs (`run_saa_diloco_cluster`)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct SweepPointReport {
    pub rad_per_uecc: f64,
    pub is_primary_source_verified: bool,
    pub epistemic_note: String,
    pub young_daly_t_opt_s: f64,
    pub naive_sync: StrategyStats,
    pub elastic_yd_hotspare: StrategyStats,
    pub diloco_periodic: StrategyStats,
    pub saa_predictive_diloco: StrategyStats,
    pub gain_vs_naive_pp: f64,
    pub gain_vs_elastic_pp: f64,
    pub gain_vs_diloco_pp: f64,
}

#[derive(Clone, Debug)]
pub struct ShellSimulationReport {
    pub saa_stats: ShellSaaStats,
    pub sweep: Vec<SweepPointReport>,
}

#[derive(Clone, Debug)]
pub struct SaaDilocoReport {
    pub num_satellites: usize,
    pub gpus_per_sat: usize,
    pub total_gpus: usize,
    pub dt_s: f64,
    pub horizon_s: f64,
    pub mc_seeds: usize,
    pub base_seed: u64,
    pub suncatcher_verified_rad_per_uecc: f64,
    pub suncatcher_verified_rad_per_sdc: f64,
    pub hbm4_extrapolation_status: String,
    pub shell2_sso: ShellSimulationReport,
    pub shell1_mid_inc: ShellSimulationReport,
    pub full_matrix: Vec<HonestMatrixRow>,
}

fn run_shell_sweep_10sat(
    shell: &OrbitalShell,
    mc_seeds: usize,
    base_seed: u64,
) -> ShellSimulationReport {
    let bg_rate = calibrate_shell_bg_dose_rate_rad_s(shell, SUNCATCHER_SSO_DOSE_RAD_YR);
    let ephem = build_constellation_ephemeris(shell, NUM_SATELLITES, bg_rate);
    let (duty_160m2, duty_320m2) = thermal_duty_for_shell(shell.inc_deg);
    let mut sweep = Vec::with_capacity(RAD_PER_UECC_SWEEP.len());

    for (sw_idx, &rad_per_uecc) in RAD_PER_UECC_SWEEP.iter().enumerate() {
        let mut naive_runs = Vec::with_capacity(mc_seeds);
        let mut elastic_cand_runs: Vec<Vec<SingleRunOutcome>> = (0..ELASTIC_CKPT_CANDIDATES_S
            .len())
            .map(|_| Vec::with_capacity(mc_seeds))
            .collect();
        let mut diloco_runs = Vec::with_capacity(mc_seeds);
        let mut saa_runs = Vec::with_capacity(mc_seeds);

        for s in 0..mc_seeds {
            let trial_seed = base_seed
                .wrapping_add((sw_idx as u64).wrapping_mul(0x0001_0000_0001))
                .wrapping_add(s as u64);
            let tape =
                generate_fault_tape(&ephem, RadiationRegime::Nominal, rad_per_uecc, trial_seed);

            naive_runs.push(simulate_naive_sync_30m(&tape));
            for (c_idx, &cand_t_s) in ELASTIC_CKPT_CANDIDATES_S.iter().enumerate() {
                elastic_cand_runs[c_idx]
                    .push(simulate_elastic_young_daly_hotspare(&tape, cand_t_s));
            }
            diloco_runs.push(simulate_diloco_periodic(&ephem, &tape));
            saa_runs.push(simulate_saa_predictive_diloco(&ephem, &tape));
        }

        // Select the grid-optimal checkpoint interval maximizing mean Elastic-HotSpare-Opt goodput.
        let mut best_c = 0usize;
        let mut best_mean = f64::NEG_INFINITY;
        for (c_idx, runs) in elastic_cand_runs.iter().enumerate() {
            let mean = runs.iter().map(|o| o.goodput_rad_only).sum::<f64>() / (mc_seeds as f64);
            if mean > best_mean {
                best_mean = mean;
                best_c = c_idx;
            }
        }
        let t_opt_s = ELASTIC_CKPT_CANDIDATES_S[best_c];

        let naive_sync = aggregate_outcomes(
            TrainingStrategy::NaiveSync30m,
            &naive_runs,
            duty_160m2,
            duty_320m2,
        );
        let elastic_yd_hotspare = aggregate_outcomes(
            TrainingStrategy::ElasticYoungDalyHotSpare,
            &elastic_cand_runs[best_c],
            duty_160m2,
            duty_320m2,
        );
        let diloco_periodic = aggregate_outcomes(
            TrainingStrategy::DiLoCoPeriodic,
            &diloco_runs,
            duty_160m2,
            duty_320m2,
        );
        let saa_predictive_diloco = aggregate_outcomes(
            TrainingStrategy::SaaPredictiveDiLoCo,
            &saa_runs,
            duty_160m2,
            duty_320m2,
        );

        let is_verified = (rad_per_uecc - SUNCATCHER_RAD_PER_UECC).abs() < 1e-9;
        let epistemic_note = if is_verified {
            "VERIFIE source primaire TPU/HBM (arXiv:2511.19468 Sec 4.3: 44 rad/UECC, p.6: 17 rad/SDC); extrapolation HBM4 NON PROUVEE".to_string()
        } else {
            format!(
                "BALAYAGE SENSIBILITE ({:.1}x Suncatcher) — extrapolation HBM4 NON PROUVEE",
                rad_per_uecc / SUNCATCHER_RAD_PER_UECC
            )
        };

        sweep.push(SweepPointReport {
            rad_per_uecc,
            is_primary_source_verified: is_verified,
            epistemic_note,
            young_daly_t_opt_s: t_opt_s,
            gain_vs_naive_pp: (saa_predictive_diloco.goodput_mean - naive_sync.goodput_mean)
                * 100.0,
            gain_vs_elastic_pp: (saa_predictive_diloco.goodput_mean
                - elastic_yd_hotspare.goodput_mean)
                * 100.0,
            gain_vs_diloco_pp: (saa_predictive_diloco.goodput_mean - diloco_periodic.goodput_mean)
                * 100.0,
            naive_sync,
            elastic_yd_hotspare,
            diloco_periodic,
            saa_predictive_diloco,
        });
    }

    ShellSimulationReport {
        saa_stats: ephem.saa_stats,
        sweep,
    }
}

/// Runs the full deterministic Monte Carlo report (10-sat sweep + full N={10,100,1000} matrix).
pub fn run_saa_diloco_cluster() -> SaaDilocoReport {
    run_saa_diloco_cluster_with_seeds(DEFAULT_MC_SEEDS, MATRIX_MC_SEEDS, BASE_SEED)
}

pub fn run_saa_diloco_cluster_with_seeds(
    mc_seeds_10sat: usize,
    mc_seeds_matrix: usize,
    base_seed: u64,
) -> SaaDilocoReport {
    let shell_sso = OrbitalShell::fcc_shell2_sso();
    let shell_mid = OrbitalShell::fcc_shell1_mid_inc();

    let shell2_sso = run_shell_sweep_10sat(&shell_sso, mc_seeds_10sat, base_seed);
    let shell1_mid_inc = run_shell_sweep_10sat(
        &shell_mid,
        mc_seeds_10sat,
        base_seed.wrapping_add(0x00FF_0000_0000_0000),
    );
    let full_matrix = run_honest_full_matrix(mc_seeds_matrix, base_seed);

    SaaDilocoReport {
        num_satellites: NUM_SATELLITES,
        gpus_per_sat: GPUS_PER_SAT,
        total_gpus: TOTAL_GPUS,
        dt_s: DT_S,
        horizon_s: HORIZON_S,
        mc_seeds: mc_seeds_10sat,
        base_seed,
        suncatcher_verified_rad_per_uecc: SUNCATCHER_RAD_PER_UECC,
        suncatcher_verified_rad_per_sdc: SUNCATCHER_RAD_PER_SDC,
        hbm4_extrapolation_status: HBM4_EXTRAPOLATION_STATUS.to_string(),
        shell2_sso,
        shell1_mid_inc,
        full_matrix,
    }
}

fn print_shell_section(shell_rep: &ShellSimulationReport) {
    let s = &shell_rep.saa_stats;
    println!("---------------------------------------------------------------------------------------------------------");
    println!(
        "Shell: {} (N={}, alt={:.1} km, inc={:.1} deg, T={:.2} min, {:.2} orbits/24h)",
        s.shell_name, s.n_sats, s.alt_km, s.inc_deg, s.orbital_period_min, s.orbits_per_24h
    );
    println!("  Dose status : {}", s.dose_epistemic_label);
    println!(
        "  SAA (mean)  : {:.2} crossings/24h | {:.1} min ({:.1}% of 24h) | dose {:.4} rad/24h ({:.1}% in SAA, {:.1} rad/yr)",
        s.saa_crossings_per_24h,
        s.saa_total_minutes_24h,
        s.saa_time_fraction * 100.0,
        s.dose_total_rad_24h,
        s.dose_saa_fraction * 100.0,
        s.annualized_dose_rad_yr
    );
    println!();
    println!(
        "  {:<8} | {:<21} | {:>8} | {:>15} | {:>7} | {:>7} | {:>7} | {:>7}",
        "rad/UECC", "Strategy", "Rad-Only", "p05..p95 %", "Th 160m2", "Th 320m2", "UECC/d", "SDC/d"
    );
    println!("  {}", "-".repeat(100));
    for pt in &shell_rep.sweep {
        let tag = if pt.is_primary_source_verified {
            format!("{:.0}*", pt.rad_per_uecc)
        } else {
            format!("{:.0}", pt.rad_per_uecc)
        };
        for st in [
            &pt.naive_sync,
            &pt.elastic_yd_hotspare,
            &pt.diloco_periodic,
            &pt.saa_predictive_diloco,
        ] {
            println!(
                "  {:<8} | {:<21} | {:>7.2}% | {:>6.2}%..{:>6.2}% | {:>6.2}% | {:>6.2}% | {:>7.2} | {:>7.2}",
                tag,
                st.strategy.as_str(),
                st.goodput_mean * 100.0,
                st.goodput_p05 * 100.0,
                st.goodput_p95 * 100.0,
                st.goodput_thermal_160m2 * 100.0,
                st.goodput_thermal_320m2 * 100.0,
                st.uecc_events_mean,
                st.sdc_events_mean
            );
        }
        println!(
            "    -> T_opt={:.0}s | d(SAA-DiLoCoP)={:+.2}pp | d(SAA-ElastYD)={:+.2}pp | d(SAA-Naive)={:+.2}pp",
            pt.young_daly_t_opt_s, pt.gain_vs_diloco_pp, pt.gain_vs_elastic_pp, pt.gain_vs_naive_pp
        );
    }
}

pub fn print_saa_diloco_report(report: &SaaDilocoReport) {
    println!("=========================================================================================================");
    println!("STARMIND AI1 — HONEST SAA RADIATION, SDC & PREDICTIVE DiLoCo REPORT (Pure Rust)");
    println!("=========================================================================================================");
    println!(
        "Model  : Suncatcher Section 4.3 = {:.0} rad/UECC (*), p.6 = {:.0} rad/SDC | Status: {}",
        report.suncatcher_verified_rad_per_uecc,
        report.suncatcher_verified_rad_per_sdc,
        report.hbm4_extrapolation_status
    );
    println!(
        "Metric : UECC-only goodput (excl. unmitigated SDC; ~1.5% checksum overhead not deducted)"
    );
    print_shell_section(&report.shell2_sso);
    print_shell_section(&report.shell1_mid_inc);
    println!();
    print_honest_full_matrix(&report.full_matrix);
}

// ---------------------------------------------------------------------------
// Non-Tautological Unit & Physical Invariant Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_exact_time_conservation_all_4_strategies() {
        let shell = OrbitalShell::fcc_shell2_sso();
        let bg = calibrate_shell_bg_dose_rate_rad_s(&shell, SUNCATCHER_SSO_DOSE_RAD_YR);

        for &n_sats in &[10usize, 100usize] {
            let ephem = build_constellation_ephemeris(&shell, n_sats, bg);
            // Use 10x Polar SPE flux so UECCs, rollbacks, hot-spare exhaustion, and stragglers all trigger!
            let tape = generate_fault_tape(
                &ephem,
                RadiationRegime::PolarSpe {
                    target_mean_mult: 10.0,
                },
                SUNCATCHER_RAD_PER_UECC,
                BASE_SEED ^ (n_sats as u64),
            );
            let lambda = (n_sats * GPUS_PER_SAT) as f64 * ephem.mean_dose_rate_rad_s * 10.0
                / SUNCATCHER_RAD_PER_UECC;
            let t_opt = young_daly_optimal_ckpt_s(FULL_CKPT_OVERHEAD_S, 1.0 / lambda);

            let outcomes = [
                ("Naive-Sync-30m", simulate_naive_sync_30m(&tape)),
                (
                    "Elastic-HotSpare-Opt",
                    simulate_elastic_young_daly_hotspare(&tape, t_opt),
                ),
                ("DiLoCo-Periodic", simulate_diloco_periodic(&ephem, &tape)),
                (
                    "SAA-Predictive-DiLoCo",
                    simulate_saa_predictive_diloco(&ephem, &tape),
                ),
            ];

            for (name, o) in &outcomes {
                let sum = o.total_accounted_s();
                assert!(
                    (sum - HORIZON_S).abs() < 1e-6,
                    "Time conservation violated for {} (N={}): sum={:.9}, expected={:.1} (u={:.2}, c={:.2}, r={:.2}, s={:.2}, l={:.2})",
                    name, n_sats, sum, HORIZON_S, o.useful_s, o.ckpt_s, o.recovery_s, o.sync_s, o.lost_s
                );
                assert!(
                    o.useful_s >= 0.0
                        && o.ckpt_s >= 0.0
                        && o.recovery_s >= 0.0
                        && o.sync_s >= 0.0
                        && o.lost_s >= 0.0
                );
                assert!((0.0..=1.0).contains(&o.goodput_rad_only));
                // Strict CRN: all 4 strategies must see the exact same UECC & SDC counts.
                assert_eq!(o.uecc_events, tape.total_uecc_events);
                assert_eq!(o.sdc_events, tape.total_sdc_events);
            }
        }
    }

    #[test]
    fn test_uncommitted_work_at_horizon_not_credited() {
        // Zero faults: verify that uncommitted work at t=86400s is counted in lost_s, NOT useful_s.
        let shell = OrbitalShell::fcc_shell2_sso();
        let bg = calibrate_shell_bg_dose_rate_rad_s(&shell, SUNCATCHER_SSO_DOSE_RAD_YR);
        let ephem = build_constellation_ephemeris(&shell, 10, bg);
        let zero_tape = RadiationFaultTape {
            n_sats: 10,
            uecc_sat: vec![false; NUM_STEPS * 10],
            uecc_count_per_step: vec![0; NUM_STEPS],
            total_uecc_events: 0,
            total_sdc_events: 0,
        };

        let o_naive = simulate_naive_sync_30m(&zero_tape);
        let o_diloco = simulate_diloco_periodic(&ephem, &zero_tape);

        assert!(
            o_naive.lost_s > 0.0,
            "Expected non-zero uncommitted tail at t=24h in Naive-Sync-30m, got lost_s={}",
            o_naive.lost_s
        );
        assert!(
            o_diloco.lost_s > 0.0,
            "Expected non-zero uncommitted tail at t=24h in DiLoCo-Periodic, got lost_s={}",
            o_diloco.lost_s
        );
        assert!((o_naive.total_accounted_s() - HORIZON_S).abs() < 1e-6);
        assert!((o_diloco.total_accounted_s() - HORIZON_S).abs() < 1e-6);
    }

    #[test]
    fn test_walker_constellation_has_distinct_orbital_phases() {
        let shell = OrbitalShell::fcc_shell2_sso();
        let bg = calibrate_shell_bg_dose_rate_rad_s(&shell, SUNCATCHER_SSO_DOSE_RAD_YR);
        let ephem = build_constellation_ephemeris(&shell, 100, bg);

        // Verify that not all satellites enter SAA simultaneously (unlike sat-0 cloning!).
        let mut max_simultaneous_in_saa = 0usize;
        for step in 0..NUM_STEPS {
            let row = step * 100;
            let count = (0..100)
                .filter(|&sat| (ephem.flags[row + sat] & FLAG_IN_SAA) != 0)
                .count();
            if count > max_simultaneous_in_saa {
                max_simultaneous_in_saa = count;
            }
        }
        assert!(
            max_simultaneous_in_saa > 0 && max_simultaneous_in_saa < 50,
            "Walker constellation must spread SAA passages across satellites, got max_simultaneous={}/100",
            max_simultaneous_in_saa
        );
    }

    #[test]
    fn test_young_daly_hotspare_and_diloco_sync_scaling_laws() {
        // Young/Daly T_opt decreases as MTBF decreases.
        let t_10 = young_daly_optimal_ckpt_s(20.0, 10_000.0);
        let t_100 = young_daly_optimal_ckpt_s(20.0, 1_000.0);
        let t_1000 = young_daly_optimal_ckpt_s(20.0, 100.0);
        assert!(t_10 > t_100 && t_100 > t_1000);
        assert!((t_100 - (40_000.0_f64).sqrt()).abs() < 1e-9);

        // Hot-spare pool: 2% min 1.
        assert_eq!(elastic_hot_spare_count(10), 1);
        assert_eq!(elastic_hot_spare_count(100), 2);
        assert_eq!(elastic_hot_spare_count(1_000), 20);

        // DiLoCo outer sync O(log2 N) overhead.
        let s10 = diloco_sync_overhead_s(10);
        let s100 = diloco_sync_overhead_s(100);
        let s1000 = diloco_sync_overhead_s(1_000);
        assert!((s10 - 10.0).abs() < 1e-9);
        assert!(s100 > s10 && s1000 > s100);
        assert!((s1000 - (10.0 + 2.0 * 100.0_f64.log2())).abs() < 1e-9);
    }

    #[test]
    fn test_sdc_to_uecc_physical_ratio_and_thermal_coupling() {
        let shell = OrbitalShell::fcc_shell2_sso();
        let bg = calibrate_shell_bg_dose_rate_rad_s(&shell, SUNCATCHER_SSO_DOSE_RAD_YR);
        let ephem = build_constellation_ephemeris(&shell, 100, bg);
        let tape = generate_fault_tape(
            &ephem,
            RadiationRegime::PolarSpe {
                target_mean_mult: 10.0,
            },
            SUNCATCHER_RAD_PER_UECC,
            BASE_SEED,
        );

        // Expected ratio is 44 / 17 = 2.5882; with ~670 UECC & ~1730 SDC, ratio must be within [2.2, 3.0].
        let ratio = (tape.total_sdc_events as f64) / (tape.total_uecc_events.max(1) as f64);
        assert!(
            (2.2..=3.0).contains(&ratio),
            "Expected SDC/UECC ratio near 44/17=2.59, got {:.3} (SDC={}, UECC={})",
            ratio,
            tape.total_sdc_events,
            tape.total_uecc_events
        );

        let o = simulate_saa_predictive_diloco(&ephem, &tape);
        assert!((o.effective_goodput(THERMAL_DUTY_IDEAL) - o.goodput_rad_only).abs() < 1e-12);
        assert!(
            o.effective_goodput(THERMAL_DUTY_RAD_160M2)
                < o.effective_goodput(THERMAL_DUTY_RAD_320M2)
        );
        assert!(o.effective_goodput(THERMAL_DUTY_RAD_320M2) < o.goodput_rad_only);

        // Exact cross-module coupling check against ai1_leakage_cbf::compute_honest_thermal_summary.
        let summary = crate::ai1_leakage_cbf::compute_honest_thermal_summary();
        let find_duty = |shell_id: &str, a_emit: f64| -> f64 {
            summary
                .iter()
                .find(|r| r.shell_id == shell_id && (r.a_emit_m2 - a_emit).abs() < 1e-6)
                .expect("missing thermal summary row")
                .cbf_duty_frac
        };
        assert!((THERMAL_DUTY_SHELL1_160M2 - find_duty("FCC-S1-558km-b20", 160.0)).abs() < 5e-4);
        assert!((THERMAL_DUTY_SHELL1_320M2 - find_duty("FCC-S1-558km-b20", 320.0)).abs() < 5e-4);
        assert!(
            (THERMAL_DUTY_SHELL2_SSO_160M2 - find_duty("FCC-S2a-575km-b75", 160.0)).abs() < 5e-4
        );
        assert!(
            (THERMAL_DUTY_SHELL2_SSO_320M2 - find_duty("FCC-S2a-575km-b75", 320.0)).abs() < 5e-4
        );
    }

    #[test]
    fn test_polar_spe_leaves_saa_unchanged_and_hits_high_latitudes() {
        let shell_sso = OrbitalShell::fcc_shell2_sso();
        let bg_sso = calibrate_shell_bg_dose_rate_rad_s(&shell_sso, SUNCATCHER_SSO_DOSE_RAD_YR);
        let ephem_sso = build_constellation_ephemeris(&shell_sso, 10, bg_sso);

        let shell_mid = OrbitalShell::fcc_shell1_mid_inc();
        let bg_mid = calibrate_shell_bg_dose_rate_rad_s(&shell_mid, SUNCATCHER_SSO_DOSE_RAD_YR);
        let ephem_mid = build_constellation_ephemeris(&shell_mid, 10, bg_mid);

        // Shell 2 SSO spends ~32% of its orbit at |lat| >= 60 deg; Shell 1 (29 deg) spends 0%.
        assert!(
            ephem_sso.high_lat_fraction > 0.25 && ephem_sso.high_lat_fraction < 0.45,
            "Unexpected SSO high-lat fraction: {:.4}",
            ephem_sso.high_lat_fraction
        );
        assert_eq!(ephem_mid.high_lat_fraction, 0.0);

        // Polar SPE calibrated to 10x mean orbital dose leaves SAA cells strictly disjoint & unchanged.
        let spe_extra = polar_spe_extra_rate_rad_s(&ephem_sso, 10.0);
        let mut sum_spe_rate = 0.0;
        let mut overlap_saa_and_polar = 0usize;
        for idx in 0..ephem_sso.dose_rate_rad_s.len() {
            let f = ephem_sso.flags[idx];
            let in_saa = (f & FLAG_IN_SAA) != 0;
            let in_polar = (f & FLAG_HIGH_LAT_SPE) != 0;
            if in_saa && in_polar {
                overlap_saa_and_polar += 1;
            }
            let r = ephem_sso.dose_rate_rad_s[idx] + if in_polar { spe_extra } else { 0.0 };
            sum_spe_rate += r;
        }
        assert_eq!(
            overlap_saa_and_polar, 0,
            "SAA (-26 deg lat) and polar SPE (|lat| >= 60 deg) must be disjoint"
        );
        let mean_spe_rate = sum_spe_rate / (ephem_sso.dose_rate_rad_s.len() as f64);
        assert!(
            (mean_spe_rate / ephem_sso.mean_dose_rate_rad_s - 10.0).abs() < 1e-9,
            "Polar SPE mean dose must equal exactly 10x nominal, got {:.9}x",
            mean_spe_rate / ephem_sso.mean_dose_rate_rad_s
        );
    }

    #[test]
    fn test_strict_determinism_crn() {
        let r1 = run_honest_full_matrix(2, 0xCAFE_1234_5678_9ABC);
        let r2 = run_honest_full_matrix(2, 0xCAFE_1234_5678_9ABC);
        assert_eq!(r1.len(), r2.len());
        for (a, b) in r1.iter().zip(r2.iter()) {
            assert_eq!(a.naive_sync_30m.to_bits(), b.naive_sync_30m.to_bits());
            assert_eq!(
                a.elastic_yd_hotspare.to_bits(),
                b.elastic_yd_hotspare.to_bits()
            );
            assert_eq!(a.diloco_periodic.to_bits(), b.diloco_periodic.to_bits());
            assert_eq!(
                a.saa_predictive_diloco.to_bits(),
                b.saa_predictive_diloco.to_bits()
            );
            assert_eq!(a.sdc_per_day.to_bits(), b.sdc_per_day.to_bits());
        }
    }

    #[test]
    fn test_honest_full_matrix_stdout() {
        let rows = run_honest_full_matrix(MATRIX_MC_SEEDS, BASE_SEED);
        print_honest_full_matrix(&rows);

        // 5 scenarios (3 on Shell 2 SSO + 2 on Shell 1 Mid-Inc) x 3 cluster sizes = 15 rows.
        assert_eq!(rows.len(), 15);
        for r in &rows {
            assert!(!r.naive_sync_30m.is_nan() && (0.0..=1.0).contains(&r.naive_sync_30m));
            assert!(
                !r.elastic_yd_hotspare.is_nan() && (0.0..=1.0).contains(&r.elastic_yd_hotspare)
            );
            assert!(!r.diloco_periodic.is_nan() && (0.0..=1.0).contains(&r.diloco_periodic));
            assert!(
                !r.saa_predictive_diloco.is_nan() && (0.0..=1.0).contains(&r.saa_predictive_diloco)
            );
            assert!(r.sdc_per_day > 0.0 && !r.sdc_per_day.is_nan());
        }
    }
}
