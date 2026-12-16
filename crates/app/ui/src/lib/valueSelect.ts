/**
 * A class or size select on the unknown system or connection panel (#258,
 * #259). Rust resolves the value and where it comes from (ADR 0008); this
 * only picks how the select shows it.
 */

/**
 * A select's `value`, and the label of its default ("") option. An
 * inferred value is that default option, in italic, so choosing any value
 * overrides it; otherwise the default is "not known", which clears a value
 * set by hand.
 */
export function valueSelect(
  value: string | null,
  inferred: boolean,
): { value: string; defaultLabel: string; inferredDefault: boolean } {
  return inferred && value !== null
    ? { value: "", defaultLabel: value, inferredDefault: true }
    : { value: value ?? "", defaultLabel: "not known", inferredDefault: false };
}
