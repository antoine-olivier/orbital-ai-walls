# Orbital AI Hits a Wall — Starmind AI1 V2

**Antoine Olivier**, Independent Researcher · *Not affiliated with SpaceX, xAI or NVIDIA*

**[Live interactive physics demo → orbital-ai-walls.pages.dev](https://orbital-ai-walls.pages.dev)**

![Orbital AI hits a wall at 18 GW](web/assets/share.jpg)

Every figure in the web demo is computed live in your browser from a **105 KB zero-import Rust/WebAssembly engine** (`web/starmind_wasm.wasm`), backed by **56/56 Rust tests** and **7 machine-checked Lean 4 bounds** (`formal/`). Zero cloud APIs.

```bash
cargo test                  # 56/56 Rust physics & Pareto tests
node verify-v2.mjs          # Verify shipped 105 KB WASM binary offline
sha256sum web/starmind_wasm.wasm
```

Full methodology and assumptions: [v2-report.md](v2-report.md).

[ScaleGuard results](experiments/scaleguard-nvfp4-pytorch/README.md) cover
three separate GPU probes (131,072 bit-flips refuting our own NVFP4 defense under true FP32 scales). Reading the recorded results requires no training.

At 1 GW of useful IT power, **19 of 28 orbital designs** pass all screens
under Optimistic, JPL 34 and JPL 59 (**15** orbital + ground = 16 on the
Pareto front, as dawn–dusk SSO dominates 30° inclined LEO) and **17 of 28**
under ASCEND (**13** orbital + ground = 14 on the front). At **10 GW**, only
Optimistic keeps orbital survivors (**9 of 28** feasible, **6** orbital +
ground = 7 on the front). At **100 GW and 175 GW**, **0 of 28** orbital
designs pass across all four mass models: including the +0.284 kg/kW extra
radiator mass (2.557 km²/GW upper bound at 5 kg/m²), alumina binds at
**18.0 GW** in LEO (before the **33.2 GW** launch ceiling; 18.4 / 33.9 GW
before the radiator mass penalty), and the 4.77× Tsiolkovsky tanker
multiplier closes L1 by 10 GW.

The repository also retains exploratory V1/V1.5 simulation archives
(SAA-DiLoCo checkpoints, OrbitDual, RadPrior) and a retired ScaleGuard probe.
These archives are kept for transparency and are **not** presented as flight
evidence or validated hardware defenses.

## Assumptions and limits

Starmind AI1 refers to SpaceX's publicly described orbital compute satellite (175 kW average, 160 m² radiator). Public specs do not state whether 160 m² is projected or total emitting area, so both 160 m² and 320 m² are modeled. This independent project is not affiliated with SpaceX, xAI or NVIDIA.

- Assumed: 72 GPUs (NVL72-class rack), 105 °C junction limit. Each satellite carries one modeled rack.
  Dry mass is an estimate.
- The viewer propagates 100,000 orbits. Its live fault model covers 10 satellites.
  Separate offline runs compare checkpoint strategies for 10, 100 or 1,000.
- The checkpoint metric is committed compute time as a share of the 24-hour
  budget. Only progress saved by the deadline counts.
  The comparison excludes silent corruption, thermal throttling and the cost of reaching a target loss.
- All results describe scenarios. There are no flight measurements here.

### Radiation inputs

[Project Suncatcher, arXiv:2511.19468](https://arxiv.org/abs/2511.19468)
reports the following radiation inputs.

- [p. 5](https://arxiv.org/pdf/2511.19468#page=5) — ~150 rad/year in a
  650 km sun-synchronous orbit with 10 mm of aluminum shielding.
- [Sec. 4.3](https://arxiv.org/pdf/2511.19468) — ~44 rad per uncorrectable
  memory error (UECC).
- [p. 6](https://arxiv.org/pdf/2511.19468#page=6) — ~17 rad per silent
  data corruption event (SDC).

The simulation adopts the 650 km estimate at lower altitudes. The error
rates come from TPU experiments. Their applicability to HBM4 is unknown.

## Algebraic bounds in Lean

[StarmindBounds.lean](formal/StarmindBounds.lean) contains seven theorems
on conservation and scaling across six topics. They cover projected area,
loss of solar array area at fixed mass, the JPL mass floor, aggregation at
fixed total area and mass, and alumina scaling at 1 and 100 GW. The two
heat pump lemmas give one sanity identity + one numeric Carnot bound
for a lift from 350 K to 450 K.

The proofs check integer inequalities under the stated assumptions.
Their scope excludes empirical validation of the inputs and verification
of the Rust and WebAssembly implementations.

Run `lean formal/StarmindBounds.lean` from the repository root with Lean 4.33.0.
The file uses Lean's built-in libraries without Mathlib, custom axioms or
`sorry` placeholders.

## Run the tests

With stable Rust and Cargo installed, run this from the repository root.

```sh
cargo test --workspace --offline
```

The two crates use only the Rust standard library. The 36 original tests cover physics
(6), thermal control (8), cluster faults (8), OrbitDual (6) and the viewer (8).
V2 adds 10 fleet, 8 attitude and 2 JSON tests, for **56 total**.
One native benchmark checks a 16.6 ms frame budget. It depends on CPU speed
and load, and does not measure browser rendering.

## Open the browser demo

With Node.js 18 or newer, run the local server from the repository root.

```sh
node serve.mjs
```

Open [the viewer](http://127.0.0.1:8000/) in any modern browser. Drag the
useful IT power slider from 1 to 175 GW, switch mass models, click any fleet
cell for its datasheet, or scroll to the twilight BRDF section and the live
SHA-256 verification block. The demo requires neither CUDA nor Python.

No sign-in, downloads or build steps are needed after checkout. The browser
loads its assets locally. The source links open external sites on demand.

## Reproduce the comparison

The [cluster test](crates/starmind-mpc/src/saa_diloco_cluster.rs) prints
the full matrix when Cargo test output capture is disabled (`-- --nocapture`).
Each strategy sees the same fault sequence for a given run. The table shows
means over 10 seeds for 1,000 satellites at 575 km and 97.7° inclination.
The stress case adds polar exposure above 60° absolute latitude to bring
the orbit-average dose to ten times nominal.

| Committed compute time over 24 hours | Nominal | Polar stress |
| --- | ---: | ---: |
| Synchronous, 30-minute checkpoints | 0.00% | 0.00% |
| Elastic sync, 2% hot spares | 61.34% | 0.06% |
| Periodic DiLoCo | 95.87% | 89.07% |
| DiLoCo with South Atlantic Anomaly checkpoints | 96.15% | 89.60% |

### What did the full SAA policy add (and equal-cost ablation)?

For each seed we subtracted the periodic DiLoCo result from the SAA-aware
DiLoCo result on the same fault sequence (full policy: predictive schedule +
10 s micro-checkpoints + 30 s warm resume inside SAA, giving **+0.274 pp**
nominal and **+0.526 pp** polar stress). Under an equal-cost ablation
(identical 20 s writes and 180 s recovery for both policies, isolating the
schedule alone), the paired difference drops to **−0.013 pp** (nominal) and
**+0.242 pp** (polar stress) — showing that the nominal headline gain comes
from the faster warm-resume/micro-checkpoint assumptions, not the schedule
alone.

| Paired difference | Nominal | Polar stress |
| --- | ---: | ---: |
| Mean | +0.264 | +0.515 |
| Sample standard deviation | 0.024 | 0.019 |
| Minimum to maximum | +0.240 to +0.322 | +0.482 to +0.544 |
| SAA wins / pairs | 10/10 | 10/10 |

<details>
<summary>Per-seed differences in percentage points</summary>

The trial index is the zero-based loop index in `run_honest_full_matrix`.
Both scenarios use 1,000 satellites and 44 rad/UECC. Each column pairs
strategies within its own scenario.

| Trial | Nominal | Polar stress |
| ---: | ---: | ---: |
| 0 | +0.250602 | +0.531468 |
| 1 | +0.248006 | +0.504509 |
| 2 | +0.263365 | +0.515193 |
| 3 | +0.256648 | +0.543686 |
| 4 | +0.267397 | +0.495209 |
| 5 | +0.322136 | +0.516406 |
| 6 | +0.282285 | +0.507013 |
| 7 | +0.240220 | +0.538363 |
| 8 | +0.253947 | +0.481719 |
| 9 | +0.252604 | +0.518575 |

</details>

The simulator counts silent errors separately. In these runs it counted
1,731.7 per day on average at nominal dose and 17,304.7 under polar stress.
The comparison credits no unfinished work at the end of the day.

The [thermal test](crates/starmind-mpc/src/ai1_leakage_cbf.rs) uses a separate
chip and radiator model. At 558 km and 29° inclination, the controller limits compute power.
It averages 48.73 kW at 160 m² and 123.92 kW at 320 m².
The corresponding maximum junction temperatures are 95.09 °C and 104.20 °C.

## OrbitDual · battery use in eclipse

The [Rust scheduler](crates/starmind-mpc/src/orbit_dual.rs) assigns prefill
to sunlit nodes and sends the key/value cache to nodes in eclipse for decode.
It keeps weights resident. Excluded nodes receive a budget for rollouts
that need later verification (RLVR). Those rollouts earn no training credit.

Each split token costs 16.80 mJ in sunlight plus 4.20 mJ for decode and
0.32 mJ for the optical link in eclipse. That totals 21.32 mJ, slightly
above the 21.00 mJ local cost. The dispatch tests account for every
microjoule, limit transfers and check fallback when a resource runs out.

The following **archived simulation** covered 100 satellites at 558 km,
29° inclination, 320 m² emitting area and a modeled 400 Gbit/s link for 24 h.
The battery column includes system costs. SDC counts silent data corruptions
during training across the constellation.

| Policy and pack per satellite | Battery mJ/eclipse token | Eclipse starvation | Training SDCs | Million tokens/s/sat |
| --- | ---: | ---: | ---: | ---: |
| Equinox thermal only, 1,500 kg | 30.45 | 0.0% | 110 | 5.14 |
| Equinox thermal only, 500 kg | 32.89 | 32.1% | 283 | 5.05 |
| OrbitDual KV + RLVR, 500 kg | 9.36 | 7.8% | 0 | 4.53 |

At equal pack mass the battery energy ratio was 3.5×, with 10.3% lower
throughput. Compared with the 1,500 kg baseline, the smaller pack saved
1,000 kg per satellite by assumption and increased eclipse starvation.
Zero observed training SDCs gives no guarantee of immunity.

A separate 24-hour capacity test replays the thermal power profile at
100 orbital phase offsets with 500 and 1,500 kg packs. It routes nodes
in the South Atlantic Anomaly to rollouts and tests saturated demand
with and without transfers. Unused power does not alter the replay.

The original 24-hour driver was unavailable. The Rust module reconstructs
the slot energy model from its specification. Its tests do not reproduce the
archived throughput, starvation, battery averages or fault counts. The model
assumes instantaneous matching and omits optical acquisition and routing.

## RadPrior · five of eight workers hit by a simulated solar particle event

In the [PyTorch experiment](experiments/radprior-pytorch/), random bfloat16
bit flips drove Coord-Trimmed-Mean to `inf` on one of two seeds.
RadPrior-Nesterov had zero divergences in two seeds. Its O(Nd) aggregation
took 1.61 ms versus 49.50 ms for Coord-Median on an RTX 3070 (30.7× ratio).
This comparison covers aggregation alone.

The supplied prior identified all five targets. With sparse faults (regime C),
trimming gave lower validation loss, 2.9367 versus 3.0027 for RadPrior.
The [recorded results](experiments/radprior-pytorch/results.json) include
each seed. The public rerun uses a different corpus.

## ScaleGuard · retired probe (counterexample confirmed)

The [archived PyTorch probes](experiments/scaleguard-nvfp4-pytorch/README.md)
omitted NVIDIA Blackwell/Rubin NVFP4's global per-tensor FP32 scale factor
(which normalizes the maximum E4M3 block scale to `448`). With the true
NVFP4 FP32 global scale restored, **`0.00%`** of finite E4M3 single-bit flips
can exceed `1.25× max_sc` (structural property, since `448` is the largest
finite E4M3 value; vs 37–44% in the buggy unnormalized probe). Remaining
single-bit effects are `1.03%` NaN (`0x7F`), `12.5%` sign-bit flips, and
local scale jumps on low-magnitude blocks (without exceeding `448`).
Accordingly, ScaleGuard is **retired** as an NVFP4 defense; the archive is
kept solely as a negative record.

## Model inputs and licensing

- [FCC DA 26-1273](https://docs.fcc.gov/public/attachments/DA-26-1273A1.pdf)
  informs the two orbital bands of 550 to 568 km and 565 to 585 km.
- [Jing, chip leakage and temperature](https://doi.org/10.21203/rs.3.rs-11473415/v1)
  motivates the leakage sensitivity sweep around 85 °C.

Original code is available under the [MIT license](LICENSE).
The bundled Three.js modules and OrbitControls retain their [MIT notice](web/vendor/LICENSE).
The day, night and packed Earth textures are credited to
[Solar System Scope](https://www.solarsystemscope.com/textures/) under
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) via
[mrdoob/three.js examples/textures/planets](https://github.com/mrdoob/three.js/tree/dev/examples/textures/planets).
See the [file credits and provenance limits](web/assets/ATTRIBUTION.md).