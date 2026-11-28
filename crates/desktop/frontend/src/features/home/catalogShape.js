// The catalog commands return { total, cards, updated }. Reading `.games` off
// that payload gives undefined, which used to blank the whole homepage while the
// header still showed a correct count. Normalise once, here, so no screen has to
// remember the wire field name.

import { Code, appError } from "../../lib/errors.js";

/**
 * Turn a catalog payload into a plain array of cards.
 * Throws a readable AppError when the shape is wrong, instead of returning
 * undefined and letting a caller crash somewhere unrelated.
 *
 * @param {unknown} payload
 * @param {string} where Command name, for the log.
 * @returns {Array<object>}
 */
export function cardsOf(payload, where = "catalog") {
  if (!payload || typeof payload !== "object") {
    throw appError(
      Code.badResponse,
      "The catalog returned no data.",
      `${where}: payload was ${payload === null ? "null" : typeof payload}`,
    );
  }
  const cards = /** @type {{cards?: unknown}} */ (payload).cards;
  if (!Array.isArray(cards)) {
    throw appError(
      Code.badResponse,
      "The catalog returned an unexpected shape.",
      `${where}: expected a cards array, got ${typeof cards}`,
    );
  }
  return cards;
}
