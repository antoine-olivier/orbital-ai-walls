//! OrbitDual dispatch reconstructed from the documented energy model.
//!
//! One slot pools sunlit prefill capacity and eclipse decode capacity. Callers
//! supply usable energy *after* thermal, bus and battery losses, and a bound
//! on KV transfers. There is no packet queue or weight migration. This kernel
//! does not recreate the historical 24-hour thermal and fault trajectories.

/// Microjoules per completed token. Charge the optical link to the receiver.
pub const PREFILL_UJ: u64 = 16_800;
pub const DECODE_UJ: u64 = 4_200;
pub const KV_UJ: u64 = 320;
const LOCAL_UJ: u64 = PREFILL_UJ + DECODE_UJ;
const REMOTE_UJ: u64 = DECODE_UJ + KV_UJ;

/// Energy at the compute rails for a single scheduling interval.
#[derive(Clone, Copy, Debug, Default)]
pub struct Slot {
    /// Low-risk sunlit nodes, available for prefill or training.
    pub sun_uj: u64,
    /// Low-risk nodes in eclipse, available for decode or local inference.
    pub eclipse_uj: u64,
    /// Disjoint energy on excluded nodes, reserved for verifiable rollouts.
    pub excluded_uj: u64,
    pub demand_tokens: u64,
    /// Cache entries transferable during the interval, zero for local-only.
    pub link_tokens: u64,
}

/// All energy fields are disjoint. Rollouts require later verification and
/// earn no completed inference tokens or trusted gradient updates here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dispatch {
    pub split_tokens: u64,
    pub local_tokens: u64,
    pub unmet_tokens: u64,
    pub prefill_uj: u64,
    pub decode_uj: u64,
    pub link_uj: u64,
    pub local_uj: u64,
    pub training_budget_uj: u64,
    pub rlvr_budget_uj: u64,
    pub battery_left_uj: u64,
}

impl Dispatch {
    pub fn battery_used_uj(&self) -> u64 {
        self.decode_uj + self.link_uj + self.local_uj
    }
}

impl Slot {
    /// Prefer the cheapest eclipse-side tokens. Each remote decode consumes
    /// exactly one sunlit prefill. Fall back to whole local tokens only.
    pub fn dispatch(self) -> Dispatch {
        let split = self
            .demand_tokens
            .min(self.link_tokens)
            .min(self.sun_uj / PREFILL_UJ)
            .min(self.eclipse_uj / REMOTE_UJ);
        let remaining = self.eclipse_uj - split * REMOTE_UJ;
        let local = (self.demand_tokens - split).min(remaining / LOCAL_UJ);
        Dispatch {
            split_tokens: split,
            local_tokens: local,
            unmet_tokens: self.demand_tokens - split - local,
            prefill_uj: split * PREFILL_UJ,
            decode_uj: split * DECODE_UJ,
            link_uj: split * KV_UJ,
            local_uj: local * LOCAL_UJ,
            training_budget_uj: self.sun_uj - split * PREFILL_UJ,
            rlvr_budget_uj: self.excluded_uj,
            battery_left_uj: remaining - local * LOCAL_UJ,
        }
    }
}

