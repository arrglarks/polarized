import type { CharacterStatus } from "./bindings";

/** Whether the status is trouble the user should see without looking. */
export function needsAttention(status: CharacterStatus): boolean {
  return status.kind === "TokenExpired" || status.kind === "EsiError";
}

/** How long until `at`, roughly, for "retrying in …". */
function inWords(at: number, now: number): string {
  const seconds = Math.max(0, Math.round((at - now) / 1000));
  if (seconds < 60) return seconds <= 1 ? "a moment" : `${seconds} s`;
  const minutes = Math.round(seconds / 60);
  return minutes === 1 ? "1 min" : `${minutes} min`;
}

/** A short description of a character's status, at time `now` (UTC ms). */
export function statusText(status: CharacterStatus, now: number): string {
  switch (status.kind) {
    case "Ok":
      return "Logged in";
    case "TokenExpired":
      return "Login expired: log in again";
    case "EsiError":
      return status.retry_at > now
        ? `EVE servers unreachable, retrying in ${inWords(status.retry_at, now)}`
        : "EVE servers unreachable, retrying";
    case "Offline":
      return "Offline";
  }
}
