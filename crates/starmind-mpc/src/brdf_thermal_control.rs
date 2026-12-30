//! Direct reflection from a single sun-tracking facet. Conditional photometry,
//! not a fitted AI1 material model. See v2-report.md for the source anchors.
use crate::pareto_n_star::{twilight_deg, AI1_PV, ALTITUDE_M, ARCSEC, ETA_FIN, PIXEL_ARCSEC, SIGMA};
use crate::physics::EARTH_RADIUS_M;
use std::f64::consts::PI;

pub const LIMIT: f64 = 0.30;
const VISOR: f64 = 6.84;
/// Approximate projected bus + solar-array area [m^2] of a Starlink v1.0/1.5 VisorSat (Mallama 2021).
const VISORSAT_AREA_M2: f64 = 28.0;
const COLD: f64 = 320.;
const LEAK: f64 = 0.0045;

#[derive(Clone, Copy, Debug)]
pub struct Optics {
    pub diffuse_fraction: f64,
    pub diffuse_albedo: f64,
    pub fresnel: f64,
    pub exponent: f64,
    /// Assumed sun-normal apparent magnitude at 1000 km (normal incidence, phase = 0 deg).
    pub reference_mag: f64,
}
impl Optics {
    /// Area-scaled VisorSat diffuse floor: scales Mallama (2021) V = 6.84 from ~28 m^2 VisorSat to 840 m^2 AI1 facet.
    pub fn visor_limit() -> Self {
        Self {
            diffuse_fraction: 1.,
            diffuse_albedo: 1.,
            fresnel: 0.,
            exponent: 0.,
            reference_mag: VISOR - 2.5 * (AI1_PV / VISORSAT_AREA_M2).log10(),
        }
    }
    /// Two ideal component limits. Match a hypothetical normal-incidence
    /// peak/mean contrast scaled consistently to the 840 m^2 facet area.
    pub fn film_limit() -> Self {
        let d = 1. - 0.975;
        let contrast = 10_f64.powf((VISOR - (-1.7)) / 2.5);
        let diffuse = Self::visor_limit().brdf(1., 1., 1., 1.);
        Self {
            diffuse_fraction: d,
            fresnel: 1.,
            exponent: 8. * PI * diffuse * (contrast - d) / (1. - d) - 1.,
            ..Self::visor_limit()
        }
    }
    pub fn panel_limit() -> Self {
        // DTC bright-end stress case, scaling equal surface brightness by area.
        Self {
            reference_mag: 1. - 2.5 * (AI1_PV / 125.).log10(),
            ..Self::visor_limit()
        }
    }
    fn valid(self) -> bool {
        [self.diffuse_fraction, self.diffuse_albedo, self.fresnel]
            .iter()
            .all(|v| (0. ..=1.).contains(v))
            && self.exponent.is_finite()
            && self.exponent >= 0.
            && self.reference_mag.is_finite()
    }
    /// Isotropic Ashikhmin–Shirley. Independent diffuse and glossy patches.
    /// i,o,h are normal cosines. k = light dot half-vector.
    pub fn brdf(self, i: f64, o: f64, h: f64, k: f64) -> f64 {
        if i <= 0. || o <= 0. || k <= 0. {
            return 0.;
        }
        let scatter = |x: f64| 1. - (1. - x / 2.).powi(5);
        let rd = 28. / (23. * PI) * self.diffuse_albedo * scatter(i) * scatter(o);
        let fresnel = self.fresnel + (1. - self.fresnel) * (1. - k).powi(5);
        let rs = (self.exponent + 1.) * h.clamp(0., 1.).powf(self.exponent) * fresnel
            / (8. * PI * k * i.max(o));
        self.diffuse_fraction * rd + (1. - self.diffuse_fraction) * rs
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Geometry {
    pub range_m: f64,
    pub phase_deg: f64,
    pub nadir_sun_deg: f64,
    pub sunlit: bool,
}
/// Coplanar, anti-solar azimuth. Solar depression is measured at the observer.
/// Finite Earth, parallel solar rays. Elevation = phase + depression on this branch.
pub fn geometry(elevation: f64, depression: f64) -> Option<Geometry> {
    if !(0. ..=90.).contains(&elevation)
        || !(0. ..=twilight_deg()).contains(&depression)
        || elevation < depression
    {
        return None;
    }
    let r = EARTH_RADIUS_M + ALTITUDE_M;
    let e = elevation.to_radians();
    let beta = (EARTH_RADIUS_M / r * e.cos()).asin();
    let phase_deg = elevation - depression;
    let nadir_sun_deg = beta.to_degrees() + phase_deg;
    Some(Geometry {
        range_m: r * beta.cos() - EARTH_RADIUS_M * e.sin(),
        phase_deg,
        nadir_sun_deg,
        sunlit: nadir_sun_deg > 90. - twilight_deg(),
    })
}

/// Projected solid angle / pi for a uniform Earth disk. Integrate azimuth
/// analytically over the visible part of each annulus and use midpoint rings in cos(angle).
fn earth_view(cos_nadir: f64) -> f64 {
    let c = cos_nadir.clamp(-1., 1.);
    let s = (1. - c * c).sqrt();
    let radius = EARTH_RADIUS_M / (EARTH_RADIUS_M + ALTITUDE_M);
    if s <= (1. - radius * radius).sqrt() {
        return c.max(0.) * radius * radius;
    }
    const RINGS: usize = 64;
    let du = (1. - (1. - radius * radius).sqrt()) / RINGS as f64;
    let mut total = 0.;
    for j in 0..RINGS {
        let u = 1. - (j as f64 + 0.5) * du;
        let a = c * u;
        let b = s * (1. - u * u).sqrt();
        let angle = (-a / b).clamp(-1., 1.).acos();
        total += 2. * (a * angle + b * angle.sin());
    }
    total * du / PI
}
fn environment(view: f64) -> f64 {
    // Scale combined LEO IR/albedo linearly with projected Earth disk view (0 facing deep space).
    let r2 = (EARTH_RADIUS_M / (EARTH_RADIUS_M + ALTITUDE_M)).powi(2);
    200. * (view / r2).clamp(0., 1.)
}
fn thermal(q0: f64, q: f64, pv_loss: f64) -> (f64, f64) {
    // Include fin/view efficiency ETA_FIN = 0.85 consistently with pareto_n_star and ai1_leakage_cbf.
    let emission = |t: f64| ETA_FIN * 0.92 * SIGMA * (t.powi(4) - 2.725_f64.powi(4));
    // Energy conservation: dissipated IT heat scales with harvested PV power (1 - pv_loss).
    let heat = (emission(COLD) - q0).max(0.) * (1. - pv_loss).clamp(0., 1.);
    if heat <= 0. && q <= 0. {
        return (2.725, 0.);
    }
    // Fixed area: solve the steady balance including leakage above COLD.
    let mut t = COLD;
    for _ in 0..16 {
        let leak_factor = 1. + LEAK * (t - COLD).max(0.);
        let excess = emission(t) - q - heat * leak_factor;
        let d_leak = if t > COLD { heat * LEAK } else { 0. };
        t -= excess / (4. * ETA_FIN * 0.92 * SIGMA * t.powi(3) - d_leak);
        t = t.max(2.725);
    }
    let denom = emission(COLD) - q;
    let extra_mass = if denom > 0. {
        (heat / denom - 1.).max(0.)
    } else {
        0.
    };
    (t, extra_mass)
}

#[derive(Debug, Clone)]
pub struct Attitude {
    pub theta_deg: f64,
    pub phi_deg: f64,
    pub pv_loss: f64,
    pub net_loss: f64,
    pub extra_mass: f64,
    pub temp_k: f64,
    pub earth_view: f64,
    pub relative_flux: f64,
    pub pixel_flux: f64,
    /// None means no direct light from this facet (infinite suppression).
    pub delta_mag: Option<f64>,
    pub v: Option<f64>,
}
impl Attitude {
    pub fn wins(&self) -> bool {
        self.v.is_none_or(|v| v > 7.)
    }
    fn dominates(&self, b: &Self) -> bool {
        self.relative_flux <= b.relative_flux
            && self.net_loss <= b.net_loss
            && self.extra_mass <= b.extra_mass
            && (self.relative_flux < b.relative_flux
                || self.net_loss < b.net_loss
                || self.extra_mass < b.extra_mass)
    }
}
pub struct Curve {
    pub geometry: Geometry,
    pub points: Vec<Attitude>,
    pub dead_zone: Option<bool>,
    pub min_net_loss: Option<f64>,
    pub evaluated: usize,
}

/// Exact 3-objective skyline over the declared command set. Independent 30%
/// screen scans all commands, even when the display budget is more restrictive.
pub fn optimize(
    optics: Optics,
    elevation: f64,
    depression: f64,
    pv_budget: f64,
) -> Result<Curve, &'static str> {
    if !optics.valid() || !(0. ..=1.).contains(&pv_budget) {
        return Err("invalid optical inputs");
    }
    let g = geometry(elevation, depression).ok_or("invalid twilight geometry")?;
    let mut curve = Curve {
        geometry: g,
        points: vec![],
        dead_zone: None,
        min_net_loss: None,
        evaluated: 0,
    };
    if !g.sunlit {
        return Ok(curve);
    }
    let phase = g.phase_deg.to_radians();
    let sun = g.nadir_sun_deg.to_radians();
    let k = (phase / 2.).cos();
    // Anchor reference_mag to normal-incidence Lambertian BRDF so specular peaks do not jump with phase.
    let base = Optics::visor_limit().brdf(1., 1., 1., 1.);
    if base <= 0. || !base.is_finite() {
        return Err("no reference flux");
    }
    let m0 = optics.reference_mag + 5. * (g.range_m / 1e6).log10();
    let q0 = environment(earth_view(-sun.cos()));
    let mut reachable = false;
    // 1 degree tilt plus exact 30% boundary, 5 degree roll. Reflected
    // rolls have identical observables by coplanar symmetry.
    let mut tilts: Vec<_> = (0..=90).map(|t| (t as f64).to_radians()).collect();
    tilts.push((1. - LIMIT).acos());
    let budget_edge = (1. - pv_budget).acos();
    let extra_edge = !tilts
        .iter()
        .any(|a| (*a - budget_edge).abs() <= f64::EPSILON);
    if extra_edge {
        tilts.push(budget_edge);
    }
    for theta in tilts {
        let (st, ct) = theta.sin_cos();
        let pv = if theta == (1. - LIMIT).acos() {
            LIMIT
        } else if theta == budget_edge {
            pv_budget
        } else {
            1. - ct
        };
        for phi in (0..=180).step_by(5) {
            if theta == 0. && phi != 0 {
                continue;
            }
            let x = st * (phi as f64).to_radians().cos();
            let dot = |a: f64| ct * a.cos() + x * a.sin();
            let out = dot(phase).max(0.);
            let view = earth_view(-dot(sun));
            let (temp_k, extra_mass) = thermal(q0, environment(view), pv);
            curve.evaluated += 1;
            if temp_k > 350. {
                continue;
            }
            let net_loss = pv + LEAK * (temp_k - COLD).max(0.);
            let flux = if theta >= PI / 2. || out <= f64::EPSILON {
                0.
            } else {
                ct * out * optics.brdf(ct, out, dot(phase / 2.), k) / base
            };
            if !flux.is_finite() {
                return Err("non-finite flux");
            }
            let delta_mag = (flux > 0.).then(|| -2.5 * flux.log10());
            // Trail dilution is governed by cross-track angular width, not full 2D projected area.
            let span_m = (AI1_PV * out).sqrt();
            let width_px = (span_m * ARCSEC / g.range_m / PIXEL_ARCSEC).max(1.);
            let point = Attitude {
                theta_deg: theta.to_degrees(),
                phi_deg: phi as f64,
                pv_loss: pv,
                net_loss,
                extra_mass,
                temp_k,
                earth_view: view,
                relative_flux: flux,
                pixel_flux: flux / width_px,
                delta_mag,
                v: delta_mag.map(|gain| m0 + gain),
            };
            if point.wins() && !(extra_edge && theta == budget_edge) {
                reachable |= net_loss <= LIMIT && pv <= LIMIT;
                curve.min_net_loss =
                    Some(curve.min_net_loss.unwrap_or(f64::INFINITY).min(net_loss));
            }
            if pv > pv_budget + f64::EPSILON {
                continue;
            }
            if curve.points.iter().any(|a| {
                a.dominates(&point)
                    || (a.relative_flux, a.net_loss, a.extra_mass) == (flux, net_loss, extra_mass)
            }) {
                continue;
            }
            curve.points.retain(|a| !point.dominates(a));
            curve.points.push(point);
        }
    }
    curve.dead_zone = Some(!reachable);
    curve
        .points
        .sort_by(|a, b| a.net_loss.total_cmp(&b.net_loss));
    Ok(curve)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn horizon_shadow_and_zenith_range() {
        assert!(!geometry(10., 10.).unwrap().sunlit);
        assert!(optimize(Optics::visor_limit(), 10., 10., LIMIT)
            .unwrap()
            .dead_zone
            .is_none());
        assert!((geometry(90., 6.).unwrap().range_m - ALTITUDE_M).abs() < 1e-6);
        assert!(geometry(5., 6.).is_none());
    }
    #[test]
    fn reciprocal_brdf_with_specular_peak() {
        let film = Optics::film_limit();
        let k = 0.9;
        let f = film.brdf(0.7, 0.8, k, k);
        assert_eq!(f, film.brdf(0.8, 0.7, k, k));
        assert!(film.brdf(k, k, 1., k) > 1000. * f);
        assert_eq!(film.brdf(0., 1., 1., 1.), 0.);
    }
    #[test]
    fn disk_view_and_heat_balance() {
        let r = EARTH_RADIUS_M / (EARTH_RADIUS_M + ALTITUDE_M);
        assert_eq!(earth_view(1.), r * r);
        assert_eq!(earth_view(-1.), 0.);
        assert!((earth_view(0.5) - earth_view(-0.5) - 0.5 * r * r).abs() < 1e-10);
        assert_eq!(environment(0.), 0.);
        assert!((environment(r * r) - 200.).abs() < 1e-10);
        let (t, m) = thermal(150., 200., 0.);
        assert!(m > 0. && t > COLD && t < 350.);
        let flux = |v: f64| ETA_FIN * 0.92 * SIGMA * (v.powi(4) - 2.725_f64.powi(4));
        assert!((flux(t) - 200. - (flux(COLD) - 150.) * (1. + LEAK * (t - COLD))).abs() < 1e-9);
        // Tilting away from Sun reduces harvested PV power and lowers equilibrium temperature.
        let (t_tilted, m_tilted) = thermal(150., 200., 0.30);
        assert!(t_tilted < COLD && m_tilted == 0.);
    }
    #[test]
    fn film_glint_has_no_phase_normalization_jump() {
        let film = Optics::film_limit();
        let base = Optics::visor_limit().brdf(1., 1., 1., 1.);
        let g = geometry(30., 6.).unwrap();
        let phase = g.phase_deg.to_radians();
        let k = (phase / 2.).cos();
        // Exact specular glint geometry: theta = phase/2, phi = 0 => i = o = k, h = 1.
        let flux = k * k * film.brdf(k, k, 1., k) / base;
        let m0 = film.reference_mag + 5. * (g.range_m / 1e6).log10();
        let v_glint = m0 - 2.5 * flux.log10();
        // Area-scaled (840/28 m^2 -> -3.69 mag) normal-incidence specular glint: V_glint ~= -5.41.
        assert!(v_glint > -5.7 && v_glint < -5.1, "unexpected glint V={v_glint}");
    }
    #[test]
    fn dead_zone_independent_of_requested_budget() {
        let dark = optimize(Optics::panel_limit(), 30., 6., 0.).unwrap();
        assert_eq!(dark.dead_zone, Some(true));
        assert!(dark.min_net_loss.unwrap() > LIMIT);
        assert_eq!(dark.points.len(), 1);
        assert!(dark.points[0].relative_flux > 0. && dark.points[0].relative_flux <= 1.);
        let visor = optimize(Optics::visor_limit(), 30., 6., 0.).unwrap();
        assert!(visor.min_net_loss.unwrap() < dark.min_net_loss.unwrap());
    }
    #[test]
    fn constrained_front_has_no_dominated_pair() {
        let c = optimize(Optics::film_limit(), 45., 6., LIMIT).unwrap();
        assert!(c.points.len() > 1);
        for a in &c.points {
            assert!(a.pv_loss <= LIMIT + f64::EPSILON && a.temp_k <= 350.);
            assert!(a.pixel_flux <= a.relative_flux);
            assert!(!c.points.iter().any(|b| b.dominates(a)));
        }
    }
    #[test]
    fn continuous_budget_cannot_change_grid_diagnostic() {
        let first = optimize(Optics::panel_limit(), 45., 6., 0.38).unwrap();
        let other = optimize(Optics::panel_limit(), 45., 6., LIMIT).unwrap();
        assert_eq!(first.min_net_loss, other.min_net_loss);
        assert_eq!(first.dead_zone, other.dead_zone);
        assert_eq!(other.evaluated, 1 + 91 * 37);
    }
    #[test]
    fn reject_invalid_inputs() {
        assert!(optimize(Optics::visor_limit(), 30., 6., f64::NAN).is_err());
        assert!(optimize(
            Optics {
                diffuse_fraction: 2.,
                ..Optics::visor_limit()
            },
            30.,
            6.,
            LIMIT
        )
        .is_err());
    }
}
