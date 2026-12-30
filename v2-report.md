# Orbital AI Walls · Fleet size and twilight pointing

Antoine Olivier · Independent research · No affiliation with SpaceX, xAI or NVIDIA

At 1 GW of useful IT power, **19 of 28 orbital designs** pass all screens
under Optimistic (22.86 kg/kW), Turyshev et al. low (34 kg/kW) and high (59 kg/kW)
(**15** orbital + ground = 16 on the Pareto front, because 30° inclined LEO is
dominated by dawn–dusk SSO once its +6 kg/kW eclipse mass is included), and
**17 of 28** pass under ASCEND secondary (**13** orbital + ground = 14 on the
front). At **10 GW**, only Optimistic keeps orbital survivors (**6 of 28**
feasible, **6** orbital + ground = 7 on the front); Turyshev 34, Turyshev 59
and ASCEND leave zero orbital survivors. At **100 GW and 175 GW**, **0 of 28**
orbital designs pass across all four mass models:
- **Thermal sizing (not a binary veto)**: including the 0.85 fin/view
  efficiency, the upper-bound 350 K bare emitting radiator area in LEO reaches
  **2.557 km²/GW** (1.278 km²/GW double-sided physical panel = **6.39 kg/kW**
  at 5.0 kg/m² panel). This full radiator mass is built directly into the
  **22.86 kg/kW** Optimistic bottom-up budget (4,000 kg / 175 kW benchmark);
  the three literature models add the incremental double-sided excess
  **+0.142 kg/kW** above JPL's 2.50 m²/kW emitting baseline.
- **Alumina before launch cadence in LEO (under complete oxidation)**: at
  22.86 kg/kW bottom-up dry mass, the assumed 10 Gg/yr alumina budget binds at
  **2.14 GW** baseline (aluminum, 5-yr turnover; vs **7.89 GW** launch cap)
  and **10.72 GW** with CFRP + modular ORU (54.3% of the **19.74 GW** launch
  ceiling; below 54.3% net oxidation yield, launch cadence binds first).
- **L1 Tsiolkovsky tanker multiplier (4.77×)**: derived explicitly from
  `exp(3500 / (380 × 9.80665)) = 2.558` with 100 t payload, 120 t upper-stage
  dry mass and 10% boil-off margin (100 t/tanker), cutting L1 launch capacity
  to **4.14 GW** with modular ORU (**1.65 GW** without ORU) at 22.86 kg/kW,
  and **2.78 GW** (**1.11 GW** without ORU) at 34 kg/kW, blocking all 7 L1
  designs by 10 GW.

These results depend on the assumed launch capacity, fin efficiency, tanker
factor and design choices. The ground baseline accounts for grid demand only;
it omits land, water, carbon and grid-interconnect constraints and serves as
an unscreened reference anchor, not a universal optimum.

## How many objects deliver the same service?

The [fleet solver](crates/starmind-mpc/src/pareto_n_star.rs) holds useful
IT power fixed. It considers seven nominal unit sizes of 100, 175, 250,
800, 1,000, 10,000 and 10,400 kW. For each size it rounds the object count
up and assigns each object exactly the target divided by that count.
Duplicate counts within a regime are removed. Four orbital configurations
give 28 fleet designs. The ground baseline supplies the same useful power
with zero orbital objects.

The table counts feasible, non-dominated designs, including ground.
The reference run uses modular maintenance, 25% carbon-fibre reinforced
polymer (CFRP), guaranteed cooperative slots, a communication intensity
of zero and a 0.01 AU link for L1. The zero data requirement favours
workloads that can run in isolation.

| Useful IT power | Optimistic (pass / front) | Turyshev 34 (pass / front) | Turyshev 59 (pass / front) | ASCEND (pass / front) |
| --- | ---: | ---: | ---: | ---: |
| 1 GW | 20 / 16 | 20 / 16 | 20 / 16 | 18 / 14 |
| 10 GW | 7 / 7 | 1 / 1 | 1 / 1 | 1 / 1 |
| 100 GW | 1 / 1 | 1 / 1 | 1 / 1 | 1 / 1 |
| 175 GW | 1 / 1 | 1 / 1 | 1 / 1 | 1 / 1 |

