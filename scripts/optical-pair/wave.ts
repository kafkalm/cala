// A breaking swell, seen obliquely along the crest. Distances are in canvas units.
type Plot = (x: number, y: number, size: number, hue: number, alpha: number) => void;
export function createWave() {
  const { PI, sin, cos } = Math;
  const tau = 2 * PI;
  let seed = 3141;
  const rand = () => (seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) / 4294967296;
  const points = (n: number) =>
    Array.from({ length: n }, () => ({
      u: rand(),
      z: rand(),
      m: rand(),
      j: rand() + rand() - 1,
      k: rand() + rand() - 1,
      r: rand() ** 2,
    }));
  const body = points(11700).sort((a, b) => a.z - b.z),
    spray = points(2700),
    ocean = points(6400),
    mist = points(10200);

  function cubic(a: number, b: number, c: number, d: number, t: number) {
    const v = 1 - t;
    return v * v * v * a + 3 * v * t * (v * b + t * c) + t * t * t * d;
  }
  function crest(z: number, phase: number) {
    const q = phase + z * 0.012;
    return [
      7 + 21 * sin(q) + 5 * sin(q * 2 + z * 0.03),
      -145 + 0.0013 * z * z - 16 * cos(q) + 8 * sin(z * 0.05 + phase * 2),
    ];
  }

  return function wave(time: number, dot: Plot) {
    const cycle = (time + 4.22) / 8,
      phase = cycle * tau;
    // Look down the breaking wave as the camera swings from side to side.
    const yaw = 0.385 + 0.095 * sin(phase),
      pitch = 0.27 + 0.072 * cos(phase);
    const cy = cos(yaw),
      sy = sin(yaw),
      cp = cos(pitch),
      sp = sin(pitch);
    function project(x: number, y: number, z: number, size: number, hue: number, alpha: number) {
      const right = x * cy + z * sy,
        depth = z * cy - x * sy;
      const near = depth * cp - y * sp;
      const scale = 625 / (625 - near);
      dot(
        right * scale,
        (y * cp + depth * sp) * scale,
        size * scale,
        hue,
        alpha * Math.min(1, 0.77 + near * 0.0021),
      );
    }

    // Drifting droplets surround the water on the near and far sides.
    function veil(front: boolean) {
      for (const p of mist) {
        const v = p.z * 2 - 1,
          a = tau * p.u + phase + v * 0.7;
        const radius =
          (p.m > 0.42 ? 210 : 119) +
          19 * sin(4 * a + v * 6 + phase) +
          22 * sin(a * 2 - phase + v * 9) +
          p.j * 32;
        const r = radius * Math.sqrt(1 - v * v);
        const x = r * cos(a),
          z = r * sin(a),
          y = radius * v;
        const d = (z * cy - x * sy) * cp - y * sp;
        if (front ? d <= 0 : d > 0) continue;
        project(
          x,
          y,
          z,
          0.61 + 1.59 * p.r,
          0.54 + 0.22 * sin(a * 2 + v * 6 - phase),
          Math.min(0.98, Math.max(0.53, 0.75 - d * 0.0028)),
        );
      }
    }
    veil(false);
    // Each ribbon moves from the foot up to the lip, then curls back toward
    // the viewer. The crest breaks at different times along its depth.
    for (const p of body) {
      const z = ((p.m < 0.66 ? (Math.floor(p.z * 26) + 0.5) / 26 : p.z) - 0.5) * 340;
      const u = (p.u + cycle * (p.m < 0.32 ? 1 : 2)) % 1;
      const [x0, y0] = crest(z, phase);
      const q = phase + z * 0.016;
      let x, y;
      if (u < 0.56) {
        const v = u / 0.56;
        x = cubic(-195, -126, -97, x0, v);
        y = cubic(125, 86, y0 - 6, y0, v);
      } else {
        const v = (u - 0.56) / 0.44,
          reach = 118 + 19 * sin(q);
        x = x0 + cubic(0, reach, reach + 7, -26 + 16 * cos(q), v);
        y = y0 + cubic(0, 0, 204 + 22 * cos(q), 103 + 23 * sin(q), v);
      }
      const eddy = sin(0.08 * z + u * 14 - phase * 2) * 6 + 4 * cos(21 * u + z * 0.15 + phase);
      const swell = Math.max(0, (u - 0.55) * 2);
      const width = 2.8 + 14 * p.m ** 4 + 3 * swell;
      project(
        x + p.j * width + eddy,
        y + p.k * width + eddy * 0.7,
        z + 104 * swell * swell,
        0.6 + 1.51 * p.r,
        0.37 + 0.36 * sin(u * 12 + z * 0.005 + 0.6) + 0.1 * sin(z * 0.06 + phase),
        (0.76 + 0.23 * p.m) * Math.min(1, (1 - u) * 9, u * 16),
      );
    }

    // A second swell travels across the lower, nearer side of the volume.
    for (const p of ocean) {
      const x = ((p.u + cycle) % 1) * 610 - 305,
        z = p.z * 322 - 148;
      const a = x * 0.019 + z * 0.024 - phase * 2;
      const y =
        80 - 30 * cos(a) - 42 * sin(x * 0.012 + 0.4 * sin(phase)) + 9 * sin(z * 0.046 + a * 2) + 6 * p.k;
      project(
        x - 17 * sin(a),
        y,
        z,
        0.68 + 1.71 * p.r,
        0.41 + 0.3 * sin(a * 2 + z * 0.04),
        0.78 * Math.min(1, (305 - Math.abs(x)) / 55),
      );
    }
    // Emit from the crest at launch time so detached spray follows gravity.
    for (const p of spray) {
      const age = (p.u + cycle * 5) % 1,
        dt = age * 1.6,
        z = p.z * 268 - 134;
      const [x, y] = crest(z, phase - (dt * tau) / 8);
      project(
        x + (94 + 92 * p.j) * dt,
        y - (13 + 121 * p.m) * dt + 102 * dt * dt,
        z + dt * (43 + 95 * p.k),
        0.55 + 2.08 * p.r,
        0.57,
        (1 - age) * 0.95 * Math.min(1, age * 14),
      );
    }
    veil(true);
  };
}
