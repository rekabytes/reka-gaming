// Builds the admin pages into dist/. reka-admin serves dist/index.html and
// dist/assets/. Same toolchain as the desktop frontend: esbuild with
// esbuild-svelte, plus the Tailwind CLI. No dev server: run reka-admin.
//
//   node build.mjs           one-shot, minified
//   node build.mjs --watch   rebuild on edit

import { copyFile, mkdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { spawn } from "node:child_process";
import process from "node:process";
import * as esbuild from "esbuild";
import svelte from "esbuild-svelte";
import { contentHash, stampAssets } from "./stamp.mjs";

const here = import.meta.dirname;
const outdir = join(here, "dist");
const assets = join(outdir, "assets");
const watch = process.argv.includes("--watch");

const options = {
  entryPoints: [join(here, "src/main.js")],
  outfile: join(assets, "main.js"),
  bundle: true,
  format: "esm",
  target: "es2022",
  sourcemap: watch ? "inline" : false,
  minify: !watch,
  logLevel: "info",
  plugins: [svelte({ compilerOptions: { css: "external" } })],
};

const tailwind = [
  join(here, "node_modules/@tailwindcss/cli/dist/index.mjs"),
  "-i",
  join(here, "src/app.css"),
  "-o",
  join(assets, "app.css"),
];

function runTailwind(extra) {
  return new Promise((done, fail) => {
    const child = spawn(process.execPath, [...tailwind, ...extra], { cwd: here, stdio: "inherit" });
    child.on("error", fail);
    if (extra.includes("--watch")) return done(child);
    child.on("exit", (code) =>
      code === 0 ? done() : fail(new Error(`Tailwind exited with code ${code}. Run npm install here.`)),
    );
  });
}

try {
  await mkdir(assets, { recursive: true });
  await copyFile(join(here, "index.html"), join(outdir, "index.html"));
  if (watch) {
    await runTailwind([]);
    const tw = await runTailwind(["--watch"]);
    const ctx = await esbuild.context(options);
    await ctx.watch();
    const stop = async () => {
      tw.kill();
      await ctx.dispose();
      process.exit(0);
    };
    process.on("SIGINT", stop);
    process.on("SIGTERM", stop);
  } else {
    await Promise.all([esbuild.build(options), runTailwind(["--minify"])]);
    // A new bundle needs a new URL, or browsers keep the old one. See stamp.mjs.
    const hashes = {};
    for (const name of ["app.css", "main.css", "main.js"]) {
      hashes[name] = contentHash(await readFile(join(assets, name)));
    }
    const html = await readFile(join(here, "index.html"), "utf8");
    await writeFile(join(outdir, "index.html"), stampAssets(html, hashes));
    console.log("admin pages built");
  }
} catch (err) {
  console.error(err instanceof Error ? err.message : String(err));
  process.exit(1);
}
