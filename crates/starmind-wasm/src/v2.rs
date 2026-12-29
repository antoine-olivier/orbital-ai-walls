//! V2 ABI. The returned UTF-8 bytes live until the next JSON call on this thread.
//! Read v2_json_len() and reacquire memory.buffer after each call.
use starmind_mpc::brdf_thermal_control::{optimize, Optics};
use starmind_mpc::pareto_n_star::*;
use std::cell::RefCell;
use std::fmt::Write;

thread_local! { static OUTPUT:RefCell<String>=const {RefCell::new(String::new())}; }

#[no_mangle]
pub extern "C" fn v2_json_len() -> usize {
    OUTPUT.with(|s| s.borrow().len())
}

fn encode(f: impl FnOnce(&mut String) -> Result<(), &'static str>) -> *const u8 {
    OUTPUT.with(|buf| {
        let mut s = buf.borrow_mut();
        s.clear();
        if let Err(message) = f(&mut s) {
            s.clear();
            write!(s, r#"{{"error":"{message}"}}"#).unwrap();
        }
        s.as_ptr()
    })
}

// Only finite numbers and booleans. Field names are compile-time identifiers.
macro_rules! fields {
    ($s:expr,$obj:expr,$($key:ident),+) => {
        $(write!($s,",\"{}\":{}",stringify!($key),$obj.$key).unwrap();)+
    }
}
fn optional(v: Option<f64>) -> String {
    v.map_or_else(|| "null".into(), |x| x.to_string())
}

/// model 0..3 optimistic / JPL low / high / ASCEND. Flags 1 ORU, 2 CFRP,
/// 4 cooperative slots. Slot distances must be in the same units.
#[no_mangle]
pub extern "C" fn pareto_json(
    gw: f64,
    model: u32,
    flags: u32,
    gamma: f64,
    au: f64,
    d_const: f64,
    d_slot: f64,
    d_pert: f64,
) -> *const u8 {
    encode(|s| {
        let model = match model {
            0 => MassModel::Optimistic,
            1 => MassModel::JplLow,
            2 => MassModel::JplHigh,
            3 => MassModel::Ascend,
            _ => return Err("invalid mass model"),
        };
        let sc = Scenario {
            modular: flags & 1 != 0,
            cfrp: flags & 2 != 0,
            slots: (flags & 4 != 0).then_some(Slots {
                d_const,
                d_slot,
                d_pert,
            }),
            gamma_bits_j: gamma,
            distance_au: au,
        };
        let f = compute_pareto_frontier(gw, model, sc)?;
        write!(s,r#"{{"target_gw":{gw},"front":{:?},"dsoc_bps":{},"twilight_deg":{},"mask_px":{},"mask_arcsec":{},"leakage_per_k":{:?},"designs":["#,f.indices,dsoc_bps(au),twilight_deg(),MASK_PIXELS,MASK_PIXELS*PIXEL_ARCSEC,LEAKAGE).unwrap();
        for (i, d) in f.designs.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            write!(s, r#"{{"regime":"{:?}""#, d.regime).unwrap();
            fields!(
                s,
                d,
                unit_kw,
                n_obj,
                n_oru,
                n_acc,
                n_launches_20yr,
                m_cum_reentry_20yr,
                mass_kg,
                a_pv,
                a_rad,
                a_sb_low,
                a_sb_high,
                a_opt,
                a_coll,
                theta_arcsec,
                al2o3_gg_year,
                internal_index,
                debris_index,
                fragments_10cm,
                fragments_1cm,
                beyond_socit_calibration,
                unit_loss,
                delta_v_ms,
                latency_delta_s,
                cost_factor,
                grid_gw,
                capacity_gw
            );
            write!(s, r#","walls":{{"passes":{}"#, d.walls.passes()).unwrap();
            fields!(s, d.walls, rubin, climate, logistics, link, thermal);
            s.push_str("}}");
        }
        s.push_str("]}");
        Ok(())
    })
}

/// Presets are sensitivity bounds. Use mode 3 to supply measured coefficients.
#[no_mangle]
pub extern "C" fn brdf_json(
    mode: u32,
    elevation: f64,
    depression: f64,
    pv_budget: f64,
    d: f64,
    albedo: f64,
    f0: f64,
    n: f64,
    m: f64,
) -> *const u8 {
    encode(|s| {
        let optics = match mode {
            0 => Optics::visor_limit(),
            1 => Optics::film_limit(),
            2 => Optics::panel_limit(),
            3 => Optics {
                diffuse_fraction: d,
                diffuse_albedo: albedo,
                fresnel: f0,
                exponent: n,
                reference_mag: m,
            },
            _ => return Err("invalid coating"),
        };
        let c = optimize(optics, elevation, depression, pv_budget)?;
        let dead = match c.dead_zone {
            Some(true) => "true",
            Some(false) => "false",
            None => "null",
        };
        write!(
            s,
            r#"{{"conditional":true,"dead_zone":{dead},"min_net_loss":{},"evaluated":{}"#,
            optional(c.min_net_loss),
            c.evaluated
        )
        .unwrap();
        fields!(s, c.geometry, range_m, phase_deg, nadir_sun_deg, sunlit);
        fields!(
            s,
            optics,
            diffuse_fraction,
            diffuse_albedo,
            fresnel,
            exponent,
            reference_mag
        );
        s.push_str(",\"points\":[");
        for (i, p) in c.points.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            write!(
                s,
                r#"{{"v":{},"delta_mag":{}"#,
                optional(p.v),
                optional(p.delta_mag)
            )
            .unwrap();
            fields!(
                s,
                p,
                theta_deg,
                phi_deg,
                pv_loss,
                net_loss,
                extra_mass,
                temp_k,
                earth_view,
                relative_flux,
                pixel_flux
            );
            s.push('}');
        }
        s.push_str("]}");
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overwrites_only_after_next_request() {
        let ptr = pareto_json(175., 0, 3, 0., 0.01, 0., 0., 0.);
        OUTPUT.with(|s| {
            let data = s.borrow();
            assert_eq!(data.as_ptr(), ptr);
            assert!(data.contains("\"front\":[0]") && data.contains("\"n_obj\":1000000,"));
        });
        let len = v2_json_len();
        brdf_json(0, 30., 6., 0., 0., 0., 0., 0., 0.);
        assert!(v2_json_len() < len);
        OUTPUT.with(|s| assert!(s.borrow().contains("\"dead_zone\":false")));
    }
    #[test]
    fn invalid_inputs_have_json_error() {
        pareto_json(1., 9, 0, 0., 0.01, 0., 0., 0.);
        OUTPUT.with(|s| assert_eq!(&*s.borrow(), r#"{"error":"invalid mass model"}"#));
    }
}
