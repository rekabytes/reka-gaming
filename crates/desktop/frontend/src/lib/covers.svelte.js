// One Steam asset, read reactively from the queue in covers.js.
//
//   const cover = useCover(() => ({ appId: game.steamAppId, kind: "header", title: game.title }));
//   {#if cover.src}<img src={cover.src} alt="" />{/if}
//
// `src` is the data URL once the queue answers, and null before that and after a
// miss: Steam has no logo for plenty of games, and a settled null is the answer.
// `settled` turns true once the queue has answered, or at once when there was
// nothing to ask, so a game with neither id nor title falls back to its initials
// instead of holding a skeleton open forever.
//
// A component needing two assets, the wide hero and its transparent logo, calls
// this twice. The getters share one subscription each and unsubscribe when the
// effect re-runs, so a card whose game changes never reads the old game's answer.

import { requestCover, coverFor, hasCover, onCovers, shouldAsk } from "./covers.js";

/**
 * @param {() => { appId?: number|null, kind?: string, title?: string|null }} get
 *   Read inside an effect, so whatever it touches is tracked.
 */
export function useCover(get) {
  let src = $state(null);
  let settled = $state(false);

  $effect(() => {
    const { appId, kind = "header", title = "" } = get() ?? {};
    const name = typeof title === "string" ? title.trim() : "";
    // Drop the previous answer before asking. A hero carousel that steps to a
    // new game must not keep showing the old game's art under the new title.
    src = null;
    settled = false;

    if (!shouldAsk(appId, kind, name)) {
      settled = true;
      return;
    }

    requestCover(appId, kind, name);
    const read = () => {
      // hasCover means the queue answered, not that a picture exists.
      if (!hasCover(appId, kind, name)) return;
      src = coverFor(appId, kind, name) ?? null;
      settled = true;
    };
    read();
    return onCovers(read);
  });

  return {
    get src() {
      return src;
    },
    get settled() {
      return settled;
    },
  };
}
