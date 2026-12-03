// Computers' Rename (a row's menu): the name this phone shows for a saved computer. Its wisp and its tasks keep theirs.
import { createSignal, type JSX } from 'solid-js';
import { Button, Dialog, Field, Input } from '@wisp/ui';

type T = (k: string, vars?: Record<string, string>) => string;

/** Rename a computer on this phone: the name shown here (its tasks and its wisp keep theirs). */
export function RenameDialog(props: { readonly open: boolean; readonly onOpenChange: (o: boolean) => void; readonly name: string; readonly t: T; readonly onSave: (name: string) => void }): JSX.Element {
  const [name, setName] = createSignal(props.name);
  const save = (): void => {
    const n = name().trim();
    props.onOpenChange(false);
    if (n && n !== props.name) props.onSave(n);
  };
  return (
    <Dialog
      size="sm"
      part="phone.computer.rename-dialog"
      title={props.t('phone.computer.rename')}
      open={props.open}
      onOpenChange={(o) => {
        if (o) setName(props.name);
        props.onOpenChange(o);
      }}
      footer={
        <>
          <Button variant="secondary" onClick={() => props.onOpenChange(false)}>
            {props.t('phone.cancel')}
          </Button>
          <Button variant="primary" part="phone.computer.rename-save" disabled={!name().trim()} onClick={save}>
            {props.t('phone.computer.renameSave')}
          </Button>
        </>
      }
    >
      <Field label={props.t('phone.add.name')}>
        <Input value={name()} onInput={setName} onKeyDown={(e) => e.key === 'Enter' && save()} part="phone.computer.rename-input" />
      </Field>
    </Dialog>
  );
}
