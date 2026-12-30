# Orbital AI Walls

**Antoine Olivier**, Independent Researcher · *Not affiliated with SpaceX, xAI or NVIDIA*

**[Live interactive physics demo → orbital-ai-walls.pages.dev](https://orbital-ai-walls.pages.dev)** · **[18-page technical paper (PDF) → web/orbital-ai-walls.pdf](web/orbital-ai-walls.pdf)**

![Orbital AI hits a wall](web/assets/share.jpg)

Can gigawatt-scale AI datacenters run in Earth orbit? This repository ships a **105 KB zero-import Rust/WebAssembly physics engine** (`web/starmind_wasm.wasm`), **57 Rust tests** (35 on the active V2 solver + WASM interface, 22 on archived V1/V1.5 modules), **7 standalone Lean 4 integer bounds** (`formal/StarmindBounds.lean`), a **18-page LaTeX paper** (`paper/`), and an interactive **WebGL2 / HTML5** web demo (`web/`). Zero cloud APIs.

## Headline Results

- **Baseline LEO ceiling (`2.14 GW`, aluminum frame, 5-year turnover, `4,000 kg / 175 kW = 22.86 kg/kW` bottom-up dry-mass benchmark):** Under complete oxidation and an assumed `10,000 t/yr` stratospheric alumina budget, re-entry alumina binds before baseline launch capacity (`7.89 GW`).
- **Best-case LEO ceiling (`10.7 GW`, `22.86 kg/kW` + CFRP structure + modular ORU servicing):** Combining `27%` Al carbon-fiber frames and `2.5x` modular replacement lifts the alumina ceiling to `10.7 GW` vs `19.7 GW` launch capacity (`7.18 GW` under Turyshev et al. 2026 low `34 kg/kW`, `6.10 GW` under ASCEND secondary `40–115 kg/kW`, `4.14 GW` under Turyshev et al. 2026 high `59 kg/kW`). Cooperative slots reduce the internal collision index but do not move any wall. Note: if net alumina oxidation yield drops below `54.3%`, launch cadence binds before alumina.
- **100 GW & 175 GW:** **`0 / 28`** orbital architectures pass across all four mass models (already failing launch logistics at `100 GW`).
- **Sun–Earth L1 (`4.77×` tanker multiplier):** Escaping satellite re-entry via L1 requires `3.77` LEO refueling tankers per `100 t` payload ship (`Δv = 3.5 km/s`, `Isp = 380 s`, `10%` boil-off margin), cutting L1 launch capacity to `4.14 GW` with modular ORU servicing (`1.65 GW` without ORU; `2.78 GW` / `1.11 GW` at `34 kg/kW`), imposing `9.98 s` pure light-speed RTT, and giving a `111.6 Gbit/s` **single-terminal** optical downlink baseline (ideal `1/r²` scaling from NASA Psyche DSOC; higher aggregate throughput requires parallel terminals).
- **Vacuum heat & twilight glare:** Bare 350 K emitting radiator area (`2.557 km²/GW`, or `1.28 km²/GW` double-sided physical panel = `6.39 kg/kW` at `5 kg/m²` panel) is built directly into the `22.86 kg/kW` bottom-up mass budget (and charged incrementally at `+0.142 kg/kW` above JPL's `2.50 m²/kW` emitting baseline for the heavier models), never a binary veto. On an `840 m²` facet at `30°` elevation / `6°` solar depression, meeting Rubin `V > 7` costs `57.7%` net power for bare panels and `45.5%` even with area-scaled VisorSat diffuse darkening (both exceeding the `30%` budget); directional mirror films cut the `30°/6°` penalty to `0%` (`1.4%` at `45°/6°`) at the cost of bright off-axis specular glints.

Full methodology, equations, and caveats: **[v2-report.md](v2-report.md)** and **[web/orbital-ai-walls.pdf](web/orbital-ai-walls.pdf)**.

## Repository Map

| Path | Role |
| --- | --- |
| [`crates/starmind-mpc/`](crates/starmind-mpc/) | Pure-std Rust physics engine (Pareto fleet solver, twilight BRDF, thermal controller, 47 tests) |
| [`crates/starmind-wasm/`](crates/starmind-wasm/) | Zero-import `wasm32-unknown-unknown` target + 10 viewer/interface tests |
| [`web/`](web/) | Static interactive demo (`index.html`, `js/`, `assets/`, `starmind_wasm.wasm`, `orbital-ai-walls.pdf`) |
| [`formal/StarmindBounds.lean`](formal/StarmindBounds.lean) | 7 standalone Lean 4.33.0 integer sanity checks (zero Mathlib, zero `sorry`) |
| [`paper/`](paper/) | 18-page LaTeX v6 paper (`body.tex`, `main-journal.tex`, `main-human.tex`, 30 BibTeX refs) |
| [`v2-report.md`](v2-report.md) | Engineering specification, test matrix, and WASM JSON API contract |

## Verify Offline (Zero Network)

```bash
cargo test --workspace --offline     # 57/57 Rust tests (zero external crates)
node verify-v2.mjs                   # Verify shipped 105 KB WASM binary offline
sha256sum web/starmind_wasm.wasm     # Expected: F27C632F153B6A3A074464EDE9312F17F0A33093838AE042F4E67A2CE20F4980
lean formal/StarmindBounds.lean      # Optional: verify 7 Lean 4.33.0 bounds
```

To rebuild the WASM binary from source and verify the freshly compiled output:

```bash
cargo build --offline --release -p starmind-wasm --target wasm32-unknown-unknown
node verify-v2.mjs target/wasm32-unknown-unknown/release/starmind_wasm.wasm
```

To open the interactive demo locally (Node.js 18+):

```bash
node serve.mjs                       # Opens at http://127.0.0.1:8000/
```

Offline checks cover the shipped fleet/optical WASM engine, Rust unit tests, and Lean 4 integer bounds. Historical GPU fault-injection probes (ScaleGuard-NVFP4, retired because it missed in-range bit flips once NVIDIA's per-tensor FP32 scale normalization was restored) are documented in the paper as archived negative results and their raw training artifacts are not bundled in this repository.

## Scope & Limits

- **No MW/GW orbital compute flight data:** Only kW-class in-orbit testbeds (such as China's 12-satellite Three-Body Computing cluster) have flown. All gigawatt figures are first-principles parametric scenarios.
- **Unscreened ground anchor:** The terrestrial reference counts grid GW only (no land, water, or interconnect constraints) and is excluded from all orbital pass counts (`0/28`–`19/28`).
- **Live WASM vs. sampled visuals:** The 28-design matrix, wall ceilings, stress-test toggles, and BRDF optics run live in `web/starmind_wasm.wasm`. The 3D globe and re-entry/L1 canvases sample positions for legibility; the 100,000-orbit propagation benchmark is exercised in `verify-v2.mjs` and Rust tests.
- **Lean 4 scope:** The 7 theorems verify standalone integer inequalities under their stated hypotheses; they are not formally extracted to the Rust/WASM binaries.

## Archived V1/V1.5 Modules

For transparency, `crates/starmind-mpc/src/` retains earlier exploratory modules (`saa_diloco_cluster.rs`, `ai1_leakage_cbf.rs`, `orbit_dual.rs`) covered by the 57 Rust tests. They are exploratory simulation archives, not flight hardware claims.

## Licensing & Credits

- Original code and paper sources: **[MIT License](LICENSE)**.
- Self-hosted fonts (`IBM Plex Sans` / `IBM Plex Mono`, SIL OFL 1.1) and Earth/cloud textures (NASA Blue/Black Marble & Solar System Scope MODIS clouds, CC BY 4.0): see **[web/assets/CREDITS.txt](web/assets/CREDITS.txt)** and **[web/assets/OFL.txt](web/assets/OFL.txt)**.
