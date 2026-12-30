'use strict';

const state = {
  gw: 10,
  ...FLEET_DEFAULTS,
  pick: { orbit: 0, size: SHOWN.size },
  ...SKY_DEFAULTS,
  surface: 0,
  custom: null,
  tilt: 0,
};
const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
let orbitScene = null;
let duskScene = null;

/* --------------------------------------------------------------- Fleet */

let fleet = null;
let limits = null;
let walls = [];
let limitsKey = '';
const cells = [];

const callLabel = () => `pareto_json(${engine.paretoArgs(state).join(', ')})`;
const settings = (model = state.model) => ({ model, flags: state.flags, gamma: state.gamma, au: state.au });

function computeLimits() {
  const key = JSON.stringify(settings());
  if (key === limitsKey) return;
  limits = searchLimits(settings());
  walls = MODELS.map((_, model) => wallOf(settings(model)));
  limitsKey = key;
  renderWalls();
}

function giant(el, value, unit) {
  el.replaceChildren(value, ...(unit ? [h('small', {}, unit)] : []));
}

/** Notches on the rail, one per mass model, and the wall in the title. */
function renderWalls() {
  const spot = (gw) => `${toUnit(clamp(gw, GW_MIN, GW_MAX)) * 100}%`;
  $('notches').replaceChildren(...walls.map((gw, i) => {
    if (!Number.isFinite(gw)) return '';
    const notch = h('i', { class: `notch${i === state.model ? ' on' : ''}` });
    notch.style.left = spot(gw);
    return notch;
  }));
  const tr = I18N.t();
  $('power-slider').style.setProperty('--wall', spot(walls[state.model]));
  document.querySelectorAll('#models .pick-note').forEach((note, i) => {
    note.replaceChildren(...(Number.isFinite(walls[i]) ? [tr.pickHitsWall(gwLimit(walls[i]))] : [tr.pickNoCeiling]));
  });
  renderWallChart();
  renderStressTest();
  rollWall(walls[state.model]);
}

let sensCacheKey = '';
let sensCache = [];
const SENS_CONFIGS = [
  { flags: 0, key: 'sBase' },
  { flags: FLAG.cfrp, key: 'sCfrp' },
  { flags: FLAG.oru, key: 'sOru' },
  { flags: FLAG.cfrp | FLAG.oru | FLAG.slots, key: 'sAll' },
];

function renderStressTest() {
  if (!$('stress-rows') && !$('sens-rows')) return;
  const tr = I18N.t();
  const key = `${state.model}:${state.gamma}:${state.au}`;
  if (key !== sensCacheKey) {
    sensCache = SENS_CONFIGS.map((cfg) => ({
      ...cfg,
      gw: wallOf({ model: state.model, flags: cfg.flags, gamma: state.gamma, au: state.au }),
    }));
    sensCacheKey = key;
  }
  const baseGw = sensCache[0]?.gw ?? walls[state.model];
  const curGw = walls[state.model];
  const wallEl = $('stress-wall');
  const deltaEl = $('stress-delta');
  const causeEl = $('stress-cause');
  if (wallEl) wallEl.textContent = Number.isFinite(curGw) ? `${gwLimit(curGw)} GW` : `>${GW_MAX} GW`;
  if (deltaEl) {
    if (Number.isFinite(curGw) && Number.isFinite(baseGw) && baseGw > 0 && Math.abs(curGw - baseGw) > 0.05) {
      const pctGain = ((curGw - baseGw) / baseGw) * 100;
      deltaEl.textContent = `${pctGain >= 0 ? '+' : ''}${Math.round(pctGain)}%`;
    } else if (!Number.isFinite(curGw) && Number.isFinite(baseGw)) {
      deltaEl.textContent = tr.stressAboveMax;
    } else {
      deltaEl.textContent = tr.stressBaselineTag;
    }
  }
  if (causeEl && limits) {
    const cellsNow = limits.flatMap((row) => row);
    const last = cellsNow.reduce((a, b) => (b.first > a.first ? b : a));
    const cLabel = tr.causes[last.cause] ?? CAUSES[last.cause].giant;
    causeEl.textContent = Number.isFinite(curGw) ? tr.stressStoppedBy(cLabel) : tr.lockNoCeiling;
  }
  document.querySelectorAll('#stress-presets .preset-btn').forEach((btn) => {
    btn.setAttribute('aria-pressed', String(Number(btn.dataset.flags) === state.flags));
  });
  if ($('sens-model')) $('sens-model').textContent = tr.models[state.model] ?? MODELS[state.model];
  const finiteWalls = sensCache.map((r) => (Number.isFinite(r.gw) ? r.gw : GW_MAX));
  const maxVal = Math.max(1, ...finiteWalls);
  const rowsEl = $('sens-rows');
  if (rowsEl) {
    rowsEl.replaceChildren(...sensCache.map((r) => {
      const shownGw = Number.isFinite(r.gw) ? r.gw : GW_MAX;
      const pctW = clamp((shownGw / maxVal) * 100, 4, 100);
      const gain = Number.isFinite(r.gw) && Number.isFinite(baseGw) ? r.gw - baseGw : null;
      const gainTxt = r.flags === 0 ? '' : gain !== null && gain > 0.05 ? `+${gwLimit(gain)} GW` : !Number.isFinite(r.gw) ? `>${GW_MAX} GW` : '+0 GW';
      const fill = h('i', { class: 'sens-fill' });
      fill.style.width = `${pctW.toFixed(1)}%`;
      const row = h('button', { type: 'button', class: `sens-row${r.flags === state.flags ? ' is-active' : ''}` },
        h('span', { class: 'sens-label' }, tr[r.key] ?? r.key),
        h('div', { class: 'sens-track' }, fill),
        h('span', { class: 'sens-val' }, Number.isFinite(r.gw) ? `${gwLimit(r.gw)} GW` : `>${GW_MAX} GW`, gainTxt ? h('small', {}, gainTxt) : null));
      row.addEventListener('click', () => { stopIntro(); setFleet({ flags: r.flags }); });
      return row;
    }));
  }
  const shareX = $('share-x');
  if (shareX) shareX.href = `https://x.com/intent/tweet?text=${encodeURIComponent(buildProofBrief())}`;
  renderCustomSat();
  renderOrbitVsGround();
}

const DEFAULT_CUSTOM_KG = 22.9;
let customKg = DEFAULT_CUSTOM_KG;
function renderCustomSat() {
  if (!$('csat-wall') || !fleet) return;
  const tr = I18N.t();
  const refWall = walls[0]; // Optimistic FCC 4 t WASM wall for current flags
  const refFleet = engine.pareto({ gw: 100, model: 0, flags: state.flags, gamma: state.gamma, au: state.au });
  const refLeo = orbitDesigns(refFleet, SHOWN.orbit)[SHOWN.size].d;
  const refKgKw = refLeo.mass_kg / (100 * 1e6);
  const ratio = refKgKw / customKg;
  const impliedWall = Number.isFinite(refWall) ? refWall * ratio : Infinity;
  const al100t = (refLeo.al2o3_gg_year * 1000) / ratio;
  const rockets100Yr = (refLeo.n_launches_20yr / 20) / ratio;
  if ($('csat-kg') && document.activeElement !== $('csat-kg')) $('csat-kg').value = customKg;
  if ($('csat-kg-out')) $('csat-kg-out').textContent = `${upTo(customKg, 1)} kg/kW`;
  $('csat-wall').textContent = Number.isFinite(impliedWall) ? `${gwLimit(impliedWall)} GW` : `>${GW_MAX} GW`;
  $('csat-al').textContent = `${int(al100t)} ${tr.burnAlUnit}`;
  $('csat-rockets').textContent = `${int(rockets100Yr)} ${tr.burnLaunchUnit}`;
  const csatMail = $('csat-mailto');
  if (csatMail) {
    const body = `Testing ${upTo(customKg, 1)} kg/kW -> implied orbital wall: ${Number.isFinite(impliedWall) ? gwLimit(impliedWall) + ' GW' : '>' + GW_MAX + ' GW'}. Here is the parameter I think should change:`;
    csatMail.href = `mailto:antoineolivier@keplercircle.org?subject=${encodeURIComponent('Orbital AI Walls - Custom parameter challenge')}&body=${encodeURIComponent(body)}`;
  }
}

function renderOrbitVsGround() {
  if (!$('ovg-rockets') || !fleet) return;
  const tr = I18N.t();
  const leo = orbitDesigns(fleet, SHOWN.orbit)[SHOWN.size].d;
  const l1 = orbitDesigns(fleet, 3)[SHOWN.size].d;
  if ($('ovg-eyebrow')) $('ovg-eyebrow').textContent = tr.ovgEyebrowAt(upTo(state.gw, 1));
  $('ovg-rockets').textContent = int(leo.n_launches_20yr);
  $('ovg-al').textContent = `${int(leo.al2o3_gg_year * 1000)} ${tr.burnAlUnit}`;
  $('ovg-rtt').textContent = `${fix(l1.latency_delta_s, 1)} s`;
}

function buildProofBrief() {
  const tr = I18N.t();
  const modelName = tr.models[state.model] ?? MODELS[state.model];
  const flagNames = [];
  if (state.flags & FLAG.cfrp) flagNames.push('CFRP');
  if (state.flags & FLAG.oru) flagNames.push('ORU');
  if (state.flags & FLAG.slots) flagNames.push('Slots');
  const cfg = flagNames.length ? flagNames.join('+') : 'Baseline';
  const curGw = walls[state.model];
  const cellsNow = limits ? limits.flatMap((row) => row) : [];
  const last = cellsNow.length ? cellsNow.reduce((a, b) => (b.first > a.first ? b : a)) : null;
  const cause = last ? (tr.causes[last.cause] ?? CAUSES[last.cause].giant) : '';
  const url = `${location.origin}${location.pathname}#${toHash()}`;
  return [
    'Orbital AI Walls (105 KB Rust/WASM · 0 cloud APIs · 7 Lean 4 bounds)',
    `${modelName} · ${cfg} -> Wall: ${Number.isFinite(curGw) ? `${gwLimit(curGw)} GW` : `>${GW_MAX} GW`}${cause ? ` (${cause})` : ''}`,
    `Verify live: ${url}`,
  ].join('\n');
}

let activeEvTab = 0;

function renderWallChart() {
  renderEvidenceTab(activeEvTab);
}

