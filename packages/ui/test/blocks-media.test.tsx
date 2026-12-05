// An answer's pictures and videos (v1 blocks.js R.image, R.video, zoomInSet; ui/viewer.js; ui/image.js): full screen
// goes through the answer's media in order, Copy puts the picture on the clipboard, Show in folder names the file.
import { afterEach, expect, test, vi } from 'vitest';
import { mount, part, tick } from './helpers.tsx';
import { Answer, type BlockContext } from '../src/index.ts';
import { fileName, fileSaver, savesNatively } from '../src/blocks/media-copy.ts';

const click = (el: Element | null | undefined): void => void el?.dispatchEvent(new MouseEvent('click', { bubbles: true }));
const key = (k: string, o: KeyboardEventInit = {}): void => void dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, ...o }));
const count = (): string => document.querySelector("[data-kit='viewer-count']")?.textContent ?? '';

afterEach(() => (vi.unstubAllGlobals(), vi.restoreAllMocks()));

test('a picture opens full screen, the arrows go through the answers pictures and videos, Escape closes_v1_media_viewer', async () => {
  const revealed: string[] = [];
  const ctx: BlockContext = { media: (p) => (p.startsWith('http') ? p : `/api/sessions/s/file?path=${encodeURIComponent(p)}`), revealFile: (p) => void revealed.push(p) };
  mount(() => (
    <Answer
      ctx={ctx}
      blocks={[
        { type: 'image', path: 'shots/before.png', caption: 'Before' },
        { type: 'text', text: 'and after' },
        { type: 'image', path: 'shots/after.png', caption: 'After', source: '/tmp/after.png' },
        { type: 'video', path: 'run.mp4', caption: 'The run' },
        { type: 'image', src: 'https://example.com/a.png' },
      ]}
    />
  ));
  const imgs = document.querySelectorAll("[data-kit='rb-image']");
  expect(imgs[0]?.getAttribute('src')).toBe('/api/sessions/s/file?path=shots%2Fbefore.png');
  // the second picture: 2 of 4, in the answer's order
  click(imgs[1]);
  await tick();
  expect(document.querySelector("[data-kit='viewer-img']")?.getAttribute('alt')).toBe('After');
  expect(count()).toBe('2 / 4');
  key('ArrowRight');
  await tick();
  expect(count()).toBe('3 / 4');
  expect(document.querySelector("[data-kit='viewer-vid']")).not.toBeNull(); // the video plays there
  expect(part('block.viewer.copy')).toBeNull(); // a video has no copy
  key('ArrowLeft');
  key('ArrowLeft');
  await tick();
  expect(count()).toBe('1 / 4');
  expect(part('block.viewer.prev')?.hasAttribute('disabled')).toBe(true);
  expect(part('block.viewer.download')?.getAttribute('download')).toBe('before.png');
  key('Escape');
  await tick();
  expect(document.querySelector("[data-kit='viewer']")).toBeNull();

  // Show in folder: where the agent saved it; a link has none
  click(part('image.tools.folder'));
  expect(revealed).toEqual(['shots/before.png']);
  const folders = document.querySelectorAll("[data-part='image.tools.folder']");
  expect(folders.length).toBe(2);
  click(folders[1]);
  expect(revealed.at(-1)).toBe('/tmp/after.png');
  expect(fileName('/api/sessions/s/file?path=%2Ftmp%2Fx%20y.webp')).toBe('x y.webp');
  expect(fileName('https://x.dev/render', 'The chart')).toBe('The-chart.png');
});

test('Copy image puts a PNG on the clipboard and says so on the button; ⌘C in the viewer copies too_v1_copy_image', async () => {
  const wrote: string[][] = [];
  vi.stubGlobal(
    'ClipboardItem',
    class {
      readonly types: string[];
      constructor(o: Record<string, unknown>) {
        this.types = Object.keys(o);
      }
    },
  );
  // the picture is drawn onto a canvas as a PNG (jsdom has neither decode nor a canvas)
  vi.spyOn(HTMLImageElement.prototype, 'decode').mockResolvedValue(undefined);
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({ drawImage: () => undefined } as never);
  vi.spyOn(HTMLCanvasElement.prototype, 'toBlob').mockImplementation((cb) => cb(new Blob(['x'], { type: 'image/png' })));
  Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { write: async (items: { types: string[] }[]) => void wrote.push(items.flatMap((i) => i.types)) } });
  mount(() => <Answer ctx={{ media: (p) => `/f/${p}` }} blocks={[{ type: 'image', path: 'a.png' }]} />);
  click(part('image.tools.copy'));
  await tick();
  expect(wrote).toEqual([['image/png']]);
  expect(part('image.tools.copy')?.getAttribute('aria-label')).toBe('Copied');
  click(document.querySelector("[data-kit='rb-image']"));
  await tick();
  expect(count()).toBe(''); // one picture: no count, no arrows
  expect(part('block.viewer.next')).toBeNull();
  key('c', { metaKey: true });
  await tick();
  expect(wrote.length).toBe(2);
  expect(part('block.viewer.copy')?.hasAttribute('data-done')).toBe(true);
});

