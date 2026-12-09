// TaskHead's line to the plugins' buttons in it (HeadButton): one says while it's pressed (what it opens is open), so a
// folded head drops its panel toggle, which would close the same thing (Design mode's chat beside its stage).
import { createContext } from 'solid-js';

/** pressed: count one more until the returned release; absent outside a task's head */
export const HeadPressed = createContext<() => () => void>();