function renderEvidenceTab(idx) {
  activeEvTab = idx;
  const diag = $('ev-diagram');
  if (!diag) return;
  const tr = I18N.t();
  const sv = tr.svg;
  document.querySelectorAll('#ev-tabs .ev-tab').forEach((b, i) => {
    b.setAttribute('aria-selected', String(i === idx));
    if (tr.evTabs[i]) b.textContent = tr.evTabs[i];
  });

  const rawW = [
    Number.isFinite(walls[0]) ? walls[0] : 10.72,
    Number.isFinite(walls[1]) ? walls[1] : 7.15,
    Number.isFinite(walls[2]) ? walls[2] : 4.13,
    Number.isFinite(walls[3]) ? walls[3] : 6.08,
  ];
  const maxAxis = Math.max(15, Math.ceil(Math.max(...rawW) / 5) * 5);

  const svgs = [
    `<svg viewBox="0 0 560 250" role="img" aria-label="Orbital wall by mass study">
      <defs>
        <linearGradient id="g-sun" x1="0" y1="0" x2="1" y2="0"><stop offset="0%" stop-color="#ffd9a0" stop-opacity=".35"/><stop offset="100%" stop-color="#ffd9a0"/></linearGradient>
        <linearGradient id="g-emb" x1="0" y1="0" x2="1" y2="0"><stop offset="0%" stop-color="#ff5a2b" stop-opacity=".35"/><stop offset="100%" stop-color="#ff7a4d"/></linearGradient>
      </defs>
      ${[0, 0.25, 0.5, 0.75, 1].map((f) => {
        const v = Math.round(f * maxAxis);
        const x = 192 + f * 310;
        return `<line x1="${x}" y1="24" x2="${x}" y2="218" stroke="rgba(255,255,255,0.08)" stroke-dasharray="3 4"/>
          <text x="${x}" y="238" text-anchor="middle" fill="#6f7a8a" font-family="IBM Plex Sans,sans-serif" font-size="11">${v} GW</text>`;
      }).join('')}
      ${[
        [tr.models[0].split(' (')[0], '22.9 kg/kW', rawW[0], 'url(#g-sun)', '#ffd9a0', 48],
        [tr.models[1].split(' (')[0], '34 kg/kW', rawW[1], 'url(#g-emb)', '#ff8a66', 98],
        [tr.models[3].split(' (')[0], '40–115 kg/kW', rawW[3], 'url(#g-emb)', '#ff7347', 148],
        [tr.models[2].split(' (')[0], '59 kg/kW', rawW[2], 'url(#g-emb)', '#ff5a2b', 198],
      ].map(([name, sub, gw, fill, dot, y]) => {
        const bw = Math.max(4, Math.min(310, (gw / maxAxis) * 310));
        const lbl = gw <= 1.001 ? '< 1 GW' : `${gwLimit(gw)} GW`;
        return `<text x="6" y="${y - 4}" fill="#eef3fa" font-family="IBM Plex Sans,sans-serif" font-size="14" font-weight="600">${name}</text>
          <text x="6" y="${y + 12}" fill="#7f8a9a" font-family="IBM Plex Sans,sans-serif" font-size="11.5">${sub}</text>
          <rect x="192" y="${y - 10}" width="310" height="14" fill="rgba(255,255,255,0.04)" rx="7"/>
          <rect x="192" y="${y - 10}" width="${bw.toFixed(1)}" height="14" fill="${fill}" rx="7"/>
          <circle cx="${(192 + bw).toFixed(1)}" cy="${y - 3}" r="4.5" fill="${dot}"/>
          <text x="${(204 + bw).toFixed(1)}" y="${y + 2}" fill="#fff" font-family="IBM Plex Sans,sans-serif" font-size="14" font-weight="600">${lbl}</text>`;
      }).join('')}
    </svg>`,

    `<svg viewBox="0 0 560 250" role="img" aria-label="Atmospheric re-entry alumina cross-section">
      <defs>
        <radialGradient id="e-limb" cx="50%" cy="190%" r="120%"><stop offset="55%" stop-color="#040812"/><stop offset="76%" stop-color="#143a78"/><stop offset="82%" stop-color="#69b4ff" stop-opacity=".75"/><stop offset="100%" stop-color="#000" stop-opacity="0"/></radialGradient>
        <linearGradient id="ozone-g" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#ff5a2b" stop-opacity="0"/><stop offset="50%" stop-color="#ff5a2b" stop-opacity=".28"/><stop offset="100%" stop-color="#ff5a2b" stop-opacity="0"/></linearGradient>
        <linearGradient id="streak" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="#ff5a2b" stop-opacity="0"/><stop offset="75%" stop-color="#ffaa64" stop-opacity=".85"/><stop offset="100%" stop-color="#fff7e6"/></linearGradient>
      </defs>
      <rect x="0" y="96" width="560" height="72" fill="url(#ozone-g)"/>
      <path d="M -40 220 Q 280 165 600 220 L 600 260 L -40 260 Z" fill="url(#e-limb)"/>
      <path d="M -20 218 Q 280 165 580 218" fill="none" stroke="#69b4ff" stroke-width="1.6" opacity=".8"/>
      <path d="M -20 144 Q 280 96 580 144" fill="none" stroke="#ff7a52" stroke-width="1.1" stroke-dasharray="5 6" opacity=".65"/>
      <line x1="16" y1="30" x2="544" y2="30" stroke="rgba(255,255,255,0.14)" stroke-dasharray="3 5"/>
      <text x="16" y="21" fill="#8f9bad" font-family="Inter,sans-serif" font-size="11.5">${sv.leoTurnover}</text>
      <text x="544" y="114" text-anchor="end" fill="#ffb399" font-family="Space Grotesk,sans-serif" font-size="12" font-weight="600">${sv.ozoneLim}</text>
      <text x="280" y="232" text-anchor="middle" fill="#8cb8f5" font-family="Space Grotesk,sans-serif" font-size="12" font-weight="600" letter-spacing="2">${sv.earth}</text>
      ${[[76, 36, 178, 122], [194, 34, 308, 118], [322, 36, 434, 126], [420, 34, 510, 134]].map(([x1, y1, x2, y2]) =>
        `<path d="M ${x1} ${y1} Q ${(x1 + x2) * 0.52} ${(y1 + y2) * 0.44} ${x2} ${y2}" fill="none" stroke="url(#streak)" stroke-width="2.4" stroke-linecap="round"/>
         <circle cx="${x2}" cy="${y2}" r="3.2" fill="#fff7e6"/><circle cx="${x2}" cy="${y2}" r="9" fill="#ff8a4c" opacity=".28"/>
         <circle cx="${x2 - 14}" cy="${y2 - 8}" r="1.4" fill="#ffb880" opacity=".75"/><circle cx="${x2 - 22}" cy="${y2 - 15}" r="1.1" fill="#ff8a4c" opacity=".55"/>`
      ).join('')}
    </svg>`,

    `<svg viewBox="0 0 560 250" role="img" aria-label="4.77x tanker rocket staging diagram">
      <defs>
        <linearGradient id="plume" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#fff4d6"/><stop offset="45%" stop-color="#ff8a4c" stop-opacity=".75"/><stop offset="100%" stop-color="#ff5a2b" stop-opacity="0"/></linearGradient>
        <linearGradient id="plume-b" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#e8f5ff"/><stop offset="50%" stop-color="#5aa2ff" stop-opacity=".7"/><stop offset="100%" stop-color="#5aa2ff" stop-opacity="0"/></linearGradient>
      </defs>
      <text x="12" y="22" fill="#8f9bad" font-family="Inter,sans-serif" font-size="11.5">${sv.tankersHead}</text>
      <text x="456" y="22" text-anchor="middle" fill="#8cb8f5" font-family="Inter,sans-serif" font-size="11.5">${sv.payloadHead}</text>
      ${[0, 1, 2, 3].map((k) => {
        const x = 44 + k * 76;
        const op = k === 3 ? 0.62 : 1;
        return `<g opacity="${op}">
          <path d="M ${x} 46 C ${x + 12} 62 ${x + 13} 82 ${x + 13} 142 L ${x - 13} 142 C ${x - 13} 82 ${x - 12} 62 ${x} 46 Z" fill="#18120c" stroke="#ffb380" stroke-width="1.3" ${k === 3 ? 'stroke-dasharray="4 3"' : ''}/>
          <polygon points="${x - 8},143 ${x + 8},143 ${x},184" fill="url(#plume)"/>
          <text x="${x}" y="110" text-anchor="middle" fill="#ffd9a0" font-family="Space Grotesk,sans-serif" font-size="11" font-weight="600">${k === 3 ? '0.77×' : '1.0×'}</text>
          <text x="${x}" y="202" text-anchor="middle" fill="#8f9bad" font-family="Inter,sans-serif" font-size="11">${sv.tanker(k + 1)}</text>
        </g>`;
      }).join('')}
      <path d="M 308 102 L 382 102" fill="none" stroke="#ffd9a0" stroke-width="1.6" stroke-dasharray="5 4"/>
      <polygon points="380,97 390,102 380,107" fill="#ffd9a0"/>
      <text x="346" y="92" text-anchor="middle" fill="#ffd9a0" font-family="Space Grotesk,sans-serif" font-size="11.5" font-weight="600">${sv.refuel}</text>
      <g>
        <path d="M 456 38 C 472 58 474 82 474 148 L 438 148 C 438 82 440 58 456 38 Z" fill="#0d1b36" stroke="#69b4ff" stroke-width="1.8"/>
        <polygon points="444,149 468,149 456,196" fill="url(#plume-b)"/>
        <text x="456" y="106" text-anchor="middle" fill="#fff" font-family="Space Grotesk,sans-serif" font-size="12" font-weight="600">100 t</text>
        <text x="456" y="214" text-anchor="middle" fill="#8cb8f5" font-family="Space Grotesk,sans-serif" font-size="12" font-weight="600">${sv.toL1}</text>
      </g>
      <text x="12" y="238" fill="#ffd9a0" font-family="Space Grotesk,sans-serif" font-size="13.5" font-weight="600">${sv.totalL1}</text>
    </svg>`,

    `<svg viewBox="0 0 560 250" role="img" aria-label="DSOC laser optical scaling diagram">
      <defs>
        <clipPath id="ev-earth-clip"><circle cx="72" cy="122" r="42"/></clipPath>
        <clipPath id="ev-night-clip"><rect x="30" y="80" width="46" height="84"/></clipPath>
        <radialGradient id="ev-atmo-halo" cx="56%" cy="50%" r="52%">
          <stop offset="68%" stop-color="#4da3ff" stop-opacity=".42"/>
          <stop offset="84%" stop-color="#2a6ee0" stop-opacity=".14"/>
          <stop offset="100%" stop-color="#000" stop-opacity="0"/>
        </radialGradient>
        <linearGradient id="ev-terminator" x1="0" y1="0" x2="1" y2="0">
          <stop offset="0%" stop-color="#02040a" stop-opacity=".95"/>
          <stop offset="46%" stop-color="#030714" stop-opacity=".82"/>
          <stop offset="63%" stop-color="#061024" stop-opacity=".16"/>
          <stop offset="100%" stop-color="#000" stop-opacity="0"/>
        </linearGradient>
        <radialGradient id="ev-fresnel" cx="62%" cy="44%" r="56%">
          <stop offset="0%" stop-color="#000" stop-opacity="0"/>
          <stop offset="80%" stop-color="#1d56b8" stop-opacity=".18"/>
          <stop offset="100%" stop-color="#8ac8ff" stop-opacity=".72"/>
        </radialGradient>
        <linearGradient id="beam" x1="0" y1="0" x2="1" y2="0"><stop offset="0%" stop-color="#7fd4ff" stop-opacity=".42"/><stop offset="100%" stop-color="#ffd9a0" stop-opacity=".08"/></linearGradient>
      </defs>
      <circle cx="72" cy="122" r="56" fill="url(#ev-atmo-halo)"/>
      <g clip-path="url(#ev-earth-clip)">
        <rect x="30" y="80" width="84" height="84" fill="#040916"/>
        <image href="./assets/earth-day.webp" x="-8" y="80" width="168" height="84" preserveAspectRatio="xMidYMid slice"/>
        <image href="./assets/earth-clouds.jpg" class="svg-screen" opacity="0.46" x="-4" y="80" width="168" height="84" preserveAspectRatio="xMidYMid slice"/>
        <rect x="30" y="80" width="84" height="84" fill="url(#ev-terminator)"/>
        <g clip-path="url(#ev-night-clip)">
          <image href="./assets/earth-lights.webp" class="svg-screen" opacity="0.92" x="-8" y="80" width="168" height="84" preserveAspectRatio="xMidYMid slice"/>
        </g>
        <circle cx="72" cy="122" r="42" fill="url(#ev-fresnel)"/>
      </g>
      <circle cx="72" cy="122" r="42.4" fill="none" stroke="rgba(130, 195, 255, 0.45)" stroke-width="1"/>
      <text x="72" y="186" text-anchor="middle" fill="#dce4f0" font-family="Space Grotesk,sans-serif" font-size="12" font-weight="600">${sv.earth}</text>
      <polygon points="115,119 474,68 474,176 115,125" fill="url(#beam)"/>
      <line x1="115" y1="122" x2="474" y2="122" stroke="#9be0ff" stroke-width="1.6" stroke-dasharray="7 5"/>
      <circle cx="294" cy="122" r="5" fill="#fff"/><circle cx="294" cy="122" r="14" fill="#7fd4ff" opacity=".28"/>
      <ellipse cx="486" cy="122" rx="18" ry="34" fill="none" stroke="#ffd9a0" stroke-width="1.2" opacity=".55"/>
      <circle cx="486" cy="122" r="4.5" fill="#ffd9a0"/>
      <text x="486" y="186" text-anchor="middle" fill="#ffd9a0" font-family="Space Grotesk,sans-serif" font-size="12" font-weight="600">${sv.l1Node}</text>
      <text x="294" y="38" text-anchor="middle" fill="#fff" font-family="Space Grotesk,sans-serif" font-size="21" font-weight="600">${sv.laserCap}</text>
      <text x="294" y="60" text-anchor="middle" fill="#9be0ff" font-family="Inter,sans-serif" font-size="12">${sv.laserSub}</text>
      <text x="294" y="226" text-anchor="middle" fill="#8f9bad" font-family="Inter,sans-serif" font-size="12">${sv.laserDist}</text>
    </svg>`,

    `<svg viewBox="0 0 560 250" role="img" aria-label="NASA breakup power law distribution">
      <defs>
        <linearGradient id="deb-fill" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#ff5a2b" stop-opacity=".35"/><stop offset="100%" stop-color="#ff5a2b" stop-opacity="0"/></linearGradient>
      </defs>
      ${[48, 96, 144, 192].map((y) => `<line x1="56" y1="${y}" x2="526" y2="${y}" stroke="rgba(255,255,255,0.07)"/>`).join('')}
      <path d="M 74 34 Q 168 128 518 184 L 518 192 L 74 192 Z" fill="url(#deb-fill)"/>
      <path d="M 74 34 Q 168 128 518 184" fill="none" stroke="#ff7a4d" stroke-width="2.8" stroke-linecap="round"/>
      <line x1="224" y1="26" x2="224" y2="192" stroke="#ffd9a0" stroke-width="1.3" stroke-dasharray="4 4"/>
      <circle cx="224" cy="126" r="6" fill="#ffd9a0"/><circle cx="224" cy="126" r="14" fill="#ffd9a0" opacity=".22"/>
      <text x="240" y="114" fill="#ffd9a0" font-family="Space Grotesk,sans-serif" font-size="14" font-weight="600">${sv.debTrack}</text>
      <text x="240" y="133" fill="#aeb8c6" font-family="Inter,sans-serif" font-size="12">${sv.debSub}</text>
      <text x="56" y="220" fill="#8f9bad" font-family="Inter,sans-serif" font-size="12">1 cm</text>
      <text x="224" y="220" text-anchor="middle" fill="#ffd9a0" font-family="Space Grotesk,sans-serif" font-size="12" font-weight="600">10 cm</text>
      <text x="518" y="220" text-anchor="end" fill="#8f9bad" font-family="Inter,sans-serif" font-size="12">100 cm →</text>
      <text x="56" y="22" fill="#8f9bad" font-family="Inter,sans-serif" font-size="11.5">${sv.debY}</text>
    </svg>`,

    `<svg viewBox="0 0 560 250" role="img" aria-label="Power loss to pass Rubin V=7 telescope limit">
      <defs>
        <linearGradient id="g-red" x1="0" y1="0" x2="1" y2="0"><stop offset="0%" stop-color="#ff5a2b" stop-opacity=".35"/><stop offset="100%" stop-color="#ff5a2b"/></linearGradient>
        <linearGradient id="g-grn" x1="0" y1="0" x2="1" y2="0"><stop offset="0%" stop-color="#5ce69a" stop-opacity=".35"/><stop offset="100%" stop-color="#5ce69a"/></linearGradient>
      </defs>
      <text x="6" y="24" fill="#8f9bad" font-family="Inter,sans-serif" font-size="11.5">${sv.glareHead}</text>
      ${[
        [sv.glareBare, 57.74, 'url(#g-red)', '#ff5a2b', 64, sv.lost('57.7%')],
        [sv.glareVisor, 45.5, 'url(#g-red)', '#ff8a66', 114, sv.lost('45.5%')],
        [sv.glareMirror, 0, 'url(#g-grn)', '#5ce69a', 164, sv.lost('0.0%')],
      ].map(([label, pctVal, fill, dot, y, txt]) => {
        const bw = (pctVal / 65) * 310;
        const bar = bw > 0 ? `<rect x="176" y="${y - 12}" width="${bw.toFixed(1)}" height="16" fill="${fill}" rx="8"/>` : '';
        return `<text x="6" y="${y}" fill="#eef3fa" font-family="IBM Plex Sans,sans-serif" font-size="14" font-weight="600">${label}</text>
          <rect x="176" y="${y - 12}" width="310" height="16" fill="rgba(255,255,255,0.04)" rx="8"/>
          ${bar}
          <circle cx="${(176 + bw).toFixed(1)}" cy="${y - 4}" r="4.5" fill="${dot}"/>
          <text x="${(188 + bw).toFixed(1)}" y="${y + 1}" fill="#fff" font-family="IBM Plex Sans,sans-serif" font-size="14" font-weight="600">${txt}</text>`;
      }).join('')}
      <line x1="6" y1="202" x2="544" y2="202" stroke="rgba(255,255,255,0.12)"/>
      <text x="6" y="228" fill="#ffd9a0" font-family="Space Grotesk,sans-serif" font-size="13.5" font-weight="600">${sv.radArea}</text>
      <text x="544" y="228" text-anchor="end" fill="#8f9bad" font-family="Inter,sans-serif" font-size="12.5">${sv.radNote}</text>
    </svg>`,
  ];

  const t = tr.evData[idx] ?? tr.evData[0];
  diag.innerHTML = svgs[idx] ?? svgs[0];
  $('ev-src-ref').textContent = t.ref;
  $('ev-src-title').textContent = t.title;
  $('ev-src-eq').textContent = t.eq;
  $('ev-src-desc').textContent = t.desc;
  const linksEl = $('ev-src-links');
  if (linksEl) {
    const srcs = [
      [['EU ASCEND (Horizon Europe)', 'https://ascend-horizon.eu/'], ['NASA JPL', 'https://www.jpl.nasa.gov/']],
      [['Ferreira et al. (2024) GRL', 'https://doi.org/10.1029/2024GL109280'], ['NOAA CSL Stratosphere', 'https://csl.noaa.gov/']],
      [['SpaceX Starship', 'https://www.spacex.com/vehicles/starship/'], ['NASA · Lagrange points', 'https://science.nasa.gov/resource/what-is-a-lagrange-point/']],
      [['NASA Psyche DSOC Mission', 'https://www.jpl.nasa.gov/missions/dsoc/']],
      [['NASA ODPO Breakup Model', 'https://orbitaldebris.jsc.nasa.gov/modeling/']],
      [['Vera C. Rubin Observatory', 'https://rubinobservatory.org/'], ['IAU CPS SatHub', 'https://cps.iau.org/']],
    ][idx] ?? [];
    linksEl.replaceChildren(...srcs.map(([label, href]) =>
      h('a', { href, target: '_blank', rel: 'noopener noreferrer' }, `${label} ↗`)));
  }
}

