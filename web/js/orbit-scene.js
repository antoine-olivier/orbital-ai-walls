'use strict';

/*
 * The opening scene. Earth is ray-traced with a small single-scattering
 * atmosphere, and every satellite of the fleet is one GPU point.
 * Counts, alumina and pass/fail come in through set(). Sizes, orbital
 * positions and haze thickness are illustrative.
 */

const ORBIT_COMMON = `
  const float PI = 3.14159265;
  uniform vec3 uCam, uRight, uUp, uFwd, uSun, uPole, uNode;
  uniform vec2 uLens, uShift;
  uniform float uTime;
  float hash(float n) { return fract(sin(n * 12.9898) * 43758.5453); }
`;

const ORBIT_EARTH = `
  in vec2 vUv;
  out vec4 color;
  ${ORBIT_COMMON}
  uniform mat3 uGeo;
  uniform sampler2D uDay, uLights, uClouds;
  uniform float uHaze, uSteps, uMaps, uDead;

  const float TOP = 1.05;       // atmosphere ceiling, in Earth radii
  const float HR = 0.0058;      // scale heights, thickened to read on screen
  const float HM = 0.0024;
  const vec3 TAU_R = vec3(0.055, 0.135, 0.33);
  const float TAU_M = 0.035;

  vec2 sphere(vec3 o, vec3 d, float r) {
    float b = dot(o, d), c = dot(o, o) - r * r, h = b * b - c;
    if (h < 0.0) return vec2(1e9, -1e9);
    h = sqrt(h);
    return vec2(-b - h, -b + h);
  }

  // Column of air towards the Sun, after Schüler's Chapman approximation.
  float column(float r, float mu, float H) {
    float X = 1.0 / H, h = max(r - 1.0, 0.0) / H, c = sqrt(X + h);
    if (mu >= 0.0) return c / (c * mu + 1.0) * exp(-h);
    float x0 = sqrt(1.0 - mu * mu) * (X + h);
    return min(2.0 * sqrt(x0) * exp(min(X - x0, 30.0)) - c / (1.0 - c * mu) * exp(-h), 1e6);
  }

  float hg(float mu, float g) {
    float k = 1.0 + g * g - 2.0 * g * mu;
    return (1.0 - g * g) / (4.0 * PI * k * sqrt(k));
  }

  float h31(vec3 p) { p = fract(p * vec3(.1031, .1030, .0973)); p += dot(p, p.yxz + 33.33); return fract((p.x + p.y) * p.z); }

  float noise3(vec3 p) {
    vec3 i = floor(p), f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float n000 = h31(i), n100 = h31(i + vec3(1,0,0)), n010 = h31(i + vec3(0,1,0)), n110 = h31(i + vec3(1,1,0));
    float n001 = h31(i + vec3(0,0,1)), n101 = h31(i + vec3(1,0,1)), n011 = h31(i + vec3(0,1,1)), n111 = h31(i + vec3(1,1,1));
    return mix(mix(mix(n000, n100, f.x), mix(n010, n110, f.x), f.y),
               mix(mix(n001, n101, f.x), mix(n011, n111, f.x), f.y), f.z);
  }
  float fbm3(vec3 p) {
    return 0.55 * noise3(p) + 0.30 * noise3(p * 2.13 + 11.7) + 0.15 * noise3(p * 4.41 + 23.1);
  }
  vec2 sphereUv(vec3 g) {
    float lat = asin(clamp(g.z, -1.0, 1.0)), lon = atan(g.y, g.x);
    return vec2(lon / (2.0 * PI) + 0.5, 0.5 - lat / PI);
  }
  // Fast 120 FPS real satellite cloud advection: differential zonal winds (trade winds + jet streams)
  // with dual-phase cyclic blending (zero procedural FBM cost per pixel).
  float sampleCloud(vec3 gc, vec2 dx, vec2 dy) {
    float lat = asin(clamp(gc.z, -1.0, 1.0));
    float zonal = -cos(3.0 * lat) * 0.0022;
    vec2 baseUv = sphereUv(gc);
    float period = 28.0;
    float p0 = fract(uTime / period);
    float p1 = fract(uTime / period + 0.5);
    float blend = abs(2.0 * p0 - 1.0);
    vec2 uv0 = baseUv + vec2(zonal * p0 * period, 0.0);
    vec2 uv1 = baseUv + vec2(zonal * p1 * period, 0.0);
    float c0 = textureGrad(uClouds, uv0, dx, dy).r;
    float c1 = textureGrad(uClouds, uv1, dx, dy).r;
    return mix(c0, c1, blend);
  }

  vec3 stars(vec3 d) {
    vec3 sum = vec3(0.0);
    for (float k = 0.0; k < 2.0; k++) {
      float scale = 90.0 + 110.0 * k;
      vec3 q = d * scale, cell = floor(q);
      float seed = h31(cell + k * 57.0);
      if (seed > 0.9) {
        vec3 at = cell + 0.25 + 0.5 * vec3(h31(cell + 1.7), h31(cell + 4.1), h31(cell + 9.2));
        float d2 = dot(q - at, q - at);
        float mag = pow(h31(cell + 23.0), 7.0);
        float px = scale * uLens.y * 0.0016;
        sum += mix(vec3(1.0, 0.82, 0.62), vec3(0.72, 0.84, 1.0), h31(cell + 31.0)) * (0.05 + 1.5 * mag) * exp(-d2 / (px * px + 0.0006));
      }
    }
    return sum;
  }

  void main() {
    vec2 ndc = vUv * 2.0 - 1.0 - uShift;
    vec3 d = normalize(uFwd + uRight * ndc.x * uLens.x + uUp * ndc.y * uLens.y);
    float jitter = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715))));

    vec2 ground = sphere(uCam, d, 1.0), air = sphere(uCam, d, TOP);
    bool hit = ground.x > 0.0 && ground.x < 1e8;
    vec3 col = vec3(0.0);
    float sunDot = dot(d, uSun);

    if (!hit) {
      col = stars(d);
      col += vec3(1.0, 0.94, 0.84) * 260.0 * smoothstep(0.99996, 0.999985, sunDot);
    } else if (uMaps > 0.0) {
      vec3 n = normalize(uCam + d * ground.x);
      vec3 g = uGeo * n;
      vec2 uv = sphereUv(g);
      // Gradients from a seam-free longitude, so the date line stays clean.
      vec2 alt = vec2(fract(uv.x + 0.5), uv.y);
      vec2 dx = dFdx(uv), dy = dFdy(uv), ax = dFdx(alt), ay = dFdy(alt);
      if (abs(ax.x) + abs(ay.x) < abs(dx.x) + abs(dy.x)) { dx = ax; dy = ay; }

      float mu = dot(n, uSun);
      vec3 day = textureGrad(uDay, uv, dx, dy).rgb;
      float sea = smoothstep(0.0, 0.05, day.b - day.r * 1.15) * (1.0 - smoothstep(0.5, 0.7, day.r));
      // Richer natural continent contrast and deep realistic ocean blue.
      day = mix(pow(day, vec3(0.92)) * 1.32, vec3(0.008, 0.032, 0.082) + day * 0.24, sea);

      // Zero-cost terrain relief along the day-night terminator using screen-space land derivatives.
      float elev = dot(day, vec3(0.30, 0.52, 0.18));
      vec3 tRight = normalize(cross(uUp, n));
      vec3 tUp = cross(n, tRight);
      vec3 nBump = normalize(n + (tRight * dFdx(elev) + tUp * dFdy(elev)) * 14.0 * (1.0 - sea));

      // Fast 1-tap cloud shadow cast onto the ground (soft shadow doesn't need dual-phase blend).
      vec3 sunProj = normalize(n + uSun * (0.0075 / max(mu, 0.18)));
      vec2 shUv = sphereUv(uGeo * sunProj);
      float rawShade = textureGrad(uClouds, shUv, dx, dy).r;
      float shade = smoothstep(0.18, 0.78, rawShade);

      vec3 through = exp(-TAU_R * column(1.0, mu, HR) - TAU_M * 1.1 * column(1.0, mu, HM));
      float lit = max(dot(nBump, uSun), 0.0);
      vec3 sunlight = through * 4.0;
      vec3 surface = day * lit * (1.0 - 0.62 * shade);
      // Warm twilight sunset band right along the day-night terminator.
      float terminator = exp(-pow((mu - 0.02) / 0.11, 2.0));
      surface += day * vec3(0.45, 0.16, 0.05) * terminator * (1.0 - 0.5 * shade) * 0.45;
      vec3 halfway = normalize(uSun - d);
      float glint = pow(max(dot(n, halfway), 0.0), 160.0) * sea * (1.0 - shade);
      surface += vec3(0.92, 0.84, 0.72) * glint * smoothstep(-0.02, 0.12, mu) * 1.25;
      col = surface * sunlight;
      col += day * vec3(0.11, 0.21, 0.44) * smoothstep(-0.28, 0.14, mu) * 0.68;

      float night = smoothstep(0.02, -0.16, mu);
      float city = textureGrad(uLights, uv, dx, dy).r;
      float wide = textureLod(uLights, uv, 3.6).r;
      float close = 1.0 - smoothstep(0.00005, 0.00030, length(fwidth(n)) * 0.16);
      vec2 grid = uv * vec2(24000.0, 12000.0), gi = floor(grid), gf = fract(grid) - 0.5;
      float spark = h31(vec3(gi, 3.0));
      float grain = mix(1.0, 0.16 + 4.2 * smoothstep(0.62, 1.0, spark) * smoothstep(0.42, 0.0, length(gf)), close);
      vec3 glow = mix(vec3(1.0, 0.50, 0.17), vec3(1.0, 0.72, 0.42), spark) * (pow(city * 1.75, 1.9) * 1.7 * grain + pow(wide * 2.0, 1.6) * 0.30);
      col += glow * night * exp(-uHaze * 0.35);
      // Moonlit base: clear land/ocean separation on the night side (deep navy oceans vs moonlit slate land).
      vec3 nightLand = vec3(0.028, 0.038, 0.054) + day * vec3(0.11, 0.13, 0.16);
      vec3 nightSea = vec3(0.003, 0.010, 0.024);
      col += mix(nightLand, nightSea, sea) * night * (0.55 + 0.45 * max(dot(n, -d), 0.0));

      // Elevated 3D cloud deck (r = 1.0075) with real NASA clouds, cyclic flow warping & terminator warmth.
      vec2 cHit = sphere(uCam, d, 1.0075);
      if (cHit.x > 0.0 && cHit.x < ground.x) {
        vec3 nc = normalize(uCam + d * cHit.x);
        vec3 gc = uGeo * nc;
        float rawC = sampleCloud(gc, dx, dy);
        float cAlpha = smoothstep(0.16, 0.82, rawC) * 0.94;
        if (cAlpha > 0.005) {
          // Self-shadowing along Sun direction for fluffy 3D cloud-top relief.
          float rawTop = sampleCloud(uGeo * normalize(nc + uSun * 0.0032), dx, dy);
          float selfLit = clamp(0.76 + (rawC - rawTop) * 2.4, 0.38, 1.18);
          float cMu = dot(nc, uSun);
          vec3 cThrough = exp(-TAU_R * column(1.0075, cMu, HR) - TAU_M * column(1.0075, cMu, HM));
          vec3 warmEdge = mix(vec3(1.0, 0.98, 0.96), vec3(1.0, 0.60, 0.32), smoothstep(0.28, -0.04, cMu));
          vec3 cDay = warmEdge * cThrough * (0.12 + 0.88 * smoothstep(-0.08, 0.52, cMu)) * smoothstep(-0.14, 0.08, cMu) * 3.1 * selfLit;
          vec3 cNight = vec3(0.014, 0.020, 0.036) * smoothstep(0.06, -0.18, cMu);
          col = mix(col, cDay + cNight, cAlpha);
        }
      }
    }

    // Single scattering along the view ray.
    float a = max(air.x, 0.0), b = hit ? ground.x : air.y;
    if (b > a) {
      float steps = uSteps, ds = (b - a) / steps;
      vec3 odR = vec3(0.0), sumR = vec3(0.0), sumM = vec3(0.0), sumH = vec3(0.0);
      float odM = 0.0, odH = 0.0, air0 = 0.0;
      for (float i = 0.0; i < steps; i++) {
        vec3 p = uCam + d * (a + ds * (i + 0.2 + 0.6 * jitter));
        float r = length(p), h = r - 1.0, mu = dot(p, uSun) / r;
        float dR = exp(-h / HR) / HR * ds, dM = exp(-h / HM) / HM * ds;
        // Alumina settles in a shell above the weather.
        float z = (h - 0.027) / 0.0175;
        float dH = exp(-z * z) * ds * 13.0 * uHaze;
        float g0 = (h - 0.0165) / 0.0022;
        air0 += exp(-g0 * g0) * ds;
        odR += TAU_R * dR * 0.5; odM += TAU_M * dM * 0.5; odH += dH * 0.5;
        vec3 light = exp(-odR - odM * 1.1 - odH * 0.55 - TAU_R * column(r, mu, HR) - TAU_M * 1.1 * column(r, mu, HM));
        sumR += light * dR; sumM += light * dM;
        sumH += (light + vec3(0.40, 0.42, 0.45) * smoothstep(-0.98, 0.1, mu) * exp(-odH)) * dH;
        odR += TAU_R * dR * 0.5; odM += TAU_M * dM * 0.5; odH += dH * 0.5;
      }
      col *= exp(-odR - odM * 1.1 - odH * 0.6);
      float mu2 = sunDot * sunDot;
      col += sumR * TAU_R * (3.0 / (16.0 * PI)) * (1.0 + mu2) * 14.5;
      col += sumM * TAU_M * min(hg(sunDot, 0.76), 2.0) * 4.0;
      col += sumH * mix(vec3(0.88, 0.90, 0.93), vec3(0.92, 0.46, 0.27), uDead * 0.85) * (min(hg(sunDot, 0.5), 0.6) + 0.05) * 2.1;
      col += vec3(0.30, 0.62, 0.36) * air0 * 0.10;
    }
    color = vec4(col, 1.0);
  }`;

