'use strict';

/*
 * Everything numeric. Every figure on the page is read from
 * ./starmind_wasm.wasm, or recovered by probing it. The constants here are
 * labels, input ranges and defaults, never results.
 */

const WASM_URL = './starmind_wasm.wasm';

const ORBITS = [
  { regime: 'Ddsso550', name: 'Dawn–dusk SSO', note: 'Rides the day–night line. Modeled as always sunlit.' },
  { regime: 'DualLayerMilp', name: 'Dual layer', note: 'Same mass as dawn–dusk, cheaper to deploy, with a slower link.' },
  { regime: 'LeoEquatorial30', name: '30° LEO', note: 'Loses sunlight every orbit, so it carries extra battery and panel mass.' },
  { regime: 'L1Heliocentric', name: 'Sun–Earth L1', note: 'No re-entry and no trail in the sky. Tankers use up the launch budget.' },
];
const MODELS = [
  'Optimistic (FCC 4 t / 22.9 kg/kW)',
  'Turyshev et al. low (34 kg/kW)',
  'Turyshev et al. high (59 kg/kW)',
  'ASCEND secondary (40–115 kg/kW)',
];

const CAUSES = {
  alumina: { bit: 1, giant: 'Alumina dust', word: 'alumina', long: 're-entry alumina', wall: 'climate' },
  launch: { bit: 2, giant: 'Launch capacity', word: 'launch', long: 'launch capacity', wall: 'logistics' },
  many: { bit: 4, giant: 'Crowded sky', word: 'too many', long: 'the object count', wall: 'rubin' },
  wide: { bit: 8, giant: 'Too wide', word: 'too wide', long: 'apparent width', wall: 'rubin' },
  link: { bit: 16, giant: 'Laser link', word: 'link', long: 'the L1 laser link', wall: 'link' },
  thermal: { bit: 32, giant: 'Heat', word: 'thermal', long: 'heat rejection', wall: 'thermal' },
};
const CAUSE_KEYS = Object.keys(CAUSES);

const SURFACES = [
  { name: 'Bare solar panel', mode: 2 },
  { name: 'Dark visor (VisorSat)', mode: 0 },
  { name: 'Mirror film', mode: 1 },
  { name: 'Custom coating', mode: 3 },
];
const CUSTOM = 3;

const GW_MIN = 1;
const GW_MAX = 175;
const TICKS = [1, 2, 5, 10, 20, 50, 100, 175];
const FLAG = { oru: 1, cfrp: 2, slots: 4 };
// Normalized slot distances. They meet 2 × d_pert ≤ d_const − d_slot.
const SLOTS = { d_const: 4, d_slot: 1, d_pert: 1 };
const FLEET_DEFAULTS = { model: 0, flags: 7, gamma: 0, au: 0.01 };
const SKY_DEFAULTS = { elev: 30, dep: 6 };
// The fleet on screen: the 175 kW class, second size in the catalogue.
const SHOWN = { orbit: 0, size: 1 };

/* ------------------------------------------------------------- Helpers */

const $ = (id) => document.getElementById(id);
const clamp = (x, lo, hi) => Math.min(hi, Math.max(lo, x));

function h(tag, props = {}, ...children) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (v === undefined || v === null || v === false) continue;
    if (k === 'class') el.className = v;
    else el.setAttribute(k, v === true ? '' : v);
  }
  el.append(...children.flat().filter((c) => c !== null && c !== undefined && c !== false));
  return el;
}
function s(tag, attrs = {}, ...children) {
  const el = document.createElementNS('http://www.w3.org/2000/svg', tag);
  for (const [k, v] of Object.entries(attrs)) if (v !== null && v !== undefined) el.setAttribute(k, v);
  el.append(...children.flat().filter(Boolean));
  return el;
}

const formats = new Map();
function fmt(x, options) {
  const loc = typeof I18N !== 'undefined' ? I18N.t().locale : 'en-US';
  const key = loc + JSON.stringify(options);
  if (!formats.has(key)) formats.set(key, new Intl.NumberFormat(loc, options));
  return formats.get(key).format(x).replace('-', '−');
}
const int = (x) => fmt(Math.round(x) || 0, { maximumFractionDigits: 0 });
const fix = (x, n) => fmt(x, { minimumFractionDigits: n, maximumFractionDigits: n });
const upTo = (x, n) => fmt(x, { maximumFractionDigits: n });
const sig = (x, n = 3) => fmt(x, { maximumSignificantDigits: n });
const pct = (x, n = 1) => `${fix(x * 100, n)}%`;
const gwLimit = (gw) => (gw >= 100 ? int(gw) : fix(gw, 1));
const gwShort = (gw) => (gw >= 20 ? int(gw) : upTo(gw, 1));
const unitText = (kw) => (kw >= 1000 ? `${sig(kw / 1000)} MW` : `${sig(kw)} kW`);
function list(words) {
  if (words.length < 2) return words.join('');
  return `${words.slice(0, -1).join(', ')} and ${words.at(-1)}`;
}
/** A number that remembers the call it came from. */
function live(text, path, raw) {
  return h('data', { class: 'live', value: String(raw), 'data-path': path }, text);
}

