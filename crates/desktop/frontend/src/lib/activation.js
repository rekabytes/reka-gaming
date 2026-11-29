// Shared: the activation gate. Which step comes before the tabs, the check on
// a typed key, and the wording for an activation. Used by App, Account and the
// activation screen. The server decides if a key is real; this only catches
// what is clearly not a key.

import { Code, appError } from "./errors.js";

/** Which step comes before the tabs, from the `account_gate` reply. */
export function stage(gate) {
  if (!gate) return "checking";
  if (!gate.locked) return "open";
  if (gate.banned) return "banned";
  if (gate.stale) return "offline";
  if (!gate.me) return "sign-in";
  if (gate.blocked) return "blocked";
  return "key";
}

const KEY_CHARS = /^[0-9A-Z]{16}$/;

/**
 * Check a typed key before sending it. Returns an AppError, or null when it
 * looks like a key. Case, spaces, dashes and the REKA prefix do not matter.
 */
export function validateKey(input) {
  let text = String(input ?? "").replace(/[\s-]/g, "").toUpperCase();
  if (!text) {
    return appError(Code.invalidInput, "Type your activation key.", "", "It looks like REKA-XXXX-XXXX-XXXX-XXXX.");
  }
  if (text.length === 20 && text.startsWith("REKA")) text = text.slice(4);
  if (!KEY_CHARS.test(text)) {
    return appError(
      Code.invalidInput,
      "That does not look like an activation key.",
      "",
      "A key has 16 letters and numbers after REKA, such as REKA-7KQ2-M9XD-4HTP-W3NB.",
    );
  }
  return null;
}

/** "until 30 Nov 2027" or "with no end date", for the Account page. */
export function activationText(activation) {
  if (!activation) return "";
  if (!activation.expires_at) return "Activated with no end date";
  const date = new Date(activation.expires_at * 1000).toLocaleDateString(undefined, {
    day: "numeric",
    month: "short",
    year: "numeric",
  });
  return `Activated until ${date}`;
}
