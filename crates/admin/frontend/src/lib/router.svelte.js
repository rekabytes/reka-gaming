// A small path router: the console has five pages, so no router library.

export const route = $state({ path: location.pathname, search: location.search });

function sync() {
  route.path = location.pathname;
  route.search = location.search;
}

window.addEventListener("popstate", sync);

/**
 * Show `path`. `replace` swaps the current history entry instead of adding
 * one, which the login page uses so the keyed URL leaves the history.
 * The route state is always updated, even when the address already matches.
 */
export function go(path, { replace = false } = {}) {
  const url = new URL(path, location.origin);
  if (url.pathname + url.search !== location.pathname + location.search) {
    if (replace) history.replaceState(null, "", url.pathname + url.search);
    else history.pushState(null, "", url.pathname + url.search);
  }
  sync();
}

/** Turn an <a> click into in-page navigation. */
export function link(event) {
  const a = event.currentTarget;
  if (event.metaKey || event.ctrlKey || event.shiftKey || event.button !== 0) return;
  event.preventDefault();
  go(a.getAttribute("href"));
}
