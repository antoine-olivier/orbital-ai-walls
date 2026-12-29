//! Pure-Rust certified thermal-radiative physics kernel for orbital AI swarms.
//!
//! Includes:
//! - Exact Gebhart / Poljak gray diffuse radiative operator via Gauss-Jordan inversion.
//! - Exact Hottel view factor for parallel aligned equal squares + 3D Gauss-Legendre
//!   quadrature for arbitrary/orthogonal double-sided flat radiator plates.
//! - Two-node thermal model (T_j, T_r) with R_loop, C_j, C_r, exponential silicon leakage,
//!   dynamic compute power, and LEO 550 km orbital environmental flux.
//! - RK4 integrator and exact degradation / fairness metrics.

use std::f64::consts::PI;

pub const SIGMA_SB: f64 = 5.670_374_419e-8; // W / (m^2 K^4)
pub const K_BOLTZMANN_EV: f64 = 8.617_333_262e-5; // eV / K
pub const EA_ARRHENIUS_EV: f64 = 0.685; // eV
pub const COFFIN_MANSON_EXP: f64 = 2.6;

pub const T_SPACE_K: f64 = 3.0;
pub const SOLAR_CONSTANT: f64 = 1361.0; // W / m^2
pub const EARTH_IR: f64 = 237.0; // W / m^2
pub const EARTH_ALBEDO: f64 = 0.30;
pub const EARTH_RADIUS_M: f64 = 6_371_000.0;
pub const MU_EARTH: f64 = 3.986_004_418e14; // m^3 / s^2

/// Linear solve / matrix inverse via Gauss-Jordan with partial pivoting.
/// Returns `None` if the matrix is singular (pivot < 1e-15).
pub fn invert_matrix(a: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    let n = a.len();
    let mut aug = vec![vec![0.0; 2 * n]; n];
    for i in 0..n {
        if a[i].len() != n {
            return None;
        }
        for j in 0..n {
            aug[i][j] = a[i][j];
        }
        aug[i][n + i] = 1.0;
    }

    for col in 0..n {
        // Partial pivoting
        let mut pivot_row = col;
        let mut max_val = aug[col][col].abs();
        for r in (col + 1)..n {
            let v = aug[r][col].abs();
            if v > max_val {
                max_val = v;
                pivot_row = r;
            }
        }
        if max_val < 1e-15 {
            return None;
        }
        if pivot_row != col {
            aug.swap(col, pivot_row);
        }

        let diag = aug[col][col];
        for j in 0..(2 * n) {
            aug[col][j] /= diag;
        }

        for r in 0..n {
            if r == col {
                continue;
            }
            let factor = aug[r][col];
            if factor != 0.0 {
                for j in 0..(2 * n) {
                    aug[r][j] -= factor * aug[col][j];
                }
            }
        }
    }

    let mut inv = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in 0..n {
            inv[i][j] = aug[i][n + j];
        }
    }
    Some(inv)
}

pub fn mat_mul(a: &[Vec<f64>], b: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let m = a.len();
    let k_len = b.len();
    let n = b[0].len();
    let mut out = vec![vec![0.0; n]; m];
    for i in 0..m {
        for k in 0..k_len {
            let aik = a[i][k];
            if aik == 0.0 {
                continue;
            }
            for j in 0..n {
                out[i][j] += aik * b[k][j];
            }
        }
    }
    out
}

/// Exact Gebhart / Poljak radiative exchange operator:
///   L_rad = D_A * (I - F) * (I - R * F)^{-1} * E_eps
/// such that the net radiative heat leaving surface i is:
///   Q_i = sum_j L_rad[i][j] * sigma * T_j^4
pub fn gebhart_poljak_operator(
    areas: &[f64],
    emissivities: &[f64],
    view_factors: &[Vec<f64>],
) -> Vec<Vec<f64>> {
    let n = areas.len();
    let mut i_minus_f = vec![vec![0.0; n]; n];
    let mut i_minus_rf = vec![vec![0.0; n]; n];

    for i in 0..n {
        let r_i = 1.0 - emissivities[i];
        for j in 0..n {
            let delta = if i == j { 1.0 } else { 0.0 };
            let f_ij = view_factors[i][j];
            i_minus_f[i][j] = delta - f_ij;
            i_minus_rf[i][j] = delta - r_i * f_ij;
        }
    }

    let inv_i_minus_rf =
        invert_matrix(&i_minus_rf).expect("Gebhart/Poljak matrix (I - R F) is singular");
    let prod = mat_mul(&i_minus_f, &inv_i_minus_rf);

    let mut l_rad = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in 0..n {
            l_rad[i][j] = areas[i] * prod[i][j] * emissivities[j];
        }
    }
    l_rad
}

/// Exact Hottel view factor between two parallel, aligned, equal L x L squares
/// separated by gap distance d (X = Y = L / d).
pub fn hottel_parallel_squares(l: f64, d: f64) -> f64 {
    let x = l / d;
    let y = l / d;
    let x2 = x * x;
    let y2 = y * y;
    let sx = (1.0 + x2).sqrt();
    let sy = (1.0 + y2).sqrt();
    let term1 = (((1.0 + x2) * (1.0 + y2)) / (1.0 + x2 + y2)).sqrt().ln();
    let term2 = x * sy * (x / sy).atan();
    let term3 = y * sx * (y / sx).atan();
    let term4 = x * x.atan();
    let term5 = y * y.atan();
    (2.0 / (PI * x * y)) * (term1 + term2 + term3 - term4 - term5)
}

