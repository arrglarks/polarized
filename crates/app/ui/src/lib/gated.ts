/**
 * Gated maps in the create and join dialogs: the policy picker's list and
 * the wording of a gated invite's preview. Rust decides what passes and
 * resolves every name (ADR 0008); this only keeps the picker's list and
 * words what Rust says.
 */
import type {
  CharacterCheck,
  EntityName,
  PolicyEntity,
  PolicyIds,
  PolicyKind,
  PolicyName,
} from "./bindings";
import { mapNameProblem } from "./mapName";

/** The most corps and alliances a policy holds (`AccessPolicy::MAX_IDS`). */
export const POLICY_MAX = 16;

/** Shown wherever a gated map is created or joined (ADR 0014). */
export const ANONYMITY_WARNING =
  "Every character you switch on for a gated map is shown to all its members and checked against these corps and alliances.";

export function kindLabel(kind: PolicyKind): string {
  return kind === "Corporation" ? "Corp" : "Alliance";
}

function same(a: PolicyEntity, b: PolicyEntity): boolean {
  return a.id === b.id && a.kind === b.kind;
}

/** `policy` with each of `added` that isn't listed yet, up to 16. */
export function addToPolicy(
  policy: PolicyEntity[],
  added: PolicyEntity[],
): PolicyEntity[] {
  const next = [...policy];
  for (const e of added) {
    if (next.length >= POLICY_MAX) break;
    if (!next.some((p) => same(p, e))) next.push(e);
  }
  return next;
}

/**
 * What a name lookup's `found` matches do to `policy`. EVE matches a name in
 * any case, and tickers too, so one name can find a corp and an alliance:
 * one match is added at once, and several are offered as `choices` (those
 * not listed yet) for the user to pick.
 */
export function lookedUp(
  policy: PolicyEntity[],
  found: PolicyEntity[],
): { policy: PolicyEntity[]; choices: PolicyEntity[] } {
  if (found.length === 1) return { policy: addToPolicy(policy, found), choices: [] };
  return { policy, choices: found.filter((f) => !policy.some((p) => same(p, f))) };
}

/** One of several matches, as the picker offers it: "corp Hard Knocks Inc.". */
export function choiceText(e: PolicyEntity): string {
  return `${kindLabel(e.kind).toLowerCase()} ${e.name}`;
}

/** The policy as `create_gated_map` takes it. */
export function policyIds(policy: PolicyEntity[]): PolicyIds {
  return {
    corp_ids: policy.filter((e) => e.kind === "Corporation").map((e) => e.id),
    alliance_ids: policy.filter((e) => e.kind === "Alliance").map((e) => e.id),
  };
}

/** Whether the create dialog can submit. Rust checks again. */
export function canCreate(
  name: string,
  gated: boolean,
  policy: PolicyEntity[],
): boolean {
  if (mapNameProblem(name) !== null) return false;
  return !gated || (policy.length > 0 && policy.length <= POLICY_MAX);
}

export function policyCountText(count: number): string {
  return `${count} of ${POLICY_MAX}. A character passes if its corp, or its corp's alliance, is listed.`;
}

/** The suggestions still worth offering. */
export function suggestionsToShow(
  suggestions: PolicyEntity[],
  policy: PolicyEntity[],
): PolicyEntity[] {
  if (policy.length >= POLICY_MAX) return [];
  return suggestions.filter((s) => !policy.some((p) => same(p, s)));
}

function nameOrId(e: { id: number; name: string | null }): string {
  return e.name ?? `#${e.id}`;
}

/** A policy entry's name, or its raw ID when ESI couldn't say. */
export function policyNameText(entry: PolicyName): string {
  return nameOrId(entry);
}

/** One of your characters against a gated invite's policy. */
export function checkText(check: CharacterCheck): { mark: string; text: string } {
  const parts = [check.corporation, check.alliance]
    .filter((e): e is EntityName => e !== null)
    .map(nameOrId);
  if (check.verdict === "NotAllowed") parts.push("not allowed");
  if (check.verdict === "Unverifiable") parts.push("can't check now");
  return {
    mark: check.verdict === "Passes" ? "✓" : "✗",
    text: parts.join(" · "),
  };
}
