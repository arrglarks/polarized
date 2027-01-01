/**
 * An at-once control's change (ADR 0016 rule 9, spec #316 §1.11): a select
 * or toggle writes as soon as you change it. When Rust refuses the change,
 * the user is told why and the control goes back to the last pushed value,
 * so it never keeps showing a choice Rust refused. A refusal brings no push
 * to put it back, which is why the control is set here.
 */
export async function changeAtOnce(
  /** The control, as its DOM element: a `<select>` here. */
  control: { value: string },
  /** The control's latest pushed value, read once the write is refused. */
  pushed: () => string,
  write: () => Promise<unknown>,
  /** Shows the refusal: in the notices, unless ADR 0016 has an exception. */
  onError: (e: unknown) => void,
): Promise<boolean> {
  return writeAtOnce(write, onError, () => (control.value = pushed()));
}

/** `changeAtOnce` for a checkbox: a refused switch goes back to the
 * latest pushed state. */
export function switchAtOnce(
  control: { checked: boolean },
  pushed: () => boolean,
  write: () => Promise<unknown>,
  onError: (e: unknown) => void,
): Promise<boolean> {
  return writeAtOnce(write, onError, () => (control.checked = pushed()));
}

/** `switchAtOnce` for a switch that can ask the user something first:
 * `write` says whether it is on now, which it isn't if they cancelled. */
export function switchAsAnswered(
  control: { checked: boolean },
  pushed: () => boolean,
  write: () => Promise<boolean>,
  onError: (e: unknown) => void,
): Promise<boolean> {
  return switchAtOnce(control, pushed, async () => (control.checked = await write()), onError);
}

async function writeAtOnce(
  write: () => Promise<unknown>,
  onError: (e: unknown) => void,
  goBack: () => void,
): Promise<boolean> {
  try {
    await write();
    return true;
  } catch (e) {
    goBack();
    onError(e);
    return false;
  }
}
