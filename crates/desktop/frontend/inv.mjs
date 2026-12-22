import { compile } from "svelte/compiler";
import fs from "node:fs";

function inventory(files) {
  const out = { elems: [], texts: [], attrs: [], classes: [], branches: 0, loops: 0, events: [] };
  for (const f of files) {
    let src = fs.readFileSync(f, "utf8");
    src = src.replace(/<style>[\s\S]*?<\/style>/g, "");      // styles checked separately
    src = src.replace(/^\s*import[^;]+;/gm, "");              // module graph irrelevant here
    const { js } = compile(src, { generate: "client", css: "injected", filename: f });
    const code = js.code;
    for (const m of code.matchAll(/(?:^|[^.\w])(?:element|template|svg)\(\s*"([a-z0-9-]+)"/g)) out.elems.push(m[1]);
    for (const m of code.matchAll(/text\(\s*-?\d+\s*,\s*"((?:[^"\\]|\\.)*)"/g)) out.texts.push(m[1]);
    for (const m of code.matchAll(/attr\(\s*\w+\s*,\s*"([^"]+)"/g)) out.attrs.push(m[1]);
    for (const m of code.matchAll(/"(svelte-[a-z0-9]+)"/g)) out.classes.push(m[1]);
    for (const m of code.matchAll(/\b(event|animate|transition)\w*\(/g)) out.events.push(m[1]);
    out.branches += (code.match(/\{#if|@_if|_if_block|branch\(/g) || []).length;
    out.loops += (code.match(/each\(|_each\(|for of|each_block/g) || []).length;
  }
  return out;
}
const a = inventory(JSON.parse(process.argv[2]));
const b = inventory(JSON.parse(process.argv[3]));
let bad = 0;
for (const k of ["elems", "texts", "attrs", "events"]) {
  const ca = a[k].slice().sort(), cb = b[k].slice().sort();
  if (JSON.stringify(ca) !== JSON.stringify(cb)) {
    bad++;
    const missing = ca.filter((x, i) => x !== cb[i]);
    console.log(`DIFF ${k}: before ${ca.length} after ${cb.length}`);
    const A = Object.entries(ca.reduce((m, x) => ((m[x] = (m[x] || 0) + 1), m), {}));
    const B = Object.entries(cb.reduce((m, x) => ((m[x] = (m[x] || 0) + 1), m), {}));
    const onlyA = A.filter(([n, c]) => (B.find(([m]) => m === n)?.[1] ?? 0) < c).map(([n, c]) => `${n} x${c}`);
    const onlyB = B.filter(([n, c]) => (A.find(([m]) => m === n)?.[1] ?? 0) < c).map(([n, c]) => `${n} x${c}`);
    console.log(`   only before: ${onlyA.join(", ") || "none"}`);
    console.log(`   only after : ${onlyB.join(", ") || "none"}`);
  } else {
    console.log(`same ${k}: ${ca.length}`);
  }
}
console.log(`branches ${a.branches} -> ${b.branches} | loops ${a.loops} -> ${b.loops}`);
process.exit(bad ? 1 : 0);
