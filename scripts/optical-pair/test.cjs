// Run with playwright-core and locally installed Chrome or Playwright WebKit.
const { chromium, webkit } = require('../../crates/cala-core/browser/node_modules/playwright-core');
const { pathToFileURL } = require('node:url');
const lab = require('./build.cjs');
const assert = require('node:assert/strict');

async function run() {
  const browser = process.argv.includes('--webkit')
    ? await webkit.launch()
    : await chromium.launch({ channel: 'chrome' });
  try {
    const page = await browser.newPage({ reducedMotion: 'reduce' });
    await page.goto(pathToFileURL(lab).href);
    // Rasterize without the numeric field. Change the sender before reading
    // the old PNG via the independent file input.
    await page.fill('#code', '01234567');
    await page.click('#read');
    assert.equal(await page.locator('output').textContent(), '读到 0123 – 4567');
    const png = await page.locator('#mark').screenshot();
    await page.fill('#code', '99999999');
    await page.click('#read');
    assert.equal(await page.locator('output').textContent(), '读到 9999 – 9999');
    await page.setInputFiles('#file', { name: 'frame.png', mimeType: 'image/png', buffer: png });
    await page.waitForFunction(
      () => document.querySelector('output').textContent === '读到 0123 – 4567',
      undefined,
      { timeout: 5000 },
    );
    const samples = await page.evaluate(async () => {
      let seed = 73;
      const rand = () => (seed = (Math.imul(1664525, seed) + 1013904223) >>> 0) / 4294967296;
      const results = {};
      const canvas = document.createElement('canvas');
      canvas.width = canvas.height = 768;
      const source = canvas.getContext('2d', { willReadFrequently: true });
      const frame = document.createElement('canvas');
      frame.width = 640;
      frame.height = 480;
      const g = frame.getContext('2d', { willReadFrequently: true });
      const check = (group, image, code) => {
        const r = (results[group] ??= { correct: 0, miss: 0, wrong: 0 });
        const value = Optical.scan(image);
        if (value === code) r.correct++;
        else if (value === null) r.miss++;
        else r.wrong++;
      };
      // Pinhole projection from a square onto a camera plane, unrelated
      // to the four-point transform inside the reader. Never pass a crop.
      function project(src, span, deg, rotation, exposure = 1, noise = 0, glare = 0) {
        const img = g.createImageData(640, 480);
        const theta = (deg * Math.PI) / 180;
        const cx = 320 + 100 * (rand() - 0.5),
          cy = 240 + 54 * (rand() - 0.5);
        const c = Math.cos(rotation),
          s = Math.sin(rotation);
        for (let y = 0; y < 480; y++)
          for (let x = 0; x < 640; x++) {
            const u = ((x - cx) * c + (y - cy) * s) / span;
            const v = ((y - cy) * c - (x - cx) * s) / span;
            const a = u / (Math.cos(theta) - (u * Math.sin(theta) * span) / 800);
            const b = v * (1 + (a * Math.sin(theta) * span) / 800);
            const xx = Math.floor((a + 0.5) * src.width),
              yy = Math.floor((b + 0.5) * src.height);
            const inside = xx >= 0 && yy >= 0 && xx < src.width && yy < src.height;
            const j = (yy * src.width + xx) * 4,
              i = (y * 640 + x) * 4;
            const light = noise * (rand() - 0.5) + glare * Math.exp(-((x - 315 + y * 0.22) ** 2) / 2500);
            for (let k = 0; k < 3; k++) img.data[i + k] = (inside ? src.data[j + k] : 232) * exposure + light;
            img.data[i + 3] = 255;
          }
        g.putImageData(img, 0, 0);
        return img;
      }
      for (let i = 0; i < 24; i++) {
        const code =
          ['00000000', '99999999', '01234567', '00000001'][i] ??
          String(Math.floor(rand() * 1e8)).padStart(8, '0');
        Optical.createRenderer(canvas, code)(i * 0.83);
        source.save();
        source.globalAlpha = 1;
        source.setTransform(1, 0, 0, 1, 0, 0);
        source.globalCompositeOperation = 'destination-over';
        source.fillStyle = 'white';
        source.fillRect(0, 0, canvas.width, canvas.height);
        source.restore();
        const src = source.getImageData(0, 0, 768, 768);
        check('raw', src, code);
        for (const size of [320, 200, 144]) {
          g.fillStyle = 'white';
          g.fillRect(0, 0, 640, 480);
          g.drawImage(canvas, 320 - size / 2, 240 - size / 2, size, size);
          check('scale' + size, g.getImageData(0, 0, 640, 480), code);
        }
        const angle = rand() * Math.PI * 2;
        for (const deg of [0, 25, 40, 55]) {
          check('tilt' + deg, project(src, 300, deg, angle), code);
        }
        project(src, 300, 20, angle, 0.75, 20, 42);
        const jpg = new Image();
        jpg.src = frame.toDataURL('image/jpeg', 0.75);
        await jpg.decode();
        g.drawImage(jpg, 0, 0);
        check('jpeg+noise+glare', g.getImageData(0, 0, 640, 480), code);
        // Downsample and enlarge to approximate loss of detail.
        const small = document.createElement('canvas');
        for (const factor of [3, 6]) {
          project(src, 300, 20, angle);
          small.width = 640 / factor;
          small.height = 480 / factor;
          small.getContext('2d').drawImage(frame, 0, 0, small.width, small.height);
          g.drawImage(small, 0, 0, 640, 480);
          check('defocus' + factor, g.getImageData(0, 0, 640, 480), code);
        }
        // A second rasterization: screen pixels, then a tilted shot with
        // channel imbalance, followed by video-like chroma subsampling.
        const screen = document.createElement('canvas');
        screen.width = screen.height = 320;
        const display = screen.getContext('2d');
        display.drawImage(canvas, 0, 0, 320, 320);
        const shotSeed = seed;
        for (const bias of [-0.06, 0.06]) {
          const shot = project(display.getImageData(0, 0, 320, 320), 240, 28, angle, 0.86, 8, 16);
          for (let k = 0; k < shot.data.length; k += 4) {
            shot.data[k] *= 1 + bias;
            shot.data[k + 2] *= 1 - bias;
          }
          g.putImageData(shot, 0, 0);
          jpg.src = frame.toDataURL('image/jpeg', 0.8);
          await jpg.decode();
          g.drawImage(jpg, 0, 0);
          check(bias > 0 ? 'warm' : 'cool', g.getImageData(0, 0, 640, 480), code);
        }
        seed = shotSeed;
        // Obscure the whole data ring, leaving plausible particle content.
        g.fillStyle = 'white';
        g.fillRect(0, 0, 640, 480);
        g.drawImage(canvas, 216, 216, 336, 336, 190, 110, 260, 260);
        check('no-ring', g.getImageData(0, 0, 640, 480), null);
      }
      return results;
    });
    console.table(samples);
    for (const [name, r] of Object.entries(samples)) {
      assert.equal(r.wrong, 0, name);
      assert.equal(r.miss, 0, name);
    }
  } finally {
    await browser.close();
  }
}
run().catch((err) => {
  console.error(err);
  process.exitCode = 1;
});