let wallShown = null;
let wallFrame = 0;
function rollWall(target) {
  const paint = (gw) => { $('wall').textContent = `${gwShort(gw)} GW`; };
  cancelAnimationFrame(wallFrame);
  if (!Number.isFinite(target)) { $('wall').textContent = I18N.t().heroWallNone; wallShown = null; return; }
  if (still || wallShown === null) { wallShown = target; paint(target); return; }
  const from = wallShown;
  const start = performance.now();
  const step = (now) => {
    const t = clamp((now - start) / 520, 0, 1);
    wallShown = from + (target - from) * (1 - (1 - t) ** 3);
    paint(wallShown);
    if (t < 1) wallFrame = requestAnimationFrame(step);
  };
  wallFrame = requestAnimationFrame(step);
}

function renderFleet() {
  try {
    fleet = engine.record('fleet', callLabel(), () => engine.pareto(state));
  } catch (error) {
    showError('fleet-error', `The module rejects these values: ${error.message}.`);
    return;
  }
  $('fleet-error').hidden = true;
  computeLimits();

  const all = orbital(fleet);
  const passing = all.filter((d) => d.walls.passes).length;
  renderGiants(passing, all.length);
  renderStory();
  renderScene(passing);
  renderOrbitVsGround();
  if ($('appendix')?.open && activeAppTab === 0) renderDesigns();
  $('designs-note').textContent = `${int(passing)} of ${int(all.length)} pass at ${upTo(state.gw, 1)} GW with ${MODELS[state.model]} masses`;
  renderControls();
  renderLastCall('fleet');
}

