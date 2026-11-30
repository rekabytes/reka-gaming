// design/tokens.css is the one palette. These tests fail when a consumer stops
// reading from it, which is the failure mode that let three copies drift apart.
import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { render } from "../../scripts/site-tokens.mjs";

const root = join(import.meta.dirname, "..", "..");
const read = (p) => readFile(join(root, p), "utf8");

// Declarations only: name to value, ignoring comments and blank lines.
function declarations(css) {
  const out = {};
  for (const line of stripComments(css).split("\n")) {
    const m = line.match(/^\s*(--[\w-]+)\s*:\s*(.+?)\s*;?\s*$/);
    if (m) out[m[1]] = m[2].trim();
  }
  return out;
}

function stripComments(css) {
  return css.replace(/\/\*[\s\S]*?\*\//g, "");
}

// Everything a var() in this text resolves to, following alias chains.
function resolveAll(map) {
  const walk = (value, depth = 0) => {
    const m = value.match(/^var\((--[\w-]+)\)$/);
    if (!m || depth > 8) return value;
    return walk(map[m[1]] ?? value, depth + 1);
  };
  return Object.fromEntries(Object.entries(map).map(([k, v]) => [k, walk(v)]));
}

const source = declarations(await read("design/tokens.css"));
const resolved = resolveAll(source);

test("the token source has no stray comment marker", async () => {
  const css = await read("design/tokens.css");
  // Line matching above cannot see whether a /* was ever closed, and an
  // unclosed one swallows @theme: every test here still passed while
  // `node build.mjs` failed with "Missing opening {". Balance is the cheap
  // check that catches it.
  assert.equal(
    (css.match(/\/\*/g) || []).length,
    (css.match(/\*\//g) || []).length,
    "design/tokens.css has an unbalanced comment; Tailwind refuses to build it",
  );
});

test("the palette defines the colours AGENTS.md promises", () => {
  // A rename here is a visible change on three surfaces, so pin the values.
  assert.equal(resolved["--color-bg"], "#0b0d12");
  assert.equal(resolved["--color-surface"], "#12151d");
  assert.equal(resolved["--color-accent"], "#5b8cff");
});

test("no frontend declares a colour of its own", async () => {
  const hex = /#[0-9a-fA-F]{3,8}\b/g;
  const rgba = /rgba?\(/g;
  for (const file of [
    "crates/desktop/frontend/src/app.css",
    "crates/admin/frontend/src/app.css",
  ]) {
    const css = await read(file);
    const stripped = css.replace(/\/\*[\s\S]*?\*\//g, "");
    assert.equal(stripped.match(hex), null, `${file} has a hex colour`);
    assert.equal(stripped.match(rgba), null, `${file} has an rgb(a) colour`);
  }
});

test("both frontends import the one source", async () => {
  for (const file of [
    "crates/desktop/frontend/src/app.css",
    "crates/admin/frontend/src/app.css",
  ]) {
    const css = await read(file);
    assert.match(css, /@import "\.\.\/\.\.\/\.\.\/\.\.\/design\/tokens\.css";/, file);
  }
});

test("the desktop keeps timing, and only timing, outside the palette", async () => {
  const css = await read("crates/desktop/frontend/src/app.css");
  const local = declarations(css);
  for (const name of ["--nav-h", "--motion-spin", "--motion-sweep", "--motion-pulse", "--motion-shimmer"]) {
    assert.ok(name in local, `${name} should stay in app.css`);
  }
  // A colour creeping back in is exactly the drift this issue was about.
  const palette = Object.keys(local).filter((n) => /color|glow|tint|line$|-soft|-strong/.test(n));
  assert.deepEqual(palette, [], `app.css still declares palette vars: ${palette}`);
});

test("the site's generated copy matches the source exactly", async () => {
  const committed = await read("site/public/tokens.css");
  assert.equal(committed, await render());
});

test("the site inherits palette values instead of restating them", async () => {
  const site = await read("site/public/site.css");
  const at = site.indexOf(":root");
  const block = site.slice(at, site.indexOf("}", at) + 1);
  const local = declarations(block);
  // Names the palette already uses: site.css must not mention them at all.
  for (const name of ["--bg", "--line", "--text", "--accent", "--accent-soft"]) {
    assert.equal(local[name], undefined, `${name} must come from tokens.css, not site.css`);
  }
  // Names only the site uses. Declaring them is right; restating a colour
  // literal is not, so each must point back at a palette token.
  for (const [name, target] of [["--surface", "--color-surface"], ["--surface-2", "--color-line-soft"]]) {
    assert.equal(local[name], `var(${target})`, `${name} must alias the palette, not copy it`);
  }
  // These are tuned apart from the app on purpose. If one is deleted by
  // accident the page silently recolours, so pin the values that remain.
  assert.equal(local["--line-strong"], "#2c3346");
  assert.equal(local["--dim"], "#a6afc2");
  assert.equal(local["--faint"], "#6b7488");
  assert.equal(local["--radius"], "14px");
});

test("the admin image can resolve the token import it copies", async () => {
  const docker = await read("crates/admin/Dockerfile");
  const css = await read("crates/admin/frontend/src/app.css");
  const link = css.match(/@import\s+"((?:\.\.\/)+)design\/tokens\.css"/);
  assert.ok(link, "admin app.css no longer imports design/tokens.css");

  // Resolve the import the way the image build would, and require the COPY to
  // put design/ exactly there. A plain "contains COPY design" assertion would
  // pass after a WORKDIR or path change that still breaks the build.
  const workdir = docker.match(/^WORKDIR\s+(\S+)/m);
  const copy = docker.match(/^COPY\s+design\s+(\/\S+)/m);
  assert.ok(workdir, "no WORKDIR in the admin Dockerfile");
  assert.ok(
    copy,
    "the pages stage must COPY design/ somewhere: app.css reaches outside the frontend folder",
  );
  const up = (link[1].match(/\.\.\//g) || []).length;
  // app.css sits in <WORKDIR>/src, so the import walks up from there.
  const from = `${workdir[1]}/src`.split("/");
  for (let n = 0; n < up; n += 1) from.pop();
  const want = `${from.join("/")}/design`;
  assert.equal(
    copy[1].replace(/\/$/, ""),
    want,
    `design/ is copied to ${copy[1]}, but app.css resolves the import at ${want}`,
  );
  assert.ok(
    docker.indexOf("COPY design") < docker.indexOf("RUN node build.mjs"),
    "design/ must be copied before the pages build runs",
  );
});

test("the page links the generated palette before its own", async () => {
  const html = await read("site/public/index.html");
  const at = html.indexOf("/tokens.css");
  const after = html.indexOf("/site.css");
  // site.css only aliases palette names, so a missing link leaves the page
  // unstyled rather than wrong; order matters because it reads as a cascade.
  assert.notEqual(at, -1, "index.html no longer links tokens.css");
  assert.notEqual(after, -1, "index.html no longer links site.css");
  assert.ok(at < after, "tokens.css must be linked before site.css");
});

test("the page still resolves every var it uses", async () => {
  const site = declarations(await read("site/public/site.css"));
  const generated = declarations(await read("site/public/tokens.css"));
  const have = { ...generated, ...site };
  const css = await read("site/public/site.css");
  const used = new Set([...css.matchAll(/var\((--[\w-]+)\)/g)].map((m) => m[1]));
  const missing = [...used].filter((n) => !(n in have));
  assert.deepEqual(missing, [], `site.css reads vars nothing defines: ${missing}`);
});