const ORBIT_FLEET = `
  ${ORBIT_COMMON}
  uniform float uShell, uSpread, uThick, uCount, uDead, uSize, uGain, uPhase, uNear;
  const int PLANES = 288;

  float vdc(int i) {
    uint b = uint(i);
    b = (b << 16u) | (b >> 16u);
    b = ((b & 0x55555555u) << 1u) | ((b & 0xAAAAAAAAu) >> 1u);
    b = ((b & 0x33333333u) << 2u) | ((b & 0xCCCCCCCCu) >> 2u);
    b = ((b & 0x0F0F0F0Fu) << 4u) | ((b & 0xF0F0F0F0u) >> 4u);
    b = ((b & 0x00FF00FFu) << 8u) | ((b & 0xFF00FF00u) >> 8u);
    return float(b) * 2.3283064365386963e-10;
  }

  // Satellite i keeps its orbit as the fleet grows: two crisp 3D Walker shells (53 deg + 97.6 deg SSO).
  vec3 satellite(int id, out vec3 along, out float turn) {
    int plane = id % PLANES, slot = id / PLANES;
    float node = vdc(plane) * 2.0 * PI + (hash(float(id % 2903) + 0.7) - 0.5) * 0.012;
    turn = fract(float(slot) * 0.6180339887 + float(plane) * 0.3819660113 + vdc(plane) * 0.5);
    float u = turn * 2.0 * PI + uPhase * ((id % 2 == 0) ? 1.0 : 0.88);
    vec3 n = uNode * cos(node) + cross(uPole, uNode) * sin(node);
    // Split evenly between 53 deg mid-inclination shell and 97.6 deg sun-synchronous polar shell.
    bool mid = (id % 2) == 0;
    vec3 m = mid
      ? (cross(uPole, n) * 0.6018 + uPole * 0.7986)
      : (cross(uPole, n) * -0.1323 + uPole * 0.9912);
    along = n * -sin(u) + m * cos(u);
    float r = uShell + (mid ? 0.0 : 0.008) + (hash(float(id % 4099)) - 0.5) * uThick;
    return (n * cos(u) + m * sin(u)) * r;
  }

  bool hidden(vec3 p) {
    vec3 v = p - uCam;
    float len = length(v), b = dot(uCam, v / len), c = dot(uCam, uCam) - 1.0, h = b * b - c;
    return h > 0.0 && -b - sqrt(h) > 0.0 && -b - sqrt(h) < len;
  }

  float sunlit(vec3 p) {
    float s = dot(p, uSun);
    return s > 0.0 ? 1.0 : smoothstep(0.994, 1.012, length(p - uSun * s));
  }

  // The loss of the fleet sweeps around the ring.
  float fallen(float turn) { return smoothstep(0.0, 0.35, uDead * 1.35 - turn); }

  vec4 project(vec3 p) {
    vec3 v = p - uCam;
    float z = dot(v, uFwd);
    return vec4(dot(v, uRight) / uLens.x + uShift.x * z, dot(v, uUp) / uLens.y + uShift.y * z, z * 0.2, z);
  }
`;

