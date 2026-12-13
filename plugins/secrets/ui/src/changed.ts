// A secret was added from the Add secret dialog (an overlay of its own): Settings → Secrets reads its list again.
import { createSignal } from 'solid-js';

const [added, setAdded] = createSignal(0);
export { added };
export const bump = (): void => void setAdded((n) => n + 1);
