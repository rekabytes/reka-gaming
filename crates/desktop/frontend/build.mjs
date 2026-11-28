// Svelte needs a JS compiler, so this is the one Node script in the repo.
// No Vite, no TypeScript, no svelte-check. esbuild + esbuild-svelte + Tailwind CLI.
//
//   node build.mjs           one-shot build into dist/
//   node build.mjs --watch   build, serve dist/ on :50101, rebuild on edit
//
// `cargo tauri dev` runs the watch form and expects the fixed port.
//
// Two outputs: main.js/main.css from esbuild (Svelte component styles), and
// app.css from the Tailwind CLI (tokens + utilities). Both are linked in
// index.html, Tailwind first so component rules can override utilities.

import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { copyFile, mkdir } from "node:fs/promises";
import { extname, join, normalize, resolve } from "node:path";
import { spawn } from "node:child_process";
import process from "node:process";
import * as esbuild from "esbuild";
import svelte from "esbuild-svelte";

const here = import.meta.dirname;
const outdir = join(here, "dist");
const watch = process.argv.includes("--watch");
const PORT = 50101;

const options = {
  entryPoints: [join(here, "src/main.js")],
  outfile: join(outdir, "main.js"),
  bundle: true,
  format: "esm",
  target: "es2022",
  sourcemap: watch ? "inline" : false,
  minify: !watch,
  logLevel: "info",
  plugins: [
    svelte({
      compilerOptions: { css: "external" },
    }),
  ],
};

const TYPES = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".map": "application/json; charset=utf-8",
};

async function copyStatic() {
  await mkdir(outdir, { recursive: true });
  await copyFile(join(here, "index.html"), join(outdir, "index.html"));
}

// Tailwind scans src/ for class names, including inside .svelte files.
const tailwindArgs = [
  join(here, "node_modules/@tailwindcss/cli/dist/index.mjs"),
  "-i",
  join(here, "src/app.css"),
  "-o",
  join(outdir, "app.css"),
];

function buildTailwind() {
  return new Promise((done, fail) => {
    const child = spawn(
      process.execPath,
      [...tailwindArgs, ...(watch ? [] : ["--minify"])],
      { cwd: here, stdio: "inherit" },
    );
    child.on("error", fail);
    child.on("exit", (code) =>
      code === 0
        ? done()
        : fail(new Error(`Tailwind exited with code ${code}. Run npm install in frontend/.`)),
    );
  });
}

function watchTailwind() {
  const child = spawn(process.execPath, [...tailwindArgs, "--watch"], {
    cwd: here,
    stdio: "inherit",
  });
  child.on("error", (err) => {
    console.error(`Tailwind watcher failed: ${err.message}`);
    process.exit(1);
  });
  return child;
}

function serve() {
  const root = resolve(outdir);
  const server = createServer(async (req, res) => {
    try {
      const url = new URL(req.url ?? "/", `http://localhost:${PORT}`);
      const rel = normalize(decodeURIComponent(url.pathname)).replace(/^(\.\.[/\\])+/, "");
      const file = resolve(root, `.${rel === "/" ? "/index.html" : rel}`);
      // Refuse anything that escapes dist/.
      if (file !== root && !file.startsWith(root + "/")) {
        res.writeHead(403).end("Forbidden");
        return;
      }
      const body = await readFile(file);
      res.writeHead(200, {
        "content-type": TYPES[extname(file)] ?? "application/octet-stream",
        "cache-control": "no-store",
      });
      res.end(body);
    } catch {
      res.writeHead(404, { "content-type": "text/plain" }).end("Not found");
    }
  });

  server.on("error", (err) => {
    console.error(`dev server failed on :${PORT}: ${err.message}`);
    process.exit(1);
  });

  server.listen(PORT, () => console.log(`frontend on http://localhost:${PORT}`));
  return server;
}

try {
  await copyStatic();
  if (watch) {
    // First pass must finish before the server answers, or app.css 404s.
    await buildTailwind();
    const tw = watchTailwind();
    const ctx = await esbuild.context(options);
    await ctx.watch();
    const server = serve();
    const stop = async () => {
      tw.kill();
      await ctx.dispose();
      server.close();
      process.exit(0);
    };
    process.on("SIGINT", stop);
    process.on("SIGTERM", stop);
  } else {
    await Promise.all([esbuild.build(options), buildTailwind()]);
    console.log("frontend built");
  }
} catch (err) {
  console.error(err instanceof Error ? err.message : String(err));
  process.exit(1);
}