const ORBIT_POINTS = `
  ${ORBIT_FLEET}
  out vec3 vColor;
  void main() {
    vec3 along; float turn;
    vec3 p = satellite(gl_VertexID, along, turn);
    float light = mix(sunlit(p), 1.0, 0.03 + 0.22 * fallen(turn));
    vec4 clip = project(p);
    if (hidden(p) || clip.w < 0.004 || light < 0.01) { gl_Position = vec4(2.0, 2.0, 2.0, 1.0); gl_PointSize = 1.0; vColor = vec3(0.0); return; }
    gl_Position = clip;
    float near = clamp(uSize / clip.w, 0.0, 9.0);
    gl_PointSize = max(near, 1.5);
    float seed = hash(float(gl_VertexID % 7919) + 3.0);
    // Panels catch the Sun as they turn.
    float flash = pow(max(0.0, sin(uPhase * 9.0 + seed * 60.0)), 28.0) * step(0.82, seed) * 5.0;
    vec3 warm = mix(vec3(0.66, 0.82, 1.0), vec3(1.0, 0.90, 0.72), step(0.7, seed));
    vec3 lost = mix(vec3(1.0, 0.09, 0.015), vec3(1.0, 0.28, 0.05), seed);
    lost = mix(lost, vec3(1.0, 0.72, 0.42) * 1.5, step(0.965, seed));
    float dead = fallen(turn);
    vColor = mix(warm, lost, dead) * (0.28 + 2.4 * seed * seed * seed * seed + flash * (1.0 - dead)) * light * uGain;
    // A point that must stay at 1.5 px keeps its energy by dimming.
    float share = near / gl_PointSize;
    vColor *= mix(0.55, 1.0, share);
    // Up close the modelled satellite takes over from the dot.
    vColor *= mix(1.0, smoothstep(0.12, 0.45, length(p - uCam)), uNear);
  }`;

