// A project's two letters for its badge on a task row (ProjectBadge.tsx), pure.

/** Two letters for a name: the first and last word's initials when it has several (billing-api → BA), else its first
 *  two letters (wisp → WI). Letters and digits only; '' for a name without any. */
export function badgeLetters(name: string): string {
  const words = name.split(/[^\p{L}\p{N}]+/u).filter(Boolean);
  if (words.length === 0) return '';
  const first = words[0] as string;
  const last = words[words.length - 1] as string;
  const two = words.length > 1 ? ([...first][0] ?? '') + ([...last][0] ?? '') : [...first].slice(0, 2).join('');
  return two.toUpperCase();
}
