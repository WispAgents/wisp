// The media viewer (v1 ui/viewer.js, blocks.js zoomInSet): a picture or video from an answer, full screen. Given the
// answer's other pictures and videos, in order, the arrows, ← / → and the count go through them. A click on a
// picture zooms in there and out again, a drag pans it and two fingers pinch it; Escape, × or a click beside it
// closes. Copy (also ⌘C / Ctrl+C) and Download take a picture elsewhere; a video plays with its own controls and has
// no zoom or copy.
import { createSignal, onCleanup, onMount, Show, type JSX } from 'solid-js';
import { Portal } from 'solid-js/web';
import { Icon } from '../content/Icon.tsx';
import { useBlockT } from './context.tsx';
import { copyImage, fileName, saveFile } from './media-copy.ts';
import '../css/media.css';

export interface ViewItem {
  readonly src: string;
  readonly alt: string;
  readonly video?: boolean;
}

const SET = "[data-kit='rb-media']:not([data-broken]) [data-kit='rb-image'], [data-kit='rb-media']:not([data-broken]) [data-kit='rb-video']";
const setOf = (from: Element): Element[] => [...((from.closest("[data-kit='answer']") ?? from.parentElement)?.querySelectorAll(SET) ?? [])];

/** The picture or video `at` in the set `from` belongs to (mediaSet's order), or `from` itself when it has no set. */
export function mediaAt(from: Element, at: number): Element {
  const all = setOf(from);
  return all.includes(from) ? (all[at] ?? from) : from;
}

/** The answer's pictures and videos that loaded, in order, and where `from` is among them (v1 zoomInSet). */
export function mediaSet(from: Element): { readonly list: readonly ViewItem[]; readonly at: number } {
  const all = setOf(from);
  const list = all.map((m) => ({ src: m.getAttribute('src') ?? '', alt: (m.tagName === 'VIDEO' ? m.getAttribute('aria-label') : m.getAttribute('alt')) ?? '', video: m.tagName === 'VIDEO' }));
  const at = all.indexOf(from);
  return at < 0 ? { list: [{ src: from.getAttribute('src') ?? '', alt: from.getAttribute('alt') ?? '', video: from.tagName === 'VIDEO' }], at: 0 } : { list, at };
}

const ZOOM = 2.5;
/** v1 viewer.js: at most 8× (or the picture's own pixels, if bigger); each + or − is 1.6× */
const MAX = 8;
const STEP = 1.6;

