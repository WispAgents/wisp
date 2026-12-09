// Lazy shortcuts and command palette items for manual task ordering in Needs you, Working,
// Scheduled and For later (Done and Archived ignore it). Loaded after the first screen (ADR-0185).
import './i18n/lazy.ts';
import type { PluginClient } from '@wisp/client';
import type { PaletteContext, PaletteItem, PluginUiLater } from '@wisp/shell/contract';
import { isOrderableSection, orderIdOf } from './model/order-read.ts';
import { moveTaskStep, moveTaskToTop, resetTaskOrder } from './order-actions.ts';
import type { SectionId } from './model/sections.ts';
import { peekModel } from './model-ref.ts';

interface Target {
  readonly section: SectionId;
  readonly id: string;
  readonly idx: number;
  readonly len: number;
  readonly ordered: boolean;
}

function focusedKey(focused: string | undefined, nav: PaletteContext['nav']): string | undefined {
  if (focused) return focused;
  return nav.main.kind === 'task' ? String(nav.main.id) : undefined;
}

/** Find the focused/open task inside one of the four orderable sections, or undefined (e.g. Done/Archived). */
function targetOf(client: PluginClient, focused: string | undefined, nav: PaletteContext['nav']): Target | undefined {
  const key = focusedKey(focused, nav);
  if (!key) return undefined;
  const model = peekModel(client);
  if (!model) return undefined;
  const sec = model.sections();
  const order = model.taskOrder();
  for (const sid of ['needs', 'working', 'scheduled', 'forLater'] as const) {
    if (!isOrderableSection(sid)) continue;
    const entries = sec[sid];
    const idx = entries.findIndex((e) => (e.kind === 'task' && e.key === key) || (e.kind === 'group' && e.runs.some((r) => r.key === key)));
    if (idx < 0) continue;
    const entry = entries[idx];
    if (!entry) continue;
    const id = orderIdOf(entry);
    return { section: sid, id, idx, len: entries.length, ordered: order.includes(id) };
  }
  return undefined;
}

const later: PluginUiLater = {
  palette: [
    {
      id: 'shell-list.order',
      order: 35,
      items: (ctx) => {
        if (ctx.narrowed) return [];
        const hit = targetOf(ctx.client, ctx.focused, ctx.nav);
        if (!hit) return [];
        const out: PaletteItem[] = [];
        const group = 'shell.palette.group.actions';
        if (hit.idx > 0) {
          out.push({
            id: 'shell-list.move-top',
            group,
            label: 'shell-list.key.top',
            icon: 'to-top',
            kbd: '⇧T',
            keywords: 'first top prioritize reorder order',
            run: () => moveTaskToTop(ctx.client, hit.id),
          });
          out.push({
            id: 'shell-list.move-up',
            group,
            label: 'shell-list.key.up',
            icon: 'arrow-up',
            kbd: '⌥↑',
            keywords: 'up earlier reorder order',
            run: () => moveTaskStep(ctx.client, hit.section, hit.id, -1),
          });
        }
        if (hit.idx < hit.len - 1) {
          out.push({
            id: 'shell-list.move-down',
            group,
            label: 'shell-list.key.down',
            icon: 'arrow-down',
            kbd: '⌥↓',
            keywords: 'down later reorder order',
            run: () => moveTaskStep(ctx.client, hit.section, hit.id, 1),
          });
        }
        if (hit.ordered) {
          out.push({
            id: 'shell-list.reset-order',
            group,
            label: 'shell-list.key.reset',
            icon: 'replay',
            kbd: '⇧U',
            keywords: 'reset auto sort order',
            run: () => resetTaskOrder(ctx.client, hit.id),
          });
        }
        return out;
      },
    },
  ],
  shortcuts: [
    {
      id: 'shell-list.move-top',
      keys: 'shift+t',
      label: 'shell-list.key.top',
      group: 'list',
      run: (ctx) => {
        const hit = targetOf(ctx.client, ctx.focused, ctx.nav);
        if (!hit || hit.idx === 0) return false;
        moveTaskToTop(ctx.client, hit.id);
        return true;
      },
    },
    {
      id: 'shell-list.move-up',
      keys: 'alt+arrowup',
      label: 'shell-list.key.up',
      group: 'list',
      run: (ctx) => {
        const hit = targetOf(ctx.client, ctx.focused, ctx.nav);
        if (!hit || hit.idx === 0) return false;
        moveTaskStep(ctx.client, hit.section, hit.id, -1);
        return true;
      },
    },
    {
      id: 'shell-list.move-down',
      keys: 'alt+arrowdown',
      label: 'shell-list.key.down',
      group: 'list',
      run: (ctx) => {
        const hit = targetOf(ctx.client, ctx.focused, ctx.nav);
        if (!hit || hit.idx >= hit.len - 1) return false;
        moveTaskStep(ctx.client, hit.section, hit.id, 1);
        return true;
      },
    },
    {
      id: 'shell-list.reset-order',
      keys: 'shift+u',
      label: 'shell-list.key.reset',
      group: 'list',
      run: (ctx) => {
        const hit = targetOf(ctx.client, ctx.focused, ctx.nav);
        if (!hit || !hit.ordered) return false;
        resetTaskOrder(ctx.client, hit.id);
        return true;
      },
    },
  ],
};

export default later;
