// Lazy loader for untrusted remote plugin UIs (ADR-0048): keeps the 574-line remote iframe bridge + kit.json off the first screen.
import type { PluginUiDef } from '../contract.ts';
import type { RemoteUi } from './index.ts';

export async function loadRemoteUiDefs(list: readonly RemoteUi[]): Promise<PluginUiDef[]> {
  if (list.length === 0) return [];
  const { remoteUiDefs } = await import('./index.ts');
  return remoteUiDefs(list);
}
