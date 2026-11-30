// Adds ?v=<content hash> to each /assets/ link in index.html.
//
// The asset names never change (main.js, main.css, app.css), and Cloudflare
// tells browsers to keep them for 4 hours whatever reka-admin sends. Without a
// new URL, a browser keeps running the old bundle after a release: in 0.1.10
// that meant the Sellers page still opened the seller home, with no Add form.
// index.html itself is served no-store, so the new links reach the browser.

import { createHash } from "node:crypto";

/** The first 12 hex characters of the SHA-256 of `bytes`. */
export function contentHash(bytes) {
  return createHash("sha256").update(bytes).digest("hex").slice(0, 12);
}

/**
 * Rewrite `/assets/<name>` links in `html` to `/assets/<name>?v=<hash>`.
 * `hashes` maps a file name to its hash. A link to a file not in the map
 * is left alone.
 */
export function stampAssets(html, hashes) {
  return html.replace(/(["'])\/assets\/([\w.-]+)\1/g, (whole, quote, name) =>
    name in hashes ? `${quote}/assets/${name}?v=${hashes[name]}${quote}` : whole,
  );
}
