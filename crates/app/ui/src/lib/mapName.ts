/** The longest map name, in UTF-8 bytes (`MapName::MAX_BYTES` in Rust). */
export const MAP_NAME_MAX_BYTES = 64;

/**
 * Why `name` can't be a map name, or `null` if it can. Rust checks again; this
 * is so the dialog can say so before submitting.
 */
export function mapNameProblem(name: string): string | null {
  if (name.length === 0) return "The name can't be empty.";
  const bytes = new TextEncoder().encode(name).length;
  if (bytes > MAP_NAME_MAX_BYTES) {
    return `The name is ${bytes} bytes; at most ${MAP_NAME_MAX_BYTES} are allowed.`;
  }
  return null;
}
