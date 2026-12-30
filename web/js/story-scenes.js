'use strict';

/*
 * Sections 2 & 3 - Lightweight HiDPI Canvas 2D cinematic scenes
 * (zero extra WebGL contexts, razor-sharp anti-aliased vector & particle motion):
 *   - BurnupScene: curved Earth limb + stratosphere band + live re-entry meteor shower
 *                  whose density & alumina haze scale with WASM n_obj and al2o3_gg_year.
 *   - L1Scene:     Earth (left) -> Sun-Earth L1 (right, 1.5M km) with animated 4.77x
 *                  tanker transfer arcs and a real-time 10-second round-trip laser pulse.
 */

class BurnupScene {
  constructor(canvas, { still = false } = {}) {
    this.canvas = canvas;
    this.ctx = canvas.getContext('2d');
    this.still = still;
    this.running = false;
    this.time = 0;
    this.goal = { ratio: 0.55, count: 57143, broken: false, limitTons: 25000 };
    this.now = { ratio: 0.55 };
    this.nightTex = null;
    this.dayTex = null;
    this.meteors = [];
    this.dust = [];
    this.blasts = [];
    this.seed();
    this.loadMaps();
  }

  triggerCollision(fragmentsCount = 0) {
    // Spawn a dramatic two-satellite orbital impact in the upper-right sky above the ozone layer.
    const cx = 0.56 + (Math.random() - 0.5) * 0.22;
    const cy = 0.30 + (Math.random() - 0.5) * 0.10;
    const sparks = [];
    const n = 130;
    for (let i = 0; i < n; i++) {
      const a = Math.random() * Math.PI * 2;
      const spd = 0.04 + Math.random() * 0.28;
      // Debris spreads fastest along the horizontal orbital shear belt + some falls downward.
      sparks.push({
        vx: Math.cos(a) * spd * 1.9,
        vy: Math.sin(a) * spd * 0.65 + (Math.random() < 0.28 ? 0.08 : 0),
        size: 0.7 + Math.random() * 1.5,
        warm: Math.random(),
      });
    }
    this.blasts.push({ x: cx, y: cy, age: 0, dur: 6.5, count: fragmentsCount, sparks });
    if (this.blasts.length > 3) this.blasts.shift();
  }

  loadMaps() {
    const load = (src, cb) => {
      const img = new Image();
      img.decoding = 'async';
      img.onload = () => { cb(img); if (this.still) this.draw(0); };
      img.src = src;
    };
    load('./assets/earth-lights.webp', (img) => { this.nightTex = img; });
    load('./assets/earth-day.webp', (img) => { this.dayTex = img; });
  }

  seed() {
    for (let i = 0; i < 120; i++) {
      this.meteors.push({
        x: Math.random(),
        y: Math.random(),
        speed: 0.22 + Math.random() * 0.34,
        len: 0.05 + Math.random() * 0.08,
        phase: Math.random(),
        size: 0.7 + Math.random() * 1.4,
      });
    }
    for (let i = 0; i < 90; i++) {
      this.dust.push({
        x: Math.random(),
        y: Math.random(),
        r: 18 + Math.random() * 55,
        drift: 0.004 + Math.random() * 0.008,
        a: 0.15 + Math.random() * 0.35,
      });
    }
  }

  set({ ratio, count, broken, limitTons = 25000 }) {
    this.goal.ratio = Math.max(0.02, ratio);
    this.goal.count = count;
    this.goal.broken = broken;
    this.goal.limitTons = limitTons;
    if (this.still) { this.now.ratio = this.goal.ratio; this.draw(0); }
  }

  start() {
    if (this.still) { this.draw(0); return; }
    if (this.running) return;
    this.running = true;
    this.last = performance.now();
    const loop = (t) => {
      if (!this.running) return;
      const dt = Math.min((t - this.last) / 1000, 0.05);
      this.last = t;
      this.draw(dt);
      this.raf = requestAnimationFrame(loop);
    };
    this.raf = requestAnimationFrame(loop);
  }

  stop() { this.running = false; cancelAnimationFrame(this.raf); }

