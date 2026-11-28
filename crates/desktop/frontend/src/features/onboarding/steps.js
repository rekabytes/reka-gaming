// Onboarding step definitions and validation.
// Validation returns an AppError from lib/errors.js so the screen renders it with
// the same ErrorNote every other feature uses.

import { Code, appError } from "../../lib/errors.js";

export const steps = [
  { key: "deps", label: "Dependencies" },
  { key: "folder", label: "Library folder" },
  { key: "review", label: "Review" },
];

/** What the user chose on the dependencies step. */
export const depChoice = {
  agree: "agree",
  skip: "skip",
};

/**
 * Validate one step. Returns an AppError, or null when the step is satisfied.
 * @param {number} index
 * @param {{deps: string, folder: string}} state
 */
export function validateStep(index, { deps, folder }) {
  if (index === 0) {
    if (deps !== depChoice.agree && deps !== depChoice.skip) {
      return appError(
        Code.invalidInput,
        "Choose whether to install the required dependencies.",
        "",
        "Pick Install or Skip to continue.",
      );
    }
    return null;
  }

  if (index === 1) {
    const value = folder.trim();
    if (!value) {
      return appError(
        Code.invalidInput,
        "Pick a folder for your library.",
        "",
        "Choose one from the list, or browse for a folder.",
      );
    }
    return null;
  }

  return null;
}

/** Human summary of the dependency decision, for the review step. */
export function describeDeps(deps) {
  if (deps === depChoice.agree) return "Install what is missing";
  if (deps === depChoice.skip) return "Skipped for now";
  return "Not chosen";
}
