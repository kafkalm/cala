/// <reference lib="esnext.typedarrays" />
import {ImageAddon} from '@xterm/addon-image';
import type {IMarker, Terminal} from '@xterm/xterm';

// addon-image 0.10 exposes no public way to insert an animated canvas.
// Keep its cell placement, scrollback, clipping and eviction for every frame.
type ImageLayer = {
  _storage: {
    addImage(canvas: HTMLCanvasElement, options: {
      scrolling: true; layer: 'top'; zIndex: number; cursorPos: 'iip';
    }): number;
    _images: Map<number, {marker: IMarker}>;
  };
  _renderer: {cellSize: {width: number; height: number}};
};

function dimension(value: string | null, cell: number, count: number) {
  if (!value || value === 'auto') return 0;
  const n = parseFloat(value);
  return value.endsWith('%') ? n * cell * count / 100 : value.endsWith('px') ? n : n * cell;
}

export function loadTerminalImages(term: Terminal) {
  // The addon handles Kitty (including queries) and SIXEL. Decode iTerm images
  // here because the built-in iTerm handler only draws the first GIF frame.
  const addon = new ImageAddon({kittySupport: true, iipSupport: false});
  term.loadAddon(addon);
  const {_storage, _renderer} = addon as unknown as ImageLayer;
  let disposed = false;
  const handler = term.parser.registerOscHandler(1337, async data => {
    const split = data.indexOf(':');
    if (!data.startsWith('File=') || split < 0) return false;
    const options = new URLSearchParams(data.slice(5, split).replaceAll(';', '&'));
    if (options.get('inline') !== '1') return false;
    const payload = data.slice(split + 1);
    const type = payload.startsWith('R0lGOD') ? 'image/gif' :
      payload.startsWith('iVBOR') ? 'image/png' : payload.startsWith('/9j/') ? 'image/jpeg' : '';
    if (!type) return false;
    let decoder: ImageDecoder | undefined;
    try {
      const bytes = Uint8Array.fromBase64(payload);
      decoder = new ImageDecoder({data: bytes, type, transfer: [bytes.buffer]});
      await decoder.tracks.ready;
      const track = decoder.tracks.selectedTrack!;
      const {image} = await decoder.decode();
      if (disposed) { image.close(); return true; }
      const {width: cw, height: ch} = _renderer.cellSize;
      const w = image.displayWidth, h = image.displayHeight;
      const width = dimension(options.get('width'), cw, term.cols);
      const height = dimension(options.get('height'), ch, term.rows);
      const scale = width ? width / w : height ? height / h :
        Math.min(1, term.cols * cw / w, (term.rows - 1) * ch / h);
      const canvas = document.createElement('canvas');
      const x = Math.floor(w * scale);
      const y = Math.floor(height && options.get('preserveAspectRatio') === '0' ? height : h * scale);
      if (!(x > 0 && y > 0 && x * y <= 4096 ** 2)) {
        image.close();
        return true;
      }
      canvas.width = x;
      canvas.height = y;
      const ctx = canvas.getContext('2d')!;
      const delay = draw(ctx, image);
      const id = _storage.addImage(canvas, {scrolling: true, layer: 'top', zIndex: 0, cursorPos: 'iip'});
      if (track.frameCount > 1 && !matchMedia('(prefers-reduced-motion: reduce)').matches) {
        const {marker} = _storage._images.get(id)!;
        play(term, marker, decoder, track, ctx, delay, Math.ceil(y / ch));
        decoder = undefined;
      }
    } catch { /* Invalid inline images must not interrupt shell output. */ }
    finally { decoder?.close(); }
    return true;
  });
  return () => { disposed = true; handler.dispose(); };
}

function draw(ctx: CanvasRenderingContext2D, frame: VideoFrame) {
  const {width, height} = ctx.canvas;
  const delay = (frame.duration || 100000) / 1000;
  ctx.globalCompositeOperation = 'copy';
  ctx.drawImage(frame, 0, 0, width, height);
  frame.close();
  return delay;
}

function play(term: Terminal, marker: IMarker, decoder: ImageDecoder, track: ImageTrack,
              ctx: CanvasRenderingContext2D, delay: number, rows: number) {
  let index = 0, loops = 0;
  const buffer = term.buffer.active;
  let timer = window.setTimeout(next, delay);
  const cleanup = marker.onDispose(stop);
  function stop() {
    clearTimeout(timer);
    cleanup.dispose();
    decoder.close();
  }
  async function next() {
    const end = marker.line - buffer.viewportY;
    const start = end - rows + 1;
    if (term.buffer.active !== buffer || end < 0 || start >= term.rows || !term.element!.clientHeight) {
      timer = window.setTimeout(next, 250);
      return;
    }
    if (++index === track.frameCount) {
      if (++loops > track.repetitionCount) return stop();
      index = 0;
    }
    try {
      const {image} = await decoder.decode({frameIndex: index});
      timer = window.setTimeout(next, draw(ctx, image));
      term.refresh(Math.max(0, start), Math.min(term.rows - 1, end));
    } catch { stop(); }
  }
}