  draw(dt) {
    const c = this.canvas;
    const cw = c.clientWidth;
    const ch = c.clientHeight;
    if (!cw || !ch) return;
    const dpr = Math.min(devicePixelRatio || 1, 2);
    const w = Math.round(cw * dpr);
    const h = Math.round(ch * dpr);
    if (c.width !== w || c.height !== h) { c.width = w; c.height = h; }

    this.time += dt;
    this.now.ratio += (this.goal.ratio - this.now.ratio) * (1 - Math.exp(-dt * 8));
    const ratio = this.now.ratio;
    const heat = Math.min(1, Math.max(0, (ratio - 0.55) / 0.85));

    const ctx = this.ctx;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

    // 1. Pitch-black upper space.
    ctx.fillStyle = '#020308';
    ctx.fillRect(0, 0, cw, ch);

    // Subtle crisp stars in upper half.
    ctx.fillStyle = 'rgba(210, 224, 255, 0.35)';
    for (let i = 0; i < 65; i++) {
      const sx = ((i * 7919) % 1000) / 1000 * cw;
      const sy = ((i * 4217) % 1000) / 1000 * ch * 0.62;
      const sr = (i % 5 === 0) ? 1.2 : 0.7;
      ctx.fillRect(sx, sy, sr, sr);
    }

    // Earth curvature geometry (higher, clearer glowing horizon on mobile/tablet).
    const narrow = cw < 820;
    const earthR = narrow ? Math.max(cw * 1.25, ch * 1.35) : Math.max(cw * 2.1, ch * 2.6);
    const cx = cw * 0.5;
    const cy = ch * (narrow ? 0.56 : 0.78) + earthR;
    const stratoR = earthR + ch * (narrow ? 0.09 : 0.14);
    const upperR = earthR + ch * (narrow ? 0.18 : 0.28);

    // 2. Stratosphere alumina haze band (cool blue when safe -> glowing ember orange when past 25 Gg/yr).
    const hazeGrad = ctx.createRadialGradient(cx, cy, earthR, cx, cy, upperR + ch * 0.12);
    const rCol = Math.round(45 + 210 * heat);
    const gCol = Math.round(115 - 25 * heat);
    const bCol = Math.round(220 - 175 * heat);
    const hazeAlpha = Math.min(0.46, 0.08 + Math.min(ratio, 2.2) * 0.16);
    hazeGrad.addColorStop(0, `rgba(${rCol}, ${gCol}, ${bCol}, ${hazeAlpha * 1.15})`);
    hazeGrad.addColorStop(0.42, `rgba(${rCol}, ${gCol}, ${bCol}, ${hazeAlpha * 0.82})`);
    hazeGrad.addColorStop(0.82, `rgba(${rCol}, ${gCol}, ${bCol}, ${hazeAlpha * 0.16})`);
    hazeGrad.addColorStop(1, 'rgba(0,0,0,0)');
    ctx.fillStyle = hazeGrad;
    ctx.fillRect(0, 0, cw, ch);

    // Drifting alumina dust clouds concentrated in the stratosphere arc.
    ctx.save();
    for (let i = 0; i < this.dust.length; i++) {
      const p = this.dust[i];
      const px = ((p.x + this.time * p.drift) % 1.15 - 0.075) * cw;
      const dx = px - cx;
      const arcY = cy - Math.sqrt(Math.max(1, stratoR * stratoR - dx * dx));
      const py = arcY + (p.y - 0.5) * ch * 0.13;
      const alpha = p.a * Math.min(0.32, 0.03 + ratio * 0.12);
      const dg = ctx.createRadialGradient(px, py, 0, px, py, p.r * (0.7 + Math.min(ratio, 2) * 0.35));
      dg.addColorStop(0, `rgba(${Math.round(180 + 75 * heat)}, ${Math.round(140 - 40 * heat)}, ${Math.round(120 - 80 * heat)}, ${alpha})`);
      dg.addColorStop(1, 'rgba(0,0,0,0)');
      ctx.fillStyle = dg;
      ctx.beginPath();
      ctx.arc(px, py, p.r * 1.2, 0, Math.PI * 2);
      ctx.fill();
    }
    ctx.restore();

    // Subtle dashed stratosphere altitude line + clean labels.
    ctx.save();
    ctx.beginPath();
    ctx.arc(cx, cy, stratoR, -Math.PI * 0.65, -Math.PI * 0.35);
    ctx.strokeStyle = heat > 0.35 ? 'rgba(255, 130, 82, 0.42)' : 'rgba(130, 175, 255, 0.32)';
    ctx.setLineDash([4, 6]);
    ctx.lineWidth = 1;
    ctx.stroke();
    ctx.setLineDash([]);

    const loc = typeof I18N !== 'undefined' ? I18N.t().locale : 'en-US';
    const tr = typeof I18N !== 'undefined' ? I18N.t() : null;
    if (!narrow) {
      const limTxt = Math.round(this.goal.limitTons).toLocaleString(loc);
      const labelX = Math.min(cw - 28, cw * 0.88);
      const labelY = cy - Math.sqrt(Math.max(1, stratoR * stratoR - (labelX - cx) ** 2)) - 9;
      ctx.font = '600 11.5px "IBM Plex Mono", monospace';
      ctx.fillStyle = heat > 0.35 ? 'rgba(255, 165, 125, 0.88)' : 'rgba(180, 208, 245, 0.72)';
      ctx.textAlign = 'right';
      ctx.fillText(tr ? tr.canvasOzone(limTxt) : `ALUMINA BUDGET · ${limTxt} t/yr ASSUMED`, labelX, labelY);

      // Clear visual callout for the re-entry streaks in upper-right space.
      const tagX = Math.min(cw - 28, cw * 0.88);
      const tagY = ch * 0.27;
      ctx.fillStyle = 'rgba(255, 217, 160, 0.85)';
      ctx.fillText(tr ? tr.canvasDeadSats : 'DEAD SATELLITES BURNING UP', tagX, tagY);
      ctx.strokeStyle = 'rgba(255, 217, 160, 0.42)';
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(tagX - 180, tagY - 4);
      ctx.lineTo(tagX - 210, tagY + 14);
      ctx.stroke();
    }
    ctx.restore();

    // 3. Curved re-entry trajectories with plasma shock head + fragmentation sparks!
    const active = Math.round(Math.min(this.meteors.length, Math.max(8, 12 + Math.log10(Math.max(100, this.goal.count)) * 22 - 34)));
    ctx.save();
    ctx.lineCap = 'round';
    for (let i = 0; i < active; i++) {
      const m = this.meteors[i];
      const prog = (m.phase + this.time * m.speed) % 1;
      // Curved grazing entry arc bending gently downward into the stratosphere.
      const startX = (m.x * 1.18 - 0.16) * cw;
      const startY = ch * 0.06 + m.y * ch * 0.22;
      const curveX = cw * 0.28 * prog;
      const curveY = ch * 0.48 * (prog * 0.65 + prog * prog * 0.35);
      const hx = startX + curveX;
      const hy = startY + curveY;

      const env = Math.sin(prog * Math.PI);
      const pBack = Math.max(0, prog - m.len * (0.7 + 0.5 * env));
      const tx = startX + cw * 0.28 * pBack;
      const ty = startY + ch * 0.48 * (pBack * 0.65 + pBack * pBack * 0.35);
      const mx = (tx + hx) * 0.5;
      const my = (ty + hy) * 0.5 - 3.5 * env;

      const grad = ctx.createLinearGradient(tx, ty, hx, hy);
      grad.addColorStop(0, 'rgba(255, 95, 35, 0)');
      grad.addColorStop(0.55, `rgba(255, 138, 62, ${0.52 * env})`);
      grad.addColorStop(0.88, `rgba(255, 218, 150, ${0.88 * env})`);
      grad.addColorStop(1, `rgba(255, 252, 240, ${0.98 * env})`);

      ctx.strokeStyle = grad;
      ctx.lineWidth = m.size * (0.8 + 0.55 * heat);
      ctx.beginPath();
      ctx.moveTo(tx, ty);
      ctx.quadraticCurveTo(mx, my, hx, hy);
      ctx.stroke();

      // Glowing white-gold plasma head + fragmentation sparks during peak ablation.
      if (env > 0.25) {
        ctx.fillStyle = `rgba(255, 250, 236, ${0.92 * env})`;
        ctx.beginPath();
        ctx.arc(hx, hy, m.size * 1.25, 0, Math.PI * 2);
        ctx.fill();

        if (prog > 0.42 && prog < 0.88 && (i % 2 === 0)) {
          for (let f = 1; f <= 3; f++) {
            const lag = f * 0.018;
            const fp = Math.max(0, prog - lag);
            const spread = (f - 2) * (prog - 0.42) * 26;
            const fx = startX + cw * 0.28 * fp + spread * 0.6;
            const fy = startY + ch * 0.48 * (fp * 0.65 + fp * fp * 0.35) + Math.abs(spread) * 0.35;
            const fa = env * (1 - f * 0.24) * 0.85;
            ctx.fillStyle = `rgba(255, 175, 95, ${fa})`;
            ctx.beginPath();
            ctx.arc(fx, fy, Math.max(0.7, m.size * 0.58), 0, Math.PI * 2);
            ctx.fill();
          }
        }
      }
    }
    ctx.restore();

    // 3b. Interactive orbital satellite collisions -> expanding NASA breakup debris clouds.
    if (this.blasts.length) {
      ctx.save();
      for (let b = this.blasts.length - 1; b >= 0; b--) {
        const bl = this.blasts[b];
        bl.age += dt;
        if (bl.age > bl.dur) { this.blasts.splice(b, 1); continue; }
        const bx = bl.x * cw;
        const by = bl.y * ch;
        const fade = 1 - Math.max(0, (bl.age - bl.dur * 0.55) / (bl.dur * 0.45));

        // Initial impact flash + expanding shock ring.
        if (bl.age < 0.9) {
          const k = 1 - bl.age / 0.9;
          const rg = ctx.createRadialGradient(bx, by, 0, bx, by, 44 * (1.2 - k * 0.7));
          rg.addColorStop(0, `rgba(255, 252, 240, ${k * 0.95})`);
          rg.addColorStop(0.35, `rgba(255, 145, 70, ${k * 0.55})`);
          rg.addColorStop(1, 'rgba(255, 90, 43, 0)');
          ctx.fillStyle = rg;
          ctx.beginPath();
          ctx.arc(bx, by, 48, 0, Math.PI * 2);
          ctx.fill();

          ctx.strokeStyle = `rgba(255, 217, 160, ${k * 0.55})`;
          ctx.lineWidth = 1.2;
          ctx.beginPath();
          ctx.arc(bx, by, bl.age * 110, 0, Math.PI * 2);
          ctx.stroke();
        }

        // Expanding debris fragments sheared along the orbital plane.
        for (let i = 0; i < bl.sparks.length; i++) {
          const sp = bl.sparks[i];
          const px = bx + sp.vx * bl.age * cw;
          const py = by + sp.vy * bl.age * ch + 0.012 * bl.age * bl.age * ch;
          const alpha = fade * (0.45 + 0.55 * sp.warm);
          ctx.fillStyle = sp.warm > 0.55
            ? `rgba(255, 195, 120, ${alpha})`
            : `rgba(255, 110, 60, ${alpha})`;
          ctx.beginPath();
          ctx.arc(px, py, sp.size, 0, Math.PI * 2);
          ctx.fill();
        }

        // Live WASM fragment callout right above the impact.
        if (bl.count > 0) {
          const nStr = Math.round(bl.count).toLocaleString(loc);
          ctx.font = '600 12px "Space Grotesk", system-ui, sans-serif';
          ctx.fillStyle = `rgba(255, 225, 185, ${fade * 0.95})`;
          ctx.textAlign = 'center';
          ctx.fillText(tr ? tr.canvasCollision(nStr) : `1 COLLISION → ${nStr} DEBRIS FRAGMENTS (>10 cm)`, bx, by - 22);
        }
      }
      ctx.restore();
    }

    // 4. Photographic dark Earth horizon (real NASA night city lights + subtle coastlines + Rayleigh rim).
    ctx.save();
    ctx.beginPath();
    ctx.arc(cx, cy, earthR, 0, Math.PI * 2);
    ctx.clip();

    ctx.fillStyle = '#030816';
    ctx.fillRect(0, cy - earthR, cw, ch - (cy - earthR));

    const horizonTop = cy - earthR;
    const bandH = ch - horizonTop + 40;
    const mapW = Math.max(cw * 1.35, 1400);
    const driftX = -((this.time * 4.5) % mapW);

    if (this.dayTex) {
      ctx.save();
      ctx.globalAlpha = narrow ? 0.26 : 0.16;
      ctx.drawImage(this.dayTex, driftX, horizonTop - bandH * 0.25, mapW, mapW * 0.5);
      ctx.drawImage(this.dayTex, driftX + mapW, horizonTop - bandH * 0.25, mapW, mapW * 0.5);
      ctx.restore();
    }
    if (this.nightTex) {
      ctx.save();
      ctx.globalAlpha = narrow ? 0.95 : 0.85;
      ctx.globalCompositeOperation = 'screen';
      ctx.drawImage(this.nightTex, driftX, horizonTop - bandH * 0.25, mapW, mapW * 0.5);
      ctx.drawImage(this.nightTex, driftX + mapW, horizonTop - bandH * 0.25, mapW, mapW * 0.5);
      ctx.restore();
    }

    // Smooth dark fade into the bottom UI dash so numbers stay razor-sharp.
    const footShade = ctx.createLinearGradient(0, horizonTop, 0, ch);
    footShade.addColorStop(0, 'rgba(3, 6, 14, 0.04)');
    footShade.addColorStop(narrow ? 0.34 : 0.45, 'rgba(3, 5, 11, 0.52)');
    footShade.addColorStop(1, 'rgba(0, 0, 0, 0.95)');
    ctx.fillStyle = footShade;
    ctx.fillRect(0, horizonTop, cw, ch - horizonTop);
    ctx.restore();

    // Crisp multi-layered Rayleigh atmospheric rim along Earth's curved horizon.
    ctx.save();
    ctx.beginPath();
    ctx.arc(cx, cy, earthR, -Math.PI * 0.65, -Math.PI * 0.35);
    ctx.lineWidth = 5;
    ctx.strokeStyle = heat > 0.45 ? 'rgba(255, 120, 70, 0.24)' : 'rgba(72, 152, 255, 0.28)';
    ctx.stroke();
    ctx.lineWidth = 1.8;
    ctx.strokeStyle = heat > 0.45 ? 'rgba(255, 168, 118, 0.68)' : 'rgba(135, 198, 255, 0.78)';
    ctx.stroke();
    ctx.font = '600 12px "Space Grotesk", system-ui, sans-serif';
    ctx.fillStyle = 'rgba(190, 214, 245, 0.55)';
    ctx.textAlign = 'center';
    ctx.fillText(tr ? tr.canvasEarth : 'EARTH', cx, horizonTop + 26);
    ctx.restore();
  }
}