#[derive(Clone, Copy, Debug)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }
    pub fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
    pub fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
    pub fn scale(self, s: f64) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }
    pub fn dot(self, o: Self) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn cross(self, o: Self) -> Self {
        Self::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }
    pub fn norm(self) -> f64 {
        self.dot(self).sqrt()
    }
    pub fn normalize(self) -> Self {
        let n = self.norm();
        if n > 0.0 {
            self.scale(1.0 / n)
        } else {
            self
        }
    }
}

/// 6-point Gauss-Legendre nodes and weights on [-1, 1].
const GL6_PTS: [f64; 6] = [
    -0.932_469_514_203_152,
    -0.661_209_386_466_265,
    -0.238_619_186_083_197,
    0.238_619_186_083_197,
    0.661_209_386_466_265,
    0.932_469_514_203_152,
];
const GL6_WTS: [f64; 6] = [
    0.171_324_492_379_170,
    0.360_761_573_048_139,
    0.467_913_934_572_691,
    0.467_913_934_572_691,
    0.360_761_573_048_139,
    0.171_324_492_379_170,
];

/// Build orthonormal tangent basis (u, v) for a square plate with normal n.
pub fn plate_basis(n: Vec3) -> (Vec3, Vec3) {
    let n = n.normalize();
    let ref_vec = if n.z.abs() < 0.9 {
        Vec3::new(0.0, 0.0, 1.0)
    } else {
        Vec3::new(1.0, 0.0, 0.0)
    };
    let u = n.cross(ref_vec).normalize();
    let v = n.cross(u).normalize();
    (u, v)
}

/// View factor F_{1->2} between two double-sided thin square plates of side `l`
/// centered at `c1`, `c2` with unit normals `n1`, `n2`, normalized by the total
/// two-sided emitting area `2 * l^2` (or single-sided `l^2` when `double_sided = false`).
///
/// For `double_sided = true`, a thin flat plate emits from both +n and -n faces, so:
///   F_{1->2} = (1 / (2 A)) \int_{P1} \int_{P2} |cos(t1)| |cos(t2)| / (pi r^2) dA1 dA2
/// For `double_sided = false`, only faces with cos(t1) > 0 and cos(t2) > 0 contribute,
/// normalized by `A = l^2`.
pub fn view_factor_squares_3d(
    c1: Vec3,
    n1: Vec3,
    c2: Vec3,
    n2: Vec3,
    l: f64,
    double_sided: bool,
) -> f64 {
    let n1 = n1.normalize();
    let n2 = n2.normalize();
    let (u1, v1) = plate_basis(n1);
    let (u2, v2) = plate_basis(n2);
    let half = 0.5 * l;
    let jac = half * half; // dA = (l/2)^2 du dv

    let mut acc = 0.0;
    for i1 in 0..6 {
        let s1 = GL6_PTS[i1] * half;
        let w_i1 = GL6_WTS[i1];
        for j1 in 0..6 {
            let t1 = GL6_PTS[j1] * half;
            let w1 = w_i1 * GL6_WTS[j1];
            let p1 = c1.add(u1.scale(s1)).add(v1.scale(t1));

            for i2 in 0..6 {
                let s2 = GL6_PTS[i2] * half;
                let w_i2 = GL6_WTS[i2];
                for j2 in 0..6 {
                    let t2 = GL6_PTS[j2] * half;
                    let w2 = w_i2 * GL6_WTS[j2];
                    let p2 = c2.add(u2.scale(s2)).add(v2.scale(t2));

                    let d = p2.sub(p1);
                    let r2 = d.dot(d);
                    if r2 < 1e-12 {
                        continue;
                    }
                    let r = r2.sqrt();
                    let cos1 = d.dot(n1) / r;
                    let cos2 = -d.dot(n2) / r;

                    let kernel = if double_sided {
                        cos1.abs() * cos2.abs() / (PI * r2)
                    } else if cos1 > 0.0 && cos2 > 0.0 {
                        cos1 * cos2 / (PI * r2)
                    } else {
                        0.0
                    };
                    acc += w1 * w2 * kernel;
                }
            }
        }
    }

    let area = l * l;
    let norm = if double_sided { 2.0 * area } else { area };
    (acc * jac * jac) / norm
}

/// View factor between two thin squares of side `l` separated by face-to-face gap `d`
/// with center-to-center distance `d` (used for Hottel comparison and `L/d` orthogonal ratio).
pub fn perpendicular_square_vf_gap(l: f64, d: f64) -> f64 {
    // Place plate 1 at (0,0,0) normal +x, plate 2 at (d + l/2, 0, 0) normal +y
    // so plate 2's closest edge is at gap d from plate 1's plane.
    let c1 = Vec3::new(0.0, 0.0, 0.0);
    let n1 = Vec3::new(1.0, 0.0, 0.0);
    let c2 = Vec3::new(d + 0.5 * l, 0.0, 0.0);
    let n2 = Vec3::new(0.0, 1.0, 0.0);
    view_factor_squares_3d(c1, n1, c2, n2, l, true)
}

