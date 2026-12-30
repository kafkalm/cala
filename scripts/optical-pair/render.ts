import { makeSignal } from './signal';
import { createWave } from './wave';

export function createRenderer(canvas: HTMLCanvasElement, code: string) {
  const ctx = canvas.getContext('2d')!;
  const wave = createWave();
  const signal = makeSignal(code);
  const s = canvas.width / 512;
  ctx.setTransform(s, 0, 0, s, 256 * s, 256 * s);
  function plot(x: number, y: number, size: number, hue: number, alpha: number) {
    const d = Math.sqrt(x * x + y * y);
    if (d >= 246) return;
    ctx.globalAlpha = alpha * Math.min(1, (246 - d) / 36);
    ctx.fillStyle = signal.tone(x, y, d, hue);
    ctx.beginPath();
    ctx.arc(x, y, size, 0, Math.PI * 2);
    ctx.fill();
  }
  return (seconds: number) => {
    ctx.globalAlpha = 1;
    ctx.clearRect(-256, -256, 512, 512);
    ctx.save();
    ctx.rotate(signal.angle);
    ctx.drawImage(signal.haze, -256, -256);
    ctx.restore();
    wave(seconds, plot);
  };
}
