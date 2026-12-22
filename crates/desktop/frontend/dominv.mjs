// Compare the DOM a screen produces before and after a component split.
//
// Svelte 5 puts each run of static markup into `$.from_html(\`...\`)`, so the
// compiled output is the ground truth for which elements exist, which classes and
// attributes they carry, and which literal strings are rendered. Splitting a file
// moves markup across component boundaries and turns it into `<!>` holes in the
// parent, so nesting legitimately changes. What must not change is the inventory of
// elements, classes, attributes and text. That is what this compares.
//
//   node --experimental-strip-types? no: plain node
//   node tools/dominv.js <before files...> -- <after files...>

import { compile } from "svelte/compiler";
import fs from "node:fs";

// Drop styles and imports: this compares markup, and the imports would pull the
// real component graph into a file we only want to parse on its own.
function strip(src) {
  return src.replace(/<style>[\s\S]*?<\/style>/g, "").replace(/^\s*import[^;]+;/gm, "");
}

function inventory(files) {
  const tags = new Map();
  const classes = new Map();
  const attrs = new Map();
  const texts = new Map();
  const bump = (map, key) => map.set(key, (map.get(key) || 0) + 1);

  for (const path of files) {
    const { js } = compile(strip(fs.readFileSync(path, "utf8")), {
      generate: "client",
      css: "injected",
      filename: path,
    });
    const code = js.code;

    // Static markup templates, both html and svg.
    // Some calls carry a second argument (template count), so the closing paren
    // cannot be required to sit right after the backtick.
    for (const m of code.matchAll(/\$\.from_(?:html|svg)\(\s*`((?:[^`\\]|\\.)*)`/g)) {
      const tpl = m[1];
      for (const el of tpl.matchAll(/<([a-z0-9-]+)((?:\s+[^>]*?)?\/?>)/g)) {
        const tag = el[1];
        const rest = el[2] || "";
        bump(tags, tag);
        const cm = rest.match(/\sclass="([^"]*)"/);
        if (cm) for (const c of cm[1].trim().split(/\s+/)) bump(classes, `${tag}.${c}`);
        for (const a of rest.matchAll(/\s([a-z-]+)=/g)) {
          if (a[1] === "class") continue;
          bump(attrs, `${tag}@${a[1]}`);
        }
      }
      // literal text between tags, e.g. <p class="x">Required</p>. Whitespace is
      // collapsed because a paragraph that wraps onto several source lines is the
      // same text as one written on a single line.
      for (const t of tpl.matchAll(/>([^<>]+)</g)) {
        const s = t[1].replace(/<!>/g, " ").replace(/\s+/g, " ").trim();
        if (s) bump(texts, s);
      }
    }

    // Dynamic text written with $.text('literal') and $.set_text(..., 'literal').
    const norm = (x) => x.replace(/\s+/g, " ").trim();
    for (const m of code.matchAll(/\$\.text\(\s*'((?:[^'\\]|\\.)*)'\s*\)/g)) bump(texts, norm(m[1]));
    for (const m of code.matchAll(/\$\.set_text\(\s*\w+\s*,\s*'((?:[^'\\]|\\.)*)'\s*\)/g)) {
      bump(texts, norm(m[1]));
    }
    // class:foo={...} and class="a {b}" produce set_class / template_effect calls;
    // capture the literal class names the compiler kept.
    for (const m of code.matchAll(/\$\.set_class\(\s*\w+\s*,\s*"([^"]+)"/g)) bump(classes, m[1]);
  }
  return { tags, classes, attrs, texts };
}

const sep = process.argv.indexOf("--");
const before = process.argv.slice(2, sep);
const after = process.argv.slice(sep + 1);
const A = inventory(before);
const B = inventory(after);

let bad = 0;
for (const key of ["tags", "classes", "attrs", "texts"]) {
  const a = A[key];
  const b = B[key];
  const onlyA = [...a.keys()].filter((k) => (b.get(k) || 0) < a.get(k));
  const onlyB = [...b.keys()].filter((k) => (a.get(k) || 0) < b.get(k));
  if (onlyA.length || onlyB.length) {
    bad++;
    console.log(`DIFF ${key}`);
    if (onlyA.length) console.log(`  missing after: ${onlyA.map((k) => `${k} x${a.get(k)}`).join(", ")}`);
    if (onlyB.length) console.log(`  added after:   ${onlyB.map((k) => `${k} x${b.get(k)}`).join(", ")}`);
  } else {
    console.log(`same ${key}: ${[...a.values()].reduce((s, n) => s + n, 0)}`);
  }
}
console.log(bad ? `\n${bad} inventory differences` : "\nDOM inventory identical");
process.exit(bad ? 1 : 0);