/// Build 24 h of 10-second dispatch budgets for 100 satellites at 558 km.
/// Replay one thermal orbit at Walker phase offsets. Dynamic power samples
/// are held constant over each slot. All SAA nodes are excluded from training.
/// Unused capacity is left idle, without feeding it back into the thermal trace.
/// This is a capacity comparison, not a reconstruction of historical SDCs.
/// Demand and transferable KV entries are constellation totals per slot.
pub fn shell_one_day(battery_kg: u32, demand_tokens: u64, link_tokens: u64) -> Vec<Slot> {
    use crate::ai1_leakage_cbf as thermal;
    use crate::saa_diloco_cluster as cluster;

    const N: usize = 100;
    let shell = &thermal::build_fcc_shells()[0];
    let cfg = thermal::Ai1ThermalConfig::new(
        thermal::AI1_RAD_DOUBLE_SIDED_M2,
        "320 m²",
        thermal::DT_LOOP_NOM_K,
        thermal::T_J_HARD_NOM_C,
        thermal::JING_SLOPE_NOM_PCT_K,
    );
    let mut profile = Vec::new();
    let kg = f64::from(battery_kg);
    thermal::simulate_with_rail_trace(
        shell,
        &cfg,
        thermal::ControllerKind::CbfColdSoak,
        5.0 + kg / 1000.0,
        kg * thermal::BATT_SPECIFIC_ENERGY_WH_KG,
        |sunlit, watts| profile.push((sunlit, (watts * cluster::DT_S * 1e6) as u64)),
    );
    let orbit = cluster::OrbitalShell::fcc_shell1_mid_inc();
    let bg =
        cluster::calibrate_shell_bg_dose_rate_rad_s(&orbit, cluster::SUNCATCHER_SSO_DOSE_RAD_YR);
    let ephem = cluster::build_constellation_ephemeris(&orbit, N, bg);
    let per_plane = N / cluster::walker_num_planes(N);
    let mut slots = Vec::with_capacity(cluster::NUM_STEPS);
    for (step, flags) in ephem.flags.chunks_exact(N).enumerate() {
        let phase = step as f64 * cluster::DT_S / orbit.period_s() + orbit.u0_deg / 360.0;
        let mut slot = Slot {
            demand_tokens,
            link_tokens,
            ..Slot::default()
        };
        for (sat, flag) in flags.iter().enumerate() {
            let offset =
                (sat % per_plane) as f64 / per_plane as f64 + (sat / per_plane) as f64 / N as f64;
            let sample = ((phase + offset).rem_euclid(1.0) * profile.len() as f64) as usize;
            let (sunlit, energy) = profile[sample];
            if flag & cluster::FLAG_IN_SAA != 0 {
                slot.excluded_uj += energy;
            } else if sunlit {
                slot.sun_uj += energy;
            } else {
                slot.eclipse_uj += energy;
            }
        }
        slots.push(slot);
    }
    slots
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(slot: Slot) -> Dispatch {
        let d = slot.dispatch();
        assert_eq!(
            d.split_tokens + d.local_tokens + d.unmet_tokens,
            slot.demand_tokens
        );
        assert!(d.split_tokens <= slot.link_tokens);
        assert_eq!(d.prefill_uj + d.training_budget_uj, slot.sun_uj);
        assert_eq!(d.battery_used_uj() + d.battery_left_uj, slot.eclipse_uj);
        assert_eq!(d.rlvr_budget_uj, slot.excluded_uj);
        assert_eq!(
            u128::from(d.prefill_uj) + u128::from(d.battery_used_uj()),
            u128::from(d.split_tokens) * 21_320 + u128::from(d.local_tokens) * 21_000
        );
        d
    }

    #[test]
    fn prefill_moves_to_sunlight_and_kv_is_paid_once() {
        let slot = Slot {
            sun_uj: 16_800,
            eclipse_uj: 21_000,
            demand_tokens: 1,
            link_tokens: 1,
            ..Slot::default()
        };
        let split = check(slot);
        let local = check(Slot {
            link_tokens: 0,
            ..slot
        });
        assert_eq!(split.battery_used_uj(), 4_520);
        assert_eq!(split.link_uj, 320);
        assert_eq!(local.battery_used_uj(), 21_000);
        assert_eq!(local.training_budget_uj, 16_800);
    }

    #[test]
    fn link_and_sunlight_can_each_force_local_fallback() {
        let base = Slot {
            sun_uj: 3 * PREFILL_UJ,
            eclipse_uj: REMOTE_UJ + LOCAL_UJ,
            demand_tokens: 3,
            link_tokens: 3,
            ..Slot::default()
        };
        for slot in [
            Slot {
                link_tokens: 1,
                ..base
            },
            Slot {
                sun_uj: PREFILL_UJ,
                ..base
            },
        ] {
            let d = check(slot);
            assert_eq!((d.split_tokens, d.local_tokens, d.unmet_tokens), (1, 1, 1));
        }
    }

    #[test]
    fn excluded_nodes_only_receive_unverified_rollouts() {
        let d = check(Slot {
            excluded_uj: u64::MAX,
            demand_tokens: 10,
            link_tokens: 10,
            ..Slot::default()
        });
        assert_eq!(d.training_budget_uj, 0);
        assert_eq!(d.unmet_tokens, 10);
        assert_eq!(d.rlvr_budget_uj, u64::MAX);
    }

    #[test]
    fn no_partial_decode_or_unmatched_prefill() {
        let base = Slot {
            sun_uj: PREFILL_UJ,
            eclipse_uj: REMOTE_UJ - 1,
            demand_tokens: 1,
            link_tokens: 1,
            ..Slot::default()
        };
        let d = check(base);
        assert_eq!(d.unmet_tokens, 1);
        assert_eq!(d.prefill_uj, 0);
        assert_eq!(d.battery_used_uj(), 0);
        assert_eq!(
            check(Slot {
                eclipse_uj: REMOTE_UJ,
                ..base
            })
            .split_tokens,
            1
        );
    }

    #[test]
    fn bounded_dispatch_matches_exhaustive_small_allocations() {
        for sun in [0, PREFILL_UJ - 1, PREFILL_UJ, 4 * PREFILL_UJ, u64::MAX] {
            for battery in [0, 4_519, 4_520, 20_999, 21_000, 30_040, u64::MAX] {
                for link in 0..=5 {
                    let d = check(Slot {
                        sun_uj: sun,
                        eclipse_uj: battery,
                        excluded_uj: 75,
                        demand_tokens: 5,
                        link_tokens: link,
                    });
                    for remote in 0..=link {
                        for local in 0..=5 - remote {
                            let cost = remote * 4_520 + local * 21_000;
                            if remote * 16_800 <= sun && cost <= battery {
                                assert!(remote + local <= 5 - d.unmet_tokens);
                                if remote + local == 5 - d.unmet_tokens {
                                    assert!(d.battery_used_uj() <= cost);
                                }
                            }
                        }
                    }
                }
            }
        }
        check(Slot {
            sun_uj: u64::MAX,
            eclipse_uj: u64::MAX,
            excluded_uj: u64::MAX,
            demand_tokens: u64::MAX,
            link_tokens: u64::MAX,
        });
    }

    #[test]
    fn thermal_and_radiation_dispatch_over_a_day() {
        // Saturated queues expose the energy constraints without fitting a demand curve.
        for kg in [500, 1500] {
            let day = shell_one_day(kg, u64::MAX, u64::MAX);
            assert_eq!(day.len(), 8640);
            let mut offloaded = 0;
            let mut rollouts = 0;
            for slot in day {
                let split = check(slot);
                let local = check(Slot {
                    link_tokens: 0,
                    ..slot
                });
                assert!(split.unmet_tokens <= local.unmet_tokens);
                offloaded += split.split_tokens;
                rollouts += split.rlvr_budget_uj;
            }
            assert!(offloaded > 0 && rollouts > 0);
        }
    }
}