let wasDead = false;

function shownDesign(data, preferOrbit = SHOWN.orbit) {
  const orb = orbitDesigns(data, preferOrbit);
  const def = orb[SHOWN.size].d;
  if (def.walls.passes) return def;
  const orbPass = orb.find(({ d }) => d.walls.passes);
  if (orbPass) return orbPass.d;
  const anyPass = orbital(data).find((d) => d.walls.passes);
  return anyPass ?? def;
}

function renderGiants(passing, total) {
  const tr = I18N.t();
  const dead = passing === 0;
  const shown = shownDesign(fleet);
  $('top').classList.toggle('is-dead', dead);
  giant($('g-power'), upTo(state.gw, 1), 'GW');
  giant($('g-pass'), int(shown.n_obj), '');
  $('g-pass').classList.add('turns');
  $('g-pass-label').textContent = dead ? tr.gPassDead : tr.gPassViable;

  const cellsNow = limits.flatMap((row, o) => row.map((cell, i) => ({ ...cell, pass: orbitDesigns(fleet, o)[i].d.walls.passes })));
  const label = $('g-lock-label');
  const wallGw = walls[state.model];
  const last = cellsNow.reduce((a, b) => (b.first > a.first ? b : a));
  const causeLabel = tr.causes[last.cause] ?? CAUSES[last.cause].giant;
  if (!dead) {
    $('g-lock').textContent = causeLabel;
    label.textContent = Number.isFinite(wallGw) ? tr.lockStops(gwLimit(wallGw)) : tr.lockNoCeiling;
  } else {
    $('g-lock').textContent = causeLabel;
    label.textContent = last.first > GW_MIN ? tr.lockStopped(gwLimit(last.first)) : tr.lockBlocks1;
  }

  document.querySelectorAll('#models .pick').forEach((pick, i) => {
    pick.classList.toggle('is-out', state.gw >= walls[i]);
  });

  // Live tiered narrative + WALL HIT rupture badge synced with WASM.
  const badge = $('wall-badge');
  const badgeText = $('wall-badge-text');
  const badgeLink = $('wall-badge-link');
  const alRatio = shown.al2o3_gg_year / probe.alumina;
  const rocketsYr = shown.n_launches_20yr / 20;
  if (badgeText) {
    badgeText.textContent = dead
      ? tr.badgeWallHit
      : (typeof tr.badgeViable === 'function' ? tr.badgeViable(passing, total) : tr.badgeViable);
  }
  if (badgeLink) badgeLink.hidden = !dead;
  if (badge && dead && !wasDead) {
    badge.classList.remove('hit-pop');
    void badge.offsetWidth;
    badge.classList.add('hit-pop');
  }
  wasDead = dead;

  if (!dead) {
    $('fleet-line').textContent = alRatio < 0.5
      ? tr.fleetLow(int(shown.n_obj))
      : tr.fleetMid(int(shown.n_obj), int(alRatio * 100));
  } else if (alRatio < 2.5) {
    $('fleet-line').textContent = tr.fleetHit(causeLabel, gwLimit(wallGw));
  } else {
    $('fleet-line').textContent = tr.fleetOver(fix(alRatio, 1), int(rocketsYr));
  }

  const t = toUnit(state.gw);
  $('power-slider').style.setProperty('--x', `calc(16px + (100% - 32px) * ${t})`);
  for (const id of ['gw', 'gw2', 'gw3']) {
    const input = $(id);
    if (!input) continue;
    if (document.activeElement !== input || snapPower(fromUnit(input.value / 1000)) !== state.gw) input.value = Math.round(t * 1000);
    input.setAttribute('aria-valuetext', `${upTo(state.gw, 1)} gigawatts, ${passing} of ${total} designs pass`);
  }
  $('gw2-out').textContent = `${upTo(state.gw, 1)} GW`;
  if ($('gw3-out')) $('gw3-out').textContent = `${upTo(state.gw, 1)} GW`;
}

let burnupScene = null;
let l1Scene = null;
let wasBurnBroken = false;

function renderStory() {
  const tr = I18N.t();
  const leoOrb = orbitDesigns(fleet, SHOWN.orbit);
  const leo = (leoOrb[SHOWN.size].d.walls.passes ? leoOrb[SHOWN.size].d : leoOrb.find(({ d }) => d.walls.passes)?.d) ?? leoOrb[SHOWN.size].d;
  const l1Orb = orbitDesigns(fleet, 3);
  const l1 = (l1Orb[SHOWN.size].d.walls.passes ? l1Orb[SHOWN.size].d : l1Orb.find(({ d }) => d.walls.passes)?.d) ?? l1Orb[SHOWN.size].d;
  const t = toUnit(state.gw);
  const wallPct = `${toUnit(clamp(walls[state.model], GW_MIN, GW_MAX)) * 100}%`;
  if ($('power-slider-2')) {
    $('power-slider-2').style.setProperty('--x', `calc(16px + (100% - 32px) * ${t})`);
    $('power-slider-2').style.setProperty('--wall', wallPct);
  }
  if ($('burnup-notch')) $('burnup-notch').style.left = wallPct;

  // Section 2 · Burn-up & Alumina (plain tons/yr, zero Gg jargon)
  const alRatio = leo.al2o3_gg_year / probe.alumina;
  const alBroken = leo.walls.climate;
  const lBroken = leo.walls.logistics;
  const tonsYr = leo.al2o3_gg_year * 1000;
  const burnYr = leo.n_obj / 5;
  const perYr = leo.n_launches_20yr / 20;

  $('burnup').classList.toggle('is-dead', alBroken || lBroken);
  const bBadge = $('burnup-badge');
  const bText = $('burnup-badge-text');
  if (bText) {
    bText.textContent = alBroken
      ? tr.burnOver(fix(alRatio, 1))
      : tr.burnUnder(int(alRatio * 100));
  }
  if (bBadge && alBroken && !wasBurnBroken) {
    bBadge.classList.remove('hit-pop');
    void bBadge.offsetWidth;
    bBadge.classList.add('hit-pop');
  }
  wasBurnBroken = alBroken;

  giant($('w-burn-yr'), int(burnYr), tr.burnYrUnit);
  giant($('w-alumina'), int(tonsYr), tr.burnAlUnit);
  $('wl-alumina').textContent = alBroken
    ? tr.burnAlOver(fix(alRatio, 1))
    : tr.burnAlUnder(int(alRatio * 100));

  giant($('w-launch'), int(perYr), tr.burnLaunchUnit);
  $('wu-launch').textContent = tr.burnLaunchLabel(int(leo.n_launches_20yr));

  burnupScene?.set({ ratio: alRatio, count: leo.n_obj, broken: alBroken, limitTons: probe.alumina * 1000 });

  // Section 3 · Sun-Earth L1 Trap (real live WASM launch multiplier: L1 launches / LEO launches)
  const l1LaunchRatio = leo.n_launches_20yr > 0 ? l1.n_launches_20yr / leo.n_launches_20yr : 4.77;
  $('l1-trap').classList.toggle('is-dead', !l1.walls.passes);
  giant($('w-l1-factor'), `${fix(l1LaunchRatio, 2)}×`, '');
  $('wu-l1').textContent = tr.l1FactorLabel(int(l1.n_launches_20yr), int(leo.n_launches_20yr));
  giant($('w-l1-rtt'), fix(l1.latency_delta_s, 1), 's');
  giant($('w-l1-link'), sig(fleet.dsoc_bps / 1e9, 4), 'Gbit/s');

  l1Scene?.set({ rtt: l1.latency_delta_s, factor: l1LaunchRatio, au: state.au });
  if ($('l1-badge-text') && (!l1Scene?.ping || l1Scene.ping.done) && typeof tr.l1BadgeIdleAt === 'function') {
    $('l1-badge-text').textContent = tr.l1BadgeIdleAt(fix(l1.latency_delta_s, 1));
  }
}

function renderScene(passing) {
  const shown = shownDesign(fleet);
  orbitScene?.set({ t: toUnit(state.gw), count: shown.n_obj, haze: shown.al2o3_gg_year / probe.alumina, passing });
}

let frame = 0;
function setPower(gw) {
  state.gw = snapPower(gw);
  if (!frame) frame = requestAnimationFrame(() => { frame = 0; renderFleet(); });
  saveLater();
}
function setFleet(patch) {
  Object.assign(state, patch);
  renderFleet();
  saveLater();
}

/* ---------------------------------------------- The table of designs */

const glyph = (name) => s('svg', { class: 'glyph', 'data-g': name, viewBox: '0 0 16 16', 'aria-hidden': 'true' }, s('use', { href: `#g-${name}` }));

function buildFleet() {
  MODELS.forEach((name, i) => {
    const input = h('input', { type: 'radio', name: 'model', value: i });
    input.addEventListener('change', () => { stopIntro(); setFleet({ model: i }); });
    $('models').append(h('label', { class: 'pick' }, input, h('span', { class: 'pick-name' }, name), h('span', { class: 'pick-note' })));
  });
  $('end-min').textContent = `${GW_MIN} GW`;
  $('end-max').textContent = `${GW_MAX} GW`;

  for (const o of ORBITS) $('array-head').append(h('th', { scope: 'col' }, o.name));
  probe.sizes.forEach((kw, size) => {
    const row = h('tr', {}, h('th', { scope: 'row' }, unitText(kw)));
    ORBITS.forEach((_, orbit) => {
      const button = h('button', { type: 'button', class: 'cell', 'aria-pressed': 'false', tabindex: '-1' });
      button.addEventListener('click', () => { state.pick = { orbit, size }; renderDesigns(); saveLater(); });
      button.addEventListener('keydown', (e) => {
        const step = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
        if (!step) return;
        e.preventDefault();
        state.pick = { orbit: clamp(orbit + step[0], 0, ORBITS.length - 1), size: clamp(size + step[1], 0, probe.sizes.length - 1) };
        renderDesigns();
        cells[state.pick.orbit][state.pick.size].focus();
      });
      (cells[orbit] ??= [])[size] = button;
      row.append(h('td', {}, button));
    });
    $('array-body').append(row);
  });

  const key = (mark, ...text) => h('li', {}, mark, h('span', {}, ...text));
  $('legend').append(
    key(h('i', { class: 'swatch' }), 'Passes, with satellites needed'),
    key(h('i', { class: 'swatch dominated' }), 'Passes, but another orbit is never worse'),
    key(glyph('alumina'), 'Alumina, ', live(`${upTo(probe.alumina, 1)} Gg/yr`, 'probe: al2o3_gg_year where walls.climate flips', probe.alumina)),
    key(glyph('launch'), 'Launch ceiling'),
    key(glyph('many'), live(int(probe.objects), 'probe: n_obj where walls.rubin flips', probe.objects), ' objects'),
    key(glyph('wide'), live(`${upTo(probe.narrowestFail, 1)}″`, 'probe: smallest theta_arcsec rejected by walls.rubin at 1 GW', probe.narrowestFail), ' wide'));
}

