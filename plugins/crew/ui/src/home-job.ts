// New task's `@Ada …` (v1 sessions.js POST /sessions, F-comp-16): a prompt that starts with members is a job for
// each of them, not a task of your own. One member: New task's pill shows their own harness, model and thinking level
// (runFor), and what it shows goes with the job (v1 crewRun). Members named further in join each job as delegates (the
// crew host reads them from the words). Pure but for the client it's given.
import { uuidv7, type PluginClient } from '@wisp/client';
import type { LaunchPick, RunFor } from '@wisp/shell';
import { addressedOf } from './answers.ts';
import { assignJob, type JobRun } from './commands.ts';
import { startedTaskKey } from './checkin.ts';
import { crewData, type CrewMember } from './data.ts';

/** The words as a person reads them: `@[Bo](crew:id)` as `@Bo`. */
const plain = (text: string): string => text.replace(/@\[([^\]\n]*)\]\([a-z]+:[^)\s]+\)/g, '@$1');

/** The members the text starts with, as this computer's crew has them (one gone is left out). */
function leading(text: string, client: PluginClient): { readonly members: readonly CrewMember[]; readonly words: string } | undefined {
  const a = addressedOf(text);
  if (!a) return undefined;
  const data = crewData(client);
  const members = a.ids.map((id) => data.byId(id)).filter((m): m is CrewMember => !!m);
  return members.length > 0 ? { members, words: a.question } : undefined;
}

/** One member addressed: their own run for New task's pill (a member with no harness of their own runs as New task does). */
export function runFor(text: string, client: PluginClient): RunFor | undefined {
  const l = leading(text, client);
  const m = l?.members.length === 1 ? l.members[0] : undefined;
  if (!m?.agent) return undefined;
  return { key: m.id, agent: m.agent, ...(m.model && { model: m.model }), ...(m.effort && { effort: m.effort }) };
}

/** The pill's run as a job's: Auto picks its own model, so it goes without one. */
const jobRun = (p: LaunchPick | undefined): JobRun | undefined =>
  p?.agent ? { agent: p.agent, ...(p.agent !== 'auto' && p.model && { model: p.model }), ...(p.agent !== 'auto' && p.effort && { effort: p.effort }) } : undefined;

/**
 * Sends a New task prompt that starts with members as their jobs; false when it doesn't (or it's planned for later,
 * which Start later takes). `@Ada` with nothing after says what's missing and sends nothing.
 */
export function giveJobs(text: string, ctx: { client: PluginClient; launch?: LaunchPick; say?: (text: string) => void }, say: (names: string) => string): boolean {
  if (ctx.launch?.at !== undefined) return false;
  const l = leading(text, ctx.client);
  if (!l) return false;
  if (!l.words) {
    ctx.say?.(say(l.members.map((m) => m.name).join(', ')));
    return true;
  }
  const one = l.members.length === 1 && l.members[0]?.agent ? jobRun(ctx.launch) : undefined;
  const title = plain(l.words).split('\n')[0]?.slice(0, 80) ?? '';
  for (const m of l.members) {
    ctx.client
      .run(assignJob, { key: m.key, crewId: m.id, job: uuidv7(), prompt: l.words, title, ...(one && { run: one }) })
      .then((out) => {
        // one member's job opens, as New task opens the task it starts (v1: the job's page); several stay on Home
        const id = out?.session?.id;
        if (l.members.length !== 1 || !id) return;
        const key = startedTaskKey(m.key, id, crewData(ctx.client).sessionKey, ctx.client.peers?.list()());
        ctx.client.navigate({ t: 'openTask', id: key as never });
      })
      .catch(() => undefined); // refused: the shell's toast says why
  }
  return true;
}