const ORBIT_POINT_FRAG = `
  in vec3 vColor;
  out vec4 color;
  void main() {
    vec2 q = gl_PointCoord * 2.0 - 1.0;
    float f = max(0.0, 1.0 - dot(q, q));
    color = vec4(vColor * f * f * 1.35, 1.0);
  }`;

// Re-entering hardware: the trail buffer turns each point into a streak.
const ORBIT_REENTRY = `
  ${ORBIT_FLEET}
  uniform float uClock;
  out vec3 vColor;
  void main() {
    float id = float(gl_VertexID), life = uClock * (0.10 + 0.07 * hash(id + 1.3)) + hash(id);
    float q = fract(life), cycle = floor(life);
    float seed = hash(id * 1.7 + cycle * 3.1);
    float node = (hash(seed * 91.0) * 2.0 - 1.0) * max(uSpread, 0.25);
    float u = seed * 2.0 * PI + q * 0.75;
    vec3 n = uNode * cos(node) + cross(uPole, uNode) * sin(node);
    vec3 m = cross(uPole, n) * -0.1323 + uPole * 0.9912;
    vec3 p = (n * cos(u) + m * sin(u)) * mix(uShell, 1.006, q * q * (3.0 - 2.0 * q));
    vec4 clip = project(p);
    float heat = smoothstep(0.45, 0.8, q) * (1.0 - smoothstep(0.93, 1.0, q));
    if (hidden(p) || clip.w < 0.01) { gl_Position = vec4(2.0, 2.0, 2.0, 1.0); gl_PointSize = 1.0; vColor = vec3(0.0); return; }
    gl_Position = clip;
    gl_PointSize = clamp(uSize * 0.9 / clip.w, 1.5, 7.0);
    vColor = mix(vec3(1.0, 0.45, 0.14), vec3(1.0, 0.86, 0.66), heat) * heat * 3.2;
  }`;

// Close-up satellites: two solar wings, a radiator and a bus.
const ORBIT_MODEL = `
  ${ORBIT_FLEET}
  uniform float uScale;
  out vec2 vAt;
  out vec3 vNormal, vPos;
  flat out int vPart;
  flat out float vGone;
  void main() {
    int corner = gl_VertexID % 6; vPart = gl_VertexID / 6;
    vec2 q = vec2(corner == 1 || corner == 2 || corner == 4 ? 1.0 : -1.0, corner == 2 || corner == 4 || corner == 5 ? 1.0 : -1.0);
    vec3 along; float turn;
    vec3 p = satellite(gl_InstanceID, along, turn);
    float dist = length(p - uCam);
    if (hidden(p) || dist > 1.1 || float(gl_InstanceID) >= uCount) { gl_Position = vec4(2.0, 2.0, 2.0, 1.0); return; }
    vec3 z = uSun, y = normalize(p - uSun * dot(p, uSun)), x = cross(y, z);
    vec3 o; vec2 at = q;
    if (vPart < 2) { o = y * ((vPart == 0 ? 1.0 : -1.0) * 0.62 + q.y * 0.44) + x * q.x * 0.27; vNormal = z; }
    else if (vPart == 2) { o = -z * (0.34 + q.y * 0.26) + y * q.x * 0.20; vNormal = x; }
    else { o = y * q.y * 0.15 + x * q.x * 0.13 + z * 0.03; vNormal = z; }
    p += o * uScale;
    vAt = at; vPos = p; vGone = fallen(turn);
    gl_Position = project(p);
  }`;

const ORBIT_MODEL_FRAG = `
  in vec2 vAt;
  in vec3 vNormal, vPos;
  flat in int vPart;
  flat in float vGone;
  out vec4 color;
  ${ORBIT_COMMON}
  void main() {
    vec3 v = normalize(uCam - vPos), n = vNormal;
    bool front = dot(v, n) > 0.0;
    float spec = pow(max(dot(reflect(-uSun, n), v), 0.0), 24.0);
    vec3 earth = normalize(-vPos);
    vec3 c;
    if (vPart < 2) {
      vec2 g = abs(fract(vAt * vec2(3.0, 7.0)) - 0.5), w = fwidth(vAt * vec2(3.0, 7.0));
      float line = 1.0 - smoothstep(0.0, 1.0, min((0.5 - g.x) / w.x, (0.5 - g.y) / w.y));
      c = front ? mix(vec3(0.012, 0.030, 0.17), vec3(0.34, 0.44, 0.75), line * 0.16) * 1.5 + vec3(1.0, 0.9, 0.7) * spec * 3.0
                : vec3(0.42, 0.22, 0.07) * 0.5;
    } else if (vPart == 2) c = vec3(0.85, 0.87, 0.92) * 0.55;
    else c = front ? vec3(1.0, 0.58, 0.18) * 0.9 : vec3(0.3, 0.2, 0.1);
    vec2 e = 1.0 - abs(vAt);
    c += vec3(1.0, 0.86, 0.64) * (1.0 - smoothstep(0.0, 0.05, min(e.x, e.y))) * 0.5;
    c = mix(c, vec3(1.0, 0.18, 0.04) * (0.25 + dot(c, vec3(0.4))), vGone * 0.85);
    color = vec4(c, 1.0);
  }`;

const ORBIT_FADE = `
  in vec2 vUv; out vec4 color;
  uniform sampler2D uMap; uniform float uKeep;
  void main() { color = vec4(max(texture(uMap, vUv).rgb * uKeep - 0.0004, 0.0), 1.0); }`;

