// A small path router: the console has five pages, so no router library.

export const route = $state({ path: location.pathname, search: location.search });

window.addEventListener("popstate", () => {
  route.path = location.pathname;
  route.search = location.search;
});

export function go(path) {
  if (path === location.pathname + location.search) return;
  history.pushState(null, "", path);
  const url = new URL(path, location.origin);
  route.path = url.pathname;
  route.search = url.search;
}

/** Turn an <a> click into in-page navigation. */
export function link(event) {
  const a = event.currentTarget;
  if (event.metaKey || event.ctrlKey || event.shiftKey || event.button !== 0) return;
  event.preventDefault();
  go(a.getAttribute("href"));
}