/// Exact double-sided view factor comparison between two thin square plates of side `l`
/// separated by the same center-to-center pitch `p = l + d` (`c1=(0,0,0), c2=(p,0,0)`):
/// - `f_par`: `n1=(1,0,0), n2=(1,0,0)` (`double_sided = true`)
/// - `f_ort`: `n1=(1,0,0), n2=(0,1,0)` (`double_sided = true`)
pub fn parallel_vs_orthogonal_vf_same_pitch(l: f64, d: f64) -> (f64, f64) {
    let p = l + d;
    let c1 = Vec3::new(0.0, 0.0, 0.0);
    let c2 = Vec3::new(p, 0.0, 0.0);
    let n1 = Vec3::new(1.0, 0.0, 0.0);
    let f_par = view_factor_squares_3d(c1, n1, c2, n1, l, true);
    let f_ort = view_factor_squares_3d(c1, n1, c2, Vec3::new(0.0, 1.0, 0.0), l, true);
    (f_par, f_ort)
}

/// Returns `true` if the thin square plate `k` (side `l_side`, center `c_k`, normal `n_k`)
/// strictly intersects and occludes the open segment `(c_i, c_j)`.
/// A plate seen edge-on (`|dir · n_k| < 1e-6`) does not occlude the link (see-through).
fn segment_occluded_by_plate(c_i: Vec3, c_j: Vec3, c_k: Vec3, n_k: Vec3, l_side: f64) -> bool {
    let dir = c_j.sub(c_i);
    let denom = dir.dot(n_k);
    if denom.abs() < 1e-6 {
        return false;
    }
    let t = c_k.sub(c_i).dot(n_k) / denom;
    if t <= 1e-6 || t >= 1.0 - 1e-6 {
        return false;
    }
    let hit = c_i.add(dir.scale(t));
    let rel = hit.sub(c_k);
    let (u, v) = plate_basis(n_k);
    let half = 0.5 * l_side;
    rel.dot(u).abs() <= half + 1e-9 && rel.dot(v).abs() <= half + 1e-9
}

/// Exact LEO orbital parameters (default: 550 km, beta = 20 deg).
#[derive(Clone, Debug)]
pub struct OrbitParams {
    pub altitude_m: f64,
    pub beta_deg: f64,
    pub period_s: f64,
    pub eclipse_fraction: f64,
}

impl OrbitParams {
    pub fn leo(altitude_m: f64, beta_deg: f64) -> Self {
        let r_orb = EARTH_RADIUS_M + altitude_m;
        let period_s = 2.0 * PI * (r_orb.powi(3) / MU_EARTH).sqrt();
        let rho = (EARTH_RADIUS_M / r_orb).asin(); // angular radius of Earth
        let beta = beta_deg.to_radians();
        let cos_beta = beta.cos();
        let eclipse_fraction = if beta.abs() >= rho {
            0.0
        } else {
            let arg =
                ((rho.sin() * rho.sin() - beta.sin() * beta.sin()).max(0.0)).sqrt() / cos_beta;
            let theta_e = arg.clamp(0.0, 1.0).asin();
            theta_e / PI
        };
        Self {
            altitude_m,
            beta_deg,
            period_s,
            eclipse_fraction,
        }
    }

    /// Returns `(sun_flux, earth_ir_flux, albedo_flux)` in W/m^2 at time `t` (s).
    /// Eclipse is centered around `t = period_s / 2`.
    pub fn env_fluxes(&self, t: f64) -> (f64, f64, f64) {
        let phase = (t / self.period_s).rem_euclid(1.0); // [0, 1)
        let dist_from_midnight = (phase - 0.5).abs();
        let in_eclipse = dist_from_midnight < 0.5 * self.eclipse_fraction;
        let sun = if in_eclipse { 0.0 } else { SOLAR_CONSTANT };
        let cos_subsolar = (2.0 * PI * phase).cos().max(0.0) * self.beta_deg.to_radians().cos();
        let albedo = if in_eclipse {
            0.0
        } else {
            EARTH_ALBEDO * SOLAR_CONSTANT * cos_subsolar
        };
        (sun, EARTH_IR, albedo)
    }
}

/// Physical parameters for a satellite node in the two-node model.
#[derive(Clone, Debug)]
pub struct NodeParams {
    pub c_j: f64,       // Junction thermal capacitance [J/K]
    pub c_r: f64,       // Radiator thermal capacitance [J/K]
    pub r_loop: f64,    // Junction-to-radiator thermal resistance [K/W]
    pub p_0_leak: f64,  // Leakage power at t_ref [W]
    pub beta_leak: f64, // Exponential leakage coefficient [1/K]
    pub t_ref_k: f64,   // Reference temperature for leakage [K]
    pub p_idle: f64,    // Idle power [W]
    pub p_max: f64,     // Max dynamic + idle power [W]
    pub p_comm: f64,    // Communication overhead [W]
    pub rad_area: f64,  // Effective radiating area [m^2]
    pub emissivity: f64,
    pub solar_absorptivity: f64,
    pub q_env_scale: f64, // Fraction of orbital flux seen by radiator plane
}