/* The power scale is logarithmic. */
const toUnit = (gw) => Math.log(gw / GW_MIN) / Math.log(GW_MAX / GW_MIN);
const fromUnit = (t) => GW_MIN * (GW_MAX / GW_MIN) ** t;
function snapPower(gw) {
  const tick = TICKS.find((t) => Math.abs(Math.log(gw / t)) < 0.012);
  if (tick) return tick;
  const step = gw < 10 ? 10 : gw < 100 ? 5 : 1;
  return clamp(Math.round(gw * step) / step, GW_MIN, GW_MAX);
}

/* -------------------------------------------------------------- Engine */

class Engine {
  constructor(module, instance, bytes) {
    this.module = module;
    this.x = instance.exports;
    this.bytes = bytes;
    this.decoder = new TextDecoder();
    this.last = {};
  }

  static async load(url) {
    const response = await fetch(url);
    if (!response.ok) throw new Error(`${url} answered ${response.status}`);
    const bytes = await response.arrayBuffer();
    const module = await WebAssembly.compile(bytes);
    return new Engine(module, await WebAssembly.instantiate(module, {}), bytes);
  }

  // The buffer is read again after each call because memory can grow.
  read(pointer) {
    return this.decoder.decode(new Uint8Array(this.x.memory.buffer, pointer, this.x.v2_json_len()));
  }

  paretoArgs({ gw, model, flags, gamma, au }) {
    return [gw, model, flags, gamma, au, SLOTS.d_const, SLOTS.d_slot, SLOTS.d_pert];
  }

  pareto(q) {
    const out = JSON.parse(this.read(this.x.pareto_json(...this.paretoArgs(q))));
    if (out.error) throw new Error(out.error);
    return out;
  }

  brdf(mode, elev, dep, budget, c) {
    const o = mode === CUSTOM && c ? c : { d: 0, albedo: 0, f0: 0, n: 0, m: 0 };
    const out = JSON.parse(this.read(this.x.brdf_json(mode, elev, dep, budget, o.d, o.albedo, o.f0, o.n, o.m)));
    if (out.error) throw new Error(out.error);
    return out;
  }

  /** Timed call, kept for "Check it yourself". */
  record(kind, label, run) {
    const start = performance.now();
    const data = run();
    this.last[kind] = { label, data, ms: performance.now() - start, bytes: this.x.v2_json_len() };
    return data;
  }
}

let engine;
const probe = {};

const orbitDesigns = (data, orbit) =>
  data.designs.map((d, index) => ({ d, index })).filter(({ d }) => d.regime === ORBITS[orbit].regime);
const orbital = (data) => data.designs.filter((d) => ORBITS.some((o) => o.regime === d.regime));

/** Smallest input in [lo, hi] for which test() is true. */
function bisect(lo, hi, test, steps = 48) {
  for (let i = 0; i < steps; i++) {
    const mid = (lo + hi) / 2;
    if (test(mid)) hi = mid;
    else lo = mid;
  }
  return hi;
}

function probeThresholds() {
  const base = { ...FLEET_DEFAULTS };
  const at = (gw, orbit, size) => orbitDesigns(engine.pareto({ ...base, gw }), orbit)[size].d;
  const small = engine.pareto({ ...base, gw: GW_MIN });
  const large = engine.pareto({ ...base, gw: GW_MAX });

  // Nominal unit sizes: rounding vanishes at the largest fleet.
  probe.sizes = orbitDesigns(large, 0).map(({ d }) => Number(d.unit_kw.toPrecision(3)));
  // Panel area of one satellite on screen.
  const one = orbitDesigns(large, SHOWN.orbit)[SHOWN.size].d;
  probe.panel = one.a_pv / one.n_obj;

  // Units rejected by the optical screen even in the smallest fleet are too wide.
  probe.wide = ORBITS.map((_, o) => orbitDesigns(small, o).map(({ d }) => d.walls.rubin));
  const spans = orbitDesigns(small, 0).map(({ d }) => ({ span: d.theta_arcsec, wide: d.walls.rubin }));
  probe.widestPass = Math.max(...spans.filter((x) => !x.wide).map((x) => x.span));
  probe.narrowestFail = Math.min(...spans.filter((x) => x.wide).map((x) => x.span));

  // Object count and alumina rate at the exact point where each flag flips.
  const countGw = bisect(GW_MIN, GW_MAX, (gw) => at(gw, 0, 0).walls.rubin);
  probe.objects = at(countGw, 0, 0).n_obj;
  const aluminaGw = bisect(GW_MIN, GW_MAX, (gw) => at(gw, 0, 3).walls.climate);
  probe.alumina = at(aluminaGw, 0, 3).al2o3_gg_year;

  // L1 keeps the baseline radiator. LEO pays for the extra area in mass.
  const leo = orbitDesigns(small, 0)[0].d;
  const l1 = orbitDesigns(small, 3)[0].d;
  probe.radiator = l1.a_rad / (small.target_gw * 1e6);
  probe.areal = (leo.mass_kg - l1.mass_kg) / (leo.a_rad - l1.a_rad);

  probe.altitude = engine.brdf(2, 90, SKY_DEFAULTS.dep, 0).range_m;
}

