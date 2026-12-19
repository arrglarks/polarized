/** An edit to a sig ID field, as its `beforeinput` event describes it. */
export interface SigIdEdit {
  /** The field's text before the edit. */
  value: string;
  /** The selection before the edit; equal for a caret. */
  start: number;
  end: number;
  /** The input event's `inputType`, such as `insertText` or `deleteContentBackward`. */
  inputType: string;
  /** The text inserted, if any. */
  data: string | null;
}

/** A sig ID field after an edit. */
export interface SigIdField {
  value: string;
  caret: number;
}

const LETTER = /^[a-z]$/i;
const DIGIT = /^[0-9]$/;

/** A sig ID field's text taken apart: always a prefix of `AAA-000`. */
interface Parts {
  letters: string;
  dash: boolean;
  digits: string;
}

function parts(text: string): Parts {
  const letters = text.match(/^[A-Z]*/)![0];
  const dash = text[letters.length] === "-";
  return { letters, dash, digits: text.slice(letters.length + (dash ? 1 : 0)) };
}

const render = ({ letters, dash, digits }: Parts) => letters + (dash ? "-" : "") + digits;

/**
 * Shapes an edit to a sig ID field so the field only ever holds a prefix of
 * `AAA-000` (#312): three letters in upper case, a dash it adds for you,
 * then at most three digits. Gives the field after the edit, or null when
 * the edit is ignored and the field stays as it was. `SigId::parse` (Rust)
 * still decides whether the ID is complete.
 */
export function formatSigId(edit: SigIdEdit): SigIdField | null {
  if (edit.inputType.startsWith("insert")) return insert(edit);
  if (edit.inputType.startsWith("delete")) return remove(edit);
  return null;
}

/** Inserts `data` over the selection, one character at a time. A character
 * that doesn't fit where the caret is is dropped. */
function insert({ value, start, end, data }: SigIdEdit): SigIdField | null {
  const left = parts(value.slice(0, start));
  const right = parts(value.slice(end));
  let accepted = false;
  // A pasted line's later columns, after a space or tab, stay out.
  const [text] = (data ?? "").trim().split(/\s/);
  for (const raw of text) {
    const c = raw.toUpperCase();
    if (LETTER.test(c) && !left.dash && left.letters.length + right.letters.length < 3) {
      left.letters += c;
      if (left.letters.length + right.letters.length === 3 && !right.dash) {
        // Completing the letters adds the dash, and the caret goes past it.
        left.letters += right.letters;
        right.letters = "";
        left.dash = true;
      }
    } else if (
      DIGIT.test(c) &&
      left.letters.length === 3 &&
      left.digits.length + right.digits.length < 3
    ) {
      left.dash = true;
      left.digits += c;
    } else if (c === "-" && left.letters.length === 3 && !left.dash) {
      left.dash = true;
    } else {
      continue;
    }
    accepted = true;
  }
  if (!accepted) return null;
  if (left.dash) right.dash = false;
  const head = render(left);
  const next = head + render(right);
  return isPrefix(next) ? { value: next, caret: head.length } : null;
}

/** Deletes the selection, or with a caret what `inputType` names. A dash
 * left at the end goes too, and the digits go with a letter. */
function remove({ value, start, end, inputType }: SigIdEdit): SigIdField | null {
  if (start === end) [start, end] = deletedAt(value, start, inputType);
  if (start === end) return null;
  return { value: normalize(value.slice(0, start) + value.slice(end)), caret: start };
}

/** What a deletion from a caret at `at` takes. */
function deletedAt(value: string, at: number, inputType: string): [number, number] {
  const forward = inputType.endsWith("Forward");
  if (inputType.includes("Line")) return forward ? [at, value.length] : [0, at];
  if (inputType.includes("Word")) {
    // A word is a part of the ID, with the dash between them.
    let i = at;
    if (forward) {
      if (value[i] === "-") i++;
      while (i < value.length && value[i] !== "-") i++;
      return [at, i];
    }
    if (value[i - 1] === "-") i--;
    while (i > 0 && value[i - 1] !== "-") i--;
    return [i, at];
  }
  if (!inputType.startsWith("deleteContent")) return [at, at];
  // The dash alone would come back: take the character beyond it too.
  if (forward) return [at, Math.min(value.length, at + (value[at] === "-" ? 2 : 1))];
  return [Math.max(0, at - (value[at - 1] === "-" ? 2 : 1)), at];
}

/** What is left of `text` as a prefix of `AAA-000`: the letters, then the
 * digits only after three of them, with a dash only before a digit. */
function normalize(text: string): string {
  const [, letters, digits] = text.replaceAll("-", "").match(/^([A-Z]{0,3})([0-9]{0,3})/)!;
  return letters.length === 3 && digits ? `${letters}-${digits}` : letters;
}

/** Whether `text` is a prefix of `AAA-000`, with letters in upper case. */
function isPrefix(text: string): boolean {
  return /^([A-Z]{0,2}|[A-Z]{3}(-[0-9]{0,3})?)$/.test(text);
}

/** What a sig ID field keeps of `text` when it arrives some other way than
 * an edit `formatSigId` shapes, such as composed text: its longest start
 * that is a prefix of `AAA-000`. It adds no dash, so it never undoes a
 * deletion's. */
export function sigIdPrefix(text: string): string {
  let prefix = text.toUpperCase();
  while (!isPrefix(prefix)) prefix = prefix.slice(0, -1);
  return prefix;
}
