import { cells, encode, radius } from '../../desktop/src/shared/pairing/optical';

const anchors = [
  [radius, 0],
  [0, radius],
  [-radius, 0],
  [0, -radius],
];
// Keep the same channel ratio in the mist and droplets. Neutral changes to
// brightness and contrast can then lift the wave on dark surfaces.
function green(red: number, blue: number, tone: number) {
  return red + (blue - red) * tone;
}
const colors = Array.from({ length: 256 }, (_, i) => {
  const red = 64,
    blue = 185;
  return `rgb(${red},${Math.round(green(red, blue, i / 255))},${blue})`;
});

// Produce an immutable color field once per active eight-digit invitation.
export function makeSignal(code: string) {
  const bits = encode(code);
  const tint = new Float32Array(512 * 512);
  function lobe(x: number, y: number, r: number, strength: number) {
    for (let j = Math.floor(y - r); j <= y + r; j++)
      for (let i = Math.floor(x - r); i <= x + r; i++) {
        const t = Math.min(1, ((i - x) ** 2 + (j - y) ** 2) / (r * r));
        tint[(j + 256) * 512 + i + 256] += strength * (1 - t) ** 2;
      }
  }
  cells.forEach(([x, y], i) => lobe(x, y, i % 2 ? 20 : 17, bits[i] ? -0.19 : 0.19));
  for (const [x, y] of anchors) lobe(x, y, 36, 0.48);
  const haze = document.createElement('canvas');
  haze.width = haze.height = 512;
  const ctx = haze.getContext('2d')!;
  // More chroma in the translucent mist preserves the signal between droplets.
  const red = 42,
    blue = 223;
  const field = ctx.createImageData(512, 512);
  for (let i = 0; i < tint.length; i++) {
    const d = Math.sqrt(((i % 512) - 256) ** 2 + ((i >> 9) - 256) ** 2);
    field.data[i * 4] = red;
    field.data[i * 4 + 1] = green(red, blue, 0.42 + tint[i]);
    field.data[i * 4 + 2] = blue;
    field.data[i * 4 + 3] = Math.min(59, 14 + d * d * 0.0022, Math.max(0, (236 - d) * 2.05));
  }
  ctx.putImageData(field, 0, 0);
  const angle = ((Number(code) % 90) * Math.PI) / 180;
  const c = Math.cos(angle),
    s = Math.sin(angle);
  // Only the sampling grid rotates. Gravity and the wave stay upright.
  function tone(x: number, y: number, distance: number, hue: number) {
    const u = Math.round(c * x + s * y),
      v = Math.round(c * y - s * x);
    const sample = tint[(v + 256) * 512 + u + 256];
    const freedom = Math.max(0.1, Math.min(1, (144 - distance) / 42));
    const value = 0.42 + sample + freedom * (hue - 0.42);
    return colors[Math.max(0, Math.min(255, Math.round(value * 255)))];
  }
  return { haze, angle, tone };
}
