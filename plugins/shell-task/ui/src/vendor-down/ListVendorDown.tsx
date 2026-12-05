// The vendor-down card at the top of the Tasks list, on a phone only (ADR-0168, mock B's phone).
import type { JSX } from 'solid-js';
import type { ExtensionProps } from '@wisp/shell/contract';
import VendorDown from './VendorDown.tsx';

export default function ListVendorDown(props: ExtensionProps): JSX.Element {
  return <VendorDown {...props} where="list" />;
}