class L1Scene {
  constructor(canvas, { still = false } = {}) {
    this.canvas = canvas;
    this.ctx = canvas.getContext('2d');
    this.still = still;
    this.running = false;
    this.time = 0;
    this.rtt = 10.0;
    this.factor = 4.77;
    this.au = 0.01;
    this.ping = null;
    this.onPing = null;
    this.earthTex = null;
    this.nightTex = null;
    this.cloudTex = null;
    this.loadEarthMaps();
    this.tankers = [];
    for (let i = 0; i < 24; i++) {
      this.tankers.push({
        phase: i / 24,
        arc: (i % 2 === 0 ? 1 : -1) * (0.28 + ((i * 37) % 100) / 100 * 0.72),
        speed: 0.11 + ((i * 53) % 100) / 100 * 0.06,
      });
    }
  }

  loadEarthMaps() {
    const load = (src, cb) => {
      const img = new Image();
      img.decoding = 'async';
      img.onload = () => { cb(img); if (this.still) this.draw(0); };
      img.src = src;
    };
    load('./assets/earth-day.webp', (img) => { this.earthTex = img; });
    load('./assets/earth-lights.webp', (img) => { this.nightTex = img; });
    load('./assets/earth-clouds.jpg', (img) => { this.cloudTex = img; });
  }