function renderDesigns() {
  const front = new Set(fleet.front);
  ORBITS.forEach((orbit, o) => orbitDesigns(fleet, o).forEach(({ d, index }, i) => {
    const button = cells[o][i];
    const causes = failing(d, o, i).sort((a, b) => limits[o][i].by[a] - limits[o][i].by[b]);
    const status = d.walls.passes ? (front.has(index) ? 'pass' : 'dominated') : 'fail';
    const picked = state.pick.orbit === o && state.pick.size === i;
    const name = `${unitText(probe.sizes[i])}, ${orbit.name}`;
    button.dataset.state = status;
    button.setAttribute('aria-pressed', String(picked));
    button.tabIndex = picked ? 0 : -1;
    button.classList.toggle('stacked', causes.length > 2);
    button.setAttribute('aria-label', status === 'fail'
      ? `${name}: fails on ${list(causes.map((c) => CAUSES[c].long))}`
      : `${name}: passes with ${int(d.n_obj)} satellites${status === 'pass' ? '' : ', but another orbit is never worse'}`);
    button.replaceChildren(...(status === 'fail'
      ? [h('span', { class: 'glyphs' }, ...causes.map(glyph)), h('span', { class: 'word' }, CAUSES[causes[0]]?.word ?? 'fails')]
      : [int(d.n_obj)]));
  }));

  const index = fleet.designs.findIndex((d) => d.regime === 'TerrestrialAnchor');
  if (index >= 0) {
    const g = fleet.designs[index];
    $('ground').replaceChildren(h('b', {}, 'Ground anchor: '), live(`${upTo(g.grid_gw, 1)} GW`, `${callLabel()}\ndesigns[${index}].grid_gw`, g.grid_gw), ' of grid demand, unscreened and not counted');
  }
  renderSheet();
}

function limitNumber(gw, cause) {
  return live(`${gwLimit(gw)} GW`, `probe: first power where walls.${CAUSES[cause].wall} is true`, gw);
}

function meter(label, value, ratio, over, note) {
  const fill = h('i');
  fill.style.width = `${clamp(ratio, 0, 1) * 100}%`;
  return h('div', {},
    h('div', { class: 'meter-top' }, h('span', {}, label), h('span', {}, ...value)),
    h('div', { class: `meter-bar${over ? ' over' : ''}` }, fill),
    note ? h('p', { class: 'meter-note' }, ...note) : null);
}

function renderSheet() {
  const { orbit, size } = state.pick;
  const { d, index } = orbitDesigns(fleet, orbit)[size];
  const cell = limits[orbit][size];
  const call = callLabel();
  const field = (text, name) => live(text, `${call}\ndesigns[${index}].${name}`, d[name]);
  const useful = fleet.target_gw * 1e6; // kW
  const isL1 = orbit === 3;
  $('sheet-title').textContent = `${unitText(probe.sizes[size])} units, ${ORBITS[orbit].name}`;

  let status;
  if (d.walls.passes) {
    status = Number.isFinite(cell.first)
      ? ['Passes every screen until ', limitNumber(cell.first, cell.cause), `, then ${CAUSES[cell.cause].long} stops it.`]
      : ['Passes every screen on this scale.'];
  } else {
    const now = failing(d, orbit, size).sort((a, b) => cell.by[a] - cell.by[b]);
    status = ['Fails on ', ...now.flatMap((c, k) => [
      k ? (k === now.length - 1 ? ' and ' : ', ') : '', CAUSES[c].long,
      ...(cell.by[c] > 0 ? [' from ', limitNumber(cell.by[c], c)] : [' at any power'])]), '.'];
  }

  const meters = h('div', { class: 'meters' }, meter('Launch ceiling', [field(`${gwLimit(d.capacity_gw)} GW`, 'capacity_gw')], fleet.target_gw / d.capacity_gw, d.walls.logistics));
  if (!isL1) {
    meters.append(
      meter('Re-entry alumina', [field(sig(d.al2o3_gg_year), 'al2o3_gg_year'), ' of ', live(`${upTo(probe.alumina, 1)} Gg/yr`, 'probe: al2o3_gg_year where walls.climate flips', probe.alumina)], d.al2o3_gg_year / probe.alumina, d.walls.climate),
      meter('Objects in orbit', [field(int(d.n_obj), 'n_obj'), ' of ', live(int(probe.objects), 'probe: n_obj where walls.rubin flips', probe.objects)], d.n_obj / probe.objects, d.n_obj >= probe.objects),
      meter('Width seen from the ground', [field(`${fix(d.theta_arcsec, 1)}″`, 'theta_arcsec')], d.theta_arcsec / probe.narrowestFail, probe.wide[orbit][size],
        probe.wide[orbit][size] ? ['The widest unit that passes spans ', live(`${fix(probe.widestPass, 1)}″`, 'probe: largest theta_arcsec accepted by walls.rubin at 1 GW', probe.widestPass), '.'] : null));
  }
  // Radiator: a sizing cost, never a veto.
  const rad = d.a_rad / useful;
  const extra = Math.max(0, rad - probe.radiator);
  const base = h('i');
  base.style.width = `${(Math.min(rad, probe.radiator) / Math.max(rad, probe.radiator)) * 100}%`;
  const bar = h('div', { class: 'meter-bar' }, base);
  if (extra > 1e-6) {
    const over = h('i', { class: 'extra' });
    over.style.left = `${(probe.radiator / rad) * 100}%`;
    over.style.width = `${(extra / rad) * 100}%`;
    bar.append(over);
  }
  meters.append(h('div', {},
    h('div', { class: 'meter-top' }, h('span', {}, 'Radiator'), h('span', {}, field(`${fix(rad, 3)} km²/GW`, 'a_rad'))), bar,
    h('p', { class: 'meter-note' }, ...(extra > 1e-6
      ? ['Hatched: above the ', live(fix(probe.radiator, 2), 'L1 design a_rad ÷ power (baseline allowance)', probe.radiator), ' baseline. Costs ',
        live(`${fix(extra * probe.areal, 3)} kg/kW`, 'extra a_rad × areal mass, both read from designs[]', extra * probe.areal), ' of mass, never a rejection.']
      : ['At the baseline allowance, so no extra mass.']))));

  const row = (label, ...value) => h('div', {}, h('dt', {}, label), h('dd', {}, ...value));
  $('sheet-body').replaceChildren(h('p', { class: 'sheet-status' }, ...status, ' ', ORBITS[orbit].note), meters,
    h('dl', { class: 'facts' },
      row('Mass at launch', field(`${int(d.mass_kg / 1000)} t`, 'mass_kg'), ', ', field(`${sig(d.mass_kg / useful)} kg/kW`, 'mass_kg')),
      row(isL1 ? 'Launches in 20 years, with tankers' : 'Launches in 20 years', field(int(d.n_launches_20yr), 'n_launches_20yr')),
      row('Service lost with one unit', field(`${sig(d.unit_loss * 100, 2)}%`, 'unit_loss')),
      row('Fragments over 10 cm if one breaks up', field(int(d.fragments_10cm), 'fragments_10cm')),
      !(state.flags & FLAG.slots) && row('Internal collision index', field(fmt(d.internal_index, { notation: 'compact', maximumSignificantDigits: 3 }), 'internal_index')),
      d.latency_delta_s > 0 && row('Added latency', field(`${sig(d.latency_delta_s)} s`, 'latency_delta_s')),
      d.cost_factor !== 1 && row('Relative deployment cost', field(`× ${sig(d.cost_factor)}`, 'cost_factor')),
      isL1 && row('Laser link capacity', live(`${sig(fleet.dsoc_bps / 1e9, 4)} Gbit/s`, `${call}\ndsoc_bps`, fleet.dsoc_bps))));
}

function renderControls() {
  for (const input of document.getElementsByName('model')) input.checked = Number(input.value) === state.model;
  $('f-oru').checked = Boolean(state.flags & FLAG.oru);
  $('f-cfrp').checked = Boolean(state.flags & FLAG.cfrp);
  $('f-slots').checked = Boolean(state.flags & FLAG.slots);
  if (document.activeElement !== $('f-gamma')) $('f-gamma').value = state.gamma;
  if (document.activeElement !== $('f-au')) $('f-au').value = state.au;
  $('link-capacity').replaceChildren('Link: ', live(`${sig(fleet.dsoc_bps / 1e9, 4)} Gbit/s`, `${callLabel()}\ndsoc_bps`, fleet.dsoc_bps));
  const notches = $('notches').children;
  for (let i = 0; i < notches.length; i++) notches[i].classList.toggle('on', i === state.model);
}

/* ------------------------------------------------------------ Twilight */

const sky = { runs: [], curves: [], error: null };
const hiddenAt = (p) => p.v === null;

function skyLabel(i) {
  const { mode } = SURFACES[i];
  const c = mode === CUSTOM && state.custom ? state.custom : { d: 0, albedo: 0, f0: 0, n: 0, m: 0 };
  return `brdf_json(${[mode, state.elev, state.dep, 1, c.d, c.albedo, c.f0, c.n, c.m].join(', ')})`;
}

function computeSky() {
  try {
    const runs = SURFACES.map(({ mode }, i) => {
      if (mode === CUSTOM && !state.custom) return null;
      const run = () => engine.brdf(mode, state.elev, state.dep, 1, state.custom);
      return i === state.surface ? null : run();
    });
    runs[state.surface] = engine.record('twilight', skyLabel(state.surface),
      () => engine.brdf(SURFACES[state.surface].mode, state.elev, state.dep, 1, state.custom));
    sky.runs = runs;
    sky.curves = runs.map((r) => (r ? bestByTilt(r.points) : null));
    sky.error = null;
  } catch (error) {
    sky.error = error.message;
  }
  renderSky();
}

function buildSky() {
  SURFACES.forEach((surface, i) => {
    const input = h('input', { type: 'radio', name: 'surface', value: i });
    input.addEventListener('change', () => setSurface(i));
    $('surfaces').append(h('label', { class: 'pick' }, input, h('span', { class: 'pick-name' }, surface.name), h('span', { class: 'pick-note' })));
  });
}

