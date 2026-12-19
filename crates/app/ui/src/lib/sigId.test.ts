import { expect, test } from "vitest";
import { formatSigId, sigIdPrefix } from "./sigId";

/** Types `data` into `value`, whose caret or selection is marked by `|`
 * (one `|` for a caret, two around a selection). Gives the field after,
 * with its caret marked, or null when the field doesn't change. */
function type(marked: string, data: string, inputType = "insertText"): string | null {
  const start = marked.indexOf("|");
  const end = marked.lastIndexOf("|") - (marked.lastIndexOf("|") > start ? 1 : 0);
  const value = marked.replaceAll("|", "");
  const out = formatSigId({ value, start, end, inputType, data });
  return out && out.value.slice(0, out.caret) + "|" + out.value.slice(out.caret);
}

/** Types each character of `text` in turn into an empty field. */
function typeAll(text: string): string {
  let field = "|";
  for (const c of text) field = type(field, c) ?? field;
  return field;
}

test("letters show in upper case", () => {
  expect(type("|", "a")).toBe("A|");
  expect(typeAll("ab")).toBe("AB|");
});

test("completing the third letter adds the dash, with the caret after it", () => {
  expect(typeAll("abc")).toBe("ABC-|");
  expect(type("AB|", "c")).toBe("ABC-|");
});

test("typing the dash after the auto dash makes no second dash", () => {
  expect(type("ABC-|", "-")).toBeNull();
  expect(typeAll("abc-")).toBe("ABC-|");
  expect(typeAll("abc-123")).toBe("ABC-123|");
});

test("a dash typed after three letters that lost theirs goes in", () => {
  expect(type("ABC|", "-")).toBe("ABC-|");
  expect(type("ABC|-12", "-")).toBe("ABC-|12");
});

test("a digit straight after the letters gets the dash before it", () => {
  expect(type("ABC|", "1")).toBe("ABC-1|");
  expect(typeAll("abc123")).toBe("ABC-123|");
});

test("only letters go in the first part", () => {
  expect(type("|", "1")).toBeNull();
  expect(type("A|", "-")).toBeNull();
  expect(type("AB|", " ")).toBeNull();
  expect(type("A|", "é")).toBeNull();
  expect(typeAll("a1b2c")).toBe("ABC-|");
});

test("only digits go after the dash, at most three", () => {
  expect(type("ABC-|", "d")).toBeNull();
  expect(type("ABC-1|", "-")).toBeNull();
  expect(type("ABC-12|", "x")).toBeNull();
  expect(type("ABC-123|", "4")).toBeNull();
});

test("a complete ID takes nothing more, anywhere", () => {
  expect(type("ABC-123|", "d")).toBeNull();
  expect(type("|ABC-123", "x")).toBeNull();
  expect(type("AB|C-123", "x")).toBeNull();
  expect(type("ABC-1|23", "9")).toBeNull();
});

test("an insertion that would push a character out of its part is ignored", () => {
  expect(type("|A", "x")).toBe("X|A");
  expect(type("|AB", "x")).toBe("XAB-|");
  expect(type("|ABC", "x")).toBeNull();
  expect(type("ABC-|12", "9")).toBe("ABC-9|12");
  expect(type("ABC|-12", "9")).toBe("ABC-9|12");
  expect(type("A|C", "b")).toBe("ABC-|");
});

test("typing over a selection replaces it", () => {
  expect(type("A|B|C-123", "x")).toBe("AX|C-123");
  expect(type("ABC-1|2|3", "9")).toBe("ABC-19|3");
  expect(type("AB|C|-123", "d")).toBe("ABD|-123");
  expect(type("|ABC-123|", "x")).toBe("X|");
});

test("typing over a selection with a character that doesn't fit changes nothing", () => {
  expect(type("A|B|C-123", "1")).toBeNull();
  expect(type("ABC-1|2|3", "x")).toBeNull();
});

