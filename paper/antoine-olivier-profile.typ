#set page(
  paper: "a4",
  margin: (top: 1.3cm, bottom: 1.15cm, left: 1.25cm, right: 1.25cm),
  footer: context [
    #set text(size: 9.0pt, fill: rgb("#475569"))
    #line(length: 100%, stroke: 0.45pt + rgb("#cbd5e1"))
    #v(2pt)
    #grid(
      columns: (1fr, auto),
      [Antoine Olivier · Independent Researcher (France)],
      [#link("https://orbital-ai-walls.pages.dev")[orbital-ai-walls.pages.dev]],
    )
  ],
)

#let ink = rgb("#0f172a")
#let body = rgb("#334155")
#let muted = rgb("#475569")
#let accent = rgb("#1e40af")
#let accent-soft = rgb("#eff6ff")
#let card-bg = rgb("#f8fafc")
#let rule = rgb("#cbd5e1")

#set text(font: "Segoe UI", size: 10.4pt, fill: body, lang: "en")
#set par(leading: 0.56em, spacing: 0.42em)

#let section-head(label) = block(above: 1.35em, below: 0.6em)[
  #grid(
    columns: (auto, 1fr),
    gutter: 8pt,
    align: horizon,
    text(size: 10.4pt, weight: "bold", fill: accent, tracking: 0.05em)[#upper(label)],
    line(length: 100%, stroke: 0.75pt + rule),
  )
]

#let pill(txt) = box(
  fill: accent-soft,
  inset: (x: 6pt, y: 2pt),
  radius: 2.5pt,
  text(size: 9.4pt, weight: "bold", fill: accent)[#txt],
)

#let kpi(num, label) = block(
  fill: card-bg,
  stroke: (top: 2.5pt + accent, rest: 0.5pt + rgb("#e2e8f0")),
  inset: (x: 6pt, y: 10pt),
  radius: 3pt,
  width: 100%,
)[
  #align(center)[
    #text(size: 20pt, weight: "bold", fill: ink)[#num]
    #v(2pt)
    #text(size: 9.8pt, fill: muted)[#label]
  ]
]

#let rcard(title, tag, metric, b1, b2) = block(
  fill: white,
  stroke: 0.75pt + rule,
  inset: (x: 10pt, y: 10pt),
  radius: 4pt,
  width: 100%,
)[
  #grid(
    columns: (1fr, auto),
    gutter: 4pt,
    align: horizon,
    text(size: 11.4pt, weight: "bold", fill: ink)[#title],
    pill(metric),
  )
  #v(2pt)
  #text(size: 9.6pt, fill: muted)[#tag]
  #v(3.5pt)
  #line(length: 100%, stroke: 0.5pt + rgb("#e2e8f0"))
  #v(3.5pt)
  #set list(marker: text(fill: accent, weight: "bold")[▪], spacing: 0.5em, body-indent: 0.5em)
  - #text(size: 10.0pt)[#b1]
  - #text(size: 10.0pt)[#b2]
]

// ── HEADER WITH HEAD-CENTERED PORTRAIT ──
#block(
  stroke: (left: 4pt + accent),
  inset: (left: 11pt, y: 2pt),
)[
  #grid(
    columns: (auto, 1fr, auto),
    gutter: 11pt,
    align: horizon,
    [
      #box(
        clip: true,
        radius: 6pt,
        stroke: 0.8pt + rule,
        width: 56pt,
        height: 56pt,
        image("antoine-head.jpg", width: 56pt, height: 56pt, fit: "cover"),
      )
    ],
    [
      #text(size: 24pt, weight: "bold", fill: ink, tracking: -0.02em)[Antoine Olivier]
      #v(2pt)
      #text(size: 10.6pt, weight: "medium", fill: accent)[AI Harness Engineering · Multi-Model Evals · Red-Teaming]
      #v(2pt)
      #text(size: 9.3pt, fill: muted)[Independent researcher (France) · Open to Mistral, Google DeepMind, SpaceX & European AI labs]
    ],
    [
      #set text(size: 9.6pt, fill: muted)
      #align(right)[
        #link("mailto:antoineolivier@keplercircle.org")[#text(fill: ink, weight: "medium")[antoineolivier\@keplercircle.org]]\
        #link("https://x.com/_antoineolivier")[#text(fill: ink)[x.com/\_antoineolivier]] · #link("https://github.com/antoine-olivier")[#text(fill: ink)[GitHub]]\
        #link("https://orcid.org/0009-0009-9710-3682")[#text(fill: ink)[ORCID 0009-0009-9710-3682]]
      ]
    ],
  )
]

#v(10pt)