  set({ rtt = 10.0, factor = 4.77, au = 0.01 }) {
    this.rtt = Math.max(1, rtt);
    this.factor = Math.max(1, factor);
    this.au = Math.max(0.01, au);
    if (this.still) this.draw(0);
  }

  sendPrompt(onUpdate) {
    this.ping = { age: 0, dur: this.rtt, done: false };
    this.onPing = onUpdate;
    if (this.onPing) this.onPing({ state: 'sending', t: 0, dur: this.rtt });
  }

  start() {
    if (this.still) { this.draw(0); return; }
    if (this.running) return;
    this.running = true;
    this.last = performance.now();
    const loop = (t) => {
      if (!this.running) return;
      const dt = Math.min((t - this.last) / 1000, 0.05);
      this.last = t;
      this.draw(dt);
      this.raf = requestAnimationFrame(loop);
    };
    this.raf = requestAnimationFrame(loop);
  }

  stop() { this.running = false; cancelAnimationFrame(this.raf); }

  draw(dt) {
    const c = this.canvas;
    const cw = c.clientWidth;
    const ch = c.clientHeight;
    if (!cw || !ch) return;
    const dpr = Math.min(devicePixelRatio || 1, 2);
    const w = Math.round(cw * dpr);
    const h = Math.round(ch * dpr);
    if (c.width !== w || c.height !== h) { c.width = w; c.height = h; }

    this.time += dt;
    const ctx = this.ctx;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

    // 1. Deep space black + crisp pinpoint stars.
    ctx.fillStyle = '#020307';
    ctx.fillRect(0, 0, cw, ch);
    ctx.fillStyle = 'rgba(210, 224, 255, 0.34)';
    for (let i = 0; i < 75; i++) {
      const sx = ((i * 6733) % 1000) / 1000 * cw;
      const sy = ((i * 3571) % 1000) / 1000 * ch;
      ctx.fillRect(sx, sy, i % 6 === 0 ? 1.3 : 0.7, i % 6 === 0 ? 1.3 : 0.7);
    }

    const narrowL1 = cw < 760;
    const midY = ch * (narrowL1 ? 0.50 : 0.60);
    const earthX = cw * (narrowL1 ? 0.20 : 0.19);
    const l1X = cw * (narrowL1 ? 0.83 : 0.82);
    const earthR = Math.min(cw, ch) * (narrowL1 ? 0.12 : 0.105);

    // Subtle warm Sun glow far off to the right edge (Sun lies beyond L1).
    const sunGrad = ctx.createRadialGradient(cw * 1.06, midY, 0, cw * 1.06, midY, cw * 0.34);
    sunGrad.addColorStop(0, 'rgba(255, 220, 150, 0.24)');
    sunGrad.addColorStop(0.45, 'rgba(255, 175, 95, 0.06)');
    sunGrad.addColorStop(1, 'rgba(0,0,0,0)');
    ctx.fillStyle = sunGrad;
    ctx.fillRect(0, 0, cw, ch);

    // 2. Animated 4.77x tanker transfer arcs (Earth -> L1).
    const arcSpan = Math.min(ch * 0.18, 130);
    ctx.save();
    for (let i = 0; i < this.tankers.length; i++) {
      const tk = this.tankers[i];
      const cpX = (earthX + l1X) * 0.5;
      const cpY = midY + tk.arc * arcSpan;

      // Faint orbital transfer trajectory.
      ctx.beginPath();
      ctx.moveTo(earthX + earthR * 1.1, midY);
      ctx.quadraticCurveTo(cpX, cpY, l1X, midY);
      ctx.strokeStyle = 'rgba(255, 130, 75, 0.08)';
      ctx.lineWidth = 1;
      ctx.stroke();

      // Moving tanker dot + short ember wake.
      const u = (tk.phase + this.time * tk.speed) % 1;
      const u0 = Math.max(0, u - 0.055);
      const bx = (t) => (1 - t) * (1 - t) * (earthX + earthR * 1.1) + 2 * (1 - t) * t * cpX + t * t * l1X;
      const by = (t) => (1 - t) * (1 - t) * midY + 2 * (1 - t) * t * cpY + t * t * midY;
      const x1 = bx(u), y1 = by(u);
      const x0 = bx(u0), y0 = by(u0);

      const g = ctx.createLinearGradient(x0, y0, x1, y1);
      g.addColorStop(0, 'rgba(255, 90, 43, 0)');
      g.addColorStop(1, 'rgba(255, 175, 110, 0.85)');
      ctx.strokeStyle = g;
      ctx.lineWidth = 1.8;
      ctx.beginPath();
      ctx.moveTo(x0, y0);
      ctx.lineTo(x1, y1);
      ctx.stroke();

      ctx.fillStyle = '#ffd9a0';
      ctx.beginPath();
      ctx.arc(x1, y1, 2.3, 0, Math.PI * 2);
      ctx.fill();
    }
    // Crisp callout linking the orange transfer arcs directly to the 4.67x giant figure.
    const tr = typeof I18N !== 'undefined' ? I18N.t() : null;
    const loc = tr ? tr.locale : 'en-US';
    if (!narrowL1) {
      ctx.font = '600 11.5px "IBM Plex Mono", monospace';
      ctx.fillStyle = 'rgba(255, 180, 120, 0.88)';
      ctx.textAlign = 'center';
      ctx.fillText(tr ? tr.canvasTankers(this.factor.toFixed(2)) : `${this.factor.toFixed(2)}× TANKER FLIGHTS`, (earthX + l1X) * 0.5, midY - arcSpan * 0.56 - 10);
    }
    ctx.restore();

    // 3. Direct laser link line + REAL-TIME 10.0 s round-trip light pulse (ambient or interactive prompt!).
    ctx.save();
    const xStart = earthX + earthR * 1.15;
    const xEnd = l1X - 18;
    ctx.beginPath();
    ctx.moveTo(xStart, midY);
    ctx.lineTo(xEnd, midY);
    ctx.strokeStyle = this.ping && !this.ping.done ? 'rgba(130, 210, 255, 0.55)' : 'rgba(130, 195, 255, 0.28)';
    ctx.lineWidth = this.ping && !this.ping.done ? 1.8 : 1.2;
    ctx.stroke();

    let pos = 0;
    let returning = false;
    const distKm = this.au * 149597870.7;
    const distM = (distKm / 1e6).toFixed(1);
    const rttTxt = this.rtt.toFixed(1);
    let caption = tr
      ? (typeof tr.canvasL1Caption === 'function' ? tr.canvasL1Caption(distM, rttTxt) : tr.canvasL1Caption)
      : `${distM}M km · ${rttTxt} s real-time light RTT`;

    if (this.ping) {
      if (!this.ping.done) {
        this.ping.age += dt;
        if (this.ping.age >= this.ping.dur) {
          this.ping.age = this.ping.dur;
          this.ping.done = true;
          this.onPing?.({ state: 'done', t: this.ping.dur, dur: this.ping.dur });
        } else {
          const half = this.ping.dur * 0.5;
          returning = this.ping.age >= half;
          pos = returning ? 1 - (this.ping.age - half) / half : this.ping.age / half;
          this.onPing?.({ state: returning ? 'returning' : 'sending', t: this.ping.age, dur: this.ping.dur });
        }
      }
      if (!this.ping.done) {
        const km = (Math.round((returning ? distKm * (1 - pos) : distKm * pos) / 1000) * 1000).toLocaleString(loc);
        caption = returning
          ? (tr ? tr.canvasL1Ret(this.ping.age.toFixed(1), this.ping.dur.toFixed(1)) : `1st token returning · ${this.ping.age.toFixed(1)} s / ${this.ping.dur.toFixed(1)} s`)
          : (tr ? tr.canvasL1Send(km, this.ping.age.toFixed(1)) : `Prompt travelling at light speed · ${km} km (${this.ping.age.toFixed(1)} s)`);
      } else {
        const cycle = (this.time % this.rtt) / this.rtt;
        pos = cycle < 0.5 ? cycle * 2 : (1 - cycle) * 2;
      }
    } else {
      const cycle = (this.time % this.rtt) / this.rtt;
      pos = cycle < 0.5 ? cycle * 2 : (1 - cycle) * 2;
    }

    const lx = xStart + pos * (xEnd - xStart);
    const activePing = this.ping && !this.ping.done;
    const rad = activePing ? 26 : 18;
    const pg = ctx.createRadialGradient(lx, midY, 0, lx, midY, rad);
    if (activePing && returning) {
      pg.addColorStop(0, 'rgba(255, 245, 210, 1.0)');
      pg.addColorStop(0.35, 'rgba(255, 195, 95, 0.55)');
      pg.addColorStop(1, 'rgba(255, 160, 60, 0)');
    } else {
      pg.addColorStop(0, 'rgba(215, 245, 255, 0.98)');
      pg.addColorStop(0.35, 'rgba(90, 190, 255, 0.48)');
      pg.addColorStop(1, 'rgba(90, 185, 255, 0)');
    }
    ctx.fillStyle = pg;
    ctx.beginPath();
    ctx.arc(lx, midY, rad, 0, Math.PI * 2);
    ctx.fill();

    ctx.fillStyle = '#ffffff';
    ctx.beginPath();
    ctx.arc(lx, midY, activePing ? 4.2 : 3, 0, Math.PI * 2);
    ctx.fill();

    // Distance & live pulse caption (with dark halo so orbital dots never wash it out).
    const shownCaption = narrowL1 && !activePing ? `${distM}M km · ${rttTxt} s` : caption;
    ctx.font = '500 12px "IBM Plex Mono", monospace';
    ctx.textAlign = 'center';
    ctx.strokeStyle = 'rgba(0, 0, 0, 0.92)';
    ctx.lineWidth = 5;
    ctx.lineJoin = 'round';
    ctx.strokeText(shownCaption, (earthX + l1X) * 0.5, midY - 14);
    ctx.fillStyle = activePing ? 'rgba(255, 232, 185, 0.96)' : 'rgba(220, 236, 255, 0.94)';
    ctx.fillText(shownCaption, (earthX + l1X) * 0.5, midY - 14);
    ctx.restore();

    // 4. Photographic Earth (left): real NASA day/night/cloud maps + atmospheric limb + LEO ring.
    ctx.save();
    // Outer Rayleigh atmospheric halo.
    const atmoHalo = ctx.createRadialGradient(earthX + earthR * 0.25, midY, earthR * 0.88, earthX, midY, earthR * 1.38);
    atmoHalo.addColorStop(0, 'rgba(72, 152, 255, 0.34)');
    atmoHalo.addColorStop(0.45, 'rgba(42, 108, 225, 0.14)');
    atmoHalo.addColorStop(1, 'rgba(0, 0, 0, 0)');
    ctx.fillStyle = atmoHalo;
    ctx.beginPath();
    ctx.arc(earthX, midY, earthR * 1.38, 0, Math.PI * 2);
    ctx.fill();

    // Subtle LEO satellite shell ring around Earth.
    ctx.strokeStyle = 'rgba(255, 225, 175, 0.26)';
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.ellipse(earthX, midY, earthR * 1.18, earthR * 1.18, 0, 0, Math.PI * 2);
    ctx.stroke();

    // Clip to Earth disc and paint rotating NASA maps.
    ctx.save();
    ctx.beginPath();
    ctx.arc(earthX, midY, earthR, 0, Math.PI * 2);
    ctx.clip();

    ctx.fillStyle = '#050b18';
    ctx.fillRect(earthX - earthR, midY - earthR, earthR * 2, earthR * 2);

    const spin = (this.time * 0.012 + 0.18) % 1;
    const drawWrapped = (img, alpha, comp, extraSpin = 0) => {
      if (!img) return;
      const mapW = earthR * 4.0;
      const mapH = earthR * 2.0;
      const offX = -((spin + extraSpin) % 1) * mapW;
      ctx.save();
      ctx.globalAlpha = alpha;
      ctx.globalCompositeOperation = comp;
      ctx.drawImage(img, earthX - earthR + offX, midY - earthR, mapW, mapH);
      ctx.drawImage(img, earthX - earthR + offX + mapW, midY - earthR, mapW, mapH);
      ctx.restore();
    };

    // Day continents & oceans.
    drawWrapped(this.earthTex, 1.0, 'source-over');
    // Real MODIS clouds drifting slightly faster.
    drawWrapped(this.cloudTex, 0.36, 'screen', this.time * 0.003);

    // Spherical day-night terminator shadow (Sun is to the right, toward L1).
    const shade = ctx.createLinearGradient(earthX - earthR * 0.95, midY, earthX + earthR * 0.92, midY);
    shade.addColorStop(0, 'rgba(2, 4, 10, 0.94)');
    shade.addColorStop(0.46, 'rgba(3, 6, 15, 0.80)');
    shade.addColorStop(0.62, 'rgba(6, 12, 26, 0.18)');
    shade.addColorStop(1, 'rgba(0, 0, 0, 0)');
    ctx.fillStyle = shade;
    ctx.fillRect(earthX - earthR, midY - earthR, earthR * 2, earthR * 2);

    // Night city lights glowing on the dark left hemisphere.
    if (this.nightTex) {
      ctx.save();
      ctx.beginPath();
      ctx.rect(earthX - earthR, midY - earthR, earthR * 1.12, earthR * 2);
      ctx.clip();
      drawWrapped(this.nightTex, 0.92, 'screen');
      ctx.restore();
    }

    // Crisp spherical limb darkening + sunlit cobalt Fresnel edge on the right.
    const limb = ctx.createRadialGradient(earthX + earthR * 0.22, midY - earthR * 0.12, earthR * 0.55, earthX, midY, earthR);
    limb.addColorStop(0, 'rgba(0, 0, 0, 0)');
    limb.addColorStop(0.84, 'rgba(20, 65, 145, 0.18)');
    limb.addColorStop(1, 'rgba(120, 190, 255, 0.65)');
    ctx.fillStyle = limb;
    ctx.fillRect(earthX - earthR, midY - earthR, earthR * 2, earthR * 2);
    ctx.restore();

    ctx.font = '600 12.5px "Space Grotesk", system-ui, sans-serif';
    ctx.fillStyle = '#dce4f0';
    ctx.textAlign = 'center';
    ctx.fillText(tr ? tr.canvasEarth : 'EARTH', earthX, midY + earthR + 24);

    // 5. Sun-Earth L1 halo orbit reticle + micro-constellation (right).
    ctx.strokeStyle = 'rgba(255, 217, 160, 0.42)';
    ctx.lineWidth = 1.1;
    ctx.beginPath();
    ctx.ellipse(l1X, midY, 15, 26, 0.18, 0, Math.PI * 2);
    ctx.stroke();
    for (let k = 0; k < 7; k++) {
      const a = this.time * 0.65 + (k * Math.PI * 2) / 7;
      const sx = l1X + Math.cos(a) * 15;
      const sy = midY + Math.sin(a) * 26;
      ctx.fillStyle = k % 2 === 0 ? '#ffe5b8' : '#9cc8ff';
      ctx.beginPath();
      ctx.arc(sx, sy, 1.9, 0, Math.PI * 2);
      ctx.fill();
    }
    ctx.fillStyle = '#ffd9a0';
    ctx.beginPath();
    ctx.arc(l1X, midY, 3.2, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillText(tr ? tr.canvasL1Node : 'SUN–EARTH L1', l1X, midY + 46);
    ctx.restore();
  }
}