/** `onClose` gets the one it shows as it closes (a picture closes back into its own thumbnail). */
export function MediaViewer(props: { readonly list: readonly ViewItem[]; readonly at: number; readonly onClose: (at: number) => void }): JSX.Element {
  const t = useBlockT();
  const [at, setAt] = createSignal(Math.max(0, Math.min(props.list.length - 1, props.at)));
  const [zoom, setZoom] = createSignal<{ s: number; x: number; y: number } | undefined>();
  let pic: HTMLImageElement | undefined;
  // how much bigger the picture's own pixels are than it shows on screen (v1 ratio): the % counts real pixels
  const ratio = (): number => (pic && pic.offsetWidth && pic.naturalWidth ? pic.naturalWidth / pic.offsetWidth : 1);
  const scaleTo = (ns: number, x = zoom()?.x ?? 50, y = zoom()?.y ?? 50): void => {
    const s = Math.min(Math.max(MAX, ratio()), Math.max(1, ns));
    setZoom(s > 1.01 ? { s, x, y } : undefined);
  };
  const pct = (): string => `${Math.round(((zoom()?.s ?? 1) * 100) / ratio())}%`;
  const [copied, setCopied] = createSignal(false);
  const item = (): ViewItem => props.list[at()] ?? { src: '', alt: '' };
  const many = (): boolean => props.list.length > 1;
  const go = (d: number): void => {
    const n = at() + d;
    if (n < 0 || n >= props.list.length) return;
    setZoom(undefined);
    setCopied(false);
    setAt(n);
  };
  const copy = (): void => {
    void copyImage(item().src).then((ok) => setCopied(ok));
  };
  let node: HTMLDivElement | undefined;
  // the page's own keys stand down while it's open: what it handles goes no further
  const onKey = (e: KeyboardEvent): void => {
    const own = (): void => {
      e.preventDefault();
      e.stopPropagation();
    };
    if (e.key === 'Escape') return (own(), props.onClose(at()));
    const vid = item().video;
    if ((e.key === 'ArrowLeft' || e.key === 'ArrowRight') && !(vid && e.target instanceof HTMLVideoElement)) return (own(), go(e.key === 'ArrowLeft' ? -1 : 1));
    if (!vid && (e.metaKey || e.ctrlKey) && !e.altKey && e.key.toLowerCase() === 'c') return (own(), copy());
    if (!vid && (e.key === '+' || e.key === '=')) return (own(), scaleTo((zoom()?.s ?? 1) * STEP));
    if (!vid && e.key === '-') return (own(), scaleTo((zoom()?.s ?? 1) / STEP));
  };
  onMount(() => {
    addEventListener('keydown', onKey, true);
    node?.focus();
  });
  onCleanup(() => removeEventListener('keydown', onKey, true));
  // Drag pans a zoomed picture and two fingers pinch it (mouse, pen and touch alike). Zoom stays a scale about an
  // origin, so the gesture moves the origin: the picture point first under the fingers stays under them, and the
  // origin held inside the picture keeps its edges from coming into view.
  const pts = new Map<number, { x: number; y: number }>();
  let base: { s: number; ox: number; oy: number; px: number; py: number; cx: number; cy: number; d: number } | undefined;
  let moved = false;
  const [gesture, setGesture] = createSignal(false);
  const centre = (): { cx: number; cy: number; d: number } => {
    const [a, b] = [...pts.values()];
    if (!a) return { cx: 0, cy: 0, d: 0 };
    if (!b) return { cx: a.x, cy: a.y, d: 0 };
    return { cx: (a.x + b.x) / 2, cy: (a.y + b.y) / 2, d: Math.hypot(a.x - b.x, a.y - b.y) };
  };
  // where the picture's unscaled box sits (offset*, not getBoundingClientRect, which counts the scale)
  const local = (cx: number, cy: number): { x: number; y: number } => ({ x: cx - (pic?.offsetLeft ?? 0), y: cy - (pic?.offsetTop ?? 0) });
  const snap = (): void => {
    const z = zoom() ?? { s: 1, x: 50, y: 50 };
    const w = pic?.offsetWidth ?? 1;
    const h = pic?.offsetHeight ?? 1;
    const { cx, cy, d } = centre();
    const c = local(cx, cy);
    const ox = (z.x / 100) * w;
    const oy = (z.y / 100) * h;
    // the picture point now under the fingers
    base = { s: z.s, ox, oy, px: ox + (c.x - ox) / z.s, py: oy + (c.y - oy) / z.s, cx, cy, d };
  };
  const onDown = (e: PointerEvent): void => {
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    if (pts.size === 0) moved = false;
    pts.set(e.pointerId, { x: e.clientX, y: e.clientY });
    (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
    snap();
  };
  const onMove = (e: PointerEvent): void => {
    if (!pts.has(e.pointerId) || !base || !pic) return;
    pts.set(e.pointerId, { x: e.clientX, y: e.clientY });
    const { cx, cy, d } = centre();
    if (!moved && Math.hypot(cx - base.cx, cy - base.cy) < 4 && (pts.size < 2 || Math.abs(d - base.d) < 4)) return;
    // one finger on a picture that isn't zoomed has nothing to move
    if (pts.size < 2 && base.s <= 1.01) return;
    moved = true;
    setGesture(true);
    e.preventDefault();
    const s = Math.min(Math.max(MAX, ratio()), Math.max(1, pts.size >= 2 && base.d > 0 ? (base.s * d) / base.d : base.s));
    if (s <= 1.01) return void setZoom(undefined);
    const w = Math.max(1, pic.offsetWidth);
    const h = Math.max(1, pic.offsetHeight);
    const c = local(cx, cy);
    // o + s(p - o) = c  →  o = (c - s·p) / (1 - s)
    const ox = Math.min(w, Math.max(0, (c.x - s * base.px) / (1 - s)));
    const oy = Math.min(h, Math.max(0, (c.y - s * base.py) / (1 - s)));
    setZoom({ s, x: (ox / w) * 100, y: (oy / h) * 100 });
  };
  const onUp = (e: PointerEvent): void => {
    if (!pts.delete(e.pointerId)) return;
    if (pts.size) snap();
    else {
      base = undefined;
      setGesture(false);
    }
  };
  const onPic = (e: MouseEvent): void => {
    e.stopPropagation();
    // the click that ends a drag or a pinch isn't a tap
    if (moved) return void (moved = false);
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect();
    setZoom(zoom() ? undefined : { s: Math.min(4, Math.max(ZOOM, ratio())), x: ((e.clientX - box.left) / Math.max(1, box.width)) * 100, y: ((e.clientY - box.top) / Math.max(1, box.height)) * 100 });
  };
  return (
    <Portal>
      <div
        ref={node}
        data-kit="viewer"
        data-part="block.viewer"
        role="dialog"
        aria-modal="true"
        aria-label={item().alt || t('block.viewer.name')}
        tabIndex={-1}
        data-set={many() ? '' : undefined}
        data-video={item().video ? '' : undefined}
        data-zoomed={zoom() ? '' : undefined}
        data-gesture={gesture() ? '' : undefined}
        onClick={() => props.onClose(at())}
      >
        <Show
          when={item().video}
          fallback={
            <img
              data-kit="viewer-img"
              src={item().src}
              alt={item().alt}
              draggable={false}
              ref={(el) => (pic = el)}
              style={zoom() ? { '--vw-zoom': String(zoom()?.s ?? ZOOM), '--vw-x': `${zoom()?.x ?? 50}%`, '--vw-y': `${zoom()?.y ?? 50}%` } : {}}
              onClick={onPic}
              onPointerDown={onDown}
              onPointerMove={onMove}
              onPointerUp={onUp}
              onPointerCancel={onUp}
              // the wheel zooms at the pointer, as in v1
              onWheel={(e) => {
                e.preventDefault();
                const box = (e.currentTarget as HTMLElement).getBoundingClientRect();
                const at = zoom() ? undefined : { x: ((e.clientX - box.left) / Math.max(1, box.width)) * 100, y: ((e.clientY - box.top) / Math.max(1, box.height)) * 100 };
                scaleTo((zoom()?.s ?? 1) * (e.deltaY < 0 ? 1.15 : 1 / 1.15), at?.x, at?.y);
              }}
            />
          }
        >
          <video data-kit="viewer-vid" src={item().src} controls playsinline autoplay aria-label={item().alt || t('block.video.name')} onClick={(e) => e.stopPropagation()} />
        </Show>
        <Show when={many()}>
          <button
            type="button"
            data-kit="viewer-nav"
            data-side="prev"
            data-part="block.viewer.prev"
            aria-label={t('block.viewer.prev')}
            title={t('block.viewer.prevTip')}
            disabled={at() === 0}
            onClick={(e) => (e.stopPropagation(), go(-1))}
          >
            <Icon name="back" />
          </button>
          <button
            type="button"
            data-kit="viewer-nav"
            data-side="next"
            data-part="block.viewer.next"
            aria-label={t('block.viewer.next')}
            title={t('block.viewer.nextTip')}
            disabled={at() === props.list.length - 1}
            onClick={(e) => (e.stopPropagation(), go(1))}
          >
            <Icon name="chevron" />
          </button>
        </Show>
        <div data-kit="viewer-bar" data-part="block.viewer.bar" onClick={(e) => e.stopPropagation()}>
          <Show when={many()}>
            <span data-kit="viewer-count" aria-live="polite">
              {t('block.viewer.count', { n: at() + 1, of: props.list.length })}
            </span>
            <span data-kit="viewer-sep" />
          </Show>
          <Show when={!item().video}>
            <button type="button" data-kit="viewer-btn" data-part="block.viewer.out" aria-label={t('block.viewer.zoomOut')} title={t('block.viewer.zoomOut')} onClick={() => scaleTo((zoom()?.s ?? 1) / STEP)}>
              <Icon name="minus" />
            </button>
            <button type="button" data-kit="viewer-btn" data-pct="" data-part="block.viewer.pct" title={t('block.viewer.zoomFit')} onClick={() => (zoom() ? setZoom(undefined) : scaleTo(Math.min(4, Math.max(ZOOM, ratio()))))}>
              {pct()}
            </button>
            <button type="button" data-kit="viewer-btn" data-part="block.viewer.in" aria-label={t('block.viewer.zoomIn')} title={t('block.viewer.zoomIn')} onClick={() => scaleTo((zoom()?.s ?? 1) * STEP)}>
              <Icon name="plus" />
            </button>
            <span data-kit="viewer-sep" data-zoom="" />
            <button
              type="button"
              data-kit="viewer-btn"
              data-part="block.viewer.copy"
              data-done={copied() ? '' : undefined}
              aria-label={t('block.image.copy')}
              title={t('block.image.copyTip')}
              onClick={copy}
            >
              <Icon name={copied() ? 'check' : 'copy'} />
            </button>
          </Show>
          <a
            data-kit="viewer-btn"
            data-part="block.viewer.download"
            href={item().src}
            download={fileName(item().src, item().alt)}
            aria-label={t('block.image.download')}
            title={t('block.image.download')}
            onClick={(e) => {
              // the phone app's WebView would open the file in place of the app: saveFile hands it to the platform
              e.preventDefault();
              saveFile(item().src, fileName(item().src, item().alt));
            }}
          >
            <Icon name="download" />
          </a>
          <a data-kit="viewer-btn" data-part="block.viewer.open" href={item().src} target="_blank" rel="noopener" aria-label={t('block.viewer.original')} title={t('block.viewer.original')}>
            <Icon name="external" />
          </a>
          <button type="button" data-kit="viewer-btn" data-part="block.viewer.close" aria-label={t('block.viewer.close')} title={t('block.viewer.close')} onClick={() => props.onClose(at())}>
            <Icon name="x" />
          </button>
        </div>
      </div>
    </Portal>
  );
}
