// The Crew section at the top of the Tasks list in a narrow browser (v1 #secCrew): with no rail, the crew is reached
// here. A folding Crew heading with Org and +, a row per member opening their thread, a dashed row to add the first
// one, and under a member its jobs for other tasks (CrewSection.tsx). The phone apps draw no slot for it: their crew's
// jobs stay in the list's sections with the member's face, as on the desktop (Crew is their own tab).
import { lazy, type JSX } from 'solid-js';
import type { ExtensionProps } from '@wisp/shell/contract';

// its own chunk with the kit's Org pieces and their stylesheets
const CrewSection = lazy(() => import('./CrewSection.tsx'));

export default function CrewListTop(props: ExtensionProps): JSX.Element {
  return <CrewSection {...props} />;
}
