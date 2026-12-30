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

#set text(font: "Segoe UI", size: 10.3pt, fill: body, lang: "en")
#set par(leading: 0.56em, spacing: 0.42em)

#let section-head(label) = block(above: 1.3em, below: 0.58em)[
  #grid(
    columns: (auto, 1fr),
    gutter: 8pt,
    align: horizon,
    text(size: 10.3pt, weight: "bold", fill: accent, tracking: 0.05em)[#upper(label)],
    line(length: 100%, stroke: 0.75pt + rule),
  )
]

#let pill(txt) = box(
  fill: accent-soft,
  inset: (x: 6pt, y: 2pt),
  radius: 2.5pt,
  text(size: 9.3pt, weight: "bold", fill: accent)[#txt],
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
    #text(size: 9.6pt, fill: muted)[#label]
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
  #text(size: 9.5pt, fill: muted)[#tag]
  #v(3.5pt)
  #line(length: 100%, stroke: 0.5pt + rgb("#e2e8f0"))
  #v(3.5pt)
  #set list(marker: text(fill: accent, weight: "bold")[▪], spacing: 0.48em, body-indent: 0.5em)
  - #text(size: 9.9pt)[#b1]
  - #text(size: 9.9pt)[#b2]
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
  kpi("0 / 28", "orbital AI designs pass 100 GW"),
  kpi("16.9%", "broken NeurIPS math keys"),
  kpi("10,000", "fuzz mutants verified"),
  kpi("4,500+", "AZERTY Global installs"),
)

// ── 2×2 CORE SYSTEMS ──
#section-head("Core Evaluation, Verification & Prototyping Projects")

#grid(
  columns: (1fr, 1fr),
  gutter: 9pt,
  row-gutter: 9pt,
  rcard(
    "Orbital AI Walls",
    "Gigawatt Orbital Compute Study · Rust/WASM & WebGL2",
    "18-page paper",
    [Modeled physical limits of gigawatt orbital AI (*0/28* pass at 100 GW; LEO caps at *2.1–10.7 GW*, L1 at *4.1 GW*).],
    [Shipped *105 KB* zero-import Rust/WASM simulator (*57* tests, *7* Lean 4 bounds); hardened via 3-family blind AI audits.],
  ),
  rcard(
    "HARDMath2 & ZeroFloat",
    "AI Math Benchmark Audit & Exact-Arithmetic Eval",
    "32/189 errors",
    [Audited a NeurIPS 2025 math benchmark, exposing *32/189* broken answer keys (*16.9%*, *91* machine-checked certs).],
    [Built *ZeroFloat-Bench*: *10* exact-arithmetic evaluation families designed to defeat LLM memorization.],
  ),
  rcard(
    "smuggle-graph",
    "AI Agent Data-Exfiltration Firewall · Inspect AI",
    "0% FPR",
    [Built a causal firewall blocking *50/50* covert data leaks in AI agents (*320-case* bench) vs. *0/50* for an LLM judge.],
    [Caught *31/40* adaptive prompt-injection / exfiltration attacks at *0.092 ms* p95 latency.],
  ),
  rcard(
    "Multi-AI Audit Harness",
    "Sandboxed Multi-Agent Orchestration & Red-Teaming",
    "0% attack",
    [Built a sandboxed multi-model workflow pitting Claude, Gemini & GPT in blind hostile reviews with anti-cheat gates.],
    [Enforces kernel isolation and deterministic release gates; *0%* attack success on Docker security benchmark.],
  ),
)

// ── VERIFICATION DISCIPLINE ──
#section-head("Verification Discipline & Public Rigor")

#block(
  fill: accent-soft,
  stroke: (left: 3.5pt + accent, rest: 0.5pt + rgb("#bfdbfe")),
  inset: (x: 12pt, y: 9.5pt),
  radius: 4pt,
  width: 100%,
)[
  #set list(marker: text(fill: accent, weight: "bold")[▪], spacing: 0.48em, body-indent: 0.5em)
  - #text(size: 10.0pt)[*Blind cross-model review & mutation testing:* Caught an all-green zero-assertion test suite (rebuilt: *1,765* vectors, *12/12* mutants killed) and critical physics/scaling bugs before public release.]
  - #text(size: 10.0pt)[*Public failure register (CC BY 4.0):* I own every claim, test, and release gate; failed ideas (like my own NVFP4 guard) stay public. AI accelerates coding and auditing; no AI is an author.]
]

// ── PLATFORMS & OPEN SOFTWARE ──
#section-head("Open Tools, Verification Primitives & Flagship Product")

#block(
  fill: card-bg,
  stroke: 0.65pt + rule,
  inset: (x: 12pt, y: 9.5pt),
  radius: 4pt,
  width: 100%,
)[
  #set list(marker: text(fill: accent, weight: "bold")[▪], spacing: 0.52em, body-indent: 0.5em)
  - #text(size: 10.0pt)[*DiscoverIA (in development):* Open scientific collaboration platform uniting reproducible workflows with source-linked tracking of AI-assisted results.]
  - #text(size: 10.0pt)[*RefinementGate (Apache-2.0):* Automated CI gate blocking AI edits that silently weaken tests or formal specs (Z3/Lean 4 · *42/42* Rust tests · *15/15* spec-weakening cases caught).]
  - #text(size: 10.0pt)[*verify-receipts (MIT):* Cryptographically signed (Ed25519/Merkle) execution receipts proving which tests and proofs actually ran (*10/10* Lean 4 proofs · *10,000* fuzz mutants).]
  - #text(size: 10.0pt)[*AZERTY Global (EUPL-1.2, 2017–2026):* Modern French keyboard standard fixing Windows legacy AZERTY (*4,500+* installs across Windows, macOS & Linux; built from a *6.75B*-character corpus; 2 Toulouse talks).]
]

// ── AI STACK, VERIFICATION & LANGUAGES ──
#section-head("AI Harnesses, Verification Stack & Languages")

#text(size: 10.0pt)[*AI Harnesses & Models:* Claude Code · Codex · Antigravity · Gemini 4 · Mistral · Ollama]\
#v(4pt)
#text(size: 10.0pt)[*Verification & Sandboxing:* Lean 4 (dual kernels incl. Rust `nanoda`) · Z3 SMT · Inspect AI · Docker · Landlock · Ed25519]\
#v(4pt)
#text(size: 10.0pt)[*Languages:* French (native) · English (professional: papers, code & technical audits in English)]
