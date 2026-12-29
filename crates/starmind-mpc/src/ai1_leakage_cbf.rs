//! Starmind AI1 Silicon Leakage (Jiawei Jing) & O(1)/sat CBF-ColdSoak Controller
//! on FCC DA 26-1273 Debris-Compliant Shells (< 600 km).
//!
//! Pure Rust, zero external dependencies. Reuses `crate::physics`.
//!
//! Traçabilité épistémique des constantes et modèles :
//! - [CITÉ] Coques FCC DA 26-1273 (< 600 km) :
//!   - Shell 1 (Mid-inclination) : 550-568 km (558 km nom.), 26-32 deg (29 deg nom.), beta = 20 deg (~36% éclipse)
//!   - Shell 2a (SSO dawn-dusk)  : 565-585 km (575 km nom.), 97.7 deg, beta = 75 deg (ensoleillement continu)
//!   - Shell 2b (SSO seasonal)   : 565-585 km (575 km nom.), 97.7 deg, beta = 60 deg (éclipse saisonnière)
//! - [CITÉ] Fuite silicium CMOS calibrée sur Jiawei Jing (DOI 10.21203/rs.3.rs-11473415/v1) :
//!   - Croissance relative de puissance totale à T_j = 85 C (358.15 K) : 0.42-0.51 %/K (0.465 %/K nom.),
//!     balayage [0.42, 0.465, 0.51, 0.80] %/K (seuil de rupture 0.80 %/K).
//! - [CITÉ] Revêtement thermique AZ-93 EOL : alpha = 0.22, eps = 0.89.
//! - [HYPOTHÈSE] Géométrie PV (840 m^2), rendement PV EOL (eta_PV = 0.30 -> ~343 kW au soleil, 0 W en éclipse),
//!   batterie Li-Ion (180 Wh/kg, eta_chg = eta_dis = 0.92, DoD max 80%, SoC_min = 0.20),
//!   beta_leak = 0.025 /K, capacitances thermiques, dT_loop = 25 K, Q_ENV_SCALE = 0.40,
//!   et devis de masse sèche satellite (ESTIMATION PARAMÉTRIQUE, non publiée).
//! - [NON PROUVÉ] Interprétation de l'aire radiateur 160 m^2 (surface émissive totale 160 m^2 conservatrice
//!   vs surface projetée double-face 320 m^2) : les deux cas sont modélisés explicitement et séparément,
//!   sans mélanger les surfaces entre Naive et CBF-ColdSoak.

use std::time::Instant;

use crate::physics::{OrbitParams, EARTH_IR, EA_ARRHENIUS_EV, K_BOLTZMANN_EV, SIGMA_SB, T_SPACE_K};

// ---------------------------------------------------------------------------
// 1. Constants with explicit epistemic tags (CITÉ / HYPOTHÈSE / NON PROUVÉ)
// ---------------------------------------------------------------------------

// [CITÉ] FCC DA 26-1273 debris-compliant shells (< 600 km)
pub const SHELL1_ALT_NOM_M: f64 = 558_000.0; // 550-568 km
pub const SHELL1_INC_NOM_DEG: f64 = 29.0; // 26-32 deg
pub const SHELL1_BETA_DEG: f64 = 20.0;

pub const SHELL2_ALT_NOM_M: f64 = 575_000.0; // 565-585 km
pub const SHELL2_INC_NOM_DEG: f64 = 97.7;
pub const SHELL2_BETA_DAWN_DUSK_DEG: f64 = 75.0;
pub const SHELL2_BETA_SEASONAL_DEG: f64 = 60.0;

// [HYPOTHÈSE] Starmind AI1 power, solar PV & electrical bus parameters
pub const AI1_PV_AREA_M2: f64 = 840.0; // HYPOTHÈSE : surface PV 840 m^2
pub const PV_EFFICIENCY_EOL: f64 = 0.30; // HYPOTHÈSE : rendement PV spatial EOL (~343 kW au soleil, 0 W en éclipse)
pub const AI1_P_AVG_W: f64 = 175_000.0; // HYPOTHÈSE : budget moyen de référence 175 kW
pub const AI1_P_PEAK_W: f64 = 250_000.0; // HYPOTHÈSE : rail pic maximal 250 kW
pub const AI1_P_COMM_W: f64 = 3_000.0; // HYPOTHÈSE : charge télécom/bus fixe 3 kW

// [NON PROUVÉ] Radiator emitting area ambiguity (160 m^2 projected vs total)
pub const AI1_RAD_CONSERVATIVE_M2: f64 = 160.0; // NON PROUVÉ : interprétation conservatrice (160 m^2 émissifs totaux)
pub const AI1_RAD_DOUBLE_SIDED_M2: f64 = 320.0; // NON PROUVÉ : interprétation double-face (160 m^2 projetés -> 320 m^2 émissifs)

// [HYPOTHÈSE] Battery energy storage model (coupled to declared battery mass)
pub const BATT_SPECIFIC_ENERGY_WH_KG: f64 = 180.0; // HYPOTHÈSE : pack Li-Ion spatial 180 Wh/kg
pub const BATT_CHARGE_EFF: f64 = 0.92; // HYPOTHÈSE : rendement de charge
pub const BATT_DISCHARGE_EFF: f64 = 0.92; // HYPOTHÈSE : rendement de décharge
pub const BATT_DOD_MAX: f64 = 0.80; // HYPOTHÈSE : profondeur de décharge maximale 80%
pub const BATT_SOC_MIN: f64 = 1.0 - BATT_DOD_MAX; // 0.20 (plancher strict SoC)

// [HYPOTHÈSE] Historical reference (pre-AI1 baseline)
pub const HIST_PV_AREA_M2: f64 = 600.0;
pub const HIST_P_AVG_W: f64 = 120_000.0;
pub const HIST_P_PEAK_W: f64 = 150_000.0;
pub const HIST_RAD_AREA_M2: f64 = 110.0;

// [CITÉ / HYPOTHÈSE] Thermal coating (AZ-93 EOL) & loop parameters
pub const ALPHA_AZ93_EOL: f64 = 0.22; // CITÉ : absorptivité solaire AZ-93 EOL
pub const EPS_AZ93_EOL: f64 = 0.89; // CITÉ : émissivité IR AZ-93 EOL
pub const ETA_FIN: f64 = 0.85; // HYPOTHÈSE : rendement d'ailette radiateur
pub const Q_ENV_SCALE: f64 = 0.40; // HYPOTHÈSE : facteur de vue radiateur bord-au-soleil (IR Terre + albédo)

pub const DT_LOOP_NOM_K: f64 = 25.0; // HYPOTHÈSE : chute boucle fluide à 175 kW
pub const DT_LOOP_SWEEP_K: [f64; 3] = [20.0, 25.0, 30.0];

// [HYPOTHÈSE] Thermal capacitances for 175/250 kW AI1 spacecraft
pub const C_J_AI1_J_K: f64 = 1_600_000.0; // jonction + plaques froides + fluide caloporteur
pub const C_R_AI1_J_K: f64 = 1_200_000.0; // radiateur liquide déployable + accumulateur thermique

// [HYPOTHÈSE] Hard thermal safety limits
pub const T_J_HARD_NOM_C: f64 = 105.0;
pub const T_J_HARD_ALT_C: f64 = 115.0;
pub const T_R_FREEZE_C: f64 = -60.0;
pub const T_J_CAL_C: f64 = 85.0;
pub const T_J_CAL_K: f64 = T_J_CAL_C + 273.15; // 358.15 K

// [CITÉ / HYPOTHÈSE] Silicon CMOS leakage model (Jiawei Jing, DOI 10.21203/rs.3.rs-11473415/v1)
pub const BETA_LEAK_PER_K: f64 = 0.025; // HYPOTHÈSE : pente exponentielle sous-seuil CMOS (doublement ~27.7 K)
pub const JING_SLOPE_NOM_PCT_K: f64 = 0.465; // CITÉ : 0.42-0.51 %/K à T_j = 85 C (médiane 0.465 %/K)
pub const JING_SLOPE_SWEEP_PCT_K: [f64; 4] = [0.42, 0.465, 0.51, 0.80]; // CITÉ : plage Jing + seuil 0.80 %/K

// [HYPOTHÈSE — ESTIMATION PARAMÉTRIQUE] Useful compute conversion & dry-mass model
pub const USEFUL_PFLOPS_PER_KW: f64 = 2.0; // HYPOTHÈSE : FP8 dense utile par kW de P_dyn
pub const PV_KG_PER_M2: f64 = 2.0; // HYPOTHÈSE : 840 m^2 -> 1 680 kg
pub const RAD_PANEL_KG_PER_M2_PROJ: f64 = 4.0; // HYPOTHÈSE : 160 m^2 panneau physique -> 640 kg
pub const COMPUTE_KG_PER_KW_AVG: f64 = 10.0; // HYPOTHÈSE : 175 kW -> 1 750 kg
pub const BUS_MISC_KG: f64 = 930.0; // HYPOTHÈSE : structure, ADCS, propulsion, ISL optique
pub const BATT_FULL_ECLIPSE_KG: f64 = 1_500.0; // HYPOTHÈSE : pack Li-Ion pour coque ~36% éclipse (270 kWh)
pub const BATT_MIN_KEEPALIVE_KG: f64 = 200.0; // HYPOTHÈSE : batterie survie pour SSO dawn-dusk (36 kWh)
pub const F_ECLIPSE_REF: f64 = 0.3635;

// Integration & periodic convergence settings
pub const SIM_DT_S: f64 = 10.0;
pub const MAX_WARMUP_ORBITS: usize = 40;
pub const PERIODIC_TOL_K: f64 = 0.05;
pub const PERIODIC_SOC_TOL: f64 = 1e-3;

// ---------------------------------------------------------------------------
// 2. Public data structures
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControllerKind {
    NaiveConstant,
    DvfsAntiLeakage,
    CbfColdSoak,
}