/** Custom coefficients start from the surface on screen, as the module reports it. */
function seedCustom() {
  const run = sky.runs[state.surface] ?? sky.runs.find(Boolean);
  state.custom ??= { d: run.diffuse_fraction, albedo: run.diffuse_albedo, f0: run.fresnel, n: run.exponent, m: run.reference_mag };
}

function setSurface(i) {
  if (SURFACES[i].mode === CUSTOM) { seedCustom(); selectAppTab(1); }
  state.surface = i;
  computeSky();
  saveLater();
}

function renderSky() {
  const run = sky.runs[state.surface];
  const curve = sky.curves[state.surface];
  if (sky.error) showError('tw-error', `The module rejects these values: ${sky.error}.`);
  else $('tw-error').hidden = true;

  for (const input of document.getElementsByName('surface')) input.checked = Number(input.value) === state.surface;
  document.querySelectorAll('#surfaces .pick-note').forEach((note, i) => {
    const r = sky.runs[i];
    note.textContent = !r ? 'edit in deep dive' : !r.sunlit ? 'in shadow'
      : r.min_net_loss === null ? 'stays too bright'
        : r.min_net_loss === 0 ? '0% power loss' : `needs ${pct(r.min_net_loss, r.min_net_loss < 0.1 ? 1 : 0)} power loss`;
  });

  const optics = state.custom ?? (run && { d: run.diffuse_fraction, albedo: run.diffuse_albedo, f0: run.fresnel, n: run.exponent, m: run.reference_mag });
  const put = (id, value) => { if (document.activeElement !== $(id)) $(id).value = Number(Number(value).toPrecision(5)); };
  put('t-elev', state.elev);
  put('t-dep', state.dep);
  if (optics) { put('c-d', optics.d); put('c-albedo', optics.albedo); put('c-f0', optics.f0); put('c-n', optics.n); put('c-m', optics.m); }

  const bare = sky.runs[0]?.min_net_loss;
  const visor = sky.runs[1]?.min_net_loss;
  if ($('w-glare-bare') && bare !== null && bare !== undefined) {
    $('w-glare-bare').textContent = `${Math.round(bare * 100)}% power lost`;
    $('w-glare-visor').textContent = visor !== null && visor !== undefined ? `(drops to ${pct(visor, 1)} with a dark visor)` : '';
  }

  if (curve?.length) $('tilt').max = Math.round(curve.at(-1).theta_deg);
  renderTilt();
  renderLastCall('twilight');
}

function currentPoint() {
  const curve = sky.curves[state.surface];
  if (!curve?.length) return null;
  return curve.reduce((a, b) => (Math.abs(b.theta_deg - state.tilt) < Math.abs(a.theta_deg - state.tilt) ? b : a));
}

function renderTilt() {
  const run = sky.runs[state.surface];
  const p = currentPoint();
  if (!run || !p) {
    $('curve').replaceChildren();
    $('readout').replaceChildren();
    $('curve-note').textContent = run && !run.sunlit ? 'In Earth’s shadow' : 'No result';
    return;
  }
  const tilt = Math.round(p.theta_deg);
  if (document.activeElement !== $('tilt')) $('tilt').value = tilt;
  if ($('tilt-out')) $('tilt-out').textContent = `${tilt}°`;
  $('tilt').setAttribute('aria-valuetext', `${tilt} degrees, ${hiddenAt(p) ? 'not visible' : `magnitude ${fix(p.v, 1)}`}`);
  $('curve-note').textContent = `${SURFACES[state.surface].name}, tilted ${tilt}°`;
  if ($('appendix')?.open && activeAppTab === 1) { drawCurve(p); renderReadout(run, p); }
}

function renderReadout(run, p) {
  const field = (text, name) => live(text, `${skyLabel(state.surface)}\npoints[${run.points.indexOf(p)}].${name}`, p[name]);
  const item = (label, value) => h('div', {}, h('dt', {}, label), h('dd', {}, value));
  $('readout').replaceChildren(
    item('Magnitude', hiddenAt(p) ? 'Not visible' : field(fix(p.v, 2), 'v')),
    item('Net power loss', field(pct(p.net_loss, 2), 'net_loss')),
    item('Radiator, same area', field(`${fix(p.temp_k, 1)} K`, 'temp_k')),
    item('Mass, same temperature', field(p.extra_mass > 0 ? `+${pct(p.extra_mass, 2)}` : pct(0, 0), 'extra_mass')));
}

function setTilt(deg) {
  state.tilt = deg;
  renderTilt();
  saveLater();
}

function drawCurve(p) {
  const box = $('curve');
  const W = Math.max(300, box.clientWidth || 480);
  const H = Math.round(clamp(W * 0.6, 280, 440));
  const m = { l: 34, r: 14, t: 24, b: 40 };
  const visible = sky.curves.map((c) => c?.filter((q) => !hiddenAt(q)));
  const present = visible.filter((c) => c?.length);
  const xMax = Math.ceil(Math.max(...present.map((c) => c.at(-1).net_loss)) * 10) / 10;
  const top = Math.floor(Math.min(...present.map((c) => c[0].v)));
  const bottom = Math.ceil(Math.max(probe.magnitude + 4, ...present.map((c) => c[0].v + 3)));
  const x = (loss) => m.l + (W - m.l - m.r) * (loss / xMax);
  const y = (v) => m.t + (H - m.t - m.b) * ((v - top) / (bottom - top));

  const svg = s('svg', { width: W, height: H, viewBox: `0 0 ${W} ${H}`, role: 'img', 'aria-label': `Magnitude against net power loss for ${present.length} surfaces. ${SURFACES[state.surface].name} is selected.` },
    s('defs', {}, s('clipPath', { id: 'plot' }, s('rect', { x: m.l, y: m.t - 4, width: W - m.l - m.r + 6, height: H - m.t - m.b + 4 }))));
  svg.append(s('rect', { class: 'zone', x: m.l, y: y(probe.magnitude), width: W - m.l - m.r, height: y(bottom) - y(probe.magnitude) }));
  const stepY = bottom - top > 12 ? 4 : 2;
  for (let v = Math.ceil(top / stepY) * stepY; v < bottom; v += stepY) {
    svg.append(s('line', { class: 'grid', x1: m.l, x2: W - m.r, y1: y(v), y2: y(v) }), s('text', { x: m.l - 8, y: y(v) + 4.5, 'text-anchor': 'end' }, int(v)));
  }
  const stepX = xMax > 0.45 ? 0.2 : xMax > 0.2 ? 0.1 : 0.05;
  for (let t = 0; t <= xMax + 1e-9; t += stepX) svg.append(s('text', { x: x(t), y: y(bottom) + 18, 'text-anchor': t === 0 ? 'start' : t > xMax - 0.02 ? 'end' : 'middle' }, `${int(t * 100)}%`));
  svg.append(s('text', { x: W - m.r, y: H - 4, 'text-anchor': 'end' }, 'Net power loss'));

  const lines = s('g', { 'clip-path': 'url(#plot)' });
  const order = SURFACES.map((_, i) => i).filter((i) => visible[i]?.length && i !== state.surface).concat(state.surface);
  for (const i of order) lines.append(s('path', { class: `line${i === state.surface ? ' on' : ''}`, d: visible[i].map((q, k) => `${k ? 'L' : 'M'}${x(q.net_loss).toFixed(1)} ${y(q.v).toFixed(1)}`).join('') }));
  svg.append(lines, s('line', { class: 'limit', x1: m.l, x2: W - m.r, y1: y(probe.magnitude), y2: y(probe.magnitude) }),
    s('text', { class: 'name low', x: m.l + 8, y: y(bottom) - 10 }, `Fainter than V = ${upTo(probe.magnitude, 1)}`));

  const used = [];
  for (const i of [...order].reverse()) {
    const q = visible[i].find((c) => c.net_loss >= xMax * 0.06) ?? visible[i][0];
    const ly = y(q.v) - 9;
    if (used.some((u) => Math.abs(u - ly) < 16)) continue;
    used.push(ly);
    svg.append(s('text', { class: `name${i === state.surface ? ' on' : ''}${q.v > probe.magnitude + 0.6 ? ' low' : ''}`, x: x(q.net_loss) + 4, y: ly }, SURFACES[i].name));
  }
  const px = x(p.net_loss);
  svg.append(s('line', { class: 'cross', x1: px, x2: px, y1: m.t, y2: y(bottom) }));
  if (!hiddenAt(p) && p.v <= bottom) svg.append(s('circle', { class: 'dot', cx: px, cy: y(p.v), r: 7 }));

  const seek = (e) => {
    const r = box.getBoundingClientRect();
    const loss = clamp((((e.clientX - r.left) * W) / r.width - m.l) / (W - m.l - m.r), 0, 1) * xMax;
    const q = sky.curves[state.surface].reduce((a, b) => (Math.abs(b.net_loss - loss) < Math.abs(a.net_loss - loss) ? b : a));
    setTilt(Math.round(q.theta_deg));
  };
  box.onpointerdown = (e) => { box.setPointerCapture(e.pointerId); seek(e); };
  box.onpointermove = (e) => { if (box.hasPointerCapture(e.pointerId)) seek(e); };
  box.replaceChildren(svg);
}

/* ---------------------------------------------------- Check it yourself */

async function renderHash() {
  const { bytes, module } = engine;
  $('hash-facts').textContent = `${int(bytes.byteLength)} bytes, ${int(WebAssembly.Module.imports(module).length)} imports, loaded from ${WASM_URL}`;
  if (!globalThis.crypto?.subtle) {
    $('hash').textContent = 'Your browser only computes hashes over HTTPS or on localhost.';
    $('copy-hash').hidden = true;
    return;
  }
  const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes));
  const hex = [...digest].map((b) => b.toString(16).padStart(2, '0')).join('');
  $('hash').replaceChildren(...hex.match(/.{8}/g).map((part) => h('span', {}, part)));
  $('copy-hash').onclick = (e) => copy(hex, e.currentTarget);
}
function renderLastCall(kind) {
  const last = engine.last[kind];
  if (!last) return;
  $('last-call').textContent = last.label;
  $('last-facts').textContent = `Returned ${int(last.bytes)} bytes in ${last.ms < 0.1 ? 'under 0.1' : fix(last.ms, 1)} ms in this browser.`;
  if ($('raw').open) renderRaw();
}
const rawKind = () => document.querySelector('input[name="raw"]:checked').value;
function renderRaw() { $('raw-json').textContent = JSON.stringify(engine.last[rawKind()]?.data ?? null, null, 2); }

/* --------------------------------------------------------------- Shared */

function showError(id, message) { $(id).textContent = message; $(id).hidden = false; }