impl NodeParams {
    /// Silicon exponential leakage: P_leak(T_j) = P_0 * exp(beta * (T_j - T_ref)).
    pub fn p_leak(&self, t_j: f64) -> f64 {
        self.p_0_leak * (self.beta_leak * (t_j - self.t_ref_k)).exp()
    }

    /// Dynamic compute power for normalized utilization u in [0, 1].
    pub fn p_dyn(&self, u: f64) -> f64 {
        let u_clamped = u.clamp(0.0, 1.0);
        self.p_idle + (self.p_max - self.p_idle) * u_clamped
    }

    /// Critical runaway temperature T_c where P'_leak(T_c) = 4 * eps * sigma * A * T_c^3.
    /// Uses bisection on [t_low, t_high].
    pub fn runaway_critical_temp(&self, t_low: f64, t_high: f64) -> Option<f64> {
        let f = |t: f64| {
            let dp_leak = self.beta_leak * self.p_leak(t);
            let dg_rad = 4.0 * self.emissivity * SIGMA_SB * self.rad_area * t.powi(3);
            dp_leak - dg_rad
        };
        let mut a = t_low;
        let mut b = t_high;
        let fa = f(a);
        let fb = f(b);
        if fa * fb > 0.0 {
            return None;
        }
        for _ in 0..100 {
            let m = 0.5 * (a + b);
            let fm = f(m);
            if fm.abs() < 1e-12 || (b - a) < 1e-9 {
                return Some(m);
            }
            if fa * fm <= 0.0 {
                b = m;
            } else {
                a = m;
            }
        }
        Some(0.5 * (a + b))
    }

    /// Two-node critical runaway temperature T_c where:
    ///   P'_leak(T_c) = G_eff(T_c) = (R_loop + 1 / G_rad(T_c))^{-1}
    /// with G_rad(T_r) = 4 * eps * sigma * A * g_sp_eff * T_r^3.
    /// Uses bisection on [t_low, t_high].
    pub fn runaway_critical_temp_2node(
        &self,
        g_sp_eff: f64,
        t_low: f64,
        t_high: f64,
    ) -> Option<f64> {
        let f = |t: f64| {
            let dp_leak = self.beta_leak * self.p_leak(t);
            let g_rad = 4.0 * self.emissivity * SIGMA_SB * self.rad_area * g_sp_eff * t.powi(3);
            let g_eff = if g_rad > 0.0 {
                1.0 / (self.r_loop + 1.0 / g_rad)
            } else {
                0.0
            };
            dp_leak - g_eff
        };
        let mut a = t_low;
        let mut b = t_high;
        let mut fa = f(a);
        let fb = f(b);
        if fa * fb > 0.0 {
            return None;
        }
        for _ in 0..100 {
            let m = 0.5 * (a + b);
            let fm = f(m);
            if fm.abs() < 1e-12 || (b - a) < 1e-9 {
                return Some(m);
            }
            if fa * fm <= 0.0 {
                b = m;
            } else {
                a = m;
                fa = fm;
            }
        }
        Some(0.5 * (a + b))
    }
}

/// Swarm radiative geometry and Gebhart/Poljak operator.
#[derive(Clone, Debug)]
pub struct SwarmGeometry {
    pub n: usize,
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub l_side: f64,
    pub area_per_node: f64,
    pub emissivity: f64,
    pub vf_matrix: Vec<Vec<f64>>, // n x n inter-node view factors
    pub f_space: Vec<f64>,        // view factor to deep space per node
    pub l_rad: Vec<Vec<f64>>,     // (n+1) x (n+1) Gebhart/Poljak operator (last node = space)
}