impl ControllerKind {
    pub fn label(self) -> &'static str {
        match self {
            ControllerKind::NaiveConstant => "Naive-Constant",
            ControllerKind::DvfsAntiLeakage => "DVFS-AntiLeakage",
            ControllerKind::CbfColdSoak => "CBF-ColdSoak",
        }
    }
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct ShellSpec {
    pub id: &'static str,
    pub alt_m: f64,
    pub inc_deg: f64,
    pub beta_deg: f64,
    pub orbit_period_s: f64,
    pub eclipse_fraction: f64,
    /// [HYPOTHÈSE — ESTIMATION PARAMÉTRIQUE] Masse sèche totale satellite [t].
    pub sat_mass_t: f64,
    /// [HYPOTHÈSE — ESTIMATION PARAMÉTRIQUE] Masse batterie déclarée [kg].
    pub batt_mass_kg: f64,
    /// Capacité batterie déduite : `batt_mass_kg * BATT_SPECIFIC_ENERGY_WH_KG` [Wh].
    pub battery_cap_wh: f64,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct LeakageModel {
    pub slope_85c_pct_k: f64, // % / K at 85 C relative to p_ref_total_w
    pub beta_leak: f64,       // 1 / K
    pub t_cal_k: f64,         // 358.15 K
    pub p_ref_total_w: f64,   // reference total power [W] at calibration point
    pub p_leak_cal_w: f64,    // P_leak(85 C) [W]
}

impl LeakageModel {
    /// Calibrates `P_leak(T_j) = P_leak_cal * exp(beta * (T_j - T_cal))` so that
    /// `(1 / P_ref) * dP_leak/dT_j` at `T_j = 85 C` equals `slope_85c_pct_k / 100.0` exactly.
    pub fn from_jing_slope(slope_85c_pct_k: f64, p_ref_total_w: f64) -> Self {
        let slope_per_k = slope_85c_pct_k / 100.0;
        let p_leak_cal_w = (slope_per_k / BETA_LEAK_PER_K) * p_ref_total_w;
        Self {
            slope_85c_pct_k,
            beta_leak: BETA_LEAK_PER_K,
            t_cal_k: T_J_CAL_K,
            p_ref_total_w,
            p_leak_cal_w,
        }
    }

    /// Silicon leakage power [W] at junction temperature `t_j_k` [K].
    /// Clamped exponent prevents numerical overflow during runaway excursions.
    pub fn p_leak(&self, t_j_k: f64) -> f64 {
        let arg = (self.beta_leak * (t_j_k - self.t_cal_k)).clamp(-20.0, 8.0);
        self.p_leak_cal_w * arg.exp()
    }

    /// Exact analytical derivative `dP_leak / dT_j` [W/K].
    pub fn dp_leak_dt(&self, t_j_k: f64) -> f64 {
        self.beta_leak * self.p_leak(t_j_k)
    }

    /// Relative total power growth rate `(dP_leak/dT_j) / P_ref` in `%/K` at `t_j_k`.
    #[allow(dead_code)]
    pub fn relative_slope_pct_k(&self, t_j_k: f64) -> f64 {
        100.0 * self.dp_leak_dt(t_j_k) / self.p_ref_total_w
    }
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct Ai1ThermalConfig {
    pub pv_area_m2: f64,
    pub p_avg_w: f64,
    pub p_peak_w: f64,
    pub p_comm_w: f64,
    pub a_emit_m2: f64,
    pub rad_label: &'static str,
    pub dt_loop_k: f64,
    pub r_loop_k_w: f64,
    pub c_j_j_k: f64,
    pub c_r_j_k: f64,
    pub t_j_hard_c: f64,
    pub t_r_freeze_c: f64,
    pub leakage: LeakageModel,
}

impl Ai1ThermalConfig {
    pub fn new(
        a_emit_m2: f64,
        rad_label: &'static str,
        dt_loop_k: f64,
        t_j_hard_c: f64,
        jing_slope_pct_k: f64,
    ) -> Self {
        Self {
            pv_area_m2: AI1_PV_AREA_M2,
            p_avg_w: AI1_P_AVG_W,
            p_peak_w: AI1_P_PEAK_W,
            p_comm_w: AI1_P_COMM_W,
            a_emit_m2,
            rad_label,
            dt_loop_k,
            r_loop_k_w: dt_loop_k / AI1_P_AVG_W,
            c_j_j_k: C_J_AI1_J_K,
            c_r_j_k: C_R_AI1_J_K,
            t_j_hard_c,
            t_r_freeze_c: T_R_FREEZE_C,
            leakage: LeakageModel::from_jing_slope(jing_slope_pct_k, AI1_P_AVG_W),
        }
    }

    pub fn historical_ref(jing_slope_pct_k: f64) -> Self {
        Self {
            pv_area_m2: HIST_PV_AREA_M2,
            p_avg_w: HIST_P_AVG_W,
            p_peak_w: HIST_P_PEAK_W,
            p_comm_w: 2_000.0,
            a_emit_m2: HIST_RAD_AREA_M2,
            rad_label: "Hist-110m2",
            dt_loop_k: DT_LOOP_NOM_K,
            r_loop_k_w: DT_LOOP_NOM_K / HIST_P_AVG_W,
            c_j_j_k: 1_100_000.0,
            c_r_j_k: 850_000.0,
            t_j_hard_c: T_J_HARD_NOM_C,
            t_r_freeze_c: T_R_FREEZE_C,
            leakage: LeakageModel::from_jing_slope(jing_slope_pct_k, HIST_P_AVG_W),
        }
    }
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct ControllerMetrics {
    pub shell_id: &'static str,
    pub rad_label: &'static str,
    pub a_emit_m2: f64,
    pub controller: ControllerKind,
    pub converged_orbits: usize,
    pub periodic_err_k: f64,
    pub soc_periodic_err: f64,
    pub t_j_mean_c: f64,
    pub t_j_max_c: f64,
    pub t_j_min_c: f64,
    pub t_r_max_c: f64,
    pub t_r_min_c: f64,
    pub delta_t_cycle_k: f64,
    pub p_pv_avg_kw: f64,
    pub p_useful_avg_kw: f64,
    pub p_leak_avg_kw: f64,
    pub p_total_avg_kw: f64,
    pub duty_frac: f64, // p_useful_avg_kw / (cfg.p_avg_w * 1e-3)
    pub leak_fraction_pct: f64,
    pub useful_pflops_per_sat: f64,
    /// [HYPOTHÈSE — ESTIMATION PARAMÉTRIQUE] Dépend de la masse sèche paramétrique.
    pub useful_pflops_per_tonne: f64,
    pub soc_start: f64,
    pub soc_min: f64,
    pub soc_max: f64,
    pub soc_end: f64,
    pub battery_cap_kwh: f64,
    pub energy_clipped_steps: usize,
    pub violations_soc_min: usize,
    /// Max step-by-step battery energy conservation error |delta_wh - expected_delta_wh| [Wh].
    pub battery_energy_balance_max_err_wh: f64,
    /// Full-orbit battery energy closure error |sum(delta_wh) - (soc_end - soc_start)*cap_wh| [Wh].
    pub battery_orbit_closure_err_wh: f64,
    pub arrhenius_rate: f64,
    pub violations_t_j_hard: usize,
    pub violations_t_r_freeze: usize,
    pub nan_count: usize,
}

/// Résumé honnête et strictement apparié (même coque, même `A_emit`) entre
/// `Naive-Constant` et `CBF-ColdSoak`, avec bilan d'énergie PV/batterie explicite.
///
/// NOTE ÉPISTÉMIQUE :
/// - `cbf_pflops_per_t` utilise une masse sèche = **ESTIMATION PARAMÉTRIQUE** (non publiée).
/// - `cbf_duty_frac` = `cbf_avg_compute_kw / 175.0` est exporté pour couplage direct
///   au simulateur cluster (`saa_diloco_cluster.rs`).
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct HonestThermalSummaryRow {
    pub shell_id: &'static str,
    pub alt_km: f64,
    pub inc_deg: f64,
    pub beta_deg: f64,
    pub a_emit_m2: f64,
    pub rad_label: &'static str,
    /// Masse sèche satellite = ESTIMATION PARAMÉTRIQUE [t].
    pub sat_mass_t_param_est: f64,
    pub battery_cap_kwh: f64,
    pub naive_tj_max_c: f64,
    pub naive_violations: usize,
    pub naive_avg_compute_kw: f64,
    pub naive_duty_frac: f64,
    pub naive_soc_min: f64,
    pub cbf_tj_max_c: f64,
    pub cbf_violations: usize,
    pub cbf_avg_compute_kw: f64,
    pub cbf_duty_frac: f64,
    pub cbf_soc_min: f64,
    /// PFLOPS utiles par tonne (masse sèche = ESTIMATION PARAMÉTRIQUE).
    pub cbf_pflops_per_t: f64,
}

#[derive(Clone, Debug)]
pub struct JingSensitivityRow {
    pub slope_pct_k: f64,
    pub a_emit_m2: f64,
    pub naive_pflops_per_t: f64,
    pub dvfs_pflops_per_t: f64,
    pub cbf_pflops_per_t: f64,
    pub cbf_leak_frac_pct: f64,
    pub cbf_tj_max_c: f64,
    pub cbf_violations: usize,
    pub gain_cbf_vs_naive_pct: f64,
}

#[derive(Clone, Debug)]
pub struct DtLoopSensitivityRow {
    pub dt_loop_k: f64,
    pub a_emit_m2: f64,
    pub cbf_pflops_per_t: f64,
    pub cbf_tj_max_c: f64,
    pub cbf_leak_frac_pct: f64,
    pub cbf_violations: usize,
}

#[derive(Clone, Debug)]
pub struct CbfLatencyStats {
    pub samples: usize,
    pub mean_us_per_sat: f64,
    pub p99_us_per_sat: f64,
    pub max_us_per_sat: f64,
}

#[derive(Clone, Debug)]
pub struct Ai1LeakageReport {
    pub shells: Vec<ShellSpec>,
    pub honest_summary: Vec<HonestThermalSummaryRow>,
    pub nominal_results: Vec<ControllerMetrics>,
    pub tj_115c_results: Vec<ControllerMetrics>,
    pub historical_ref_results: Vec<ControllerMetrics>,
    pub jing_sensitivity: Vec<JingSensitivityRow>,
    pub dt_loop_sensitivity: Vec<DtLoopSensitivityRow>,
    pub cbf_latency: CbfLatencyStats,
}

// ---------------------------------------------------------------------------
// 3. Shell builders & satellite dry-mass / battery capacity calculation
// ---------------------------------------------------------------------------

pub fn build_fcc_shells() -> Vec<ShellSpec> {
    let specs = [
        (
            "FCC-S1-558km-b20",
            SHELL1_ALT_NOM_M,
            SHELL1_INC_NOM_DEG,
            SHELL1_BETA_DEG,
        ),
        (
            "FCC-S2a-575km-b75",
            SHELL2_ALT_NOM_M,
            SHELL2_INC_NOM_DEG,
            SHELL2_BETA_DAWN_DUSK_DEG,
        ),
        (
            "FCC-S2b-575km-b60",
            SHELL2_ALT_NOM_M,
            SHELL2_INC_NOM_DEG,
            SHELL2_BETA_SEASONAL_DEG,
        ),
    ];

    specs
        .iter()
        .map(|&(id, alt_m, inc_deg, beta_deg)| {
            let orb = OrbitParams::leo(alt_m, beta_deg);
            // [HYPOTHÈSE — ESTIMATION PARAMÉTRIQUE] Devis de masse sèche
            let m_pv = AI1_PV_AREA_M2 * PV_KG_PER_M2;
            let m_rad = AI1_RAD_CONSERVATIVE_M2 * RAD_PANEL_KG_PER_M2_PROJ;
            let m_compute = (AI1_P_AVG_W * 1e-3) * COMPUTE_KG_PER_KW_AVG;
            let m_batt = (BATT_FULL_ECLIPSE_KG * (orb.eclipse_fraction / F_ECLIPSE_REF))
                .max(BATT_MIN_KEEPALIVE_KG);
            let sat_mass_t = (m_pv + m_rad + m_compute + BUS_MISC_KG + m_batt) / 1000.0;
            let battery_cap_wh = m_batt * BATT_SPECIFIC_ENERGY_WH_KG;
            ShellSpec {
                id,
                alt_m,
                inc_deg,
                beta_deg,
                orbit_period_s: orb.period_s,
                eclipse_fraction: orb.eclipse_fraction,
                sat_mass_t,
                batt_mass_kg: m_batt,
                battery_cap_wh,
            }
        })
        .collect()
}

fn historical_sat_mass_and_batt_wh(eclipse_fraction: f64) -> (f64, f64) {
    let m_pv = HIST_PV_AREA_M2 * PV_KG_PER_M2;
    let m_rad = HIST_RAD_AREA_M2 * RAD_PANEL_KG_PER_M2_PROJ;
    let m_compute = (HIST_P_AVG_W * 1e-3) * COMPUTE_KG_PER_KW_AVG;
    let m_batt = ((BATT_FULL_ECLIPSE_KG * (HIST_P_AVG_W / AI1_P_AVG_W))
        * (eclipse_fraction / F_ECLIPSE_REF))
        .max(BATT_MIN_KEEPALIVE_KG);
    let sat_mass_t = (m_pv + m_rad + m_compute + 800.0 + m_batt) / 1000.0;
    let battery_cap_wh = m_batt * BATT_SPECIFIC_ENERGY_WH_KG;
    (sat_mass_t, battery_cap_wh)
}

// ---------------------------------------------------------------------------
// 4. O(1)/sat controllers & two-node + battery-SoC periodic RK4 simulator
// ---------------------------------------------------------------------------

/// Compute environmental heat absorbed by the radiator [W] at orbital time `t`.
#[inline]
fn radiator_env_heat_w(orbit: &OrbitParams, a_emit_m2: f64, t: f64) -> f64 {
    let (_sun, _earth_ir, albedo) = orbit.env_fluxes(t);
    Q_ENV_SCALE * (ALPHA_AZ93_EOL * albedo + EPS_AZ93_EOL * EARTH_IR) * a_emit_m2
}

/// Net radiative heat rejected by the radiator to deep space [W].
#[inline]
fn radiator_emit_w(a_emit_m2: f64, t_r_k: f64) -> f64 {
    let tr = t_r_k.max(T_SPACE_K);
    EPS_AZ93_EOL * ETA_FIN * SIGMA_SB * a_emit_m2 * (tr.powi(4) - T_SPACE_K.powi(4))
}

/// Instantaneous solar PV electrical power [W] at orbital time `t` (0 W in eclipse).
#[inline]
fn solar_pv_power_w(orbit: &OrbitParams, pv_area_m2: f64, t: f64) -> f64 {
    let (sun_flux, _earth_ir, _albedo) = orbit.env_fluxes(t);
    pv_area_m2 * PV_EFFICIENCY_EOL * sun_flux
}

/// O(1) control law returning `(p_dyn_w, p_heater_w)` for one satellite at time `t`,
/// given junction temperature `t_j_k`, radiator temperature `t_r_k`, battery state of
/// charge `soc` in `[0, 1]`, and battery capacity `battery_cap_wh` [Wh].
///
/// Enforces `P_total = P_dyn + P_leak(T_j) + P_comm + P_heater <= P_cap` and
/// energy/SoC pacing in `CbfColdSoak`. The simulator additionally enforces a strict
/// hardware bus-energy rail so compute never exceeds available PV + battery energy.
#[inline]
pub fn compute_control_step(
    kind: ControllerKind,
    cfg: &Ai1ThermalConfig,
    orbit: &OrbitParams,
    t_s: f64,
    t_j_k: f64,
    t_r_k: f64,
    soc: f64,
    battery_cap_wh: f64,
) -> (f64, f64) {
    let p_leak = cfg.leakage.p_leak(t_j_k);
    let t_j_hard_k = cfg.t_j_hard_c + 273.15;
    let t_r_freeze_k = cfg.t_r_freeze_c + 273.15;

    let phase = (t_s / orbit.period_s).rem_euclid(1.0);
    let has_eclipse = orbit.eclipse_fraction > 1e-4;
    let ecl_start = 0.5 - 0.5 * orbit.eclipse_fraction;
    let ecl_end = 0.5 + 0.5 * orbit.eclipse_fraction;
    let in_eclipse = has_eclipse && phase >= ecl_start && phase <= ecl_end;

    // Power cap: 250 kW peak rail available dynamically when thermally & energetically safe
    let p_cap_peak = cfg.p_peak_w;

    match kind {
        ControllerKind::NaiveConstant => {
            // Naive constant nominal power target (175 kW total budget).
            // No thermal barrier, no anti-leakage scheduling: as T_j climbs,
            // P_leak(T_j) eats into P_avg_w and degrades useful P_dyn.
            // (Hard physical PV+battery rail is still enforced by the plant simulator.)
            let p_dyn = (cfg.p_avg_w - p_leak - cfg.p_comm_w).max(0.0);
            (p_dyn, 0.0)
        }
        ControllerKind::DvfsAntiLeakage => {
            // Reactive DVFS: tracks an anti-leakage setpoint below T_j_hard and
            // modulates u(t) by instantaneous useful-power efficiency P_dyn / P_tot.
            let t_soft_k = t_j_hard_k - 8.0;
            let p_avail_cap = (p_cap_peak - p_leak - cfg.p_comm_w).max(0.0);

            // Proportional derating near T_j_hard
            let therm_scale = if t_j_k >= t_j_hard_k - 1.5 {
                0.0
            } else if t_j_k > t_soft_k {
                ((t_j_hard_k - 1.5 - t_j_k) / (t_j_hard_k - 1.5 - t_soft_k)).clamp(0.0, 1.0)
            } else {
                1.0
            };

            // Anti-leakage efficiency factor: penalize operating where leakage derivative is steep
            let slope_rel = cfg.leakage.dp_leak_dt(t_j_k) / cfg.p_avg_w;
            let leak_scale = (1.0 / (1.0 + 30.0 * (slope_rel - 0.0045).max(0.0))).clamp(0.55, 1.0);

            // Basic SoC derating near DoD limit
            let soc_scale = ((soc - BATT_SOC_MIN) / 0.15).clamp(0.0, 1.0);

            let p_target =
                (cfg.p_avg_w * 1.05 * therm_scale * leak_scale * soc_scale).min(p_avail_cap);
            let p_heater = if t_r_k < t_r_freeze_k + 6.0 {
                10_000.0
            } else {
                0.0
            };
            (p_target.max(0.0), p_heater)
        }
        ControllerKind::CbfColdSoak => {
            // O(1) Control Barrier Function + Analytical Leakage-Optimal Ceiling
            // + Pre-Eclipse Cold-Soak + Explicit PV/Battery Energy-Pacing Barrier.
            // Exact steady-state optimum where marginal radiative rejection G_eff equals dP_leak/dT_j:
            //   G_rad = 4 * eps * eta_fin * sigma * A_emit * T_r^3
            //   G_eff = G_rad / (1 + R_loop * G_rad)
            //   P'_leak(T_j_opt) = G_eff  =>  T_j_opt = T_cal + ln(G_eff / (beta * P_leak_cal)) / beta
            let tr_pos = t_r_k.max(250.0);
            let g_rad = 4.0 * EPS_AZ93_EOL * ETA_FIN * SIGMA_SB * cfg.a_emit_m2 * tr_pos.powi(3);
            let g_eff = g_rad / (1.0 + cfg.r_loop_k_w * g_rad);
            let t_j_opt_k = cfg.leakage.t_cal_k
                + (g_eff / (cfg.leakage.beta_leak * cfg.leakage.p_leak_cal_w))
                    .max(1e-6)
                    .ln()
                    / cfg.leakage.beta_leak;

            let t_j_safe_k = (t_j_hard_k - 0.8).min(t_j_opt_k);
            let t_r_safe_k = t_r_freeze_k + 8.0;
            let gamma_hot = 0.06; // 1/s upper thermal barrier class-K gain
            let gamma_cold = 0.04; // 1/s lower thermal barrier class-K gain

            // 1. Explicit PV + Battery SoC energy-pacing barrier (P10 fix):
            //    Never schedule bus power above sustainable PV + usable battery energy (DoD <= 80%).
            let p_pv_w = solar_pv_power_w(orbit, cfg.pv_area_m2, t_s);
            let soc_soft_floor = BATT_SOC_MIN + 0.02; // 22% soft floor (2% margin over 20% hard floor)
            let p_energy_cap_w = if has_eclipse {
                if in_eclipse {
                    let rem_ecl_s = ((ecl_end - phase).max(0.0) * orbit.period_s).max(SIM_DT_S);
                    let e_usable_wh = (soc - soc_soft_floor).max(0.0) * battery_cap_wh;
                    (e_usable_wh * BATT_DISCHARGE_EFF / (rem_ecl_s / 3600.0)).min(p_cap_peak)
                } else {
                    // In sunlight: reserve PV power to recharge battery back to SoC = 1.0 before eclipse
                    let phases_to_ecl = if phase < ecl_start {
                        ecl_start - phase
                    } else {
                        (1.0 - phase) + ecl_start
                    };
                    let rem_sun_s = (phases_to_ecl * orbit.period_s).max(60.0);
                    let e_deficit_wh = (1.0 - soc).max(0.0) * battery_cap_wh;
                    let p_charge_reserve_w =
                        (e_deficit_wh / BATT_CHARGE_EFF) / (rem_sun_s / 3600.0);
                    (p_pv_w - p_charge_reserve_w).clamp(0.0, p_cap_peak)
                }
            } else {
                p_pv_w.min(p_cap_peak)
            };

            // 2. Hard upper CBF barrier on T_j <= T_j_safe_k:
            //    C_j * gamma_hot * (T_safe - T_j) >= P_dyn + P_comm + P_leak - (T_j - T_r)/R_loop
            let q_loop = (t_j_k - t_r_k) / cfg.r_loop_k_w;
            let p_bus_ceiling = p_cap_peak.min(p_energy_cap_w);
            let p_dyn_cbf_max =
                (cfg.c_j_j_k * gamma_hot * (t_j_safe_k - t_j_k) + q_loop - cfg.p_comm_w - p_leak)
                    .clamp(0.0, (p_bus_ceiling - cfg.p_comm_w - p_leak).max(0.0));

            // 3. Hard lower CBF barrier on T_r >= T_r_safe_k (anti-freeze guard):
            let q_env = radiator_env_heat_w(orbit, cfg.a_emit_m2, t_s);
            let q_rad = radiator_emit_w(cfg.a_emit_m2, t_r_k);
            let q_loop_needed = q_rad - q_env - cfg.c_r_j_k * gamma_cold * (t_r_k - t_r_safe_k);
            let (p_dyn_cbf_min, p_heater) = if q_loop_needed > 0.0 {
                let p_floor =
                    (q_loop_needed - cfg.p_comm_w - p_leak).clamp(0.0, 0.30 * cfg.p_avg_w);
                let h_cmd = if t_r_k < t_r_safe_k + 4.0 {
                    ((t_r_safe_k + 4.0 - t_r_k) / 4.0).clamp(0.0, 1.0) * 15_000.0
                } else {
                    0.0
                };
                (p_floor, h_cmd)
            } else {
                (0.0, 0.0)
            };

            // 4. Cold-soak & anti-leakage phase scheduling (strictly bounded by energy & thermal CBFs):
            let pre_ecl_start = (ecl_start - 0.08).max(0.0);
            let post_ecl_end = (ecl_end + 0.15).min(1.0);

            let p_des_total = if has_eclipse {
                if phase >= pre_ecl_start && phase < ecl_start {
                    // Pre-eclipse cold-soak trim
                    0.96 * cfg.p_avg_w
                } else if in_eclipse || (phase > ecl_end && phase <= post_ecl_end) {
                    // Cold sink active: harvest available headroom within battery & thermal CBFs
                    p_bus_ceiling
                } else {
                    // Sunlit cruise: push useful compute up to energy/CBF envelope
                    (0.95 * cfg.p_peak_w).min(p_bus_ceiling)
                }
            } else {
                // Quasi-permanent sun (SSO dawn-dusk): maximize useful compute within PV & CBF envelope
                p_bus_ceiling
            };

            let p_dyn_des = (p_des_total - cfg.p_comm_w - p_leak - p_heater).max(0.0);
            let p_dyn_energy_max = (p_bus_ceiling - cfg.p_comm_w - p_leak - p_heater).max(0.0);
            let p_dyn = p_dyn_des.clamp(p_dyn_cbf_min, p_dyn_cbf_max.max(p_dyn_cbf_min));
            // Final strict safety projection against BOTH thermal and energy barriers
            let p_dyn_safe = p_dyn.min(p_dyn_cbf_max).min(p_dyn_energy_max);
            (p_dyn_safe, p_heater)
        }
    }
}

/// Simulate until periodic orbit convergence on `(T_j, T_r, SoC)`, then evaluate
/// one full converged orbit with RK4 and strict physical PV + battery energy conservation.
pub fn simulate_periodic_orbit(
    shell: &ShellSpec,
    cfg: &Ai1ThermalConfig,
    kind: ControllerKind,
    sat_mass_t: f64,
    battery_cap_wh: f64,
) -> ControllerMetrics {
    simulate_with_rail_trace(shell, cfg, kind, sat_mass_t, battery_cap_wh, |_, _| {})
}

/// Report (sunlit, dynamic watts) once per measurement step, after warmup.
pub(crate) fn simulate_with_rail_trace(
    shell: &ShellSpec,
    cfg: &Ai1ThermalConfig,
    kind: ControllerKind,
    sat_mass_t: f64,
    battery_cap_wh: f64,
    mut observe: impl FnMut(bool, f64),
) -> ControllerMetrics {
    let orbit = OrbitParams::leo(shell.alt_m, shell.beta_deg);
    let steps = (orbit.period_s / SIM_DT_S).ceil() as usize;
    let dt = orbit.period_s / steps as f64;
    let dt_h = dt / 3600.0;
    let battery_min_wh = battery_cap_wh * BATT_SOC_MIN;

    // Reasonable initial guess near 80 C junction / 55 C radiator / full battery
    let mut t_j = 353.15_f64;
    let mut t_r = 328.15_f64;
    let mut battery_wh = battery_cap_wh;
    let mut soc = 1.0_f64;

    let mut converged_orbits = 0usize;
    let mut periodic_err_k = f64::INFINITY;

    let rk4_step =
        |t: f64, tj: f64, tr: f64, p_dyn: f64, p_heat: f64, p_silicon_cap: f64| -> (f64, f64) {
            let deriv = |time: f64, xj: f64, xr: f64| -> (f64, f64) {
                let p_leak_phys = cfg.leakage.p_leak(xj).min(p_silicon_cap);
                let p_in = (p_dyn + cfg.p_comm_w + p_leak_phys).min(p_silicon_cap);
                let q_loop = (xj - xr) / cfg.r_loop_k_w;
                let q_env = radiator_env_heat_w(&orbit, cfg.a_emit_m2, time);
                let q_rad = radiator_emit_w(cfg.a_emit_m2, xr);
                let dtj = (p_in - q_loop) / cfg.c_j_j_k;
                let dtr = (q_loop + p_heat + q_env - q_rad) / cfg.c_r_j_k;
                (dtj, dtr)
            };

            let (k1j, k1r) = deriv(t, tj, tr);
            let (k2j, k2r) = deriv(t + 0.5 * dt, tj + 0.5 * dt * k1j, tr + 0.5 * dt * k1r);
            let (k3j, k3r) = deriv(t + 0.5 * dt, tj + 0.5 * dt * k2j, tr + 0.5 * dt * k2r);
            let (k4j, k4r) = deriv(t + dt, tj + dt * k3j, tr + dt * k3r);
            (
                tj + (dt / 6.0) * (k1j + 2.0 * k2j + 2.0 * k3j + k4j),
                tr + (dt / 6.0) * (k1r + 2.0 * k2r + 2.0 * k3r + k4r),
            )
        };

    // Helper closure for one physical step with strict PV + battery conservation
    let advance_one_step = |t: f64,
                            t_j: &mut f64,
                            t_r: &mut f64,
                            battery_wh: &mut f64,
                            soc: &mut f64|
     -> (f64, f64, f64, f64, bool) {
        let p_pv_w = solar_pv_power_w(&orbit, cfg.pv_area_m2, t);
        let e_avail_wh = (*battery_wh - battery_min_wh).max(0.0);
        let p_batt_max_out_w = e_avail_wh * BATT_DISCHARGE_EFF / dt_h;
        let p_bus_avail_w = (p_pv_w + p_batt_max_out_w).min(cfg.p_peak_w);

        let (p_dyn_cmd, p_heat_cmd) =
            compute_control_step(kind, cfg, &orbit, t, *t_j, *t_r, *soc, battery_cap_wh);

        // Strict hardware bus-energy enforcement: never compute > available energy
        let p_heat = p_heat_cmd.clamp(0.0, p_bus_avail_w);
        let p_silicon_cap = (p_bus_avail_w - p_heat).max(0.0);
        let p_leak = cfg.leakage.p_leak(*t_j).min(p_silicon_cap);
        let p_dyn_max_phys = (p_silicon_cap - cfg.p_comm_w - p_leak).max(0.0);
        let energy_clipped = p_dyn_cmd > p_dyn_max_phys + 1.0;
        let p_dyn = p_dyn_cmd.clamp(0.0, p_dyn_max_phys);
        let p_bus_actual = (p_dyn + cfg.p_comm_w + p_leak + p_heat).min(p_bus_avail_w);

        // Advance thermal state
        let (nj, nr) = rk4_step(t, *t_j, *t_r, p_dyn, p_heat, p_silicon_cap);
        *t_j = nj;
        *t_r = nr;

        // Advance battery SoC state with asymmetric charge/discharge efficiency
        let p_net_w = p_pv_w - p_bus_actual;
        if p_net_w >= 0.0 {
            *battery_wh = (*battery_wh + p_net_w * dt_h * BATT_CHARGE_EFF).min(battery_cap_wh);
        } else {
            *battery_wh = (*battery_wh + (p_net_w / BATT_DISCHARGE_EFF) * dt_h).max(battery_min_wh);
        }
        *soc = if battery_cap_wh > 0.0 {
            (*battery_wh / battery_cap_wh).clamp(0.0, 1.0)
        } else {
            1.0
        };

        (p_pv_w, p_dyn, p_leak, p_bus_actual, energy_clipped)
    };

    // Warmup orbits until periodic convergence on (T_j, T_r, SoC)
    for orb_idx in 1..=MAX_WARMUP_ORBITS {
        let tj_start = t_j;
        let tr_start = t_r;
        let soc_start = soc;
        for step in 0..steps {
            let t = step as f64 * dt;
            let _ = advance_one_step(t, &mut t_j, &mut t_r, &mut battery_wh, &mut soc);
        }
        converged_orbits = orb_idx;
        periodic_err_k = (t_j - tj_start).abs().max((t_r - tr_start).abs());
        let soc_err = (soc - soc_start).abs();
        if periodic_err_k < PERIODIC_TOL_K && soc_err < PERIODIC_SOC_TOL {
            break;
        }
    }

    // Measurement orbit (periodic steady state)
    let t_j_hard_k = cfg.t_j_hard_c + 273.15;
    let t_r_freeze_k = cfg.t_r_freeze_c + 273.15;

    let mut t_j_sum = 0.0;
    let mut t_j_max = f64::NEG_INFINITY;
    let mut t_j_min = f64::INFINITY;
    let mut t_r_max = f64::NEG_INFINITY;
    let mut t_r_min = f64::INFINITY;
    let mut p_pv_sum = 0.0;
    let mut p_useful_sum = 0.0;
    let mut p_leak_sum = 0.0;
    let mut p_total_sum = 0.0;
    let mut arrh_sum = 0.0;
    let mut soc_min = f64::INFINITY;
    let mut soc_max = f64::NEG_INFINITY;
    let mut energy_clipped_steps = 0usize;
    let mut violations_soc_min = 0usize;
    let mut violations_t_j_hard = 0usize;
    let mut violations_t_r_freeze = 0usize;
    let mut nan_count = 0usize;
    let mut batt_step_max_err_wh = 0.0_f64;
    let mut batt_delta_sum_wh = 0.0_f64;

    let soc_meas_start = soc;

    for step in 0..steps {
        let t = step as f64 * dt;
        t_j_sum += t_j;
        arrh_sum += (-EA_ARRHENIUS_EV / (K_BOLTZMANN_EV * t_j)).exp();

        let batt_prev_wh = battery_wh;
        let (p_pv_w, p_dyn, p_leak, p_tot, clipped) =
            advance_one_step(t, &mut t_j, &mut t_r, &mut battery_wh, &mut soc);

        observe(p_pv_w > 0.0, p_dyn);

        // Exact step-by-step battery energy conservation audit:
        // delta_wh == (p_pv_w - p_tot) * dt / 3600 with eta_chg = eta_dis = 0.92
        // (whenever not saturated at full capacity or clamped at DoD floor).
        let actual_delta_wh = battery_wh - batt_prev_wh;
        batt_delta_sum_wh += actual_delta_wh;
        let p_net_w = p_pv_w - p_tot;
        let expected_unclamped_delta_wh = if p_net_w >= 0.0 {
            p_net_w * dt_h * BATT_CHARGE_EFF
        } else {
            (p_net_w / BATT_DISCHARGE_EFF) * dt_h
        };
        let expected_clamped_wh =
            (batt_prev_wh + expected_unclamped_delta_wh).clamp(battery_min_wh, battery_cap_wh);
        let step_err_wh = (battery_wh - expected_clamped_wh).abs();
        if step_err_wh > batt_step_max_err_wh {
            batt_step_max_err_wh = step_err_wh;
        }

        p_pv_sum += p_pv_w;
        p_useful_sum += p_dyn;
        p_leak_sum += p_leak;
        p_total_sum += p_tot;
        if clipped {
            energy_clipped_steps += 1;
        }

        if !t_j.is_finite() || !t_r.is_finite() || !p_dyn.is_finite() || !soc.is_finite() {
            nan_count += 1;
            continue;
        }
        if t_j > t_j_max {
            t_j_max = t_j;
        }
        if t_j < t_j_min {
            t_j_min = t_j;
        }
        if t_r > t_r_max {
            t_r_max = t_r;
        }
        if t_r < t_r_min {
            t_r_min = t_r;
        }
        if soc < soc_min {
            soc_min = soc;
        }
        if soc > soc_max {
            soc_max = soc;
        }
        if soc < BATT_SOC_MIN - 1e-9 {
            violations_soc_min += 1;
        }
        if t_j > t_j_hard_k {
            violations_t_j_hard += 1;
        }
        if t_r < t_r_freeze_k {
            violations_t_r_freeze += 1;
        }
    }

    let n_steps = steps as f64;
    let p_pv_avg_kw = (p_pv_sum / n_steps) * 1e-3;
    let p_useful_avg_kw = (p_useful_sum / n_steps) * 1e-3;
    let p_leak_avg_kw = (p_leak_sum / n_steps) * 1e-3;
    let p_total_avg_kw = (p_total_sum / n_steps) * 1e-3;
    let duty_frac = p_useful_avg_kw / (cfg.p_avg_w * 1e-3);
    let leak_fraction_pct = if p_total_avg_kw > 1e-9 {
        100.0 * p_leak_avg_kw / p_total_avg_kw
    } else {
        0.0
    };
    let useful_pflops_per_sat = p_useful_avg_kw * USEFUL_PFLOPS_PER_KW;
    let useful_pflops_per_tonne = useful_pflops_per_sat / sat_mass_t;

    ControllerMetrics {
        shell_id: shell.id,
        rad_label: cfg.rad_label,
        a_emit_m2: cfg.a_emit_m2,
        controller: kind,
        converged_orbits,
        periodic_err_k,
        soc_periodic_err: (soc - soc_meas_start).abs(),
        t_j_mean_c: (t_j_sum / n_steps) - 273.15,
        t_j_max_c: t_j_max - 273.15,
        t_j_min_c: t_j_min - 273.15,
        t_r_max_c: t_r_max - 273.15,
        t_r_min_c: t_r_min - 273.15,
        delta_t_cycle_k: (t_j_max - t_j_min).max(0.0),
        p_pv_avg_kw,
        p_useful_avg_kw,
        p_leak_avg_kw,
        p_total_avg_kw,
        duty_frac,
        leak_fraction_pct,
        useful_pflops_per_sat,
        useful_pflops_per_tonne,
        soc_start: soc_meas_start,
        soc_min,
        soc_max,
        soc_end: soc,
        battery_cap_kwh: battery_cap_wh * 1e-3,
        energy_clipped_steps,
        violations_soc_min,
        battery_energy_balance_max_err_wh: batt_step_max_err_wh,
        battery_orbit_closure_err_wh: (batt_delta_sum_wh - (soc - soc_meas_start) * battery_cap_wh)
            .abs(),
        arrhenius_rate: arrh_sum / n_steps,
        violations_t_j_hard,
        violations_t_r_freeze,
        nan_count,
    }
}

/// Benchmark the O(1)/sat CBF-ColdSoak control law in microseconds per satellite.
pub fn benchmark_cbf_latency_us_per_sat() -> CbfLatencyStats {
    let orbit = OrbitParams::leo(SHELL1_ALT_NOM_M, SHELL1_BETA_DEG);
    let cfg = Ai1ThermalConfig::new(
        AI1_RAD_DOUBLE_SIDED_M2,
        "320m2-2side",
        DT_LOOP_NOM_K,
        T_J_HARD_NOM_C,
        JING_SLOPE_NOM_PCT_K,
    );
    let batt_cap_wh = BATT_FULL_ECLIPSE_KG * BATT_SPECIFIC_ENERGY_WH_KG;
    let batch_sats = 256usize;
    let samples = 200usize;
    let mut per_sat_us = Vec::with_capacity(samples);
    let mut sink = 0.0_f64;

    for s in 0..samples {
        let t_base = (s as f64) * 27.0;
        let t0 = Instant::now();
        for i in 0..batch_sats {
            let t_j = 350.0 + (i % 30) as f64 * 0.9;
            let t_r = 315.0 + (i % 25) as f64 * 1.1;
            let soc = 0.35 + (i % 20) as f64 * 0.03;
            let (p_d, p_h) = compute_control_step(
                ControllerKind::CbfColdSoak,
                &cfg,
                &orbit,
                t_base + i as f64,
                t_j,
                t_r,
                soc,
                batt_cap_wh,
            );
            sink += p_d + p_h;
        }
        let elapsed_us = t0.elapsed().as_secs_f64() * 1e6;
        per_sat_us.push(elapsed_us / batch_sats as f64);
    }
    if sink < -1.0 {
        eprintln!("unreachable sink {sink}");
    }

    per_sat_us.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mean_us_per_sat = per_sat_us.iter().sum::<f64>() / per_sat_us.len() as f64;
    let p99_idx = ((per_sat_us.len() as f64 * 0.99).ceil() as usize).min(per_sat_us.len() - 1);
    let p99_us_per_sat = per_sat_us[p99_idx];
    let max_us_per_sat = *per_sat_us.last().unwrap_or(&0.0);

    CbfLatencyStats {
        samples: samples * batch_sats,
        mean_us_per_sat,
        p99_us_per_sat,
        max_us_per_sat,
    }
}

/// Calcule le tableau récapitulatif honnête sur les 4 combinaisons :
/// `{Shell 1: 558 km / 29° / β=20°, Shell 2a: 575 km / 97.7° SSO / β=75°} × {160 m², 320 m²}`.
///
/// Garantit que `Naive-Constant` et `CBF-ColdSoak` sont toujours comparés sur la **même**
/// coque, la **même** surface émissive `A_emit`, et le **même** bilan PV/batterie.
/// Exporte `cbf_duty_frac` (= `cbf_avg_compute_kw / 175.0`) pour couplage au simulateur cluster.
pub fn compute_honest_thermal_summary() -> Vec<HonestThermalSummaryRow> {
    let shells = build_fcc_shells();
    // Shell 1 (558 km / 29 deg / beta=20 deg) and Shell 2a (575 km / 97.7 deg SSO / beta=75 deg)
    let target_shells = [&shells[0], &shells[1]];
    let rad_cases = [
        (AI1_RAD_CONSERVATIVE_M2, "160m2-cons"),
        (AI1_RAD_DOUBLE_SIDED_M2, "320m2-2side"),
    ];

    let mut rows = Vec::with_capacity(4);
    for shell in &target_shells {
        for &(a_emit, rad_label) in &rad_cases {
            let cfg = Ai1ThermalConfig::new(
                a_emit,
                rad_label,
                DT_LOOP_NOM_K,
                T_J_HARD_NOM_C,
                JING_SLOPE_NOM_PCT_K,
            );
            let m_naive = simulate_periodic_orbit(
                shell,
                &cfg,
                ControllerKind::NaiveConstant,
                shell.sat_mass_t,
                shell.battery_cap_wh,
            );
            let m_cbf = simulate_periodic_orbit(
                shell,
                &cfg,
                ControllerKind::CbfColdSoak,
                shell.sat_mass_t,
                shell.battery_cap_wh,
            );
            rows.push(HonestThermalSummaryRow {
                shell_id: shell.id,
                alt_km: shell.alt_m * 1e-3,
                inc_deg: shell.inc_deg,
                beta_deg: shell.beta_deg,
                a_emit_m2: a_emit,
                rad_label,
                sat_mass_t_param_est: shell.sat_mass_t,
                battery_cap_kwh: shell.battery_cap_wh * 1e-3,
                naive_tj_max_c: m_naive.t_j_max_c,
                naive_violations: m_naive.violations_t_j_hard + m_naive.violations_t_r_freeze,
                naive_avg_compute_kw: m_naive.p_useful_avg_kw,
                naive_duty_frac: m_naive.duty_frac,
                naive_soc_min: m_naive.soc_min,
                cbf_tj_max_c: m_cbf.t_j_max_c,
                cbf_violations: m_cbf.violations_t_j_hard + m_cbf.violations_t_r_freeze,
                cbf_avg_compute_kw: m_cbf.p_useful_avg_kw,
                cbf_duty_frac: m_cbf.duty_frac,
                cbf_soc_min: m_cbf.soc_min,
                cbf_pflops_per_t: m_cbf.useful_pflops_per_tonne,
            });
        }
    }
    rows
}

// ---------------------------------------------------------------------------
// 5. Top-level runner & formatted report printer
// ---------------------------------------------------------------------------

pub fn run_ai1_leakage_cbf() -> Ai1LeakageReport {
    let shells = build_fcc_shells();
    let rad_cases = [
        (AI1_RAD_CONSERVATIVE_M2, "160m2-cons"),
        (AI1_RAD_DOUBLE_SIDED_M2, "320m2-2side"),
    ];
    let controllers = [
        ControllerKind::NaiveConstant,
        ControllerKind::DvfsAntiLeakage,
        ControllerKind::CbfColdSoak,
    ];

    // 0. Honest paired thermal & energy summary (2 shells x 2 radiator areas)
    let honest_summary = compute_honest_thermal_summary();

    // 1. Nominal sweep (T_j_hard = 105 C, Jing = 0.465 %/K, dT_loop = 25 K)
    let mut nominal_results = Vec::new();
    for shell in &shells {
        for &(a_emit, rad_label) in &rad_cases {
            let cfg = Ai1ThermalConfig::new(
                a_emit,
                rad_label,
                DT_LOOP_NOM_K,
                T_J_HARD_NOM_C,
                JING_SLOPE_NOM_PCT_K,
            );
            for &ctrl in &controllers {
                nominal_results.push(simulate_periodic_orbit(
                    shell,
                    &cfg,
                    ctrl,
                    shell.sat_mass_t,
                    shell.battery_cap_wh,
                ));
            }
        }
    }

    // 2. Relaxed T_j_hard = 115 C check on Shell 1 (both radiator interpretations)
    let mut tj_115c_results = Vec::new();
    let shell1 = &shells[0];
    for &(a_emit, rad_label) in &rad_cases {
        let cfg = Ai1ThermalConfig::new(
            a_emit,
            rad_label,
            DT_LOOP_NOM_K,
            T_J_HARD_ALT_C,
            JING_SLOPE_NOM_PCT_K,
        );
        for &ctrl in &controllers {
            tj_115c_results.push(simulate_periodic_orbit(
                shell1,
                &cfg,
                ctrl,
                shell1.sat_mass_t,
                shell1.battery_cap_wh,
            ));
        }
    }

    // 3. Historical reference (120/150 kW, 110 m^2) on Shell 1
    let mut historical_ref_results = Vec::new();
    let cfg_hist = Ai1ThermalConfig::historical_ref(JING_SLOPE_NOM_PCT_K);
    let (m_hist_t, batt_hist_wh) = historical_sat_mass_and_batt_wh(shell1.eclipse_fraction);
    for &ctrl in &controllers {
        historical_ref_results.push(simulate_periodic_orbit(
            shell1,
            &cfg_hist,
            ctrl,
            m_hist_t,
            batt_hist_wh,
        ));
    }

    // 4. Jing leakage slope sensitivity [0.42, 0.465, 0.51, 0.80] %/K on Shell 1
    let mut jing_sensitivity = Vec::new();
    for &(a_emit, rad_label) in &rad_cases {
        for &slope in &JING_SLOPE_SWEEP_PCT_K {
            let cfg =
                Ai1ThermalConfig::new(a_emit, rad_label, DT_LOOP_NOM_K, T_J_HARD_NOM_C, slope);
            let m_naive = simulate_periodic_orbit(
                shell1,
                &cfg,
                ControllerKind::NaiveConstant,
                shell1.sat_mass_t,
                shell1.battery_cap_wh,
            );
            let m_dvfs = simulate_periodic_orbit(
                shell1,
                &cfg,
                ControllerKind::DvfsAntiLeakage,
                shell1.sat_mass_t,
                shell1.battery_cap_wh,
            );
            let m_cbf = simulate_periodic_orbit(
                shell1,
                &cfg,
                ControllerKind::CbfColdSoak,
                shell1.sat_mass_t,
                shell1.battery_cap_wh,
            );
            let gain_pct = if m_naive.useful_pflops_per_tonne > 1e-6 {
                100.0 * (m_cbf.useful_pflops_per_tonne - m_naive.useful_pflops_per_tonne)
                    / m_naive.useful_pflops_per_tonne
            } else {
                f64::INFINITY
            };
            jing_sensitivity.push(JingSensitivityRow {
                slope_pct_k: slope,
                a_emit_m2: a_emit,
                naive_pflops_per_t: m_naive.useful_pflops_per_tonne,
                dvfs_pflops_per_t: m_dvfs.useful_pflops_per_tonne,
                cbf_pflops_per_t: m_cbf.useful_pflops_per_tonne,
                cbf_leak_frac_pct: m_cbf.leak_fraction_pct,
                cbf_tj_max_c: m_cbf.t_j_max_c,
                cbf_violations: m_cbf.violations_t_j_hard + m_cbf.violations_t_r_freeze,
                gain_cbf_vs_naive_pct: gain_pct,
            });
        }
    }

    // 5. Loop delta-T sensitivity [20, 25, 30] K on Shell 1 for CBF-ColdSoak
    let mut dt_loop_sensitivity = Vec::new();
    for &(a_emit, rad_label) in &rad_cases {
        for &dt_loop in &DT_LOOP_SWEEP_K {
            let cfg = Ai1ThermalConfig::new(
                a_emit,
                rad_label,
                dt_loop,
                T_J_HARD_NOM_C,
                JING_SLOPE_NOM_PCT_K,
            );
            let m_cbf = simulate_periodic_orbit(
                shell1,
                &cfg,
                ControllerKind::CbfColdSoak,
                shell1.sat_mass_t,
                shell1.battery_cap_wh,
            );
            dt_loop_sensitivity.push(DtLoopSensitivityRow {
                dt_loop_k: dt_loop,
                a_emit_m2: a_emit,
                cbf_pflops_per_t: m_cbf.useful_pflops_per_tonne,
                cbf_tj_max_c: m_cbf.t_j_max_c,
                cbf_leak_frac_pct: m_cbf.leak_fraction_pct,
                cbf_violations: m_cbf.violations_t_j_hard + m_cbf.violations_t_r_freeze,
            });
        }
    }

    // 6. CBF O(1)/sat latency benchmark
    let cbf_latency = benchmark_cbf_latency_us_per_sat();

    Ai1LeakageReport {
        shells,
        honest_summary,
        nominal_results,
        tj_115c_results,
        historical_ref_results,
        jing_sensitivity,
        dt_loop_sensitivity,
        cbf_latency,
    }
}

pub fn print_ai1_leakage_report(report: &Ai1LeakageReport) {
    println!("================================================================================");
    println!("STARMIND AI1 : FUITE SILICIUM CMOS (JING) & CONTROLEUR CBF-COLDSOAK (FCC <600km)");
    println!("================================================================================");
    println!(
        "Geometrie AI1 [HYPOTHESE] : PV {:.0} m^2 (eta={:.2}, ~{:.1} kW soleil) | Compute {:.0}/{:.0} kW",
        AI1_PV_AREA_M2,
        PV_EFFICIENCY_EOL,
        AI1_PV_AREA_M2 * PV_EFFICIENCY_EOL * crate::physics::SOLAR_CONSTANT * 1e-3,
        AI1_P_AVG_W * 1e-3,
        AI1_P_PEAK_W * 1e-3
    );
    println!(
        "Radiateur [NON PROUVE] : 160 m^2 conservateur vs 320 m^2 double-face | Batterie [HYPOTHESE] : {:.0} Wh/kg, eta={:.2}, DoD<={:.0}%",
        BATT_SPECIFIC_ENERGY_WH_KG,
        BATT_CHARGE_EFF,
        BATT_DOD_MAX * 100.0
    );
    println!(
        "Revetement AZ-93 EOL [CITE] (alpha={:.2}, eps={:.2}) | eta_fin={:.2}, dT_loop={:.0} K [HYPOTHESE] | T_j<={:.0} C",
        ALPHA_AZ93_EOL, EPS_AZ93_EOL, ETA_FIN, DT_LOOP_NOM_K, T_J_HARD_NOM_C
    );
    println!(
        "Fuite Jing (85 C) [CITE] : {:.3} %/K nominal (balayage {:?} %/K) | beta_leak={:.3}/K [HYPOTHESE]",
        JING_SLOPE_NOM_PCT_K, JING_SLOPE_SWEEP_PCT_K, BETA_LEAK_PER_K
    );
    println!();

    println!("--- 1. Coques FCC DA 26-1273 (< 600 km) & Capacite batterie ---");
    for s in &report.shells {
        println!(
            "  {:<18} | h={:>5.1} km | i={:>4.1} deg | beta={:>4.1} deg | T_orb={:>6.1} s | f_e={:.4} | M_sat(est)={:.2} t | Batt={:.0} kWh",
            s.id,
            s.alt_m * 1e-3,
            s.inc_deg,
            s.beta_deg,
            s.orbit_period_s,
            s.eclipse_fraction,
            s.sat_mass_t,
            s.battery_cap_wh * 1e-3
        );
    }
    println!();

    println!("--- 1b. Synthese honnete appariee (meme coque, meme A_emit, bilan PV+batterie) ---");
    println!(
        "{:<18} {:>6} | {:>7} {:>5} {:>7} {:>6} | {:>7} {:>5} {:>7} {:>6} {:>8} {:>6}",
        "Coque",
        "A_emit",
        "N_TjMax",
        "N_Vio",
        "N_Puse",
        "N_Duty",
        "C_TjMax",
        "C_Vio",
        "C_Puse",
        "C_Duty",
        "PFLOPS/t",
        "SoCmin"
    );
    for r in &report.honest_summary {
        println!(
            "{:<18} {:>6.0} | {:>7.2} {:>5} {:>7.2} {:>5.1}% | {:>7.2} {:>5} {:>7.2} {:>5.1}% {:>8.2} {:>5.1}%",
            r.shell_id,
            r.a_emit_m2,
            r.naive_tj_max_c,
            r.naive_violations,
            r.naive_avg_compute_kw,
            r.naive_duty_frac * 100.0,
            r.cbf_tj_max_c,
            r.cbf_violations,
            r.cbf_avg_compute_kw,
            r.cbf_duty_frac * 100.0,
            r.cbf_pflops_per_t,
            r.cbf_soc_min * 100.0
        );
    }
    println!("  (Note: PFLOPS/t repose sur masse seche = ESTIMATION PARAMETRIQUE)");
    println!();

    println!("--- 2. Comparaison controleurs (T_j_hard = 105 C, orbite periodique convergee) ---");
    println!(
        "{:<18} {:<11} {:<17} {:>6} {:>6} {:>7} {:>6} {:>6} {:>6} {:>8} {:>5}",
        "Coque",
        "Rad",
        "Controleur",
        "TjMax",
        "TrMin",
        "P_use",
        "Duty%",
        "Lk%",
        "SoCmn",
        "PFLOPS/t",
        "Viol"
    );
    for m in &report.nominal_results {
        println!(
            "{:<18} {:<11} {:<17} {:>6.1} {:>6.1} {:>7.1} {:>5.1}% {:>5.1}% {:>5.1}% {:>8.2} {:>5}",
            m.shell_id,
            m.rad_label,
            m.controller.label(),
            m.t_j_max_c,
            m.t_r_min_c,
            m.p_useful_avg_kw,
            m.duty_frac * 100.0,
            m.leak_fraction_pct,
            m.soc_min * 100.0,
            m.useful_pflops_per_tonne,
            m.violations_t_j_hard + m.violations_t_r_freeze
        );
    }
    println!();

    println!(
        "--- 3. Sensibilite pente fuite Jing (Coque 1, 558 km beta=20 deg, T_j_hard=105 C) ---"
    );
    println!(
        "{:>6} {:>7} {:>9} {:>9} {:>9} {:>8} {:>7} {:>6} {:>5}",
        "A_emit", "Pente%", "Naive/t", "DVFS/t", "CBF/t", "Gain%", "CBF_Lk%", "TjMax", "Viol"
    );
    for row in &report.jing_sensitivity {
        let gain_str = if row.gain_cbf_vs_naive_pct.is_finite() {
            format!("{:>+7.1}%", row.gain_cbf_vs_naive_pct)
        } else {
            "   +inf%".to_string()
        };
        println!(
            "{:>6.0} {:>7.3} {:>9.2} {:>9.2} {:>9.2} {:>8} {:>7.1} {:>6.1} {:>5}",
            row.a_emit_m2,
            row.slope_pct_k,
            row.naive_pflops_per_t,
            row.dvfs_pflops_per_t,
            row.cbf_pflops_per_t,
            gain_str,
            row.cbf_leak_frac_pct,
            row.cbf_tj_max_c,
            row.cbf_violations
        );
    }
    println!();

    println!("--- 4. Sensibilite dT_loop (20-30 K) pour CBF-ColdSoak (Coque 1) ---");
    for row in &report.dt_loop_sensitivity {
        println!(
            "  A_emit={:>3.0} m^2 | dT_loop={:>2.0} K | PFLOPS/t={:>6.2} | TjMax={:>5.1} C | Lk={:>4.1}% | Viol={}",
            row.a_emit_m2,
            row.dt_loop_k,
            row.cbf_pflops_per_t,
            row.cbf_tj_max_c,
            row.cbf_leak_frac_pct,
            row.cbf_violations
        );
    }
    println!();

    println!("--- 5. Reference historique (120/150 kW, 110 m^2) & variante T_j_hard = 115 C ---");
    for m in &report.historical_ref_results {
        println!(
            "  [Hist 110m2] {:<17} | TjMax={:>6.1} C | P_use={:>6.1} kW | PFLOPS/t={:>6.2} | SoCmin={:>4.1}% | Viol={}",
            m.controller.label(),
            m.t_j_max_c,
            m.p_useful_avg_kw,
            m.useful_pflops_per_tonne,
            m.soc_min * 100.0,
            m.violations_t_j_hard + m.violations_t_r_freeze
        );
    }
    for m in &report.tj_115c_results {
        if m.controller == ControllerKind::CbfColdSoak {
            println!(
                "  [T_j<=115C ] {:<11} CBF  | TjMax={:>6.1} C | P_use={:>6.1} kW | PFLOPS/t={:>6.2} | SoCmin={:>4.1}% | Viol={}",
                m.rad_label,
                m.t_j_max_c,
                m.p_useful_avg_kw,
                m.useful_pflops_per_tonne,
                m.soc_min * 100.0,
                m.violations_t_j_hard + m.violations_t_r_freeze
            );
        }
    }
    println!();

    let lat = &report.cbf_latency;
    println!(
        "--- 6. Latence CBF-ColdSoak O(1)/sat ({} evals) : mean={:.4} us/sat | p99={:.4} us/sat | max={:.4} us/sat ---",
        lat.samples, lat.mean_us_per_sat, lat.p99_us_per_sat, lat.max_us_per_sat
    );
    println!("================================================================================");
}

// ---------------------------------------------------------------------------
// 6. Unit & regression tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jing_leakage_slope_exact_at_85c() {
        for &slope in &JING_SLOPE_SWEEP_PCT_K {
            let model = LeakageModel::from_jing_slope(slope, AI1_P_AVG_W);
            let measured_analytical = model.relative_slope_pct_k(T_J_CAL_K);
            assert!(
                (measured_analytical - slope).abs() < 1e-12,
                "analytical slope at 85 C mismatch: got {measured_analytical}, expected {slope}"
            );
            let h = 1e-4;
            let fd = (model.p_leak(T_J_CAL_K + h) - model.p_leak(T_J_CAL_K - h)) / (2.0 * h);
            let measured_fd_pct = 100.0 * fd / AI1_P_AVG_W;
            assert!(
                (measured_fd_pct - slope).abs() < 1e-7,
                "FD slope at 85 C mismatch: got {measured_fd_pct}, expected {slope}"
            );
        }
    }

    #[test]
    fn zero_nan_across_full_report() {
        let report = run_ai1_leakage_cbf();
        for m in report
            .nominal_results
            .iter()
            .chain(report.tj_115c_results.iter())
            .chain(report.historical_ref_results.iter())
        {
            assert_eq!(
                m.nan_count,
                0,
                "NaN detected in {} / {}",
                m.shell_id,
                m.controller.label()
            );
            assert!(m.t_j_max_c.is_finite());
            assert!(m.t_r_min_c.is_finite());
            assert!(m.useful_pflops_per_tonne.is_finite());
            assert!(m.leak_fraction_pct.is_finite());
            assert!(m.soc_min.is_finite());
            assert!(m.duty_frac.is_finite());
        }
        assert!(report.cbf_latency.mean_us_per_sat.is_finite());
        assert!(report.cbf_latency.mean_us_per_sat > 0.0);
    }

    #[test]
    fn battery_energy_balance_and_dod_invariant() {
        let report = run_ai1_leakage_cbf();
        for m in report
            .nominal_results
            .iter()
            .chain(report.tj_115c_results.iter())
            .chain(report.historical_ref_results.iter())
        {
            assert_eq!(
                m.violations_soc_min,
                0,
                "SoC violated DoD<=80% floor on {} ({}) / {}: soc_min={:.4}",
                m.shell_id,
                m.rad_label,
                m.controller.label(),
                m.soc_min
            );
            assert!(
                m.soc_min >= BATT_SOC_MIN - 1e-6 && m.soc_max <= 1.0 + 1e-6,
                "SoC out of [0.20, 1.00] bounds on {} / {}: [{:.4}, {:.4}]",
                m.shell_id,
                m.controller.label(),
                m.soc_min,
                m.soc_max
            );
            // Exact orbital energy conservation: bus energy cannot exceed PV energy + net battery discharge
            let orbit_h = report
                .shells
                .iter()
                .find(|s| s.id == m.shell_id)
                .map(|s| s.orbit_period_s / 3600.0)
                .unwrap_or(1.6);
            let max_batt_net_kw =
                (m.soc_start - m.soc_end).max(0.0) * m.battery_cap_kwh * BATT_DISCHARGE_EFF
                    / orbit_h;
            assert!(
                m.p_total_avg_kw <= m.p_pv_avg_kw + max_batt_net_kw + 0.5,
                "Energy conservation violated on {} ({}) / {}: P_bus_avg={:.2} kW > P_pv_avg={:.2} + dBatt={:.2} kW (soc {:.3}->{:.3})",
                m.shell_id,
                m.rad_label,
                m.controller.label(),
                m.p_total_avg_kw,
                m.p_pv_avg_kw,
                max_batt_net_kw,
                m.soc_start,
                m.soc_end
            );
            // Non-tautological step-by-step battery energy conservation check:
            // delta_wh == (p_pv_in - p_load) * dt / 3600 with eta_chg = eta_dis = 0.92.
            assert!(
                m.battery_energy_balance_max_err_wh < 1e-9,
                "Step-by-step battery energy conservation violated on {} ({}) / {}: max_err={:.3e} Wh",
                m.shell_id,
                m.rad_label,
                m.controller.label(),
                m.battery_energy_balance_max_err_wh
            );
            assert!(
                m.battery_orbit_closure_err_wh < 1e-7,
                "Full-orbit battery closure violated on {} ({}) / {}: closure_err={:.3e} Wh",
                m.shell_id,
                m.rad_label,
                m.controller.label(),
                m.battery_orbit_closure_err_wh
            );

            // For CBF-ColdSoak, periodic steady state AND self-enforced SoC >= 0.20 must hold
            // with ZERO forced emergency hardware cutoffs (energy_clipped_steps == 0).
            if m.controller == ControllerKind::CbfColdSoak {
                assert_eq!(
                    m.energy_clipped_steps,
                    0,
                    "CBF-ColdSoak triggered forced emergency battery cutoff on {} ({}): {} clipped steps",
                    m.shell_id,
                    m.rad_label,
                    m.energy_clipped_steps
                );
                assert!(
                    m.soc_periodic_err < 1e-2,
                    "CBF-ColdSoak SoC not periodic on {} ({}): soc_err={:.4}",
                    m.shell_id,
                    m.rad_label,
                    m.soc_periodic_err
                );
                assert!(
                    m.p_total_avg_kw <= m.p_pv_avg_kw + 0.5,
                    "CBF-ColdSoak periodic energy violated on {} ({}): P_bus_avg={:.2} > P_pv_avg={:.2}",
                    m.shell_id,
                    m.rad_label,
                    m.p_total_avg_kw,
                    m.p_pv_avg_kw
                );
            }
        }

        // Non-tautological contrast: on Shell 1 (36% eclipse) at 160 m^2, Naive-Constant hits
        // the battery DoD floor (soc_min == 0.200) and suffers forced emergency hardware cutoffs,
        // whereas CBF-ColdSoak stays well above 0.20 by its own control law with 0 clipped steps.
        let naive_s1_160 = report
            .nominal_results
            .iter()
            .find(|m| {
                m.shell_id == "FCC-S1-558km-b20"
                    && (m.a_emit_m2 - AI1_RAD_CONSERVATIVE_M2).abs() < 1e-6
                    && m.controller == ControllerKind::NaiveConstant
            })
            .expect("Naive Shell1 160m2 missing");
        let cbf_s1_160 = report
            .nominal_results
            .iter()
            .find(|m| {
                m.shell_id == "FCC-S1-558km-b20"
                    && (m.a_emit_m2 - AI1_RAD_CONSERVATIVE_M2).abs() < 1e-6
                    && m.controller == ControllerKind::CbfColdSoak
            })
            .expect("CBF Shell1 160m2 missing");
        assert!(
            (naive_s1_160.soc_min - BATT_SOC_MIN).abs() < 1e-3,
            "Expected Naive at 160 m^2 on Shell 1 to hit battery floor 0.200, got {:.4}",
            naive_s1_160.soc_min
        );
        assert!(
            cbf_s1_160.soc_min > BATT_SOC_MIN + 0.10 && cbf_s1_160.energy_clipped_steps == 0,
            "Expected CBF-ColdSoak at 160 m^2 on Shell 1 to stay well above 0.20 with 0 cutoffs, got soc_min={:.4}, clipped={}",
            cbf_s1_160.soc_min,
            cbf_s1_160.energy_clipped_steps
        );
    }

    #[test]
    fn cbf_coldsoak_zero_thermal_violations_all_shells_and_radiators() {
        let report = run_ai1_leakage_cbf();
        let cbf_rows: Vec<&ControllerMetrics> = report
            .nominal_results
            .iter()
            .filter(|m| m.controller == ControllerKind::CbfColdSoak)
            .collect();
        assert_eq!(
            cbf_rows.len(),
            6,
            "3 FCC shells x 2 radiator interpretations"
        );

        for m in cbf_rows {
            assert_eq!(
                m.violations_t_j_hard, 0,
                "CBF violated T_j_hard on {} ({}): T_j_max={:.2} C",
                m.shell_id, m.rad_label, m.t_j_max_c
            );
            assert_eq!(
                m.violations_t_r_freeze, 0,
                "CBF violated T_r_freeze on {} ({}): T_r_min={:.2} C",
                m.shell_id, m.rad_label, m.t_r_min_c
            );
            assert!(m.t_j_max_c <= T_J_HARD_NOM_C + 1e-6);
            assert!(m.t_r_min_c >= T_R_FREEZE_C - 1e-6);
        }
    }

    #[test]
    fn cbf_coldsoak_beats_naive_constant_on_useful_pflops_per_tonne() {
        let report = run_ai1_leakage_cbf();
        for shell in &report.shells {
            for &a_emit in &[AI1_RAD_CONSERVATIVE_M2, AI1_RAD_DOUBLE_SIDED_M2] {
                let naive = report
                    .nominal_results
                    .iter()
                    .find(|m| {
                        m.shell_id == shell.id
                            && (m.a_emit_m2 - a_emit).abs() < 1e-6
                            && m.controller == ControllerKind::NaiveConstant
                    })
                    .expect("naive result missing");
                let cbf = report
                    .nominal_results
                    .iter()
                    .find(|m| {
                        m.shell_id == shell.id
                            && (m.a_emit_m2 - a_emit).abs() < 1e-6
                            && m.controller == ControllerKind::CbfColdSoak
                    })
                    .expect("cbf result missing");

                assert!(
                    cbf.useful_pflops_per_tonne > naive.useful_pflops_per_tonne,
                    "CBF ({:.2}) should beat Naive ({:.2}) on {} ({:.0} m^2)",
                    cbf.useful_pflops_per_tonne,
                    naive.useful_pflops_per_tonne,
                    shell.id,
                    a_emit
                );
                assert!(
                    cbf.violations_t_j_hard <= naive.violations_t_j_hard,
                    "CBF must not have more violations than Naive on {} ({:.0} m^2)",
                    shell.id,
                    a_emit
                );
            }
        }
    }

    #[test]
    fn radiator_320m2_strictly_outperforms_160m2_coherence() {
        let report = run_ai1_leakage_cbf();
        for shell in &report.shells {
            let cbf_160 = report
                .nominal_results
                .iter()
                .find(|m| {
                    m.shell_id == shell.id
                        && (m.a_emit_m2 - AI1_RAD_CONSERVATIVE_M2).abs() < 1e-6
                        && m.controller == ControllerKind::CbfColdSoak
                })
                .expect("160m2 CBF missing");
            let cbf_320 = report
                .nominal_results
                .iter()
                .find(|m| {
                    m.shell_id == shell.id
                        && (m.a_emit_m2 - AI1_RAD_DOUBLE_SIDED_M2).abs() < 1e-6
                        && m.controller == ControllerKind::CbfColdSoak
                })
                .expect("320m2 CBF missing");

            assert!(
                cbf_320.useful_pflops_per_tonne > cbf_160.useful_pflops_per_tonne * 1.3,
                "320 m^2 ({:.2}) must deliver substantially more useful PFLOPS/t than 160 m^2 ({:.2}) on {}",
                cbf_320.useful_pflops_per_tonne,
                cbf_160.useful_pflops_per_tonne,
                shell.id
            );
            assert!(
                cbf_320.p_useful_avg_kw > cbf_160.p_useful_avg_kw,
                "320 m^2 must sustain higher useful power than 160 m^2"
            );
        }
    }

    #[test]
    fn jing_breakeven_slope_degrades_useful_pflops() {
        let report = run_ai1_leakage_cbf();
        let low = report
            .jing_sensitivity
            .iter()
            .find(|r| {
                (r.a_emit_m2 - AI1_RAD_DOUBLE_SIDED_M2).abs() < 1e-6
                    && (r.slope_pct_k - 0.42).abs() < 1e-6
            })
            .expect("0.42 row missing");
        let high = report
            .jing_sensitivity
            .iter()
            .find(|r| {
                (r.a_emit_m2 - AI1_RAD_DOUBLE_SIDED_M2).abs() < 1e-6
                    && (r.slope_pct_k - 0.80).abs() < 1e-6
            })
            .expect("0.80 row missing");

        assert!(
            high.cbf_pflops_per_t < low.cbf_pflops_per_t,
            "0.80 %/K break-even ({:.2}) must degrade useful PFLOPS/t vs 0.42 %/K ({:.2})",
            high.cbf_pflops_per_t,
            low.cbf_pflops_per_t
        );
        assert!(high.cbf_leak_frac_pct > low.cbf_leak_frac_pct);
        assert_eq!(high.cbf_violations, 0);
    }

    #[test]
    fn test_ai1_honest_thermal_summary() {
        let rows = compute_honest_thermal_summary();
        assert_eq!(
            rows.len(),
            4,
            "Expected 2 shells x 2 radiator areas = 4 rows"
        );

        println!("=== AI1 HONEST THERMAL & ENERGY SUMMARY (PV 840m2 eta=0.30, Batt 180Wh/kg DoD<=80%) ===");
        println!(
            "{:<18} {:>6} {:>6} | {:>8} {:>6} {:>9} {:>7} {:>6} | {:>8} {:>6} {:>9} {:>7} {:>6} {:>9}",
            "Shell",
            "A_emit",
            "BattWh",
            "N_TjMax",
            "N_Viol",
            "N_Puse_kW",
            "N_Duty",
            "N_SoCm",
            "C_TjMax",
            "C_Viol",
            "C_Puse_kW",
            "C_Duty",
            "C_SoCm",
            "PFLOPS/t*"
        );
        for r in &rows {
            println!(
                "{:<18} {:>6.0} {:>6.0} | {:>8.2} {:>6} {:>9.2} {:>7.4} {:>6.3} | {:>8.2} {:>6} {:>9.2} {:>7.4} {:>6.3} {:>9.2}",
                r.shell_id,
                r.a_emit_m2,
                r.battery_cap_kwh,
                r.naive_tj_max_c,
                r.naive_violations,
                r.naive_avg_compute_kw,
                r.naive_duty_frac,
                r.naive_soc_min,
                r.cbf_tj_max_c,
                r.cbf_violations,
                r.cbf_avg_compute_kw,
                r.cbf_duty_frac,
                r.cbf_soc_min,
                r.cbf_pflops_per_t
            );
        }
        println!("* PFLOPS/t uses dry mass = ESTIMATION PARAMETRIQUE.");

        for r in &rows {
            assert_eq!(
                r.cbf_violations, 0,
                "CBF must achieve 0 thermal violations on {} ({} m^2)",
                r.shell_id, r.a_emit_m2
            );
            assert!(
                r.cbf_soc_min >= BATT_SOC_MIN - 1e-6,
                "CBF violated battery DoD<=80% on {} ({} m^2): soc_min={:.4}",
                r.shell_id,
                r.a_emit_m2,
                r.cbf_soc_min
            );
            assert!(
                r.naive_soc_min >= BATT_SOC_MIN - 1e-6,
                "Naive violated battery DoD<=80% on {} ({} m^2): soc_min={:.4}",
                r.shell_id,
                r.a_emit_m2,
                r.naive_soc_min
            );
            if (r.a_emit_m2 - AI1_RAD_CONSERVATIVE_M2).abs() < 1e-6 {
                // At 160 m^2, radiator cannot reject 175 kW under 105 C:
                // Naive blows past 105 C, while CBF achieves 0 violations by throttling useful compute.
                assert!(
                    r.naive_violations > 0,
                    "At 160 m^2, Naive must violate T_j<=105 C on {}",
                    r.shell_id
                );
                assert!(
                    r.cbf_duty_frac > 0.20 && r.cbf_duty_frac < 0.60,
                    "At 160 m^2, CBF duty_frac ({:.4}) should reflect radiator throttling (~28-55%)",
                    r.cbf_duty_frac
                );
            } else {
                // At 320 m^2 double-sided, CBF sustains much higher duty fraction.
                assert!(
                    r.cbf_duty_frac > 0.65,
                    "At 320 m^2, CBF duty_frac ({:.4}) should exceed 0.65 on {}",
                    r.cbf_duty_frac,
                    r.shell_id
                );
            }
        }
    }
}