async function copy(text, button) {
  const tr = I18N.t();
  const label = button.textContent;
  try { await navigator.clipboard.writeText(text); button.textContent = tr.copied; } catch { button.textContent = tr.copyBlocked; }
  setTimeout(() => { button.textContent = button.id === 'copy-link' ? I18N.t().copyLink : label; }, 1600);
}

function applyLanguage(lang) {
  I18N.set(lang);
  const tr = I18N.t();
  document.title = tr.pageTitle;
  document.querySelectorAll('#lang-switch .lang-btn').forEach((b) => {
    b.setAttribute('aria-pressed', String(b.dataset.lang === I18N.lang));
  });
  document.querySelectorAll('[data-i18n]').forEach((el) => {
    const val = tr[el.dataset.i18n];
    if (typeof val === 'string') {
      if (el.dataset.i18n === 'bioP1' || el.dataset.i18n === 'bioP2' || el.dataset.i18n === 'verifySub') el.innerHTML = val;
      else el.textContent = val;
    }
  });
  if ($('ev-proof-line')) $('ev-proof-line').innerHTML = tr.evProofHtml;
  document.querySelectorAll('#models .pick-name').forEach((el, i) => {
    if (tr.models[i]) el.textContent = tr.models[i];
  });
  const rigorCards = document.querySelectorAll('#rigor-grid .rigor-card');
  rigorCards.forEach((card, i) => {
    const item = tr.rigor[i];
    if (!item) return;
    card.querySelector('.rigor-num').textContent = item[0];
    card.querySelector('h3').textContent = item[1];
    card.querySelector('p').textContent = item[2];
  });
  const workItems = document.querySelectorAll('#work-strip .work-item');
  workItems.forEach((el, i) => {
    const item = tr.work[i];
    if (!item) return;
    el.querySelector('b').textContent = item[0];
    el.querySelector('span:last-of-type').innerHTML = item[1];
  });
  document.querySelectorAll('#app-tabs .ev-tab').forEach((el, i) => {
    if (tr.appTabs?.[i]) el.textContent = tr.appTabs[i];
  });
  const boundItems = document.querySelectorAll('#bound-grid .bound-item');
  boundItems.forEach((el, i) => {
    const item = tr.bounds?.[i];
    if (!item) return;
    el.querySelector('h4').textContent = item[0];
    if (item[1]) el.querySelector('p').innerHTML = item[1];
  });
  if ($('cv-alumina') && probe.alumina) $('cv-alumina').replaceChildren(live(`${upTo(probe.alumina * 1000, 0)} t/yr`, 'probe: al2o3_gg_year where walls.climate flips', probe.alumina));
  if ($('cv-rad') && probe.radiator) $('cv-rad').replaceChildren(live(`${fix(probe.radiator, 2)} km²/GW`, 'L1 design a_rad ÷ power (baseline allowance)', probe.radiator));
  if ($('cv-areal') && probe.areal) $('cv-areal').replaceChildren(live(`${upTo(probe.areal, 2)} kg/m²`, '(LEO mass_kg − L1 mass_kg) ÷ (LEO a_rad − L1 a_rad)', probe.areal));
  const oqItems = document.querySelectorAll('#open-q-grid .oq-item');
  oqItems.forEach((el, i) => {
    const item = tr.openQ?.[i];
    if (!item) return;
    el.querySelector('h4').textContent = item[0];
    el.querySelector('p').textContent = item[1];
  });
  if (fleet) {
    renderWalls();
    renderFleet();
    renderEvidenceTab(activeEvTab);
    if (still) { burnupScene?.draw(0); l1Scene?.draw(0); }
  }
}

function toHash() {
  const p = new URLSearchParams({ gw: state.gw, model: state.model });
  if (state.pick.orbit !== 0 || state.pick.size !== SHOWN.size) p.set('cell', `${state.pick.orbit}-${state.pick.size}`);
  for (const k of ['flags', 'gamma', 'au']) if (state[k] !== FLEET_DEFAULTS[k]) p.set(k, state[k]);
  if (state.surface) p.set('surface', state.surface);
  if (state.tilt) p.set('tilt', state.tilt);
  for (const k of ['elev', 'dep']) if (state[k] !== SKY_DEFAULTS[k]) p.set(k, state[k]);
  if (state.custom) p.set('fit', ['d', 'albedo', 'f0', 'n', 'm'].map((k) => state.custom[k]).join('_'));
  if (Math.abs(customKg - DEFAULT_CUSTOM_KG) > 1e-6) p.set('kg', customKg);
  return p.toString();
}

function fromHash() {
  const raw = location.hash.slice(1);
  if (!raw.includes('=')) return false;
  const p = new URLSearchParams(raw);
  const number = (key, lo, hi, fallback, whole) => {
    const x = p.has(key) ? Number(p.get(key)) : NaN;
    return Number.isFinite(x) && x >= lo && x <= hi && (!whole || Number.isInteger(x)) ? x : fallback;
  };
  state.gw = snapPower(number('gw', GW_MIN, GW_MAX, 10));
  state.model = number('model', 0, MODELS.length - 1, FLEET_DEFAULTS.model, true);
  state.flags = number('flags', 0, 7, FLEET_DEFAULTS.flags, true);
  state.gamma = number('gamma', 0, 1e12, FLEET_DEFAULTS.gamma);
  state.au = number('au', 0.01, 2, FLEET_DEFAULTS.au);
  const [o, z] = (p.get('cell') ?? '').split('-').map(Number);
  state.pick = o in ORBITS && z >= 0 && z < probe.sizes.length ? { orbit: o, size: z } : { orbit: 0, size: SHOWN.size };
  state.elev = number('elev', 1, 90, SKY_DEFAULTS.elev);
  state.dep = number('dep', 0, 18, SKY_DEFAULTS.dep);
  state.tilt = number('tilt', 0, 90, 0);
  const fit = (p.get('fit') ?? '').split('_').map(Number);
  state.custom = fit.length === 5 && fit.every(Number.isFinite) ? { d: fit[0], albedo: fit[1], f0: fit[2], n: fit[3], m: fit[4] } : null;
  state.surface = number('surface', 0, state.custom ? 3 : 2, 0, true);
  customKg = number('kg', 4, 120, DEFAULT_CUSTOM_KG);
  return true;
}

let saveTimer = 0;
function saveLater() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => {
    history.replaceState(null, '', `${location.pathname}${location.search}#${toHash()}`);
    $('announce').textContent = `At ${$('g-power').textContent}, ${$('g-pass').textContent} ${$('g-pass-label').textContent}. ${$('g-lock').textContent} ${$('g-lock-label').textContent}.`;
  }, 350);
}

/* Tooltip: shows the call behind a number. */
function bindTips() {
  const tip = $('tip');
  const show = (el) => {
    tip.replaceChildren(h('b', {}, el.getAttribute('value')), el.dataset.path);
    tip.hidden = false;
    const a = el.getBoundingClientRect();
    const b = tip.getBoundingClientRect();
    tip.style.left = `${clamp(a.left, 12, innerWidth - b.width - 12)}px`;
    tip.style.top = `${a.bottom + b.height + 14 > innerHeight ? a.top - b.height - 8 : a.bottom + 8}px`;
  };
  const hide = () => { tip.hidden = true; };
  document.addEventListener('pointerover', (e) => { const el = e.target.closest?.('.live'); if (el) show(el); else if (e.pointerType === 'mouse') hide(); });
  document.addEventListener('click', (e) => { const el = e.target.closest?.('.live'); if (el && !el.closest('label')) show(el); else hide(); });
  addEventListener('keydown', (e) => { if (e.key === 'Escape') hide(); });
  addEventListener('scroll', hide, { passive: true, capture: true });
}

let activeAppTab = 0;
function selectAppTab(idx) {
  activeAppTab = idx;
  document.querySelectorAll('#app-tabs .ev-tab').forEach((btn) => {
    btn.setAttribute('aria-selected', String(Number(btn.dataset.app) === idx));
  });
  for (let i = 0; i < 4; i++) {
    const panel = $(`app-panel-${i}`);
    if (panel) panel.hidden = i !== idx;
  }
  if ($('appendix')?.open) {
    if (idx === 0 && fleet) renderDesigns();
    if (idx === 1 && sky.runs.length) renderTilt();
    if (idx === 3 && $('raw')?.open) renderRaw();
  }
}

