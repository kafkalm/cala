import { radius, cells, crc16, dataPositions } from './optical';

type Target = { x: number; y: number; size: number };

function unpack(bits: number[]) {
  let packet = 0;
  for (let w = 0; w < 4; w++) {
    let syndrome = 0,
      parity = 0;
    const b: number[] = [];
    for (let j = 0; j < 18; j++) {
      b[j] = bits[4 * j + w];
      if (b[j]) {
        syndrome ^= j;
        parity ^= 1;
      }
    }
    if (syndrome > 17 || (syndrome && !parity)) return null;
    if (parity) b[syndrome] ^= 1;
    dataPositions.forEach((p, i) => (packet += b[p] * 2 ** (12 * w + i)));
  }
  const value = Math.floor(packet / 65536);
  const number = value - 0x58000000;
  if (number < 0 || number >= 1e8 || crc16(value) !== packet % 65536) return null;
  return String(number).padStart(8, '0');
}

// Use connected regions in the cyan tail of the hue distribution. Only
// their centroids matter. No circular outline or fixed luminance target.
function find(
  hue: Uint8ClampedArray,
  width: number,
  height: number,
  cutoff: number,
  queue: Int32Array,
  seen: Uint8Array,
) {
  const found = [];
  seen.fill(0);
  const neighbors = [-1, 1, -width, width];
  for (let i = width + 1; i < width * (height - 1); i++) {
    if (seen[i] || hue[i] < cutoff) continue;
    let minX = width,
      minY = height,
      maxX = 0,
      maxY = 0,
      sx = 0,
      sy = 0;
    queue[0] = i;
    seen[i] = 1;
    let length = 1;
    for (let k = 0; k < length; k++) {
      const id = queue[k],
        x = id % width,
        y = Math.floor(id / width);
      minX = Math.min(x, minX);
      maxX = Math.max(x, maxX);
      minY = Math.min(y, minY);
      maxY = Math.max(y, maxY);
      sx += x;
      sy += y;
      for (const offset of neighbors) {
        const nb = id + offset;
        if (!seen[nb] && hue[nb] >= cutoff) {
          queue[length++] = nb;
          seen[nb] = 1;
        }
      }
    }
    const w = maxX - minX + 1,
      h = maxY - minY + 1;
    if (length >= 10 && length > w * h * 0.42 && Math.min(w, h) > 0.36 * Math.max(w, h))
      found.push({ x: sx / length + 0.5, y: sy / length + 0.5, size: Math.sqrt(length) });
  }
  return found.sort((a, b) => b.size - a.size).slice(0, 10);
}

// Project the local ring coordinates through the quadrilateral of targets.
function projector([a, b, c, d]: Target[]) {
  const ex = a.x - b.x + c.x - d.x,
    ey = a.y - b.y + c.y - d.y;
  const det = (b.x - c.x) * (d.y - c.y) - (d.x - c.x) * (b.y - c.y);
  const g = (ex * (d.y - c.y) - ey * (d.x - c.x)) / det;
  const h = (ey * (b.x - c.x) - ex * (b.y - c.y)) / det;
  return (x: number, y: number) => {
    const u = (1 + (y - x) / radius) / 2,
      v = (1 - (x + y) / radius) / 2;
    const w = 1 + g * u + h * v;
    return [
      (a.x * (1 - u - v) + b.x * u * (1 + g) + d.x * v * (1 + h)) / w,
      (a.y * (1 - u - v) + b.y * u * (1 + g) + d.y * v * (1 + h)) / w,
    ];
  };
}

function read(hue: Uint8ClampedArray, width: number, height: number, targets: Target[]) {
  const cx = targets.reduce((s, p) => s + p.x, 0) / 4,
    cy = targets.reduce((s, p) => s + p.y, 0) / 4;
  targets.sort((a, b) => Math.atan2(a.y - cy, a.x - cx) - Math.atan2(b.y - cy, b.x - cx));
  const dist = targets.map((p) => Math.hypot(cx - p.x, cy - p.y));
  if (
    Math.min(...dist) < Math.max(...dist) * 0.52 ||
    targets.some((t, i) => dist[i] < t.size * 2.6 || dist[i] > t.size * 14)
  )
    return null;
  const project = projector(targets);
  const values = [];
  for (const [x, y] of cells) {
    let sum = 0,
      count = 0;
    for (const [dx, dy] of [
      [0, 0],
      [-5, 0],
      [5, 0],
      [0, -5],
      [0, 5],
    ]) {
      const [px, py] = project(x + dx, y + dy);
      if (!(px >= 0 && px < width && py >= 0 && py < height)) return null;
      const v = hue[Math.floor(py) * width + Math.floor(px)];
      // Underexposed or nearly white samples carry no usable hue.
      if (v) {
        sum += v;
        count++;
      }
    }
    values.push(count ? sum / count : 0);
  }
  const sorted = values.slice().sort((a, b) => a - b);
  const lo = sorted[6],
    hi = sorted[65];
  if (hi - lo < 15) return null;
  for (const fraction of [0.5, 0.4, 0.6]) {
    const bits = values.map((v) => Number(v < lo + (hi - lo) * fraction));
    for (let i = 0; i < 4; i++) {
      const code = unpack(bits);
      if (code) return code;
      bits.push(...bits.splice(0, 18));
    }
  }
  return null;
}

// Input is exclusively RGBA pixels. No knowledge of expected code, crop or rotation.
export function scan({ data, width, height }: Pick<ImageData, 'data' | 'width' | 'height'>) {
  const hue = new Uint8ClampedArray(width * height);
  const step = width + 1;
  const blue = new Int32Array(step * (height + 1)),
    green = new Int32Array(blue.length);
  for (let y = 0; y < height; y++) {
    let b = 0,
      g = 0;
    for (let x = 0; x < width; x++) {
      const i = 4 * (x + y * width),
        k = (y + 1) * step + x + 1;
      b += data[i + 2] - data[i];
      g += data[i + 1] - data[i];
      blue[k] = blue[k - step] + b;
      green[k] = green[k - step] + g;
    }
  }
  const queue = new Int32Array(hue.length);
  const seen = new Uint8Array(hue.length);
  for (const r of [2, 1, 4, 7]) {
    hue.fill(0);
    const span = 2 * r + 1;
    for (let y = r; y < height - r; y++)
      for (let x = r; x < width - r; x++) {
        const a = (y - r) * step + x - r,
          b = a + span * step;
        const color = blue[b + span] - blue[b] - blue[a + span] + blue[a];
        if (color > span * span * 12)
          hue[y * width + x] = (255 * (green[b + span] - green[b] - green[a + span] + green[a])) / color;
      }
    for (const cutoff of [171, 157, 187, 145]) {
      const p = find(hue, width, height, cutoff, queue, seen);
      for (let a = 0; a < p.length - 3; a++)
        for (let b = a + 1; b < p.length - 2; b++)
          for (let c = b + 1; c < p.length - 1; c++)
            for (let d = c + 1; d < p.length; d++) {
              const code = read(hue, width, height, [p[a], p[b], p[c], p[d]]);
              if (code) return code;
            }
    }
  }
  return null;
}