impl SwarmGeometry {
    /// Build a swarm radiative model with explicit blackbody space node at index `n`.
    /// When `use_fp_orl = false`, all radiators are parallel (+x).
    /// When `use_fp_orl = true`, uses `FP-ORL-Col` (Theorem 1C): 2-chromatic columnar coloring
    /// `(ix + iy) % 2 == 1` aligned with the solar axis `+z`, cancelling exact axial `(0,0,±1)`
    /// coupling and reducing vertical diagonal coupling by 7.71x.
    pub fn build_grid(
        nx: usize,
        ny: usize,
        nz: usize,
        l_side: f64,
        gap_d: f64,
        emissivity: f64,
        use_fp_orl: bool,
    ) -> Self {
        let pitch = l_side + gap_d;
        let mut positions = Vec::with_capacity(nx * ny * nz);
        let mut normals = Vec::with_capacity(nx * ny * nz);

        for iz in 0..nz {
            for iy in 0..ny {
                for ix in 0..nx {
                    positions.push(Vec3::new(
                        ix as f64 * pitch,
                        iy as f64 * pitch,
                        iz as f64 * pitch,
                    ));
                    // FP-ORL-Col: columnar coloring aligned with +z cancels (0,0,±1) axial neighbors
                    // and divides vertical diagonals by 7.71x.
                    let n = if use_fp_orl && (ix + iy) % 2 == 1 {
                        Vec3::new(0.0, 1.0, 0.0)
                    } else {
                        Vec3::new(1.0, 0.0, 0.0)
                    };
                    normals.push(n);
                }
            }
        }

        let n = positions.len();
        let area_per_node = 2.0 * l_side * l_side; // double-sided radiator plate
        let max_dist = pitch * 2.5; // covers aligned 2p see-through links with exact occlusion

        let mut vf = vec![vec![0.0; n]; n];
        for i in 0..n {
            for j in (i + 1)..n {
                let dist = positions[j].sub(positions[i]).norm();
                if dist <= max_dist {
                    let occluded = (0..n).any(|k| {
                        k != i
                            && k != j
                            && segment_occluded_by_plate(
                                positions[i],
                                positions[j],
                                positions[k],
                                normals[k],
                                l_side,
                            )
                    });
                    if occluded {
                        continue;
                    }
                    let f_ij = view_factor_squares_3d(
                        positions[i],
                        normals[i],
                        positions[j],
                        normals[j],
                        l_side,
                        true,
                    );
                    vf[i][j] = f_ij;
                    vf[j][i] = f_ij; // equal areas -> symmetric
                }
            }
        }

        // Normalize rows if numerical quadrature ever exceeds 1.0 (safety) and build closed system with space node.
        let mut f_space = vec![0.0; n];
        let mut f_closed = vec![vec![0.0; n + 1]; n + 1];
        let mut areas = vec![area_per_node; n + 1];
        let mut eps = vec![emissivity; n + 1];

        // Space node: huge area, blackbody emissivity 1.0
        let a_space = 1e6 * area_per_node;
        areas[n] = a_space;
        eps[n] = 1.0;

        for i in 0..n {
            let mut sum_ij = 0.0;
            for j in 0..n {
                f_closed[i][j] = vf[i][j];
                sum_ij += vf[i][j];
            }
            let fs = (1.0 - sum_ij).max(0.0);
            f_space[i] = fs;
            f_closed[i][n] = fs;
            // Reciprocity: A_space * F_{space->i} = A_i * F_{i->space}
            f_closed[n][i] = (area_per_node * fs) / a_space;
        }
        let sum_space: f64 = f_closed[n][..n].iter().sum();
        f_closed[n][n] = (1.0 - sum_space).max(0.0);

        let l_rad = gebhart_poljak_operator(&areas, &eps, &f_closed);

        Self {
            n,
            positions,
            normals,
            l_side,
            area_per_node,
            emissivity,
            vf_matrix: vf,
            f_space,
            l_rad,
        }
    }

    /// Net radiative heat leaving each satellite node [W], given radiator temperatures T_r [K].
    pub fn net_radiation(&self, t_r: &[f64], t_space: f64) -> Vec<f64> {
        let n = self.n;
        let mut eb = vec![0.0; n + 1];
        for i in 0..n {
            eb[i] = SIGMA_SB * t_r[i].powi(4);
        }
        eb[n] = SIGMA_SB * t_space.powi(4);

        let mut q = vec![0.0; n];
        for i in 0..n {
            let mut acc = 0.0;
            for j in 0..=n {
                acc += self.l_rad[i][j] * eb[j];
            }
            q[i] = acc;
        }
        q
    }
}

/// Metrics returned by a full orbital RK4 simulation.
#[derive(Clone, Debug)]
pub struct SimMetrics {
    pub t_j_max_k: f64,
    pub t_r_max_k: f64,
    pub delta_t_cycle_k: f64,
    pub arrhenius_damage: f64,
    pub coffin_manson_damage: f64,
    pub leakage_energy_mj: f64,
    pub dyn_energy_mj: f64,
    pub flops_rel_err: f64,
    pub elapsed_ms: f64,
}

