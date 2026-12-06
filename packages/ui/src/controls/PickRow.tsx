// PickRow: one row of a list to pick from (the secret picker's vaults, items and fields): a full-width ghost Button
// whose label starts at the left, pressed while picked, a chevron at the end where picking goes one level deeper.
import type { JSX } from 'solid-js';
import { Button, type ButtonProps } from './Button.tsx';
import '../css/pick-row.css';

export function PickRow(props: Omit<ButtonProps, 'variant' | 'fill' | 'align'>): JSX.Element {
  return <Button {...props} variant="ghost" fill align="start" />;
}