function bindControls() {
  document.querySelectorAll('#lang-switch .lang-btn').forEach((btn) => {
    btn.addEventListener('click', () => applyLanguage(btn.dataset.lang));
  });
  document.querySelectorAll('#app-tabs .ev-tab').forEach((btn) => {
    btn.addEventListener('click', () => selectAppTab(Number(btn.dataset.app)));
  });
  document.querySelectorAll('#stress-presets .preset-btn').forEach((btn) => {
    btn.addEventListener('click', () => {
      stopIntro();
      setFleet({ flags: Number(btn.dataset.flags) });
    });
  });
  $('copy-proof')?.addEventListener('click', (e) => copy(buildProofBrief(), e.currentTarget));
  $('btn-jump-100')?.addEventListener('click', () => {
    stopIntro();
    const target = state.gw >= 90 ? 10 : 100;
    const from = state.gw;
    const start = performance.now();
    const step = (now) => {
      const t = clamp((now - start) / 680, 0, 1);
      const ease = 1 - (1 - t) ** 3;
      setPower(snapPower(from + (target - from) * ease));
      if (t < 1) requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  });
  $('csat-kg')?.addEventListener('input', (e) => {
    customKg = Number(e.target.value);
    renderCustomSat();
    saveLater();
  });
  $('btn-print-profile')?.addEventListener('click', () => window.print());
  const progressBar = $('read-progress-bar');
  if (progressBar) {
    const syncProgress = () => {
      const max = Math.max(1, document.documentElement.scrollHeight - window.innerHeight);
      progressBar.style.width = `${clamp((window.scrollY / max) * 100, 0, 100).toFixed(1)}%`;
    };
    addEventListener('scroll', syncProgress, { passive: true });
    addEventListener('resize', syncProgress, { passive: true });
    syncProgress();
  }
  // Engineer keyboard shortcuts (ignored while typing in inputs)
  addEventListener('keydown', (e) => {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const tag = e.target?.tagName;
    if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return;
    if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
      stopIntro();
      const u = clamp(toUnit(state.gw) + (e.key === 'ArrowRight' ? 0.04 : -0.04), 0, 1);
      setPower(snapPower(fromUnit(u)));
    } else if (['1', '2', '3', '4'].includes(e.key)) {
      stopIntro();
      setFleet({ model: Number(e.key) - 1 });
    } else if (e.key === 'l' || e.key === 'L') {
      const langs = ['en', 'fr', 'es', 'zh'];
      applyLanguage(langs[(langs.indexOf(I18N.lang) + 1) % langs.length]);
    }
  });
  // Floating side chapter rail observer
  const chDots = [...document.querySelectorAll('#chapter-rail .ch-dot')];
  if (chDots.length) {
    const obs = new IntersectionObserver((entries) => {
      const vis = entries.filter((en) => en.isIntersecting).sort((a, b) => b.intersectionRatio - a.intersectionRatio)[0];
      if (!vis) return;
      chDots.forEach((d) => d.setAttribute('aria-current', String(d.dataset.sec === vis.target.id)));
    }, { threshold: [0.2, 0.5] });
    chDots.forEach((d) => { const el = $(d.dataset.sec); if (el) obs.observe(el); });
  }
  $('appendix')?.addEventListener('toggle', () => {
    if ($('appendix').open) selectAppTab(activeAppTab);
  });
  const photo = $('about-photo');
  if (photo) {
    const ok = () => $('about-portrait')?.classList.add('has-photo');
    const miss = () => { photo.hidden = true; $('about-portrait')?.classList.remove('has-photo'); };
    if (photo.complete) { if (photo.naturalWidth > 0) ok(); else miss(); }
    else { photo.addEventListener('load', ok); photo.addEventListener('error', miss); }
  }
  for (const id of ['gw', 'gw2', 'gw3']) $(id)?.addEventListener('input', (e) => { stopIntro(); setPower(fromUnit(e.target.value / 1000)); });
  document.querySelectorAll('#ev-tabs .ev-tab').forEach((btn) => {
    btn.addEventListener('click', () => renderEvidenceTab(Number(btn.dataset.src)));
  });
  $('btn-collide')?.addEventListener('click', () => {
    const leo = fleet ? orbitDesigns(fleet, SHOWN.orbit)[SHOWN.size].d : null;
    burnupScene?.triggerCollision(leo?.fragments_10cm ?? 0);
  });
  $('btn-prompt-l1')?.addEventListener('click', () => {
    const tr = I18N.t();
    const badge = $('l1-badge-text');
    const race = $('l1-race');
    const gBar = $('race-ground');
    const gTxt = $('race-ground-t');
    const lBar = $('race-l1');
    const lTxt = $('race-l1-t');
    if (race) race.hidden = false;
    if (gBar) { gBar.style.width = '0%'; requestAnimationFrame(() => { gBar.style.width = '100%'; }); }
    if (gTxt) gTxt.textContent = tr.raceDone(fix(0.04, 2));
    l1Scene?.sendPrompt(({ state: st, t, dur }) => {
      const tNow = I18N.t();
      const pctDone = clamp((t / dur) * 100, 0, 100);
      if (lBar) lBar.style.width = `${pctDone}%`;
      if (lTxt) lTxt.textContent = st === 'done' ? tNow.raceDone(fix(dur, 1)) : `${fix(t, 1)} s`;
      if (!badge) return;
      if (st === 'sending') badge.textContent = tNow.l1Sending(fix(t, 1), fix(dur, 1));
      else if (st === 'returning') badge.textContent = tNow.l1Returning(fix(t, 1), fix(dur, 1));
      else badge.textContent = tNow.l1Arrived(fix(dur, 1));
    });
  });
  for (const [id, bit] of [['f-oru', FLAG.oru], ['f-cfrp', FLAG.cfrp], ['f-slots', FLAG.slots]]) {
    $(id).addEventListener('change', (e) => setFleet({ flags: e.target.checked ? state.flags | bit : state.flags & ~bit }));
  }
  const numeric = (id, apply) => $(id).addEventListener('input', (e) => {
    if (e.target.value !== '' && Number.isFinite(e.target.valueAsNumber)) apply(e.target.valueAsNumber);
  });
  // A rejected value keeps the last good result on screen and explains itself.
  const tryFleet = (patch) => {
    const before = { gamma: state.gamma, au: state.au };
    Object.assign(state, patch);
    renderFleet();
    if ($('fleet-error').hidden) saveLater();
    else Object.assign(state, before);
  };
  numeric('f-gamma', (gamma) => tryFleet({ gamma }));
  numeric('f-au', (au) => tryFleet({ au }));
  $('fleet-reset').addEventListener('click', () => setFleet({ flags: FLEET_DEFAULTS.flags, gamma: FLEET_DEFAULTS.gamma, au: FLEET_DEFAULTS.au }));

  $('tilt').addEventListener('input', (e) => setTilt(Number(e.target.value)));
  const trySky = (apply) => {
    const before = { elev: state.elev, dep: state.dep, surface: state.surface, custom: state.custom && { ...state.custom } };
    apply();
    computeSky();
    if (sky.error) Object.assign(state, before);
    else saveLater();
  };
  numeric('t-elev', (elev) => trySky(() => { state.elev = elev; }));
  numeric('t-dep', (dep) => trySky(() => { state.dep = dep; }));
  for (const [id, key] of [['c-d', 'd'], ['c-albedo', 'albedo'], ['c-f0', 'f0'], ['c-n', 'n'], ['c-m', 'm']]) {
    numeric(id, (value) => trySky(() => { seedCustom(); state.custom = { ...state.custom, [key]: value }; state.surface = 3; }));
  }
  $('tw-reset').addEventListener('click', () => {
    Object.assign(state, SKY_DEFAULTS, { custom: null, surface: state.surface === 3 ? 0 : state.surface });
    computeSky();
    saveLater();
  });

  $('raw').addEventListener('toggle', () => { if ($('raw').open) renderRaw(); });
  for (const input of document.getElementsByName('raw')) input.addEventListener('change', renderRaw);
  $('copy-json').addEventListener('click', (e) => copy(JSON.stringify(engine.last[rawKind()].data), e.currentTarget));
  $('copy-link').addEventListener('click', (e) => copy(`${location.origin}${location.pathname}#${toHash()}`, e.currentTarget));
  addEventListener('hashchange', () => { if (fromHash()) { stopIntro(); renderFleet(); computeSky(); } });
}

/* ---------------------------------------------------------------- Scenes */

/** Each scene runs only while it is on screen and the tab is visible. */
function whileVisible(element, scene) {
  let inView = false;
  const update = () => (inView && !document.hidden ? scene.start() : scene.stop());
  new IntersectionObserver(([entry]) => { inView = entry.isIntersecting; update(); }, { threshold: 0.02 }).observe(element);
  document.addEventListener('visibilitychange', update);
}

function placeScopeLabel() {
  if (!duskScene) return;
  const at = duskScene.layout();
  const label = $('scope-label').style;
  label.setProperty('--sx', `${at.scope[0] * 100}%`);
  label.setProperty('--sy', `calc(${(1 - at.scope[1] + at.radius) * 100}% + 10px)`);
}

function startScenes() {
  const query = new URLSearchParams(location.search);
  const pinned = query.has('quality') ? clamp(Math.round(Number(query.get('quality'))) || 0, 0, 4) : null;
  let maps = Promise.resolve();
  try {
    orbitScene = new OrbitScene($('orbit'), {
      shell: 1 + probe.altitude / 6371e3, still, level: pinned,
      onDots: () => { if (fleet) requestAnimationFrame(renderFleet); },
    });
    maps = orbitScene.loadMaps('./assets/').catch((error) => console.warn('Earth maps did not load.', error));
    whileVisible($('top'), orbitScene);
  } catch (error) {
    orbitScene = null;
    $('top').classList.add('flat');
    console.warn('The orbit scene needs WebGL2.', error);
  }
  if ($('burnup-canvas')) {
    burnupScene = new BurnupScene($('burnup-canvas'), { still });
    whileVisible($('burnup'), burnupScene);
  }
  if ($('l1-canvas')) {
    l1Scene = new L1Scene($('l1-canvas'), { still });
    whileVisible($('l1-trap'), l1Scene);
  }
  addEventListener('resize', () => {
    if (still) { orbitScene?.settle(); burnupScene?.draw(0); l1Scene?.draw(0); }
    if ($('appendix')?.open && activeAppTab === 1) renderTilt();
  });
  return Promise.race([maps, new Promise((resolve) => { setTimeout(resolve, 1500); })]);
}

/* The opening move: from one gigawatt inside the ring to the full crown. */
let introFrame = 0;
let introDone = false;
function stopIntro() {
  if (introDone) return;
  introDone = true;
  cancelAnimationFrame(introFrame);
  document.querySelector('#power-slider .thumb').classList.remove('hint');
}
function playIntro(target) {
  const start = performance.now() + 650;
  const step = (now) => {
    if (introDone) return;
    const t = clamp((now - start) / 2100, 0, 1);
    const eased = t < 0.5 ? 4 * t ** 3 : 1 - (-2 * t + 2) ** 3 / 2;
    state.gw = t === 1 ? target : snapPower(fromUnit(toUnit(target) * eased));
    renderFleet();
    if (t < 1) introFrame = requestAnimationFrame(step);
    else document.querySelector('#power-slider .thumb').classList.add('hint');
  };
  introFrame = requestAnimationFrame(step);
}

function fail(error) {
  $('fatal').hidden = false;
  $('fatal').textContent = location.protocol === 'file:'
    ? 'Browsers block WebAssembly on pages opened as files. Serve this folder over HTTP, for example with: python3 -m http.server'
    : `The model did not load: ${error.message}. Check that starmind_wasm.wasm sits next to index.html, then reload.`;
  $('fleet-line').textContent = '';
  $('wall').textContent = 'some point';
  console.error(error);
}

async function main() {
  const { repo } = document.body.dataset;
  if (/^https:\/\//.test(repo) && $('repo-link')) { $('repo-link').hidden = false; $('repo-link').href = repo; }

  engine = await Engine.load(WASM_URL);
  probeThresholds();
  const restored = fromHash();
  const target = state.gw;
  buildFleet();
  buildSky();
  bindTips();
  bindControls();

  const intro = !restored && !still;
  if (intro) state.gw = GW_MIN;
  const ready = startScenes();
  applyLanguage(I18N.lang);
  renderFleet();
  if (intro) {
    await ready;
    if (!introDone) playIntro(target);
  } else introDone = true;

  $('cv-alumina').replaceChildren(live(`${upTo(probe.alumina * 1000, 0)} t/yr`, 'probe: al2o3_gg_year where walls.climate flips', probe.alumina));
  $('cv-rad').replaceChildren(live(`${fix(probe.radiator, 2)} km²/GW`, 'L1 design a_rad ÷ power (baseline allowance)', probe.radiator));
  $('cv-areal').replaceChildren(live(`${upTo(probe.areal, 2)} kg/m²`, '(LEO mass_kg − L1 mass_kg) ÷ (LEO a_rad − L1 a_rad)', probe.areal));
  renderHash();
  probeSky();
  computeSky();
  renderLastCall('fleet');
}

main().catch(fail);