Note on the Pareto count: minimizing both object count `N` and single-unit
service loss `1/N` means different unit sizes within the same orbital regime
never dominate one another; dominance operates *across* regimes (e.g.
dawn–dusk SSO dominates 30° inclined LEO). At 100 GW and 175 GW, alumina,
launch cadence and optical screens eliminate all 28 orbital designs, leaving
only the unscreened ground anchor. Megastructure LEO units (≥ 1 MW, span
≥ 67″) fail the optical screen regardless of object count.

The solver first removes designs failing a screen, then compares every
feasible pair. A design dominates another if it improves at least one
objective and worsens none. Ties remain. The 13 minimized quantities are
grid demand, object count, launches, initial mass times the relative cost
factor, alumina, radiator area, optical area, internal collision index,
background debris index, fragments above 10 cm, single-object service loss,
added latency and additional velocity increment. No objective weights
enter the comparison. The frontier is exact on this catalogue.

### A 1 GW comparison in dawn–dusk orbit

Both configurations use cooperative slots and modular replacement.
The two fragment rows isolate the effect of changing mass assumptions.

| Quantity | 10,000 × 100 kW | 100 × 10 MW (fails optical screen) |
| --- | ---: | ---: |
| Initial ASCEND mass (incl. +0.142 kg/kW rad.) | 40,142 t | 112,017 t |
| Installed replaceable units | 10,000 | 100 |
| Accelerator equivalents | 411,429 | 411,429 |
| Minimum launches over 20 years | 643 | 1,793 |
| Cumulative reentry mass over 20 years | 64,227 t | 179,227 t |
| Alumina under full oxidation | 1.638 Gg/yr | 4.572 Gg/yr |
| Solar array / emitting radiator | 4.8 / 2.557 km² | 4.8 / 2.557 km² |
| Optical / collision area | 6.078 / 3.039 km² | 6.078 / 3.039 km² |
| Loss of service per object | 0.01% | 1% |
| Fragments above 10 cm at 40 kg/kW | 2,581 | 81,622 |
| Fragments above 10 cm with ASCEND mass | 2,588 | 176,695 |

At equal mass per kW the ratio of fragments per catastrophic breakup is
100^0.75 ≈ 31.62. With the ASCEND interpolation, fleet mass differs by
2.790× and fragment count by 68.27×. Single-object loss differs by 100×.
The fragment calculation extrapolates beyond SOCIT calibration. It estimates
consequences per event, leaving the event frequency unknown.

## What sets the fleet limits?

### Launches, mass and atmospheric reentry

The Michigan reference gives 34.7 GW at 13 kg/kW and one launch per day.
At fixed mass throughput the capacity is `34.7 × 13 / specific_mass` GW.
It is 19.74 GW at 22.86 kg/kW (with modular ORU; 7.89 GW without ORU) and
13.21 GW at 34.14 kg/kW (5.29 GW without ORU). A second screen allows
7,300 launches over 20 years at an assumed 100 t per launch, with divisible
payloads and in-orbit assembly. Either violation blocks a design. These
assumptions say nothing about actual future launch cadence.