test("a paste goes through the same rules", () => {
  const paste = (marked: string, text: string) => type(marked, text, "insertFromPaste");
  expect(paste("|", "abc-123 Cosmic Signature")).toBe("ABC-123|");
  expect(paste("|", "abc123")).toBe("ABC-123|");
  expect(paste("|", "ABC-123\tCosmic Signature\tWormhole\tUnstable Wormhole\t100,0%\t4,20 AU")).toBe(
    "ABC-123|",
  );
  expect(paste("|", "  xyz-9 ")).toBe("XYZ-9|");
  expect(paste("AB|", "c12")).toBe("ABC-12|");
  expect(paste("|", "  ")).toBeNull();
});

/** Deletes with `inputType` from the marked field, as `type` does. */
const del = (marked: string, inputType = "deleteContentBackward") => type(marked, "", inputType);

test("Backspace takes the dash with the last digit, then a letter", () => {
  expect(del("ABC-1|")).toBe("ABC|");
  expect(del("ABC|")).toBe("AB|");
  expect(del("ABC-|")).toBe("AB|");
  expect(del("ABC-12|")).toBe("ABC-1|");
});

test("Backspace or Delete over the dash takes the character beyond it", () => {
  expect(del("ABC-|123")).toBe("AB|");
  expect(del("ABC|-123", "deleteContentForward")).toBe("ABC|-23");
  expect(del("ABC|-", "deleteContentForward")).toBe("ABC|");
});

test("Delete takes the character after the caret", () => {
  expect(del("AB|C-1", "deleteContentForward")).toBe("AB|");
  expect(del("ABC-|12", "deleteContentForward")).toBe("ABC-|2");
  expect(del("ABC-1|", "deleteContentForward")).toBeNull();
  expect(del("|AB")).toBeNull();
});

test("deleting a letter takes the digits, which need three letters", () => {
  expect(del("AB|C-123")).toBe("A|C");
  expect(del("A|BC")).toBe("|BC");
});

test("deleting a selection leaves the caret where it was", () => {
  expect(del("A|BC-12|", "deleteByCut")).toBe("A|");
  expect(del("ABC-|12|", "deleteByCut")).toBe("ABC|");
  expect(del("ABC-1|23|", "deleteContentForward")).toBe("ABC-1|");
  expect(del("ABC|-1|23")).toBe("ABC|-23");
  expect(del("AB|C-1|", "deleteByCut")).toBe("AB|");
  expect(del("ABC|", "deleteByCut")).toBeNull();
});

test("deleting a word or line takes a part or everything", () => {
  expect(del("ABC-12|", "deleteWordBackward")).toBe("ABC|");
  expect(del("ABC-|12", "deleteWordBackward")).toBe("|");
  expect(del("A|BC-12", "deleteWordForward")).toBe("A|");
  expect(del("ABC-1|2", "deleteSoftLineBackward")).toBe("|");
  expect(del("AB|C-12", "deleteSoftLineForward")).toBe("AB|");
});

test("an edit that isn't typing or deleting changes nothing", () => {
  expect(type("AB|", "", "historyUndo")).toBeNull();
});

test("text from elsewhere keeps only its valid start, and gains no dash", () => {
  expect(sigIdPrefix("ABC-123")).toBe("ABC-123");
  expect(sigIdPrefix("abc-1234")).toBe("ABC-123");
  expect(sigIdPrefix("ABC")).toBe("ABC");
  expect(sigIdPrefix("ABC-")).toBe("ABC-");
  expect(sigIdPrefix("abc1")).toBe("ABC");
  expect(sigIdPrefix("ab1")).toBe("AB");
  expect(sigIdPrefix("1")).toBe("");
});

test("a paste stops at its first space or tab, so later columns stay out", () => {
  const paste = (marked: string, text: string) => type(marked, text, "insertFromPaste");
  expect(paste("|", "abc-1\tCosmic Signature\t\t\t100,0%\t4,20 AU")).toBe("ABC-1|");
  expect(paste("|", "ab c")).toBe("AB|");
});
