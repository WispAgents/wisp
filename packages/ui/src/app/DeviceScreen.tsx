// A device's live screen in the Design stage (ADR-0188): its MJPEG stream as an image (iOS) or a canvas its owner
// paints decoded video on (Android), turned to how the device is held
// and shrunk to fit, taking touches (press, drag, release), the wheel, keys and pasted text. With Pin or Area picked
// it makes a mark instead of touching: a point, or a box dragged out. Every place it reports is a fraction (0..1) of
// the screen as the user sees it; the host maps it onto the device.
import { createSignal, For, onCleanup, onMount, Show, type JSX } from "solid-js";
import type { KitProps, PartName } from "../core/props.ts";
import { fitScale } from "./DesignStage.tsx";
import { pressTimers } from "../gestures/press-scope.ts";

export type DevicePhase = "begin" | "move" | "end";

export interface DeviceMark {
  readonly kind: "pin" | "area";
  /** fractions of the screen as seen; a pin's w and h are 0 */
  readonly x: number;
  readonly y: number;
  readonly w: number;
  readonly h: number;
}

/** A note made on the screen, drawn where it was made, as a page's are: its box (an element or an area) and its number. */
export interface DeviceShownMark {
  readonly n: number;
  /** draft (red), sent (the accent), done (green, a check for its number) */
  readonly state: "draft" | "sent" | "done";
  /** an element's or area's box is drawn (solid for an element, dashed for an area); a shot has only its number */
  readonly box: "element" | "area" | undefined;
  /** fractions of the screen as seen */
  readonly x: number;
  readonly y: number;
  readonly w: number;
  readonly h: number;
}

export interface DeviceScreenProps extends KitProps {
  /** the screen's stream (`multipart/x-mixed-replace` JPEG frames); unused for `canvas` */
  readonly src: string;
  /** `image` (the default) shows `src`; `canvas` hands its canvas to `onCanvas` to paint on */
  readonly surface?: "image" | "canvas" | undefined;
  readonly onCanvas?: (el: HTMLCanvasElement) => void;
  /** the frame's size in pixels, upright (portrait), once known; 0 until then */
  readonly width: number;
  readonly height: number;
  /** how far the frame turns to show the device as it's held: 0, 90, -90 or 180 (degrees clockwise) */
  readonly turn: number;
  /** Pin or Area picked: a mark instead of a touch */
  readonly tool?: "pin" | "area" | undefined;
  /** the screen's name for screen readers (`iPhone 17 screen`) */
  readonly label: string;
  readonly onTouch: (phase: DevicePhase, x: number, y: number) => void;
  readonly onScroll: (dx: number, dy: number, x: number, y: number) => void;
  /** a named key (`Enter`, `Backspace`, `ArrowUp`, …) */
  readonly onKey: (key: string) => void;
  /** typed or pasted characters */
  readonly onText: (text: string) => void;
  readonly onMark: (m: DeviceMark) => void;
  /** the image, for a screenshot of what's on screen */
  readonly onImage?: (el: HTMLImageElement) => void;
  /** the frame's real size, once the first frame is in (when `width` wasn't known) */
  readonly onSize?: (w: number, h: number) => void;
  /** the stream failed and its retries ran out */
  readonly onError?: () => void;
  /** the notes made on this screen, drawn over it; touches go through them */
  readonly marks?: readonly DeviceShownMark[] | undefined;
}

/** Tries of a stream that fails to open (a helper slow to start on a busy machine), a moment apart, growing. */
const RETRIES = 6;

const NAMED: ReadonlySet<string> = new Set([
  "Enter",
  "Escape",
  "Backspace",
  "Tab",
  "Delete",
  "ArrowRight",
  "ArrowLeft",
  "ArrowDown",
  "ArrowUp",
  "Home",
  "End",
  "PageUp",
  "PageDown",
]);
const clamp = (v: number): number => Math.min(1, Math.max(0, v));
/** Moves closer than this (ms) are merged: a drag sends ~60 a second at most. */
const MOVE_MS = 16;

/** The size a frame `w`×`h` shows at once turned by `turn`. */
export function seenSize(
  w: number,
  h: number,
  turn: number,
): { w: number; h: number } {
  return Math.abs(turn) === 90 ? { w: h, h: w } : { w, h };
}