// ── KPI STRIP ──
#grid(
  columns: (1fr, 1fr, 1fr, 1fr),
  gutter: 8pt,
  kpi("105 KB", "Zero-import Rust/WASM"),
  kpi("16.9%", "HARDMath2 key errors"),
  kpi("10,000", "fuzz mutants tested"),
  kpi("4,512", "AZERTY Global installs"),
)

// ── 2×2 CORE SYSTEMS ──
#section-head("Core Verification, Evaluation & Prototyping Systems")

#grid(
  columns: (1fr, 1fr),
  gutter: 9pt,
  row-gutter: 9pt,
  rcard(
    "Orbital AI Walls",
    "Rust/WASM · Lean 4 · 18-Page Paper",
    "57 tests",
    [Coupled orbital compute solver (*0* external crates, *7* Lean 4 bounds, live WebGL2 demo).],
    [Passed *3-family* blind hostile audits (Claude, Gemini, GPT); retired own NVFP4 guard.],
  ),
  rcard(
    "HARDMath2 & ZeroFloat",
    "Independent Benchmark Audit",
    "32/189",
    [Found *32/189* key errors (*91* certs) in NeurIPS 2025 benchmark.],
    [*ZeroFloat-Bench*: 10 exact-arithmetic evaluation families.],
  ),
  rcard(
    "smuggle-graph",
    "Causal Firewall · Inspect AI",
    "0% FPR",
    [Blocked *50/50* covert leaks (*320-case* bench) vs. *0/50* LLM judge.],
    [Caught *31/40* adaptive attacks (*0.092 ms* p95).],
  ),
  rcard(
    "Multi-AI Audit Harness",
    "Sandboxed Multi-Agent Orchestration",
    "0% attack",
    [Kernel isolation, blind cross-model review & anti-cheat release gates.],
    [Actively upgraded; Docker security bench (*0%* attack success).],
  ),
)

// ── VERIFICATION DISCIPLINE ──
#section-head("Verification Discipline & Open Artifacts")

#block(
  fill: accent-soft,
  stroke: (left: 3.5pt + accent, rest: 0.5pt + rgb("#bfdbfe")),
  inset: (x: 12pt, y: 10pt),
  radius: 4pt,
  width: 100%,
)[
  #set list(marker: text(fill: accent, weight: "bold")[▪], spacing: 0.5em, body-indent: 0.5em)
  - #text(size: 10.2pt)[*Blind cross-model review & mutation testing:* Caught an all-green zero-assertion test suite (rebuilt: *1,765* vectors, *12/12* mutants killed) and P0 physics/scaling bugs pre-release.]
  - #text(size: 10.2pt)[*Public failure register (CC BY 4.0):* Owns every claim, control, and release gate; failed hypotheses stay public. AI accelerates coding and auditing; no AI is an author.]
]

// ── PLATFORMS & OPEN SOFTWARE ──
#section-head("Platforms, Formal Primitives & Open Software")

#block(
  fill: card-bg,
  stroke: 0.65pt + rule,
  inset: (x: 12pt, y: 10pt),
  radius: 4pt,
  width: 100%,
)[
  #set list(marker: text(fill: accent, weight: "bold")[▪], spacing: 0.55em, body-indent: 0.5em)
  - #text(size: 10.2pt)[*DiscoverIA (in development):* Scientific collaboration platform uniting reproducible workflows and verified, source-linked tracking of AI-assisted results.]
  - #text(size: 10.2pt)[*RefinementGate (Apache-2.0):* Blocks code or proof edits that silently weaken tests or specs (Z3/Lean 4 · *42/42* Rust tests · *15/15* spec-weakening cases).]
  - #text(size: 10.2pt)[*verify-receipts (MIT):* Signed Ed25519/Merkle execution receipts proving which checks actually ran (*10/10* Lean 4 proofs · *10,000* fuzz mutants).]
  - #text(size: 10.2pt)[*AZERTY Global (EUPL-1.2):* Cross-platform French keyboard (*4,073* Store + *439* SF, Dec 17, 2026); C\#/.NET 10 AOT, *6.75B* chars, *324/325* CLDR languages, 2 Toulouse talks.]
]

// ── AI STACK, VERIFICATION & LANGUAGES ──
#section-head("AI Harnesses, Verification & Languages")

#text(size: 10.2pt)[*AI Harnesses & Models:* Claude Code · Codex · Antigravity · Gemini 4 · Mistral · Ollama]\
#v(4pt)
#text(size: 10.2pt)[*Verification:* Lean 4 (dual kernels incl. Rust `nanoda`) · Z3 SMT · Inspect AI · Docker · Landlock · Ed25519]\
#v(4pt)
#text(size: 10.2pt)[*Languages:* French (native) · English (professional: papers, code & audits in English)]