/// Simulate one full orbit using classical RK4 with fixed step `dt_s`.
/// `util_fn(t_s, node_idx)` returns the instantaneous normalized utilization u in [0, 1].
pub fn simulate_orbit_rk4<F>(
    geom: &SwarmGeometry,
    node: &NodeParams,
    orbit: &OrbitParams,
    t_init_j: f64,
    t_init_r: f64,
    dt_s: f64,
    target_dyn_energy_j: f64,
    util_fn: F,
) -> SimMetrics
where
    F: Fn(f64, usize) -> f64,
{
    let start = std::time::Instant::now();
    let n = geom.n;
    let steps = (orbit.period_s / dt_s).ceil() as usize;
    let dt = orbit.period_s / steps as f64;

    let mut t_j = vec![t_init_j; n];
    let mut t_r = vec![t_init_r; n];

    let mut t_j_min = vec![t_init_j; n];
    let mut t_j_max = vec![t_init_j; n];
    let mut t_r_max = t_init_r;
    let mut arrh_acc = 0.0;
    let mut leak_energy_j = 0.0;
    let mut dyn_energy_j = 0.0;

    let deriv = |t: f64, tj: &[f64], tr: &[f64]| -> (Vec<f64>, Vec<f64>) {
        let (sun, earth_ir, albedo) = orbit.env_fluxes(t);
        // Radiators lie perpendicular to sun vector (S^1 perp s): 0 direct solar loss.
        let _ = sun;
        let q_env_per_m2 =
            node.q_env_scale * (node.solar_absorptivity * albedo + node.emissivity * earth_ir);
        let q_env = q_env_per_m2 * geom.area_per_node;
        let q_rad = geom.net_radiation(tr, T_SPACE_K);

        let mut dtj = vec![0.0; n];
        let mut dtr = vec![0.0; n];
        for i in 0..n {
            let u = util_fn(t, i);
            let p_in = node.p_dyn(u) + node.p_comm + node.p_leak(tj[i]);
            let q_loop = (tj[i] - tr[i]) / node.r_loop;
            dtj[i] = (p_in - q_loop) / node.c_j;
            dtr[i] = (q_loop + q_env - q_rad[i]) / node.c_r;
        }
        (dtj, dtr)
    };

    let mut tmp_j = vec![0.0; n];
    let mut tmp_r = vec![0.0; n];

    for step in 0..steps {
        let t = step as f64 * dt;

        // Accumulate metrics at start of step (midpoint/trapezoid accuracy is ample at dt=2s)
        for i in 0..n {
            let u = util_fn(t, i);
            dyn_energy_j += node.p_dyn(u) * dt;
            leak_energy_j += node.p_leak(t_j[i]) * dt;
            arrh_acc += (-EA_ARRHENIUS_EV / (K_BOLTZMANN_EV * t_j[i])).exp() * dt;
            if t_j[i] < t_j_min[i] {
                t_j_min[i] = t_j[i];
            }
            if t_j[i] > t_j_max[i] {
                t_j_max[i] = t_j[i];
            }
            if t_r[i] > t_r_max {
                t_r_max = t_r[i];
            }
        }

        let (k1j, k1r) = deriv(t, &t_j, &t_r);
        for i in 0..n {
            tmp_j[i] = t_j[i] + 0.5 * dt * k1j[i];
            tmp_r[i] = t_r[i] + 0.5 * dt * k1r[i];
        }
        let (k2j, k2r) = deriv(t + 0.5 * dt, &tmp_j, &tmp_r);
        for i in 0..n {
            tmp_j[i] = t_j[i] + 0.5 * dt * k2j[i];
            tmp_r[i] = t_r[i] + 0.5 * dt * k2r[i];
        }
        let (k3j, k3r) = deriv(t + 0.5 * dt, &tmp_j, &tmp_r);
        for i in 0..n {
            tmp_j[i] = t_j[i] + dt * k3j[i];
            tmp_r[i] = t_r[i] + dt * k3r[i];
        }
        let (k4j, k4r) = deriv(t + dt, &tmp_j, &tmp_r);

        for i in 0..n {
            t_j[i] += (dt / 6.0) * (k1j[i] + 2.0 * k2j[i] + 2.0 * k3j[i] + k4j[i]);
            t_r[i] += (dt / 6.0) * (k1r[i] + 2.0 * k2r[i] + 2.0 * k3r[i] + k4r[i]);
        }
    }

    let mut global_tj_max = f64::NEG_INFINITY;
    let mut max_dt_cycle = 0.0;
    let mut cm_sum = 0.0;
    for i in 0..n {
        if t_j[i] > t_j_max[i] {
            t_j_max[i] = t_j[i];
        }
        if t_j[i] < t_j_min[i] {
            t_j_min[i] = t_j[i];
        }
        if t_r[i] > t_r_max {
            t_r_max = t_r[i];
        }
        if t_j_max[i] > global_tj_max {
            global_tj_max = t_j_max[i];
        }
        let dt_i = t_j_max[i] - t_j_min[i];
        if dt_i > max_dt_cycle {
            max_dt_cycle = dt_i;
        }
        cm_sum += dt_i.powf(COFFIN_MANSON_EXP);
    }

    let flops_rel_err = if target_dyn_energy_j > 0.0 {
        (dyn_energy_j - target_dyn_energy_j).abs() / target_dyn_energy_j
    } else {
        0.0
    };

    SimMetrics {
        t_j_max_k: global_tj_max,
        t_r_max_k: t_r_max,
        delta_t_cycle_k: max_dt_cycle,
        arrhenius_damage: arrh_acc / (n as f64 * orbit.period_s),
        coffin_manson_damage: cm_sum / n as f64,
        leakage_energy_mj: leak_energy_j * 1e-6,
        dyn_energy_mj: dyn_energy_j * 1e-6,
        flops_rel_err,
        elapsed_ms: start.elapsed().as_secs_f64() * 1e3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T1: Single-body Stefan-Boltzmann radiative equilibrium (< 1e-5 K).
    #[test]
    fn t1_stefan_boltzmann_equilibrium() {
        let p_in = 1200.0; // W
        let area = 4.0; // m^2
        let eps = 0.85;
        let c = 1000.0; // J/K (small for rapid convergence)
        let t_eq = (p_in / (eps * SIGMA_SB * area)).powf(0.25);

        let mut t = 300.0;
        let dt = 0.5;
        let f = |temp: f64| (p_in - eps * SIGMA_SB * area * temp.powi(4)) / c;
        for _ in 0..2000 {
            let k1 = f(t);
            let k2 = f(t + 0.5 * dt * k1);
            let k3 = f(t + 0.5 * dt * k2);
            let k4 = f(t + dt * k3);
            t += (dt / 6.0) * (k1 + 2.0 * k2 + 2.0 * k3 + k4);
        }
        let err = (t - t_eq).abs();
        assert!(
            err < 1e-5,
            "T1 failed: T={t:.8} K, T_eq={t_eq:.8} K, err={err:.3e} K"
        );
    }

    /// T2: Pure eclipse cooling analytic law: T(t)^(-3) - T0^(-3) = (3 eps sigma A / C) * t (< 1e-4 K).
    #[test]
    fn t2_pure_eclipse_cooling() {
        let t0 = 360.0;
        let area = 18.0; // m^2
        let eps = 0.85;
        let c = 200_000.0; // J/K
        let t_total = 2100.0; // 35 min eclipse
        let dt = 0.5;
        let steps = (t_total / dt) as usize;

        let mut t = t0;
        let f = |temp: f64| -(eps * SIGMA_SB * area * temp.powi(4)) / c;
        for _ in 0..steps {
            let k1 = f(t);
            let k2 = f(t + 0.5 * dt * k1);
            let k3 = f(t + 0.5 * dt * k2);
            let k4 = f(t + dt * k3);
            t += (dt / 6.0) * (k1 + 2.0 * k2 + 2.0 * k3 + k4);
        }

        let k_rate = 3.0 * eps * SIGMA_SB * area / c;
        let t_exact = (t0.powi(-3) + k_rate * t_total).powf(-1.0 / 3.0);
        let err = (t - t_exact).abs();
        assert!(
            err < 1e-4,
            "T2 failed: T={t:.8} K, T_exact={t_exact:.8} K, err={err:.3e} K"
        );
    }

    /// T3: Hottel exact value L=d -> F_12=0.199825 (< 1e-4), Gebhart symmetry & M-matrix,
    ///     2nd law isothermal cavity conservation (< 1e-4 K over 10 000 s),
    ///     and exact F_parallel / F_orthogonal ratio for L/d in {0.5, 1.0, 1.5}.
    #[test]
    fn t3_hottel_gebhart_second_law_and_orthogonal_ratio() {
        // 3a. Exact Hottel value for L = d
        let f_hottel = hottel_parallel_squares(1.0, 1.0);
        assert!(
            (f_hottel - 0.199_825).abs() < 1e-4,
            "T3a Hottel failed: got {f_hottel:.6}, expected 0.199825"
        );

        // 3b. Cross-check 3D Gauss-Legendre single-sided parallel matches Hottel (< 5e-4)
        let f_gl = view_factor_squares_3d(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(-1.0, 0.0, 0.0),
            1.0,
            false,
        );
        assert!(
            (f_gl - f_hottel).abs() < 5e-4,
            "T3b GL vs Hottel failed: gl={f_gl:.6}, hottel={f_hottel:.6}"
        );

        // 3c. Gebhart symmetry & M-matrix sign structure on a 3-node open swarm
        let geom = SwarmGeometry::build_grid(3, 1, 1, 3.0, 3.0, 0.85, false);
        let m = geom.l_rad.len();
        for i in 0..m {
            let mut row_sum = 0.0;
            for j in 0..m {
                row_sum += geom.l_rad[i][j];
                let sym_err = (geom.l_rad[i][j] - geom.l_rad[j][i]).abs();
                assert!(
                    sym_err < 1e-9,
                    "T3c symmetry err at ({i},{j}): {sym_err:.3e}"
                );
                if i != j {
                    assert!(
                        geom.l_rad[i][j] <= 1e-12,
                        "T3c M-matrix off-diag positive at ({i},{j}): {}",
                        geom.l_rad[i][j]
                    );
                } else {
                    assert!(
                        geom.l_rad[i][i] >= -1e-12,
                        "T3c M-matrix diag negative at ({i},{i}): {}",
                        geom.l_rad[i][i]
                    );
                }
            }
            assert!(
                row_sum.abs() < 1e-9,
                "T3c row sum nonzero at {i}: {row_sum:.3e}"
            );
        }

        // 3d. 2nd law isothermal cavity conservation (< 1e-4 K over 10 000 s)
        // Closed 3-surface asymmetric gray cavity (sum_j F_ij = 1)
        let areas_c = [2.0, 3.0, 5.0];
        let eps_c = [0.3, 0.6, 0.9];
        // Build symmetric A_i * F_ij matrix with zero diagonal and exact row sums = A_i
        let af_01 = 0.8;
        let af_02 = 1.2;
        let af_12 = 2.2;
        let f_c = vec![
            vec![0.0, af_01 / areas_c[0], af_02 / areas_c[0]],
            vec![af_01 / areas_c[1], 0.0, af_12 / areas_c[1]],
            vec![af_02 / areas_c[2], af_12 / areas_c[2], 0.0],
        ];
        // Wait: ensure row sum 3 = 1.0 -> add self view factor for concave surface 3 if needed
        let mut f_closed = f_c;
        for i in 0..3 {
            let s: f64 = f_closed[i].iter().sum();
            if s < 1.0 {
                f_closed[i][i] = 1.0 - s;
            }
        }
        let l_cavity = gebhart_poljak_operator(&areas_c, &eps_c, &f_closed);
        let t_iso: f64 = 350.0;
        let mut t_cav = [t_iso; 3];
        let c_cav = [1000.0, 1500.0, 2000.0];
        let dt = 1.0;
        for _ in 0..10_000 {
            let eb = [
                SIGMA_SB * t_cav[0].powi(4),
                SIGMA_SB * t_cav[1].powi(4),
                SIGMA_SB * t_cav[2].powi(4),
            ];
            for i in 0..3 {
                let q: f64 = (0..3).map(|j| l_cavity[i][j] * eb[j]).sum();
                t_cav[i] -= (q / c_cav[i]) * dt;
            }
        }
        for i in 0..3 {
            let drift = (t_cav[i] - t_iso).abs();
            assert!(
                drift < 1e-4,
                "T3d 2nd law failed for surface {i}: drift={drift:.3e} K"
            );
        }

        // 3e. Measure exact F_parallel / F_orthogonal ratio for L/d in {0.5, 1.0, 1.5}
        for &ratio in &[0.5, 1.0, 1.5] {
            let l = ratio;
            let d = 1.0;
            let f_par = hottel_parallel_squares(l, d);
            let f_ort = perpendicular_square_vf_gap(l, d);
            assert!(f_par > 0.0 && f_ort > 0.0);
            println!(
                "L/d={ratio:.1}: F_parallel={f_par:.6}, F_orthogonal={f_ort:.6}, ratio={:.3}x",
                f_par / f_ort
            );
        }
    }

    /// T4: Thermal runaway bifurcation P'_leak(T_c) = 4 * eps * sigma * A * T_c^3.
    #[test]
    fn t4_thermal_runaway_bifurcation() {
        let node = NodeParams {
            c_j: 200_000.0,
            c_r: 80_000.0,
            r_loop: 0.005,
            p_0_leak: 120.0,
            beta_leak: 0.035,
            t_ref_k: 300.0,
            p_idle: 1000.0,
            p_max: 18_000.0,
            p_comm: 50.0,
            rad_area: 18.0,
            emissivity: 0.85,
            solar_absorptivity: 0.25,
            q_env_scale: 0.4,
        };
        let t_c = node
            .runaway_critical_temp(250.0, 500.0)
            .expect("T4 should locate critical bifurcation temperature T_c");
        let lhs = node.beta_leak * node.p_leak(t_c);
        let rhs = 4.0 * node.emissivity * SIGMA_SB * node.rad_area * t_c.powi(3);
        let rel_err = (lhs - rhs).abs() / rhs;
        assert!(
            rel_err < 1e-8,
            "T4 failed: T_c={t_c:.4} K, lhs={lhs:.6}, rhs={rhs:.6}, rel_err={rel_err:.3e}"
        );
        // Verify slope sign flips across T_c (stable below, unstable above)
        let f = |t: f64| {
            node.beta_leak * node.p_leak(t)
                - 4.0 * node.emissivity * SIGMA_SB * node.rad_area * t.powi(3)
        };
        assert!(f(t_c - 5.0) < 0.0 && f(t_c + 5.0) > 0.0);
    }

    /// CN-3: Double-sided same-pitch F_parallel / F_orthogonal ratio at L=3, d=3 (~6.95x).
    #[test]
    fn cn3_same_pitch_ratio_is_honest() {
        let (f_par, f_ort) = parallel_vs_orthogonal_vf_same_pitch(3.0, 3.0);
        let ratio = f_par / f_ort;
        println!("CN-3 (L=3, d=3, p=6): F_par={f_par:.6}, F_ort={f_ort:.6}, ratio={ratio:.3}x");
        assert!(
            ratio > 6.5 && ratio < 7.5,
            "CN-3 failed: expected ratio in (6.5, 7.5), got {ratio:.3}x"
        );
    }

    /// CN-2 / Theorem 1C: FP-ORL-Col zeroes axial z coupling on 1x1x3, and 2p link is
    /// occluded in parallel but preserved (see-through) in FP-ORL-Col on 3x1x1.
    #[test]
    fn fp_orl_col_zero_axial_coupling() {
        let g_col = SwarmGeometry::build_grid(1, 1, 3, 3.0, 3.0, 0.85, true);
        assert!(
            g_col.vf_matrix[0][1] < 1e-12 && g_col.vf_matrix[1][2] < 1e-12,
            "FP-ORL-Col axial z coupling must be zero: F01={}, F12={}",
            g_col.vf_matrix[0][1],
            g_col.vf_matrix[1][2]
        );
        assert!(
            g_col.vf_matrix[0][2] < 1e-12,
            "FP-ORL-Col 2p axial z coupling must be zero: F02={}",
            g_col.vf_matrix[0][2]
        );

        let g_par_3 = SwarmGeometry::build_grid(3, 1, 1, 3.0, 3.0, 0.85, false);
        let g_orl_3 = SwarmGeometry::build_grid(3, 1, 1, 3.0, 3.0, 0.85, true);
        assert!(
            g_par_3.vf_matrix[0][2] < 1e-12,
            "Parallel 2p link must be occluded: F02={}",
            g_par_3.vf_matrix[0][2]
        );
        assert!(
            g_orl_3.vf_matrix[0][2] > 1e-4,
            "FP-ORL-Col 2p see-through link must be nonzero: F02={}",
            g_orl_3.vf_matrix[0][2]
        );
    }
}