The Optimistic 22.86 kg/kW bottom-up benchmark combines a 4,000 kg dry-mass
class and an assumed 175 kW average IT load (4.80 PV + 6.39 double-sided
radiator + 4.50 compute/power + 7.17 bus/propulsion). The
[Turyshev et al. study](https://arxiv.org/abs/2604.27197) sets the 34 and
59 kg/kW cases. The ASCEND scenario interpolates linearly
between 40 kg/kW at 0.8 MW and 115 kg/kW at 10.4 MW, using
[the comparison in Table 5.7](https://vendor.energy/articles/orbital-data-centers-power-architecture/),
a secondary source. Values outside that range are held at the nearest
endpoint. The 100 kW value is an extrapolation. Extra servicing robotics
are excluded.

For a five-year replacement cycle, 20-year payload throughput is four times
initial mass. Modular service divides this by 2.5, with one orbital
replacement unit per object. Michigan's separate lifetimes imply
`10.31/20 + 2.69/5 = 1.0535` versus `13/5 = 2.6` kg/kW/yr.
The model uses the rounded ratio across mass scenarios. Final disposal
counts toward LEO reentry. L1 has zero modeled Earth reentry.

The [materials analysis](https://arxiv.org/abs/2510.21328) motivates
54% aluminium by mass or 27% in the lower-aluminium case with 25% CFRP.
Another composition gives 35%. Full oxidation multiplies aluminium mass
by 1.8895. The 27% choice and modular maintenance reduce the upper bound
by 5.0× together, or 4.94× with unrounded Michigan rates.
[Ferreira et al.](https://doi.org/10.1029/2024GL109280) use a different
reference yield of 12% of total mass. The
[Maloney et al.](https://repository.library.noaa.gov/view/noaa/71517/noaa_71517_DS1.pdf)
10 Gg/yr climate scenario provides a screening reference without regulatory
force.

### Heat rejection

At 350 K the JPL installed allowance is 2,500 m²/MW. Including fin and view
efficiency `η_fin = 0.85` (matching JPL Turyshev and the repository's own
thermal controller), the bare emitting area in LEO follows

```text
A = P_IT × [1 + slope × (350 − 320)] / [η_fin εσ(350⁴ − 2.725⁴) − q_env]
```

Power is in watts, σ is 5.670374 × 10⁻⁸ W m⁻² K⁻⁴, `η_fin = 0.85`, emissivity
ranges from 0.90 to 0.92 and environmental loading from 150 to 200 W/m².
The [leakage sensitivity](https://doi.org/10.21203/rs.3.rs-11473415/v1)
of 0.42–0.51%/K near 85 °C is extrapolated linearly over 30 K. This gives
**2.185–2.557 km²/GW** in LEO (breaching 2.50 km²/GW at the upper bound).
L1 uses zero environmental loading (1.771 km²/GW, passing). A 700–1,000 K
reactor loop leaves the 320–350 K computing loop in place. Reactor radiators
would add area.

For an isolated heat pump the area ratio is
`[1 + (Th − Tc)/(ηII Tc)] × (Tc/Th)⁴`. A 350 K to 450 K lift gives
0.471 at ideal efficiency and 0.665 at ηII = 0.35. This calculation
excludes Earth heating.

### Geometry, optical interference and collisions

The AI1 filing SAT-LOA-20260108-00016 and the rack scenario use 175 kW
average, 250 kW peak, 840 m² of panels, 75 m span and 72 accelerator
equivalents per 175 kW. The accelerator count rounds up across the
whole service, including ground. The model assumes thin, non-overlapping
plates, a double-sided radiator and no bus area.

```text
A_pv   = 840 × orbital_kW / 175
A_opt  = A_pv + A_rad / 2
A_coll = A_opt / 2
```

Span scales with the square root of unit power. At 550 km, 75 m spans
28.13 arcseconds using `206265 × length / distance`. The
[Rubin study](https://arxiv.org/abs/2604.09427v2) motivates a strict
LEO count below 100,000 even for V ≥ 7. The model reserves no slots for
other constellations. Its reference saturation mask spans 500 pixels at
0.2 arcseconds per pixel. Width alone cannot establish saturation.

The internal collision index is N² times the encounter cross-section of
two equal disks, four times the individual section. With
[cooperative slots](https://doi.org/10.1016/j.asr.2020.04.021) and
[bounded perturbations](https://arxiv.org/abs/2203.13354) the internal
index vanishes if `2 d_pert ≤ d_const − d_slot`. The viewer assumes
this inequality using normalized distances. It does not propagate
slot errors. The background index remains A_coll in LEO.

The [NASA breakup model discussion](https://arxiv.org/html/2507.16101v2)
motivates the 40 J/g threshold. With a 10 km/s projectile at threshold,
`N(>L) = 0.1 (m_target + m_impactor)^0.75 L^−1.71` uses kilograms
and metres. The flag `beyond_socit_calibration` marks every orbital design.

### Orbit and communication assumptions

The 30° equatorial LEO regime applies both a 1/0.65 (≈ 1.538×) solar-array
eclipse factor and a **+6 kg/kW** battery + PV mass penalty compared to
dawn–dusk sun-synchronous orbit (35% eclipse at constant average power),
affecting mass, launches, capacity and alumina consistently. Plane changes
remain outside this screen. The
[dual-layer study](https://arxiv.org/abs/2612.22339) provides the scenario
changes of −37.65% deployment cost and +0.154 s latency.

On 11 December 2023, [NASA's DSOC demonstration](https://www.jpl.nasa.gov/news/nasas-tech-demo-streams-first-video-from-deep-space-via-laser/)
transmitted 267 Mbit/s at 19 million miles (30.58 million km, **0.2044 AU**).
At 0.01 AU, ideal inverse-square scaling for one terminal gives
`267 × (0.2044 / 0.01)² = 111,550.89 Mbit/s`, or **111.55 Gbit/s**.
This geometric extrapolation omits terminal limits, weather and pointing
losses. It is not a measured L1 data rate. The L1 case adds 3,500 m/s of Δv
(modeled with the 4.77× Tsiolkovsky tanker multiplier) and **9.980 s** of round-trip
light-time latency at 0.01 AU. Required throughput is Γ × P_IT, where Γ is
the ratio of space-to-ground data to useful IT energy in bits/J. At 1 GW,
111 bits/J passes and 114 bits/J fails.

## Twilight brightness and thermal control

The [attitude solver](crates/starmind-mpc/src/brdf_thermal_control.rs)
models one planar facet at 550 km. Its three presets explore sensitivity.
The available observations do not determine a complete Ashikhmin–Shirley
fit for any of the three materials. **Custom fit** accepts independent
inputs. Absolute apparent magnitudes remain conditional.

In the solar-panel stress case, the observer sees the satellite at 30°
elevation, opposite the Sun in azimuth, with the Sun 6° below the horizon.
The phase is 24° and the range is 993 km. Each row selects the largest
integrated magnitude gain at that tilt on the command grid (roll = 180° for
all tilted rows).

| Tilt | Δmag | Net loss | Fixed-area temperature | Mass change at 320 K |
| ---: | ---: | ---: | ---: | ---: |
| 0° | 0.116 | 0.00% | 320.00 K | 0.00% |
| 17° | 0.435 | 5.44% | 322.37 K | +2.41% |
| 24° | 0.670 | 9.12% | 321.06 K | +1.13% |
| 35° | 1.227 | 18.08% | 317.47 K | 0.00% |
| 44° | 1.954 | 28.07% | 313.04 K | 0.00% |
| 58° | 4.321 | 47.01% | 302.72 K | 0.00% |

Tilting away from the Sun reduces harvested solar power by `(1 − cos θ)` and
proportionally lowers dissipated IT heat (with `η_fin = 0.85` applied
consistently with the fleet solver). For small tilts (`0° < θ ≲ 27°` at 180°
roll), increased Earth view temporarily warms the radiator up to 322.45 K
(at 16°); at larger tilts the solar drop dominates and the radiator cools.
At 44° tilt, net loss is 28.07%, V is still 0.870, and reaching **V > 7
requires at least 57.74%** net loss on this grid (`dead_zone = true`). Once
scaled by area from a ~28 m² VisorSat to an 840 m² AI facet (−3.69 mag),
the diffuse VisorSat limit at 30° elevation still needs **45.54%**
(`dead_zone = true`; 30.00% at 45°/6°, 15.20% at 60°/6°). Directional mirror
film drops the 30°/6° penalty to **0.0%** (1.36% at 45°/6°, 0.57% at 60°/6°)
at the cost of bright off-axis specular glints.

### Calculation and limits

- The coplanar antisolar geometry uses the mean Earth radius of 6,371 km.
  The clearance angle arccos(R/r) is 22.996°. In Earth shadow the
  diagnostic is undefined. The reference grid has 3,368 distinct commands.
  Tilt runs from 0° to 90° in 1° steps plus the exact 30% solar-loss
  boundary. Roll runs from 0° to 180° in 5° steps by symmetry. Zero tilt
  has one normal. A user budget can add a tilt to the displayed curve only.
- The non-dominated set minimizes integrated flux, net power loss and mass
  change on the command grid. Mean pixel flux divides integrated flux by
  transverse angular width in pixels (`sqrt(840 × out)`) with a one-pixel
  minimum. There is no instrumental convolution. An invisible facet has zero
  direct flux and JSON null magnitudes. Other spacecraft surfaces remain unmodeled.
- The isotropic Ashikhmin–Shirley mixture uses independent diffuse and
  specular terms, factors 28/(23π) and (n+1)/(8π), and Schlick Fresnel.
  Flux includes both directional cosines, anchored to normal-incidence
  Lambertian BRDF (phase = 0°). The gain is −2.5 log10(F/F₀).
  The rear-face view factor integrates projected cosine over the Earth
  disk with analytic azimuth integration and 64 radial rings. Combined
  infrared and albedo loading scales linearly from 0 W/m² (deep space) to
  200 W/m² (full nadir view).
- At fixed area the solver balances
  `η_fin εσ(T⁴ − T_space⁴) − q = Q₀(1 − pv_loss)[1 + 0.0045 max(0, T − 320)]`
  (with `η_fin = 0.85`), conserving energy as tilt lowers harvested solar power.
  Net loss adds positive leakage to `1 − cos(tilt)` without credit for
  cooling. At fixed temperature the change in area gives the change in
  mass at constant areal density (clamped at ≥ 0). These are alternative
  operating cases. The grid excludes attitude dynamics and continuous
  optimization.

[VisorSat observations](https://arxiv.org/abs/2109.07345) give mean
magnitude 6.84 at 1,000 km. The film case combines a
[−1.7 magnitude flash](https://arxiv.org/abs/2405.13091) with
[97.5% mirror area coverage](https://www.researchgate.net/publication/398497887_Simulated_Impact_on_LSST_Data_of_Starlink_V15_and_V2_Satellites).
It treats the remaining area as diffuse. Its exponent matches the
normal-incidence contrast to `10^((6.84+1.7)/2.5)`, assuming equal
distances without confirmation. The diffuse limits use unit reflectance
which cancels under normalization. The panel case scales
[one magnitude for 125 m²](https://www.nature.com/articles/s41586-025-09759-5)
to 840 m² at equal luminance with an assumed 1,000 km reference distance.
These observations do not establish the panel reflectance or film lobe.

## Reproduction and checks

Run these commands from the repository root with Rust, the WebAssembly
target and Node.js installed. The Node check uses the shipped module.

```sh
cargo test --workspace --offline
cargo fmt --all --check
rustfmt --edition 2021 --check crates/starmind-mpc/src/lib.rs crates/starmind-wasm/src/lib.rs
cargo build --offline --release -p starmind-wasm --target wasm32-unknown-unknown
node verify-v2.mjs
node verify-v2.mjs target/wasm32-unknown-unknown/release/starmind_wasm.wasm
node serve.mjs
```

- **57 Rust tests passed**, 47 in the model and 10 in the viewer library.
  No failures, ignored tests or Cargo warnings.
  The [seven Lean theorems](formal/StarmindBounds.lean) compile with
  Lean 4.33.0 (pinned in `formal/lean-toolchain`) and cover standalone
  integer inequalities under their stated assumptions (not formally linked
  to the Rust/WASM binaries).
- The release module in `web/` is **105,256 bytes** with zero imports. Its
  SHA-256 is
  `F27C632F153B6A3A074464EDE9312F17F0A33093838AE042F4E67A2CE20F4980`.
  [The offline check](verify-v2.mjs) loads it without imports and tests
  both JSON interfaces, all four targets and mass models, the DSOC link
  boundary, optical cases and the return to a 100,000-object simulation.
- Open [the local viewer](http://127.0.0.1:8000/) and open **Engineer appendix**
  (`01 · 28-Design Matrix`, `02 · Glare & BRDF`, `04 · Verify WASM`).
  Headless Chromium checks passed across `1440 × 900`, `1080 × 720`,
  `720 × 1024`, `375 × 812`, and `360 × 640`, covering fleet selection,
  ground anchor, L1 at 111 and 114 bits/J, optical presets, custom inputs,
  and live WASM SHA-256 verification without horizontal overflow or console
  errors. Offline checks cover selected fleet and optical results; historical
  GPU trials are not bundled in this repository.

### WebAssembly interface

The [exports](crates/starmind-wasm/src/v2.rs) return a UTF-8 pointer.
Read `v2_json_len()` bytes from the current memory buffer before the next
JSON call. Domain errors return an object with an `error` field.

- `pareto_json(gw, model, flags, gamma, au, d_const, d_slot, d_pert)`
  takes model indices 0 to 3 in table order. Flags 1, 2 and 4 enable
  modular maintenance, CFRP and cooperative slots. Slot distances share
  one unit. The `front` array indexes `designs` from zero. The full list
  includes rejected designs. Areas use m², masses kg and losses fractions.
- `brdf_json(mode, elevation, depression, pv_budget, d, albedo, f0, n, m)`
  takes modes 0 to 3 for VisorSat, film, panel and custom inputs. Angles
  use degrees. The solar budget ranges from zero to one. The final
  parameter is reference magnitude at 1,000 km at normal incidence (phase = 0°).
  The `points` array gives the frontier. The `dead_zone` diagnostic tests
  whether V > 7 is unreachable at or below 30% net loss on the reference grid.