export function DeviceScreen(props: DeviceScreenProps): JSX.Element {
  const part = (): PartName => props.part ?? "design.device";
  const [box, setBox] = createSignal({ w: 0, h: 0 });
  const [natural, setNatural] = createSignal({ w: 0, h: 0 });
  // the stream again after a failure: the same address with a try count, so the browser asks anew
  const [attempt, setAttempt] = createSignal(0);
  // the stream's retries, cleared when the screen goes
  const timers = pressTimers();
  let retry = (): void => {};
  onCleanup(timers.dispose);
  const src = (): string => {
    const n = attempt();
    return n === 0 ? props.src : `${props.src}${props.src.includes("?") ? "&" : "?"}try=${n}`;
  };
  const [drag, setDrag] = createSignal<
    { x0: number; y0: number; x1: number; y1: number } | undefined
  >();
  let outer: HTMLDivElement | undefined;
  let screen: HTMLDivElement | undefined;
  onMount(() => {
    if (!outer || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(
      ([e]) => e && setBox({ w: e.contentRect.width, h: e.contentRect.height }),
    );
    ro.observe(outer);
    onCleanup(() => ro.disconnect());
  });
  const w = (): number => props.width || natural().w || 390;
  const h = (): number => props.height || natural().h || 844;
  const seen = (): { w: number; h: number } => seenSize(w(), h(), props.turn);
  // the frame is device pixels (3× a point): it's always shrunk, never grown
  const scale = (): number =>
    fitScale(seen().w, seen().h, box().w - 24, box().h - 24);
  const at = (e: {
    clientX: number;
    clientY: number;
  }): { x: number; y: number } => {
    const r = screen?.getBoundingClientRect();
    if (!r || r.width <= 0 || r.height <= 0) return { x: 0.5, y: 0.5 };
    return {
      x: clamp((e.clientX - r.left) / r.width),
      y: clamp((e.clientY - r.top) / r.height),
    };
  };
  let down = false;
  let last = 0;
  let pendingMove: { x: number; y: number } | undefined;
  const onDown = (e: PointerEvent): void => {
    if (e.button !== 0) return;
    e.preventDefault();
    screen?.focus();
    screen?.setPointerCapture(e.pointerId);
    down = true;
    const p = at(e);
    if (props.tool === "area")
      return void setDrag({ x0: p.x, y0: p.y, x1: p.x, y1: p.y });
    if (props.tool === "pin") return;
    last = performance.now();
    props.onTouch("begin", p.x, p.y);
  };
  const onMove = (e: PointerEvent): void => {
    if (!down) return;
    const p = at(e);
    if (props.tool === "area")
      return void setDrag((d) => d && { ...d, x1: p.x, y1: p.y });
    if (props.tool === "pin") return;
    const now = performance.now();
    if (now - last < MOVE_MS) return void (pendingMove = p);
    last = now;
    pendingMove = undefined;
    props.onTouch("move", p.x, p.y);
  };
  const onUp = (e: PointerEvent): void => {
    if (!down) return;
    down = false;
    const p = at(e);
    if (props.tool === "pin")
      return void props.onMark({ kind: "pin", x: p.x, y: p.y, w: 0, h: 0 });
    if (props.tool === "area") {
      const d = drag();
      setDrag(undefined);
      if (!d) return;
      const x = Math.min(d.x0, p.x);
      const y = Math.min(d.y0, p.y);
      const bw = Math.abs(p.x - d.x0);
      const bh = Math.abs(p.y - d.y0);
      // a click with Area: a pin's worth of box around the point
      return void props.onMark(
        bw < 0.01 && bh < 0.01
          ? {
              kind: "area",
              x: clamp(p.x - 0.05),
              y: clamp(p.y - 0.03),
              w: 0.1,
              h: 0.06,
            }
          : { kind: "area", x, y, w: bw, h: bh },
      );
    }
    if (pendingMove) props.onTouch("move", pendingMove.x, pendingMove.y);
    pendingMove = undefined;
    props.onTouch("end", p.x, p.y);
  };
  const onWheel = (e: WheelEvent): void => {
    if (props.tool) return;
    e.preventDefault();
    const r = screen?.getBoundingClientRect();
    if (!r || r.height <= 0) return;
    const p = at(e);
    props.onScroll(e.deltaX / r.width, e.deltaY / r.height, p.x, p.y);
  };
  const onKeyDown = (e: KeyboardEvent): void => {
    if (e.metaKey || e.ctrlKey || e.altKey || e.isComposing) return;
    if (NAMED.has(e.key)) {
      e.preventDefault();
      props.onKey(e.key);
    } else if (e.key.length === 1) {
      e.preventDefault();
      props.onText(e.key);
    }
  };
  const onPaste = (e: ClipboardEvent): void => {
    const text = e.clipboardData?.getData("text/plain") ?? "";
    if (!text) return;
    e.preventDefault();
    props.onText(text);
  };
  const box_ = ():
    | { left: string; top: string; width: string; height: string }
    | undefined => {
    const d = drag();
    if (!d) return undefined;
    const pct = (v: number): string => `${(v * 100).toFixed(2)}%`;
    return {
      left: pct(Math.min(d.x0, d.x1)),
      top: pct(Math.min(d.y0, d.y1)),
      width: pct(Math.abs(d.x1 - d.x0)),
      height: pct(Math.abs(d.y1 - d.y0)),
    };
  };
  return (
    <div data-kit="dv" data-part={part()} ref={(el) => (outer = el)}>
      <div
        data-kit="dv-screen"
        data-tool={props.tool}
        role="application"
        aria-label={props.label}
        tabIndex={0}
        ref={(el) => (screen = el)}
        // seen size × scale; the frame inside keeps its upright size and turns about its middle
        style={{
          "--dv-w": `${Math.round(seen().w * scale())}px`,
          "--dv-h": `${Math.round(seen().h * scale())}px`,
          "--dv-fw": `${Math.round(w() * scale())}px`,
          "--dv-fh": `${Math.round(h() * scale())}px`,
          "--dv-turn": `${props.turn}deg`,
        }}
        onPointerDown={onDown}
        onPointerMove={onMove}
        onPointerUp={onUp}
        onPointerCancel={onUp}
        onWheel={onWheel}
        onKeyDown={onKeyDown}
        onPaste={onPaste}
        onContextMenu={(e) => e.preventDefault()}
      >
        <Show
          when={props.surface !== "canvas"}
          fallback={
            <canvas data-kit="dv-frame" ref={(el) => props.onCanvas?.(el)} />
          }
        >
        <img
          data-kit="dv-frame"
          src={src()}
          alt=""
          draggable={false}
          crossOrigin="anonymous"
          ref={(el) => props.onImage?.(el)}
          onError={() => {
            const n = attempt();
            if (n >= RETRIES) {
              props.onError?.();
              return;
            }
            retry();
            retry = timers.schedule(() => setAttempt(n + 1), 400 * 2 ** n);
          }}
          onLoad={(e) => {
            const i = e.currentTarget;
            if (
              i.naturalWidth > 0 &&
              (i.naturalWidth !== natural().w ||
                i.naturalHeight !== natural().h)
            ) {
              setNatural({ w: i.naturalWidth, h: i.naturalHeight });
              props.onSize?.(i.naturalWidth, i.naturalHeight);
            }
          }}
        />
        </Show>
        <For each={props.marks ?? []}>
          {(m) => {
            const pct = (v: number): string => `${(Math.min(Math.max(v, 0), 1) * 100).toFixed(2)}%`;
            return (
              <>
                <Show when={m.box !== undefined && m.w > 0 && m.h > 0}>
                  <div
                    data-kit="dv-mark"
                    data-kind={m.box}
                    data-state={m.state}
                    style={{ "--dv-l": pct(m.x), "--dv-t": pct(m.y), "--dv-aw": pct(m.w), "--dv-ah": pct(m.h) }}
                  />
                </Show>
                <div data-kit="dv-mark-n" data-state={m.state} style={{ "--dv-l": pct(m.x + m.w), "--dv-t": pct(m.y) }}>
                  {m.state === "done" ? "✓" : String(m.n)}
                </div>
              </>
            );
          }}
        </For>
        <Show when={box_()}>
          {(b) => (
            <div
              data-kit="dv-area"
              style={{
                "--dv-l": b().left,
                "--dv-t": b().top,
                "--dv-aw": b().width,
                "--dv-ah": b().height,
              }}
            />
          )}
        </Show>
      </div>
    </div>
  );
}