/** Magnitude target and power budget used by the dead-zone diagnostic. */
function probeSky() {
  const flat = (m) => engine.brdf(CUSTOM, SKY_DEFAULTS.elev, SKY_DEFAULTS.dep, 0, { d: 1, albedo: 1, f0: 0, n: 0, m });
  const m = bisect(0, 20, (x) => flat(x).min_net_loss === 0, 26);
  probe.magnitude = flat(m).points[0].v;
  // The grid holds whole degrees plus one extra tilt: the power budget itself.
  const extra = engine.brdf(2, SKY_DEFAULTS.elev, SKY_DEFAULTS.dep, 1).points
    .find((p) => Math.abs(p.theta_deg - Math.round(p.theta_deg)) > 1e-6);
  probe.budget = extra ? extra.pv_loss : null;
}

/** Power at which the last orbital design of a mass model fails. */
function wallOf(q) {
  const none = (gw) => !orbital(engine.pareto({ ...q, gw })).some((d) => d.walls.passes);
  if (none(GW_MIN)) return GW_MIN;
  if (!none(GW_MAX)) return Infinity;
  return bisect(GW_MIN, GW_MAX, none, 26);
}

/** Screens a design fails, by name. */
function failing(d, orbit, size) {
  const out = [];
  if (d.walls.climate) out.push('alumina');
  if (d.walls.logistics) out.push('launch');
  if (d.walls.rubin) {
    if (d.n_obj >= probe.objects) out.push('many');
    if (probe.wide[orbit][size]) out.push('wide');
  }
  if (d.walls.link) out.push('link');
  if (d.walls.thermal) out.push('thermal');
  return out;
}

/** First power at which each design fails each screen, for given settings. */
function searchLimits(q) {
  const signature = (gw) => {
    const data = engine.pareto({ ...q, gw });
    return ORBITS.flatMap((_, o) => orbitDesigns(data, o)
      .map(({ d }, i) => failing(d, o, i).reduce((bits, c) => bits | CAUSES[c].bit, 0)));
  };
  const n = probe.sizes.length;
  const cells = ORBITS.map(() => probe.sizes.map(() => ({})));
  const mark = (index, bits, gw) => {
    const cell = cells[Math.floor(index / n)][index % n];
    for (const c of CAUSE_KEYS) if (bits & CAUSES[c].bit && !(c in cell)) cell[c] = gw;
  };
  const refine = (lo, hi, a, b) => {
    if (a.every((bits, i) => bits === b[i])) return;
    if (hi / lo < 1.0002) { b.forEach((bits, i) => mark(i, bits & ~a[i], hi)); return; }
    const mid = Math.sqrt(lo * hi);
    const m = signature(mid);
    refine(lo, mid, a, m);
    refine(mid, hi, m, b);
  };
  let lo = GW_MIN;
  let a = signature(lo);
  a.forEach((bits, i) => mark(i, bits, 0)); // already failing at the smallest fleet
  const steps = 16;
  for (let k = 1; k <= steps; k++) {
    const hi = k === steps ? GW_MAX : GW_MAX ** (k / steps);
    const b = signature(hi);
    refine(lo, hi, a, b);
    lo = hi;
    a = b;
  }
  return cells.map((row) => row.map((cell) => {
    const order = Object.entries(cell).sort((x, y) => x[1] - y[1]);
    return { by: cell, first: order.length ? order[0][1] : Infinity, cause: order.length ? order[0][0] : null };
  }));
}

/** Best dimming available at each tilt, over every roll the module kept. */
function bestByTilt(points) {
  const best = new Map();
  const gain = (p) => p.delta_mag ?? Infinity;
  for (const p of points) {
    const key = p.theta_deg.toFixed(4);
    if (!best.has(key) || gain(p) > gain(best.get(key))) best.set(key, p);
  }
  return [...best.values()].sort((a, b) => a.theta_deg - b.theta_deg);
}
