//! Fixed IT service, finite architecture catalogue. Units and sources in v2-report.md.
//! A screen is a necessary-condition test, never a flight qualification.
use crate::physics::EARTH_RADIUS_M;
pub const SIGMA: f64 = 5.670374e-8;
pub const ALTITUDE_M: f64 = 550_000.;
pub const ARCSEC: f64 = 206265.;
pub const MASK_PIXELS: f64 = 500.;
pub const PIXEL_ARCSEC: f64 = 100. / MASK_PIXELS;
pub const LEAKAGE: [f64; 2] = [0.0042, 0.0051];
pub const AI1_PV: f64 = 840.;
pub const ETA_FIN: f64 = 0.85;
/// Eclipse battery + PV oversizing mass penalty [kg/kW] for 30 deg equatorial LEO (~35% eclipse).
pub const LEO30_ECLIPSE_MASS_KG_KW: f64 = 6.0;
const AU_M: f64 = 149_597_870_700.;
const C_LIGHT_MS: f64 = 299_792_458.;
const AVG_KW: f64 = 175.;
const JPL_M2_KW: f64 = 2.5;
const YEARS: f64 = 20.;
const GPU_YEARS: f64 = 5.;

/// Tsiolkovsky staged tanker multiplier for deep-space injection from LEO:
/// 100 t payload + 120 t upper-stage dry mass, 10% boil-off margin, 100 t per tanker flight.
pub fn l1_tanker_factor(delta_v_ms: f64, isp_s: f64) -> f64 {
    let ve = isp_s * 9.80665;
    let mass_ratio = (delta_v_ms / ve).exp();
    let prop_t = (100. + 120.) * (mass_ratio - 1.) * 1.10;
    1. + prop_t / 100.
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MassModel {
    Optimistic,
    JplLow,
    JplHigh,
    Ascend,
}
impl MassModel {
    pub fn kg_kw(self, kw: f64) -> f64 {
        match self {
            // Bottom-up FCC 4,000 kg / 175 kW dry-mass envelope (22.857 kg/kW):
            // 4.80 PV (4.8 m^2/kW @ 1 kg/m^2) + 6.39 double-sided radiator (1.28 m^2 panel/kW @ 5 kg/m^2)
            // + 4.50 compute/cold-plates/power + 7.17 bus/structure/avionics/propulsion.
            Self::Optimistic => 4000. / 175.,
            Self::JplLow => 34.,
            Self::JplHigh => 59.,
            // Linear scenario between ASCEND endpoints, clamped outside the data.
            Self::Ascend => 40. + (115. - 40.) * ((kw - 800.) / (10400. - 800.)).clamp(0., 1.),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Regime {
    TerrestrialAnchor,
    LeoEquatorial30,
    Ddsso550,
    DualLayerMilp,
    L1Heliocentric,
}

#[derive(Clone, Copy, Debug)]
pub struct Slots {
    pub d_const: f64,
    pub d_slot: f64,
    pub d_pert: f64,
}
impl Slots {
    pub fn certified(self) -> bool {
        self.d_const.is_finite()
            && self.d_slot > 0.
            && self.d_pert >= 0.
            && self.d_pert <= (self.d_const - self.d_slot) / 2.
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Scenario {
    pub modular: bool,
    pub cfrp: bool,
    pub slots: Option<Slots>,
    pub gamma_bits_j: f64,
    pub distance_au: f64,
}
impl Default for Scenario {
    fn default() -> Self {
        Self {
            modular: true,
            cfrp: true,
            slots: None,
            gamma_bits_j: 0.,
            distance_au: 0.01,
        }
    }
}

/// P10/P11. JPL installed area and ideal net emission are distinct quantities.
#[derive(Clone, Copy, Debug)]
pub enum Supply {
    Solar,
    Fission { reactor_k: f64 },
}
pub fn compute_area_m2(
    it_kw: f64,
    compute_k: f64,
    eps: f64,
    env: f64,
    supply: Supply,
) -> Option<f64> {
    if let Supply::Fission { reactor_k } = supply {
        if !(700. ..=1000.).contains(&reactor_k) {
            return None;
        }
    }
    if !(320. ..=350.).contains(&compute_k)
        || !(0.90..=0.92).contains(&eps)
        || !(150. ..=200.).contains(&env) && env != 0.
        || !it_kw.is_finite()
        || it_kw <= 0.
    {
        return None;
    }
    let flux = ETA_FIN * eps * SIGMA * (compute_k.powi(4) - 2.725_f64.powi(4)) - env;
    Some(it_kw * (1000. / flux).max(JPL_M2_KW))
}
pub fn pump_area_ratio(cold: f64, hot: f64, eta_ii: f64) -> Option<f64> {
    if !(cold > 0. && hot >= cold && hot.is_finite() && eta_ii > 0. && eta_ii <= 1.) {
        return None;
    }
    Some((1. + (hot - cold) / (eta_ii * cold)) * (cold / hot).powi(4))
}
pub fn twilight_deg() -> f64 {
    (EARTH_RADIUS_M / (EARTH_RADIUS_M + ALTITUDE_M))
        .acos()
        .to_degrees()
}
/// Ideal geometric scaling from NASA's 11 Dec 2023 DSOC downlink (19M miles = 0.2044 AU).
pub fn dsoc_bps(au: f64) -> f64 {
    const DSOC_DISTANCE_AU: f64 = 0.2044;
    267e6 * (DSOC_DISTANCE_AU / au).powi(2)
}
pub fn alumina_gg_year(reentry_kg_20yr: f64, cfrp: bool) -> f64 {
    reentry_kg_20yr / YEARS / 1e6 * if cfrp { 0.27 } else { 0.54 } * 1.8895
}

/// NASA SBM. None outside catastrophic branch or for invalid inputs.
pub fn fragments(target_kg: f64, impact_kg: f64, speed_ms: f64, length_m: f64) -> Option<f64> {
    if ![target_kg, impact_kg, speed_ms, length_m]
        .iter()
        .all(|v| v.is_finite() && *v > 0.)
        || impact_kg * speed_ms.powi(2) < 2. * 40_000. * target_kg
    {
        return None;
    }
    Some(0.1 * (target_kg + impact_kg).powf(0.75) * length_m.powf(-1.71))
}

#[derive(Debug, Default)]
pub struct Walls {
    pub rubin: bool,
    pub climate: bool,
    pub logistics: bool,
    pub link: bool,
    pub thermal: bool,
}
impl Walls {
    pub fn passes(&self) -> bool {
        !(self.rubin || self.climate || self.logistics || self.link || self.thermal)
    }
}

#[derive(Debug)]
pub struct Design {
    pub regime: Regime,
    pub unit_kw: f64,
    pub n_obj: u64,
    pub n_oru: u64,
    pub n_acc: u64,
    pub n_launches_20yr: u64,
    pub m_cum_reentry_20yr: f64,
    pub mass_kg: f64,
    pub a_pv: f64,
    pub a_rad: f64,
    pub a_sb_low: f64,
    pub a_sb_high: f64,
    pub a_opt: f64,
    pub a_coll: f64,
    pub theta_arcsec: f64,
    pub al2o3_gg_year: f64,
    pub internal_index: f64,
    pub debris_index: f64,
    pub fragments_10cm: f64,
    pub fragments_1cm: f64,
    pub beyond_socit_calibration: bool,
    pub unit_loss: f64,
    pub delta_v_ms: f64,
    pub latency_delta_s: f64,
    pub cost_factor: f64,
    pub grid_gw: f64,
    pub capacity_gw: f64,
    pub walls: Walls,
}
impl Design {
    // All minimized. Grid demand keeps the terrestrial boundary in the same objective space.
    pub fn objectives(&self) -> [f64; 13] {
        [
            self.grid_gw,
            self.n_obj as f64,
            self.n_launches_20yr as f64,
            self.mass_kg * self.cost_factor,
            self.al2o3_gg_year,
            self.a_rad,
            self.a_opt,
            self.internal_index,
            self.debris_index,
            self.fragments_10cm,
            self.unit_loss,
            self.latency_delta_s,
            self.delta_v_ms,
        ]
    }
    pub fn dominates(&self, other: &Self) -> bool {
        let a = self.objectives();
        let b = other.objectives();
        a.iter().zip(b).all(|(&x, y)| x <= y) && a.iter().zip(b).any(|(&x, y)| x < y)
    }
}

fn evaluate(gw: f64, model: MassModel, s: Scenario, regime: Regime, n: u64, rated_kw: f64) -> Design {
    let kw = gw * 1e6;
    let ground = regime == Regime::TerrestrialAnchor;
    let deep = regime == Regime::L1Heliocentric;
    let leo = !ground && !deep;
    let dual = regime == Regime::DualLayerMilp;
    let count = n.max(1) as f64;
    let orbital_kw = if ground { 0. } else { kw };
    let unit_kw = orbital_kw / count;
    // Linear leakage stress over 320 -> 350 K at fixed useful service, including fin/view efficiency.
    let bare_area = |eps: f64, env: f64, slope: f64| {
        let q = if deep { 0. } else { env };
        orbital_kw * 1000. * (1. + slope * (350. - 320.))
            / (ETA_FIN * eps * SIGMA * (350_f64.powi(4) - 2.725_f64.powi(4)) - q)
    };
    let a_sb_low = bare_area(0.92, 150., LEAKAGE[0]);
    let a_sb_high = bare_area(0.90, 200., LEAKAGE[1]);
    // Size radiator to cover upper-bound bare requirement (never below JPL 2.50 m^2/kW):
    // extra radiator area above 2.50 km^2/GW is a sizing/mass trade (5 kg/m^2), not a binary veto.
    let jpl_rad = if ground {
        0.
    } else {
        compute_area_m2(kw, 350., 0.9, if deep { 0. } else { 200. }, Supply::Solar).unwrap()
    };
    let rad = if ground { 0. } else { jpl_rad.max(a_sb_high) };
    // Double-sided physical radiator panel mass above JPL 2.50 m^2/kW emitting (1.25 m^2 panel/kW) at 5 kg/m^2 panel.
    // Optimistic (22.86 kg/kW) already includes the full 6.39 kg/kW LEO double-sided radiator in its bottom-up budget.
    let extra_rad_kg_kw = if orbital_kw > 0. && model != MassModel::Optimistic {
        (rad - jpl_rad).max(0.) / 2.0 * 5.0 / orbital_kw
    } else {
        0.
    };
    // 30 deg inclined LEO pays ~35% eclipse in both PV area (1/0.65) and battery+PV mass (+6 kg/kW).
    let eclipse_mass = if regime == Regime::LeoEquatorial30 {
        LEO30_ECLIPSE_MASS_KG_KW
    } else {
        0.
    };
    let specific = model.kg_kw(unit_kw) + eclipse_mass + extra_rad_kg_kw;
    let mass_kg = specific * orbital_kw;
    let unit_mass = mass_kg / count;
    // P17 rounded replacement ratio. Count the initial set and all replacements
    // through year 20 (last set retired at year 20). L1 adds Tsiolkovsky tanker flights (Isp 380 s).
    let mod_factor = if s.modular { 1. } else { 2.5 };
    let l1_factor = if deep {
        l1_tanker_factor(3500., 380.)
    } else {
        1.
    };
    let throughput = mass_kg * YEARS / GPU_YEARS / (2.5 / mod_factor);
    let launches = ((throughput / 100_000.) * l1_factor).ceil() as u64;
    let reentry = if leo { throughput } else { 0. };
    let oxide = alumina_gg_year(reentry, s.cfrp);
    let capacity = (34.7 * 13. / specific) / (mod_factor * l1_factor);
    // 30 deg inclined LEO undergoes ~35% eclipse vs dawn-dusk SSO continuous sun (1 / 0.65 ~= 1.538x).
    let eclipse_pv_factor = if regime == Regime::LeoEquatorial30 {
        1.0 / 0.65
    } else {
        1.0
    };
    let pv = AI1_PV / AVG_KW * orbital_kw * eclipse_pv_factor;
    // Thin non-overlapping plates, double-sided radiator. Optical broadside
    // and isotropically averaged collision section (Cauchy), no bus.
    let opt = pv + rad / 2.;
    let coll = opt / 2.;
    let sigma_ss = 4. * coll / count; // equal equivalent disks
    let loss = if ground { 0. } else { 1. / count };
    let speed = 10_000_f64;
    let impact = unit_mass * 80_000. / speed.powi(2);
    let breakup = |l| {
        if ground {
            0.
        } else {
            // At the exact energy threshold, avoid rounding below it in the branch test.
            fragments(unit_mass, impact.next_up(), speed, l).unwrap()
        }
    };
    let theta_arcsec = if leo {
        75. * (unit_kw / AVG_KW).sqrt() / ALTITUDE_M * ARCSEC
    } else {
        0.
    };
    Design {
        regime,
        unit_kw,
        n_obj: n,
        n_oru: if s.modular { n } else { 0 },
        n_acc: (kw * 72. / AVG_KW).ceil() as u64,
        n_launches_20yr: launches,
        m_cum_reentry_20yr: reentry,
        mass_kg,
        a_pv: pv,
        a_rad: rad,
        a_sb_low,
        a_sb_high,
        a_opt: opt,
        a_coll: coll,
        theta_arcsec,
        al2o3_gg_year: oxide,
        internal_index: if !leo || s.slots.is_some_and(Slots::certified) {
            0.
        } else {
            count.powi(2) * sigma_ss
        },
        debris_index: if leo { coll } else { 0. },
        fragments_10cm: breakup(0.1),
        fragments_1cm: breakup(0.01),
        // All large deployable designs extrapolate outside compact SOCIT geometry.
        beyond_socit_calibration: !ground,
        unit_loss: loss,
        delta_v_ms: if deep { 3500. } else { 0. },
        latency_delta_s: if deep {
            2. * s.distance_au * AU_M / C_LIGHT_MS
        } else if dual {
            0.154
        } else {
            0.
        },
        cost_factor: if dual { 1. - 0.3765 } else { 1. },
        grid_gw: if ground { gw } else { 0. },
        capacity_gw: if ground { 0. } else { capacity },
        walls: Walls {
            // Radiator is sized to meet upper-bound heat rejection (extra area penalized at 5 kg/m^2).
            thermal: a_sb_high > rad,
            // Rubin count cap (<100k even at V>=7, arXiv:2604.09427v2) or nominal megastructure >=1 MW (span >= 67 arcsec).
            // Test nominal rated_kw (not rounded unit_kw) so non-integer MW targets cannot bypass at 999.5 kW.
            rubin: leo && (n >= 100_000 || rated_kw >= 1000.),
            climate: oxide >= 10.,
            logistics: !ground && (gw > capacity || launches > 365 * 20),
            link: deep && s.gamma_bits_j * gw * 1e9 > dsoc_bps(s.distance_au),
        },
    }
}

pub struct Frontier {
    pub designs: Vec<Design>,
    pub indices: Vec<usize>,
}
/// Complete pairwise filter over all feasible catalogue entries, retaining ties.
pub fn compute_pareto_frontier(
    target_gw: f64,
    model: MassModel,
    s: Scenario,
) -> Result<Frontier, &'static str> {
    if !(1. ..=175.).contains(&target_gw)
        || !s.gamma_bits_j.is_finite()
        || s.gamma_bits_j < 0.
        || !(0.01..=2.7).contains(&s.distance_au)
    {
        return Err("invalid service or link");
    }
    use Regime::*;
    let mut designs = vec![evaluate(target_gw, model, s, TerrestrialAnchor, 0, 0.)];
    for regime in [LeoEquatorial30, Ddsso550, DualLayerMilp, L1Heliocentric] {
        for rated_kw in [100., 175., 250., 800., 1000., 10000., 10400.] {
            let n = (target_gw * 1e6 / rated_kw).ceil() as u64;
            if designs.iter().any(|d| d.regime == regime && d.n_obj == n) {
                continue;
            }
            designs.push(evaluate(target_gw, model, s, regime, n, rated_kw));
        }
    }
    let indices = designs
        .iter()
        .enumerate()
        .filter(|(_, d)| {
            d.walls.passes() && !designs.iter().any(|x| x.walls.passes() && x.dominates(d))
        })
        .map(|(i, _)| i)
        .collect();
    Ok(Frontier { designs, indices })
}

#[cfg(test)]
mod tests {
    use super::*;
    use MassModel::*;
    use Regime::*;
    fn near(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() < tol, "{a} vs {b}");
    }
    #[test]
    fn large_service_has_only_ground_and_ai1_breaks_three_limits() {
        for gw in [100., 175.] {
            for model in [Optimistic, JplLow, JplHigh, Ascend] {
                let f = compute_pareto_frontier(gw, model, Scenario::default()).unwrap();
                assert_eq!(f.indices, [0]);
                assert_eq!(f.designs[0].n_obj, 0);
                let d = &f.designs[2];
                if gw == 175. {
                    assert_eq!(d.n_obj, 1_000_000);
                }
                assert!(d.walls.rubin && d.walls.logistics && d.walls.climate);
            }
        }
    }
    #[test]
    fn catalogue_separates_launch_optical_climate_and_thermal_limits() {
        for model in [Optimistic, JplLow, JplHigh, Ascend] {
            for gw in [1., 10., 34., 100., 175.] {
                let f = compute_pareto_frontier(gw, model, Scenario::default()).unwrap();
                let orbital = &f.designs[1..];
                assert_eq!(orbital.len(), 28);
                // Radiator is sized to cover upper-bound bare requirement (extra area penalized in mass).
                assert!(orbital.iter().all(|d| !d.walls.thermal));
                if gw >= 34. {
                    assert!(orbital
                        .iter()
                        .all(|d| d.capacity_gw < gw && d.walls.logistics));
                }
                if gw >= 100. {
                    assert_eq!(orbital.iter().filter(|d| d.walls.climate).count(), 21);
                    // Count >= 100k or megastructures >= 1 MW trigger Rubin screen.
                    assert!(orbital.iter().filter(|d| d.walls.rubin).count() >= 15);
                }
            }
        }
    }
    #[test]
    fn equal_specific_mass_and_ascend_are_two_distinct_experiments() {
        let s = Scenario {
            slots: Some(Slots {
                d_const: 3.,
                d_slot: 1.,
                d_pert: 1.,
            }),
            ..Scenario::default()
        };
        let pair = |m| {
            (
                evaluate(1., m, s, Ddsso550, 10000, 100.),
                evaluate(1., m, s, Ddsso550, 100, 10000.),
            )
        };
        let (small, large) = pair(JplLow);
        near(large.fragments_10cm / small.fragments_10cm, 31.623, 0.001);
        assert_eq!(large.unit_loss / small.unit_loss, 100.);
        assert_eq!(small.internal_index, 0.);
        assert!(small.debris_index > 0.);
        let (small, large) = pair(Ascend);
        // Includes +0.142 kg/kW double-sided panel radiator excess above JPL 2.50 m^2/kW in LEO.
        near(large.mass_kg / small.mass_kg, 2.790, 0.01);
        assert!(large.fragments_10cm / small.fragments_10cm > 68.);
        assert_eq!(Ascend.kg_kw(10400.), 115.);
    }
    #[test]
    fn nasa_catastrophe_threshold_and_lengths() {
        assert_eq!(fragments(4000., 3.19, 10000., 0.1), None);
        near(fragments(4000., 3.2, 10000., 0.1).unwrap(), 2581., 1.);
        near(
            fragments(400000., 320., 10000., 0.01).unwrap(),
            4186060.,
            1.,
        );
    }
    #[test]
    fn oru_and_composite_multiply() {
        let base = Scenario {
            modular: false,
            cfrp: false,
            ..Scenario::default()
        };
        let a = evaluate(1., Optimistic, base, Ddsso550, 10000, 100.);
        let b = evaluate(1., Optimistic, Scenario::default(), Ddsso550, 10000, 100.);
        near(a.al2o3_gg_year / b.al2o3_gg_year, 5., 1e-12);
        near(a.m_cum_reentry_20yr / b.m_cum_reentry_20yr, 2.5, 1e-12);
        near(b.capacity_gw / a.capacity_gw, 2.5, 1e-12);
        assert_eq!((a.n_oru, b.n_oru), (0, 10000));
    }
    #[test]
    fn fission_keeps_gpu_loop_and_carnot_penalty() {
        let d = evaluate(1., JplLow, Scenario::default(), Ddsso550, 10000, 100.);
        // With ETA_FIN = 0.85, LEO high-leakage bare area (2.557 km^2/GW) exceeds JPL 2.50 km^2/GW,
        // so radiator is sized up to a_sb_high (with 5 kg/m^2 mass penalty) and thermal does not veto.
        assert!(d.a_sb_low < d.a_sb_high && (d.a_rad - d.a_sb_high).abs() < 1e-3 && !d.walls.thermal);
        near(
            d.a_sb_high * (ETA_FIN * 0.90 * SIGMA * 350_f64.powi(4) - 200.),
            1.153e9,
            10.,
        );
        let l1 = evaluate(1., JplLow, Scenario::default(), L1Heliocentric, 10000, 100.);
        assert!(!l1.walls.thermal && l1.latency_delta_s > 9.9);
        for supply in [
            Supply::Solar,
            Supply::Fission { reactor_k: 700. },
            Supply::Fission { reactor_k: 1000. },
        ] {
            assert_eq!(compute_area_m2(1e6, 350., 0.92, 150., supply), Some(2.5e6));
            assert!(compute_area_m2(1e6, 700., 0.92, 150., supply).is_none());
        }
        assert!(compute_area_m2(1e6, 320., 0.90, 200., Supply::Solar).unwrap() > 2.5e6);
        near(pump_area_ratio(350., 450., 1.).unwrap(), 0.4705, 0.001);
        near(pump_area_ratio(350., 450., 0.35).unwrap(), 0.665, 0.001);
    }
    #[test]
    fn slot_boundary_and_optical_cut() {
        let mut slots = Slots {
            d_const: 3.,
            d_slot: 1.,
            d_pert: 1.,
        };
        assert!(slots.certified());
        slots.d_pert += f64::EPSILON;
        let d = evaluate(
            10.,
            JplLow,
            Scenario {
                slots: Some(slots),
                ..Scenario::default()
            },
            LeoEquatorial30,
            100000,
            100.,
        );
        assert!(d.internal_index > 0. && d.walls.rubin && d.capacity_gw < 15.);
        near(75. / ALTITUDE_M * ARCSEC, 28.1, 0.1);
        assert_eq!(MASK_PIXELS * PIXEL_ARCSEC, 100.);
    }
    #[test]
    fn dsoc_inverse_square_and_link_boundary() {
        near(dsoc_bps(0.2044), 267e6, 0.001);
        near(dsoc_bps(0.01), 111.5508e9, 1e6);
        let at_limit = evaluate(
            1.,
            JplLow,
            Scenario {
                gamma_bits_j: dsoc_bps(0.01) / 1e9,
                ..Scenario::default()
            },
            L1Heliocentric,
            100,
            10000.,
        );
        assert!(at_limit.walls.passes());
        let d = evaluate(
            1.,
            JplLow,
            Scenario {
                gamma_bits_j: 114.,
                ..Scenario::default()
            },
            L1Heliocentric,
            100,
            10000.,
        );
        assert!(d.walls.link && !d.walls.rubin);
        assert_eq!(d.al2o3_gg_year + d.debris_index, 0.);
    }
    #[test]
    fn fixed_service_and_frontier_witnesses() {
        for gw in [1., 10.] {
            let f = compute_pareto_frontier(gw, Ascend, Scenario::default()).unwrap();
            if gw == 1. {
                assert!(f.indices.len() > 1);
            } else {
                // At 10 GW under ASCEND (40-115 kg/kW), LEO exceeds 10 Gg/yr alumina and L1 exceeds 4.77x tanker cap.
                assert_eq!(f.indices, [0]);
            }
            for (i, d) in f.designs.iter().enumerate() {
                near(d.unit_kw * d.n_obj as f64 / 1e6 + d.grid_gw, gw, 1e-10);
                assert_eq!(d.n_acc, f.designs[0].n_acc);
                let witness = f.indices.iter().any(|&j| f.designs[j].dominates(d));
                assert_eq!(f.indices.contains(&i), d.walls.passes() && !witness);
            }
        }
        assert!(compute_pareto_frontier(f64::NAN, JplLow, Scenario::default()).is_err());
    }
    #[test]
    fn non_integer_mw_cannot_bypass_optical_screen() {
        // Previously 1.0005 GW rounded 1 MW units to 999.5 kW < 1000 kW and bypassed Rubin.
        let f = compute_pareto_frontier(1.0005, Optimistic, Scenario::default()).unwrap();
        let orbital_pass = f.designs[1..].iter().filter(|d| d.walls.passes()).count();
        assert_eq!(orbital_pass, 19);
    }
    #[test]
    fn headline_ceilings_and_equality_boundaries() {
        let base = Scenario {
            modular: false,
            cfrp: false,
            ..Scenario::default()
        };
        let d_base = evaluate(1., Optimistic, base, Ddsso550, 5715, 175.);
        let d_full = evaluate(1., Optimistic, Scenario::default(), Ddsso550, 5715, 175.);
        let d_jpl34 = evaluate(1., JplLow, Scenario::default(), Ddsso550, 5715, 175.);
        let d_jpl59 = evaluate(1., JplHigh, Scenario::default(), Ddsso550, 5715, 175.);
        let d_asc = evaluate(1., Ascend, Scenario::default(), Ddsso550, 5715, 175.);
        // Alumina ceilings (10 Gg/yr / al2o3_gg_year at 1 GW)
        near(10. / d_base.al2o3_gg_year, 2.144, 0.01);
        near(10. / d_full.al2o3_gg_year, 10.719, 0.01);
        near(10. / d_jpl34.al2o3_gg_year, 7.176, 0.01);
        near(10. / d_jpl59.al2o3_gg_year, 4.143, 0.01);
        near(10. / d_asc.al2o3_gg_year, 6.104, 0.01);
        // L1 launch capacity (with and without ORU)
        let l1_oru = evaluate(1., Optimistic, Scenario::default(), L1Heliocentric, 5715, 175.);
        let l1_no_oru = evaluate(1., Optimistic, base, L1Heliocentric, 5715, 175.);
        near(l1_oru.capacity_gw, 4.137, 0.01);
        near(l1_no_oru.capacity_gw, 1.655, 0.01);
        // Exact equality boundary: n == 100_000 triggers rubin wall
        let eq_rubin = evaluate(10., Optimistic, Scenario::default(), Ddsso550, 100_000, 100.);
        assert!(eq_rubin.walls.rubin);
    }
}
