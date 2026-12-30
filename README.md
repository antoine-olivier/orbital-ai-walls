# Orbital AI Walls

**Antoine Olivier**, Independent Researcher · *Not affiliated with SpaceX, xAI or NVIDIA*

**[Live interactive physics demo → orbital-ai-walls.pages.dev](https://orbital-ai-walls.pages.dev)** · **[17-page technical paper (PDF) → web/orbital-ai-walls.pdf](web/orbital-ai-walls.pdf)**

![Orbital AI hits a wall](web/assets/share.jpg)

Can gigawatt-scale AI datacenters run in Earth orbit? This repository ships a **105 KB zero-import Rust/WebAssembly physics engine** (`web/starmind_wasm.wasm`), **56 Rust tests**, **7 machine-checked Lean 4 bounds** (`formal/StarmindBounds.lean`), a **17-page LaTeX paper** (`paper/`), and an interactive **WebGL2 / HTML5** web demo (`web/`). Zero cloud APIs.

## Headline Results

- **Baseline LEO ceiling (`3.61 GW`, aluminium frame, 5-year turnover, 13.58 kg/kW effective):** Stratospheric re-entry alumina (`10,000 t/yr` benchmark) binds before launch capacity (`33.2 GW`).
- **Best-case LEO ceiling (`18.0 GW`, optimistic mass + CFRP structure + modular ORU servicing + cooperative slots):** Combining carbon-fibre frames and modular replacement pushes the alumina wall to `18.0 GW` (`7.15 GW` under NASA JPL low `34 kg/kW`, `6.08 GW` under EU ASCEND `40–115 kg/kW`, `4.13 GW` under NASA JPL high `59 kg/kW`).
- **100 GW & 175 GW:** **`0 / 28`** orbital architectures pass across all four mass studies.
- **Sun–Earth L1 (`4.77×` tanker multiplier):** Escaping atmospheric re-entry via L1 requires `3.77` LEO refueling tankers per payload ship (`Δv = 3.5 km/s`, `Isp = 380 s`, `10%` boil-off), cutting L1 launch capacity to `7.11 GW` (`2.78 GW` at `34 kg/kW`), imposing `9.98 s` pure light-speed RTT, and capping fleet optical downlink at `111.6 Gbit/s` (scaled `1/r²` from NASA Psyche DSOC).
- **Vacuum heat & telescope glare:** Bare 350 K radiator area (`2.557 km²/GW`) is modeled as a real mass penalty (`+0.284 kg/kW` at `5 kg/m²`), never a binary veto. Rubin `V > 7` twilight glare is solvable via dark visors (`1.04%` power loss) or mirror films (`0%` loss).

Full methodology, equations, and caveats: **[v2-report.md](v2-report.md)** and **[web/orbital-ai-walls.pdf](web/orbital-ai-walls.pdf)**.

## Repository Map

| Path | Role |
| --- | --- |
| [`crates/starmind-mpc/`](crates/starmind-mpc/) | Pure-std Rust physics engine (Pareto fleet solver, twilight BRDF, thermal controller, 46 tests) |
| [`crates/starmind-wasm/`](crates/starmind-wasm/) | Zero-import `wasm32-unknown-unknown` target + 10 viewer/interface tests |
| [`web/`](web/) | Static interactive demo (`index.html`, `js/`, `assets/`, `starmind_wasm.wasm`, `orbital-ai-walls.pdf`) |
| [`formal/StarmindBounds.lean`](formal/StarmindBounds.lean) | 7 standalone machine-checked Lean 4.33.0 integer bounds (zero Mathlib, zero `sorry`) |
| [`paper/`](paper/) | 17-page LaTeX v6 paper (`body.tex`, `main-journal.tex`, `main-human.tex`, 30 verified BibTeX refs) |
| [`v2-report.md`](v2-report.md) | Engineering specification, test matrix, and WASM JSON API contract |

## Verify Offline (Zero Network)

```bash
cargo test --workspace --offline     # 56/56 Rust tests (zero external crates)
node verify-v2.mjs                   # Verify shipped 105 KB WASM binary offline
sha256sum web/starmind_wasm.wasm     # Expected: 5DE7B5BC892DA5A4EA96E8FE67CCBE46C80043A866D1D2D6E684ED27378577C6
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

Offline checks cover the shipped fleet/optical WASM engine, Rust unit tests, and Lean 4 arithmetic bounds. Historical GPU fault-injection probes (ScaleGuard-NVFP4, retired after restoring true per-tensor FP32 scale normalization where `max = 448` bounds finite E4M3 single-bit flips structurally) are documented in the paper as negative results and their raw training artifacts are not bundled in this repository.

## Scope & Limits

- **No MW/GW orbital compute flight data:** Only kW-class in-orbit testbeds (such as China's 12-satellite Three-Body Computing cluster) have flown. All gigawatt figures are first-principles parametric scenarios.
- **Unscreened ground anchor:** The terrestrial reference counts grid GW only (no land, water, or interconnect constraints) and is excluded from all orbital pass counts (`0/28`–`19/28`).
- **Live WASM vs. sampled visuals:** The 28-design matrix, wall ceilings, stress-test toggles, and BRDF optics run live in `web/starmind_wasm.wasm`. The 3D globe and re-entry/L1 canvases sample positions for legibility; the 100,000-orbit propagation benchmark is exercised in `verify-v2.mjs` and Rust tests.
- **Lean 4 scope:** The 7 theorems verify standalone integer inequalities under their stated hypotheses; they are not formally extracted to the Rust/WASM binaries.

## Archived V1/V1.5 Modules

For transparency, `crates/starmind-mpc/src/` retains earlier exploratory modules (`saa_diloco_cluster.rs`, `ai1_leakage_cbf.rs`, `orbit_dual.rs`) covered by the 56 Rust tests. They are exploratory simulation archives, not flight hardware claims.

## Licensing & Credits

- Original code and paper sources: **[MIT License](LICENSE)**.
- Self-hosted fonts (`IBM Plex Sans` / `IBM Plex Mono`, SIL OFL 1.1) and Earth/cloud textures (NASA Blue/Black Marble & Solar System Scope MODIS clouds, CC BY 4.0): see **[web/assets/CREDITS.txt](web/assets/CREDITS.txt)** and **[web/assets/OFL.txt](web/assets/OFL.txt)**.
