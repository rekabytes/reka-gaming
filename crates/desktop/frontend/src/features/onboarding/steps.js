// Onboarding step definitions and validation.
// Validation returns an AppError from lib/errors.js so the screen renders it with
// the same ErrorNote every other feature uses.

import { Code, appError } from "../../lib/errors.js";
import { covers } from "../../lib/exclusion.js";

const allSteps = [
  { key: "deps", label: "Dependencies" },
  { key: "folder", label: "Library folder" },
  // Windows only: Windows Security can delete game files by mistake.
  { key: "antivirus", label: "Antivirus", windowsOnly: true },
  { key: "review", label: "Review" },
];

/** The steps this platform shows, in order. */
export function stepsFor(os) {
  return allSteps.filter((step) => !step.windowsOnly || os === "windows");
}

/** What the user chose on the dependencies step. */
export const depChoice = {
  agree: "agree",
  skip: "skip",
};

/**
 * Validate one step. Returns an AppError, or null when the step is satisfied.
 * The antivirus step is optional, so it always passes.
 * @param {string} key
 * @param {{deps: string, folder: string}} state
 */
export function validateStep(key, { deps, folder }) {
  if (key === "deps") {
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

  if (key === "folder") {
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

/** Human summary of the antivirus step, for the review step. */
export function describeExclusion(excludedFolder, folder) {
  if (!excludedFolder) return "Not excluded";
  return covers(excludedFolder, folder) ? `Excluded (${excludedFolder})` : "Not excluded";
}
