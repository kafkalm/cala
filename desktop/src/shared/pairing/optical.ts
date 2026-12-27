export const radius = 177;
// Interleave four extended Hamming(18,12) words along two concentric tracks.
export const cells = Array.from({ length: 72 }, (_, i) => {
  const sector = i >> 1;
  const a = ((90 * Math.floor(sector / 9) + 13 + 8 * (sector % 9)) * Math.PI) / 180;
  const r = i % 2 ? 196 : 158;
  return [r * Math.cos(a), r * Math.sin(a)];
});

export function crc16(value: number) {
  let crc = 0xffff;
  for (let i = 31; i >= 0; i--) {
    const flip = (crc >>> 15) ^ ((value >>> i) & 1);
    crc = ((crc << 1) & 0xffff) ^ (flip ? 0x1021 : 0);
  }
  return crc;
}
export const dataPositions = [3, 5, 6, 7, 9, 10, 11, 12, 13, 14, 15, 17];
export function encode(code: string) {
  const value = 0x58000000 + Number(code); // 5 fixed bits + 27 for the decimal number
  const packet = value * 65536 + crc16(value);
  const bits: number[] = [];
  for (let w = 0; w < 4; w++) {
    const word = Math.floor(packet / 2 ** (12 * w));
    const b = Array(18).fill(0);
    let syndrome = 0;
    dataPositions.forEach((p, i) => {
      b[p] = (word >>> i) & 1;
      if (b[p]) syndrome ^= p;
    });
    for (const p of [1, 2, 4, 8, 16]) b[p] = Number(!!(syndrome & p));
    b[0] = b.reduce((x, y) => x ^ y);
    b.forEach((v, i) => (bits[4 * i + w] = v));
  }
  return bits;
}