test('a zoomed picture pans under a drag and two fingers pinch it; the click ending a drag keeps the zoom', async () => {
  mount(() => <Answer ctx={{ media: (p) => p }} blocks={[{ type: 'image', path: 'shot.png', caption: 'Shot' }]} />);
  click(document.querySelector("[data-kit='rb-image']"));
  await tick();
  const img = document.querySelector<HTMLImageElement>("[data-kit='viewer-img']");
  if (!img) throw new Error('no viewer');
  // a 200×100 picture at (0, 0) of the viewer
  for (const [k, v] of Object.entries({ offsetLeft: 0, offsetTop: 0, offsetWidth: 200, offsetHeight: 100 })) Object.defineProperty(img, k, { value: v });
  const ptr = (type: string, id: number, x: number, y: number): void =>
    void img.dispatchEvent(new PointerEvent(type, { pointerId: id, clientX: x, clientY: y, pointerType: 'touch', bubbles: true, cancelable: true }));
  const origin = (): string => `${img.style.getPropertyValue('--vw-x')} ${img.style.getPropertyValue('--vw-y')}`;
  const scale = (): number => Number(img.style.getPropertyValue('--vw-zoom') || 1);

  // pinch out about the middle: twice as far apart, twice the zoom
  ptr('pointerdown', 1, 80, 50);
  ptr('pointerdown', 2, 120, 50);
  ptr('pointermove', 1, 60, 50);
  ptr('pointermove', 2, 140, 50);
  await tick();
  expect(scale()).toBeCloseTo(2);
  expect(document.querySelector("[data-kit='viewer']")?.hasAttribute('data-gesture')).toBe(true);
  ptr('pointerup', 1, 60, 50);
  ptr('pointerup', 2, 140, 50);
  await tick();
  expect(origin()).toBe('50% 50%');

  // one finger drags left 40px: the origin moves right 40/(2-1) = 40px of 200 = 20%
  ptr('pointerdown', 3, 100, 50);
  ptr('pointermove', 3, 60, 50);
  ptr('pointerup', 3, 60, 50);
  click(img);
  await tick();
  expect(origin()).toBe('70% 50%');
  expect(scale()).toBeCloseTo(2); // the click that ended the drag didn't zoom out
  // a drag past the edge stops with the picture's edge at the viewer's
  ptr('pointerdown', 4, 100, 50);
  ptr('pointermove', 4, -400, 50);
  ptr('pointerup', 4, -400, 50);
  await tick();
  expect(origin()).toBe('100% 50%');
  // a tap still zooms out
  ptr('pointerdown', 5, 100, 50);
  ptr('pointerup', 5, 100, 50);
  click(img);
  await tick();
  expect(document.querySelector("[data-kit='viewer']")?.hasAttribute('data-zoomed')).toBe(false);
});

test('Download on a picture is the kit IconButton like Copy and Save, so a platform sizes them all alike, and saves the file', () => {
  const ctx: BlockContext = { media: (p) => `/api/sessions/s/file?path=${encodeURIComponent(p)}` };
  mount(() => <Answer ctx={ctx} blocks={[{ type: 'image', path: 'shots/before.png', caption: 'Before' }]} />);
  const dl = part('image.tools.download');
  expect(dl?.getAttribute('data-kit')).toBe('icon-button');
  expect(dl?.getAttribute('data-size')).toBe(part('image.tools.copy')?.getAttribute('data-size'));
  const saved: { href: string; download: string }[] = [];
  vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (this: HTMLAnchorElement) {
    saved.push({ href: this.getAttribute('href') ?? '', download: this.download });
  });
  click(dl);
  expect(saved).toEqual([{ href: '/api/sessions/s/file?path=shots%2Fbefore.png', download: 'before.png' }]);
});

test('in the Android app Download goes to the platform saver with the whole address, never a link the WebView would open_v1_android_download', async () => {
  const saved: [string, string][] = [];
  fileSaver((url, name) => void saved.push([url, name]));
  try {
    const opened = vi.spyOn(HTMLAnchorElement.prototype, 'click');
    const ctx: BlockContext = { media: (p) => `/api/sessions/s/file?path=${encodeURIComponent(p)}` };
    mount(() => <Answer ctx={ctx} blocks={[{ type: 'image', path: 'shots/before.png', caption: 'Before' }]} />);
    const whole = new URL('/api/sessions/s/file?path=shots%2Fbefore.png', document.baseURI).href;
    click(part('image.tools.download'));
    expect(saved).toEqual([[whole, 'before.png']]);
    // full screen: the viewer's Download too, and the link isn't followed
    click(document.querySelector("[data-kit='rb-image']"));
    await tick();
    const dl = part('block.viewer.download');
    const ev = new MouseEvent('click', { bubbles: true, cancelable: true });
    dl?.dispatchEvent(ev);
    expect(ev.defaultPrevented).toBe(true);
    expect(saved).toEqual([
      [whole, 'before.png'],
      [whole, 'before.png'],
    ]);
    expect(opened).not.toHaveBeenCalled();
    expect(savesNatively()).toBe(true);
  } finally {
    fileSaver(undefined);
  }
  expect(savesNatively()).toBe(false);
});