const ORBIT_DOWN = `
  in vec2 vUv; out vec4 color;
  uniform sampler2D uMap, uAdd; uniform vec2 uTexel; uniform float uFirst;
  vec3 tap(vec2 o) {
    vec3 c = texture(uMap, vUv + o * uTexel).rgb;
    if (uFirst > 0.0) { c = c * 0.55 + texture(uAdd, vUv + o * uTexel).rgb; c = min(max(c - 0.42, 0.0), 14.0); }
    return c;
  }
  void main() { color = vec4(tap(vec2(0.0)) * 0.5 + (tap(vec2(1, 1)) + tap(vec2(-1, 1)) + tap(vec2(1, -1)) + tap(vec2(-1, -1))) * 0.125, 1.0); }`;

const ORBIT_UP = `
  in vec2 vUv; out vec4 color;
  uniform sampler2D uMap, uAdd; uniform vec2 uTexel;
  void main() {
    vec3 c = vec3(0.0);
    for (int i = 0; i < 8; i++) {
      float a = float(i) * 0.785398;
      c += texture(uMap, vUv + vec2(cos(a), sin(a)) * uTexel * (i % 2 == 0 ? 1.6 : 1.1)).rgb;
    }
    color = vec4(c / 8.0 * 0.85 + texture(uAdd, vUv).rgb, 1.0);
  }`;

const ORBIT_FINAL = `
  in vec2 vUv; out vec4 color;
  uniform sampler2D uScene, uTrail, uBloom;
  uniform vec2 uSunAt; uniform vec3 uSunTint;
  uniform float uAspect, uFlare, uGrain, uFade, uSwarm;
  float n21(vec2 p) { p = fract(p * vec2(123.34, 345.45)); p += dot(p, p + 34.345); return fract(p.x * p.y); }
  void main() {
    vec3 c = texture(uScene, vUv).rgb + texture(uTrail, vUv).rgb + texture(uBloom, vUv).rgb * 0.17;
    vec2 q = (vUv - uSunAt) * vec2(uAspect, 1.0);
    q *= max(1.0, 0.95 / uAspect);
    float r = length(q), a = atan(q.y, q.x);
    float rays = pow(abs(sin(a * 3.0 + 0.5)), 90.0) * 5.0 + pow(abs(sin(a * 7.0 + 1.1)), 40.0);
    vec3 flare = uSunTint * (0.0024 / (r * r + 0.0007) + 0.0011 * rays / (r * r + 0.004)) * exp(-r * 1.5);
    flare += uSunTint * vec3(0.8, 0.9, 1.0) * 0.16 * exp(-abs(q.y) * 210.0) * exp(-abs(q.x) * 3.0);
    c += flare * uFlare;
    c *= 1.0 - 0.30 * smoothstep(0.45, 1.1, length((vUv - 0.5) * vec2(1.1, 1.0)));
    c = max(c * uFade, 0.0);
    c = (c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14);
    c = clamp(mix(vec3(dot(c, vec3(0.2126, 0.7152, 0.0722))), c, 1.16), 0.0, 1.0);
    c = pow(c, vec3(1.0 / 2.2));
    c += (n21(gl_FragCoord.xy + fract(uGrain) * 61.0) - 0.5) / 160.0;
    color = vec4(c, 1.0);
  }`;

class OrbitScene {
  /** Quality steps: keep crisp Earth resolution while staying fast on 60/120 Hz displays. */
  static LEVELS = [
    { pixels: 2.8e6, steps: 12, points: 180000 },
    { pixels: 2.0e6, steps: 11, points: 140000 },
    { pixels: 1.4e6, steps: 10, points: 100000 },
  ];

  constructor(canvas, { shell, still = false, level = null, onDots } = {}) {
    this.canvas = canvas;
    this.still = still;
    this.onDots = onDots;
    this.shell = shell;
    const gl = this.gl = GLKit.context(canvas);
    if (!gl) throw new Error('WebGL2 is not available');
    this.pinned = level !== null;
    this.level = level ?? (Math.min(innerWidth, innerHeight) < 600 ? 1 : 0);

    this.goal = { t: 0, count: 0, haze: 0, dead: 0, burn: 0 };
    this.now = { ...this.goal, t: 0 };
    this.clock = 0;
    this.phase = 0;
    this.fade = 0;
    this.running = false;
    this.slow = 0;
    this.frames = 0;
    this.userYaw = 0;
    this.userPitch = 0;
    this.userZoom = 1;
    this.targetZoom = 1;
    this.velYaw = 0;
    this.velPitch = 0;
    this.drag = null;

    this.frameWorld();
    this.build();
    this.bindDrag();
    canvas.addEventListener('webglcontextlost', (e) => { e.preventDefault(); this.stop(); });
    canvas.addEventListener('webglcontextrestored', () => { this.build(); this.start(); });
  }

  /** Instant 1:1 drag while holding (0 ms lag), silky coasting inertia on release. */
  bindDrag() {
    const c = this.canvas;
    c.style.cursor = 'grab';
    c.addEventListener('pointerdown', (e) => {
      if (e.button !== 0 && e.pointerType === 'mouse') return;
      c.setPointerCapture(e.pointerId);
      c.style.cursor = 'grabbing';
      this.velYaw = 0;
      this.velPitch = 0;
      this.drag = { id: e.pointerId, lastX: e.clientX, lastY: e.clientY, lastT: performance.now() };
    });
    c.addEventListener('pointermove', (e) => {
      if (!this.drag || e.pointerId !== this.drag.id) return;
      const now = performance.now();
      const dt = Math.max(0.004, (now - this.drag.lastT) / 1000);
      const dyaw = -(e.clientX - this.drag.lastX) * 0.0062;
      const dpitch = (e.clientY - this.drag.lastY) * 0.0052;
      this.userYaw += dyaw;
      this.userPitch = Math.max(-1.1, Math.min(1.1, this.userPitch + dpitch));
      // Smooth velocity estimate for coasting inertia after release.
      this.velYaw = this.velYaw * 0.4 + (dyaw / dt) * 0.6;
      this.velPitch = this.velPitch * 0.4 + (dpitch / dt) * 0.6;
      this.drag.lastX = e.clientX;
      this.drag.lastY = e.clientY;
      this.drag.lastT = now;
      if (this.still) this.draw(0);
    });
    const end = (e) => {
      if (!this.drag || e.pointerId !== this.drag.id) return;
      if (performance.now() - this.drag.lastT > 80) { this.velYaw = 0; this.velPitch = 0; }
      this.drag = null;
      c.style.cursor = 'grab';
    };
    c.addEventListener('pointerup', end);
    c.addEventListener('pointercancel', end);
    c.addEventListener('wheel', (e) => {
      if (!e.ctrlKey && !e.shiftKey) return;
      e.preventDefault();
      this.targetZoom = Math.max(0.42, Math.min(1.45, this.targetZoom * (1 + Math.sign(e.deltaY) * 0.08)));
      if (this.still) { this.userZoom = this.targetZoom; this.draw(0); }
    }, { passive: false });
  }

