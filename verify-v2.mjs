// Run with node verify-v2.mjs [path/to/starmind_wasm.wasm]. No network or third-party packages.
import { readFile } from "node:fs/promises";
import assert from "node:assert/strict";
const target = process.argv[2] ?? new URL("./web/starmind_wasm.wasm", import.meta.url);
const bytes = await readFile(target);
const {instance: {exports: w}} = await WebAssembly.instantiate(bytes);
const decode = new TextDecoder("utf-8", {fatal:true});
function read(ptr) {
  return JSON.parse(decode.decode(new Uint8Array(w.memory.buffer, ptr, w.v2_json_len())));
}
const fleet = (gw, model, flags = 7, gamma = 0, au = .01) =>
  read(w.pareto_json(gw, model, flags, gamma, au, 3, 1, 1));
const light = (mode, elevation, budget) => read(w.brdf_json(mode, elevation, 6, budget));
assert.equal(w.init_constellation(100000, 1), 100000);
for (const gw of [1,10,100,175]) {
  const counts = [];
  for (const model of [0,1,2,3]) {
    const {front, designs} = fleet(gw, model);
    assert.equal(designs.length, 29);
    assert.equal(designs[0].n_obj, 0);
    // Radiator is sized to upper-bound bare requirement (+5 kg/m^2 mass penalty above 2.50 m^2/kW).
    assert.ok(designs.every(d => !d.walls.thermal));
    if (gw === 1) assert.equal(front.length, model === 3 ? 14 : 16);
    if (gw === 10) assert.equal(front.length, model === 0 ? 7 : 1);
    if (gw >= 100) {
      assert.deepEqual(front, [0]);
      assert.ok(designs.slice(1).every(d => d.walls.logistics));
      const leo = designs.slice(1,22);
      assert.ok(leo.every(d => d.walls.climate));
      assert.ok(leo.filter(d => d.walls.rubin).length >= 15);
    }
    for (const i of front) assert.ok(designs[i].walls.passes);
    counts.push(front.length);
  }
  console.log(gw, "GW | front sizes [optimistic, JPL low, JPL high, ASCEND]", counts);
}
const r = fleet(1,3);
assert.equal(fleet(1,3,7,0,.2044).dsoc_bps,267e6);
assert.ok(Math.abs(r.dsoc_bps - 111.5508912e9) < 1e3);
for (const gamma of [111,114]) {
  const l1 = fleet(1,3,7,gamma).designs.slice(22);
  assert.equal(l1.length,7);
  assert.ok(l1.every(d => d.walls.link === (gamma === 114)));
  assert.ok(l1.every(d => Math.abs(d.latency_delta_s - 9.9801) < 0.002));
}
console.log("DSOC at 0.01 AU",r.dsoc_bps/1e9,"Gb/s");
// Dawn-dusk SSO (no eclipse, +0.142 kg/kW double-sided radiator panel mass above 2.50 m^2/kW): ratio ~= 2.7904
const [small,large] = [r.designs[8],r.designs[13]];
assert.equal(large.unit_loss / small.unit_loss,100);
assert.ok(Math.abs(large.mass_kg/small.mass_kg - 2.7904) < 0.002);
assert.ok(Math.abs(small.a_opt / 1e6 - 6.0785) < 0.002);
assert.ok(Math.abs(small.a_coll / 1e6 - 3.0392) < 0.002);
assert.equal(Math.round(small.fragments_10cm), 2588);
assert.equal(Math.round(large.fragments_10cm), 176695);
// 30 deg inclined LEO adds +6 kg/kW eclipse battery+PV mass
assert.ok(Math.abs(r.designs[6].mass_kg / r.designs[1].mass_kg - 2.558) < 0.006);
assert.ok(Math.abs(fleet(1,3,4).designs[8].al2o3_gg_year / small.al2o3_gg_year - 5) < 1e-12);
assert.ok(fleet(NaN,0).error);
// Verify headline LEO alumina ceilings and 10.72 GW cliff
assert.ok(Math.abs(10 / fleet(1,0,0).designs[9].al2o3_gg_year - 2.1439) < 0.01);
assert.ok(Math.abs(10 / fleet(1,0,7).designs[9].al2o3_gg_year - 10.7196) < 0.01);
assert.equal(fleet(10.7,0,7).designs.slice(1).filter(d => d.walls.passes).length, 6);
assert.equal(fleet(10.73,0,7).designs.slice(1).filter(d => d.walls.passes).length, 0);
const solar = light(2,30,.30);
assert.equal(solar.dead_zone,true);
assert.ok(Math.abs(solar.min_net_loss - 0.5774) < 0.001);
const visor = light(0,30,.30);
assert.equal(visor.dead_zone,true);
assert.ok(Math.abs(visor.min_net_loss - 0.4554) < 0.001);
const film = light(1,30,.30);
assert.equal(film.dead_zone,false);
assert.ok(film.min_net_loss < 0.001);
assert.equal(read(w.brdf_json(3,30,6,.30,1,1,0,0,6.84)).dead_zone,false);
assert.equal(read(w.brdf_json(1,10,10,.30)).dead_zone,null);
assert.ok(light(1,10,.30).points.every(p => Number.isFinite(p.relative_flux) && p.relative_flux >= 0));
const coldLim = read(w.brdf_json(2,0.1,0,1));
assert.ok(coldLim.points.some(p => p.theta_deg === 90 && Math.abs(p.temp_k - 2.725) < 1e-6));
// Pin key BRDF table points at 30 deg / 6 deg
const fullSolar = light(2,30,1.0);
const at44 = fullSolar.points.find(p => Math.abs(p.theta_deg - 44) < 0.1 && p.phi_deg === 180);
assert.ok(at44 && Math.abs(at44.delta_mag - 1.954) < 0.01 && Math.abs(at44.temp_k - 313.04) < 0.05);
console.log("Solar stress case | tilt, roll, delta mag, net loss, radiator K, mass change");
for (const limit of [0,.05,.10,.20,.30,.50]) {
  const p = light(2,30,limit).points
    .filter(p => p.net_loss <= limit)
    .sort((a,b) => a.relative_flux - b.relative_flux)[0];
  console.log(p.theta_deg,p.phi_deg,p.delta_mag,p.net_loss,p.temp_k,p.extra_mass);
}
w.step_frame(1);
assert.equal(w.sat_count(),100000);
assert.ok(Number.isFinite(w.get_max_temp_c()));
console.log("OK",bytes.length,"bytes");