  /** World axes: the fleet's ring faces +X, the Sun sits about 19° off it. */
  frameWorld() {
    this.sun = V3.norm([0.945, 0.196, 0.250]);
    this.pole = V3.norm([-0.1323, 0.982, -0.13]);
    this.node = V3.norm(V3.cross(this.pole, [1, 0, 0]));
    // Where the opening shot stands on the ring, and which longitude lies below.
    const psi = (130 * Math.PI) / 180;
    this.start0 = [0, Math.sin(psi), Math.cos(psi)];
    this.track0 = [0, Math.cos(psi), -Math.sin(psi)];
    // Align Earth longitude so the opening crown camera frames the United States (~35 deg N, 95 deg W).
    const crownRef = V3.norm([-0.18, 0.56, 0.81]);
    const crownFlat = V3.norm(V3.add(crownRef, V3.mul(this.pole, -V3.dot(crownRef, this.pole))));
    const crownEast = V3.cross(this.pole, crownFlat);
    const usLon = (-95 * Math.PI) / 180;
    // zero points to lon = 0 so atan2(y, x) at crownFlat equals usLon (-95 deg W).
    const zero = V3.add(V3.mul(crownFlat, Math.cos(-usLon)), V3.mul(crownEast, Math.sin(-usLon)));
    this.zero = zero;
  }

  geo(spin) {
    const e0 = V3.cross(this.pole, this.zero);
    const x = V3.add(V3.mul(this.zero, Math.cos(spin)), V3.mul(e0, Math.sin(spin)));
    const y = V3.cross(this.pole, x);
    const z = this.pole;
    return [x[0], y[0], z[0], x[1], y[1], z[1], x[2], y[2], z[2]];
  }

  build() {
    const gl = this.gl;
    this.vao = gl.createVertexArray();
    gl.bindVertexArray(this.vao);
    const full = GLKit.FULLSCREEN;
    this.prog = {
      earth: GLKit.program(gl, full, ORBIT_EARTH),
      points: GLKit.program(gl, ORBIT_POINTS, ORBIT_POINT_FRAG),
      burn: GLKit.program(gl, ORBIT_REENTRY, ORBIT_POINT_FRAG),
      model: GLKit.program(gl, ORBIT_MODEL, ORBIT_MODEL_FRAG),
      fade: GLKit.program(gl, full, ORBIT_FADE),
      down: GLKit.program(gl, full, ORBIT_DOWN),
      up: GLKit.program(gl, full, ORBIT_UP),
      final: GLKit.program(gl, full, ORBIT_FINAL),
    };
    this.maps = { day: GLKit.blank(gl), lights: GLKit.blank(gl), clouds: GLKit.blank(gl) };
    this.hasMaps = 0;
    this.targets = null;
    this.resize(true);
  }

  async loadMaps(base) {
    const gl = this.gl;
    const [day, lights, clouds] = await Promise.all([
      GLKit.image(gl, `${base}earth-day.webp`),
      GLKit.image(gl, `${base}earth-lights.webp`, { single: true }),
      GLKit.image(gl, `${base}earth-clouds.jpg`, { single: true }),
    ]);
    this.maps = { day, lights, clouds };
    this.hasMaps = 1;
    if (this.still) this.draw(0);
  }

  resize(force) {
    const gl = this.gl;
    const cw = this.canvas.clientWidth || innerWidth;
    const ch = this.canvas.clientHeight || innerHeight;
    const budget = OrbitScene.LEVELS[this.level].pixels;
    const ratio = Math.min(devicePixelRatio || 1, 2, Math.sqrt(budget / (cw * ch)));
    const w = Math.max(2, Math.round(cw * ratio));
    const h = Math.max(2, Math.round(ch * ratio));
    this.ratio = ratio;
    this.css = { w: cw, h: ch };
    if (!force && this.targets && this.canvas.width === w && this.canvas.height === h) return;
    this.canvas.width = w;
    this.canvas.height = h;
    if (this.targets) for (const t of [this.targets.scene, ...this.targets.trail, ...this.targets.down, ...this.targets.up]) GLKit.drop(gl, t);
    if (this.depth) gl.deleteRenderbuffer(this.depth);
    const scene = GLKit.target(gl, w, h);
    this.depth = gl.createRenderbuffer();
    gl.bindRenderbuffer(gl.RENDERBUFFER, this.depth);
    gl.renderbufferStorage(gl.RENDERBUFFER, gl.DEPTH_COMPONENT16, w, h);
    gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, this.depth);
    const down = [];
    for (let i = 1; i <= 3; i++) down.push(GLKit.target(gl, Math.max(2, w >> i), Math.max(2, h >> i)));
    const up = down.slice(0, -1).map((d) => GLKit.target(gl, d.w, d.h));
    this.targets = { scene, trail: [GLKit.target(gl, w, h), GLKit.target(gl, w, h)], down, up };
  }

  /** t: 0 to 1 along the power scale. count: satellites. haze: alumina ÷ reference. */
  set({ t, count, haze, passing }) {
    this.goal.t = t;
    this.goal.count = count;
    this.goal.haze = haze;
    this.goal.dead = passing > 0 ? 0 : 1;
    if (this.still) { Object.assign(this.now, this.goal); this.fade = 1; this.settle(); }
  }

  settle() {
    cancelAnimationFrame(this.raf);
    this.raf = requestAnimationFrame(() => { for (let i = 0; i < 6; i++) this.draw(0); });
  }

  start() {
    if (this.running || this.still) { if (this.still) this.settle(); return; }
    this.running = true;
    this.last = performance.now();
    const loop = (now) => {
      if (!this.running) return;
      const dt = Math.min((now - this.last) / 1000, 0.1);
      this.adapt(now - this.last);
      this.last = now;
      this.draw(dt);
      this.raf = requestAnimationFrame(loop);
    };
    this.raf = requestAnimationFrame(loop);
  }

  stop() {
    this.running = false;
    cancelAnimationFrame(this.raf);
  }

  /** Steps the quality down only if genuinely dropping below ~42 FPS (never on 60 Hz vsync). */
  adapt(ms) {
    if (this.pinned || this.frames++ < 25 || ms > 400) return;
    this.slow = this.slow * 0.93 + ms * 0.07;
    if (this.slow > 24.0 && this.level < OrbitScene.LEVELS.length - 1) {
      this.level++;
      this.slow = 0;
      this.frames = 0;
      this.resize();
    }
  }

  camera() {
    const { w, h } = this.css;
    const aspect = w / h;
    const t = this.now.t;
    const tall = aspect < 1 ? 1 : 0;

    // One-time slow cinematic pull-out (3.8 s): grazing Earth's atmospheric limb
    // with close-up 3D satellites -> smooth single arc onto the United States.
    const raw = this.still ? 1 : Math.min(1, Math.max(0, (this.clock - 0.35) / 3.85));
    const intro = raw * raw * raw * (raw * (6 * raw - 15) + 10);

    // Start low over the sunlit-to-night horizon, sweep in one clean arc to the US view.
    const limbDir = V3.norm([0.36, 0.24, 0.90]);
    const usDir = V3.norm([-0.18, 0.56, 0.81]);
    let dir = V3.slerp(limbDir, usDir, intro);

    // Apply interactive user drag rotation around Y (yaw) and local right axis (pitch).
    if (this.userYaw || this.userPitch) {
      const cy = Math.cos(this.userYaw), sy = Math.sin(this.userYaw);
      dir = [dir[0] * cy + dir[2] * sy, dir[1], -dir[0] * sy + dir[2] * cy];
      const cp = Math.cos(this.userPitch), sp = Math.sin(this.userPitch);
      const rAxis = V3.norm(V3.cross(dir, [0, 1, 0]));
      const uAxis = V3.cross(rAxis, dir);
      dir = V3.norm(V3.add(V3.mul(dir, cp), V3.mul(uAxis, sp)));
    }

    // Distance: low orbit grazing the shell (1.14) -> majestic pull-out to US (2.56 + subtle GW pull).
    const baseDist = 2.56 + 0.36 * t;
    const dist = Math.exp(Math.log(1.14) * (1 - intro) + Math.log(baseDist) * intro) * this.userZoom;
    const cam = V3.mul(dir, dist);

    // Grazing tangent gaze across the glowing atmosphere at intro=0, smoothly centering on Earth.
    // Consistent north-up axis ([0, 1, 0]) prevents any disorienting camera roll.
    const planetFwd = V3.mul(dir, -1);
    const tangent = V3.norm(V3.cross([0, 1, 0], dir));
    const grazeFwd = V3.norm(V3.add(V3.mul(planetFwd, 0.58), V3.mul(tangent, -0.81)));
    const gazeMix = Math.min(1, intro * 1.15);
    const fwd = V3.slerp(grazeFwd, planetFwd, gazeMix * gazeMix * (3 - 2 * gazeMix));
    const right = V3.norm(V3.cross(fwd, [0, 1, 0]));
    const up = V3.cross(right, fwd);

    const nearLens = tall ? 0.60 : 0.49;
    const farLens = tall ? 0.385 / aspect * 0.98 : Math.max(0.415, 0.415 * 1.35 / aspect);
    const lensY = nearLens + (farLens - nearLens) * intro;
    const shift = tall ? [0, 0.14 * intro] : [Math.min(0.32, 0.20 * aspect) * intro, 0.08 * intro];
    return { cam, right, up, fwd, lens: [lensY * aspect, lensY], shift, pull: intro, far: t, aspect };
  }

  /** Where the Sun lands on screen, and how much of it clears the limb. */
  sunOnScreen(c) {
    const z = V3.dot(this.sun, c.fwd);
    const x = V3.dot(this.sun, c.right) / (z * c.lens[0]) + c.shift[0];
    const y = V3.dot(this.sun, c.up) / (z * c.lens[1]) + c.shift[1];
    const dist = Math.hypot(...c.cam);
    const limb = Math.asin(1 / dist);
    const apart = Math.acos(Math.min(1, Math.max(-1, -V3.dot(c.cam, this.sun) / dist)));
    const clear = Math.min(1, Math.max(0, (apart - limb + 0.002) / 0.03));
    const front = z > 0 ? 1 : 0;
    const off = Math.max(Math.abs(x), Math.abs(y)) - 1;
    const edge = Math.min(1, Math.max(0, 1 - off / 0.7));
    const tint = V3.mix([1, 0.52, 0.2], [1, 0.93, 0.82], clear);
    return { at: [x * 0.5 + 0.5, y * 0.5 + 0.5], strength: front * edge * clear, tint };
  }

  draw(dt) {
    const gl = this.gl;
    if (gl.isContextLost()) return;
    this.resize();
    const { now, goal } = this;
    const ease = (rate) => 1 - Math.exp(-dt * rate);
    if (!this.still) {
      now.t += (goal.t - now.t) * ease(3.4);
      now.count = Math.exp(Math.log(Math.max(1, now.count || goal.count)) + (Math.log(Math.max(1, goal.count)) - Math.log(Math.max(1, now.count || goal.count))) * ease(5));
      now.haze += (goal.haze - now.haze) * ease(2.2);
      now.dead += Math.sign(goal.dead - now.dead) * Math.min(Math.abs(goal.dead - now.dead), dt * 0.9);
      // Coasting inertia after release only (0 ms lag while dragging).
      if (!this.drag && (Math.abs(this.velYaw) > 1e-4 || Math.abs(this.velPitch) > 1e-4)) {
        this.userYaw += this.velYaw * dt;
        this.userPitch = Math.max(-1.1, Math.min(1.1, this.userPitch + this.velPitch * dt));
        const friction = Math.exp(-dt * 5.5);
        this.velYaw *= friction;
        this.velPitch *= friction;
      }
      this.userZoom += (this.targetZoom - this.userZoom) * ease(14.0);
      this.fade = Math.min(1, this.fade + dt * 1.4);
    }
    this.clock += dt;
    this.phase += dt * 0.046;

    const level = OrbitScene.LEVELS[this.level];
    const c = this.camera();
    const { scene, trail, down, up } = this.targets;
    const W = scene.w;
    const H = scene.h;
    const px = Math.min(H / 900, W / 1000);
    // The same fleet on a smaller disc is denser, so each dot carries less light.
    const disc = (H / 2) / (c.lens[1] * Math.sqrt(Math.max(0.05, V3.dot(c.cam, c.cam) - 1)));
    const area = Math.min(1.4, Math.max(0.2, (disc / 370) ** 1.7));
    const cam = {
      uCam: c.cam, uRight: c.right, uUp: c.up, uFwd: c.fwd, uLens: c.lens, uShift: c.shift,
      uSun: this.sun, uPole: this.pole, uNode: this.node, uTime: this.clock,
    };

    // One dot per satellite, unless the device needs a lighter fleet.
    const per = Math.max(1, Math.ceil(goal.count / level.points));
    const dots = Math.round(now.count / per);
    if (per !== this.per) { this.per = per; this.onDots?.(per); }

    // A thin crown at first, a full shell at the end of the scale.
    const crowd = Math.min(1, Math.max(0, Math.log(now.count / 5000) / Math.log(200)));
    const spread = 0.035 + 0.13 * crowd + 1.42 * crowd ** 5;
    const fleet = {
      ...cam, uShell: this.shell, uSpread: spread, uCount: dots, uDead: now.dead,
      uPhase: this.phase, uSize: 3.4 * px, uScale: 0.0052, uNear: 1 - Math.min(1, c.pull * 1.6),
      uThick: 0.004 + 0.006 * crowd,
    };
    // Haze reaches full strength slowly so ten times the reference still reads.
    const haze = 1.0 * (1 - Math.exp(-(now.haze ** 2.6) * 1.1)) + 0.02 * now.haze;

    const pass = (target, program, values) => {
      gl.bindFramebuffer(gl.FRAMEBUFFER, target ? target.fb : null);
      gl.viewport(0, 0, target ? target.w : W, target ? target.h : H);
      gl.useProgram(program.p);
      GLKit.set(gl, program, values);
    };
    const full = () => gl.drawArrays(gl.TRIANGLES, 0, 3);
    const P = this.prog;
    gl.bindVertexArray(this.vao);
    gl.disable(gl.BLEND);
    gl.disable(gl.DEPTH_TEST);

    pass(scene, P.earth, {
      ...cam, uGeo: this.geo(this.clock * 0.0085), uHaze: haze, uSteps: level.steps, uMaps: this.hasMaps, uDead: now.dead,
      uDay: { tex: this.maps.day, unit: 0 }, uLights: { tex: this.maps.lights, unit: 1 }, uClouds: { tex: this.maps.clouds, unit: 2 },
    });
    full();

    if (c.pull < 0.85 || this.userZoom < 0.68) {
      gl.enable(gl.DEPTH_TEST);
      gl.clear(gl.DEPTH_BUFFER_BIT);
      pass(scene, P.model, fleet);
      gl.drawArraysInstanced(gl.TRIANGLES, 0, 24, Math.min(2800, Math.max(1, dots)));
      gl.disable(gl.DEPTH_TEST);
    }

    // Light trails: last frame fades, this frame adds (clear trails faster while rotating to prevent smear).
    const moving = this.drag || Math.abs(this.velYaw) > 0.04 || Math.abs(this.velPitch) > 0.04;
    const keep = this.still ? 0.6 : moving ? 0.15 : Math.exp(-Math.max(dt, 0.001) * (9.5 - 6.3 * c.far));
    const [a, b] = trail;
    pass(b, P.fade, { uMap: { tex: a.tex, unit: 0 }, uKeep: keep });
    full();
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE);
    const gain = (1 - keep) * (0.80 / (1 + 6 * crowd ** 3)) * (0.35 + 0.65 * c.pull) * (c.pull < 0.5 ? 1 : area) * (level.points < now.count ? 1.5 : 1);
    pass(b, P.points, { ...fleet, uGain: gain });
    gl.drawArrays(gl.POINTS, 0, Math.max(1, dots));
    const falling = Math.round(Math.min(520, 26 * now.haze + 10 * now.haze ** 1.5));
    if (falling) {
      pass(b, P.burn, { ...fleet, uClock: this.clock, uGain: 1 });
      gl.drawArrays(gl.POINTS, 0, falling);
    }
    gl.disable(gl.BLEND);
    trail.reverse();

    // Bloom: a short down and up chain.
    let source = scene;
    down.forEach((target, i) => {
      pass(target, P.down, {
        uMap: { tex: source.tex, unit: 0 }, uAdd: { tex: trail[0].tex, unit: 1 },
        uTexel: [1 / source.w, 1 / source.h], uFirst: i === 0 ? 1 : 0,
      });
      full();
      source = target;
    });
    for (let i = up.length - 1; i >= 0; i--) {
      pass(up[i], P.up, { uMap: { tex: source.tex, unit: 0 }, uAdd: { tex: down[i].tex, unit: 1 }, uTexel: [1 / source.w, 1 / source.h] });
      full();
      source = up[i];
    }

    const sun = this.sunOnScreen(c);
    pass(null, P.final, {
      uScene: { tex: scene.tex, unit: 0 }, uTrail: { tex: trail[0].tex, unit: 1 }, uBloom: { tex: source.tex, unit: 2 },
      uSunAt: sun.at, uSunTint: sun.tint, uFlare: sun.strength, uAspect: c.aspect, uGrain: this.clock * 7.3, uFade: this.fade,
    });
    full();
  }
}
