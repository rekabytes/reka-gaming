import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";

const BUZZ_HOSTS = new Set([
  "buzzheavier.com", "bzzhr.co", "bzzhr.to", "ts.bzzhr.to",
  "fafda.to", "fuckingfast.net", "fuckingfast.co",
]);
const BUZZ_LINKS = [...BUZZ_HOSTS].map((host) => `a[href*="${host}"]`).join(", ");

function httpsUrl(value, hosts) {
  try {
    const url = new URL(value);
    return url.protocol === "https:" && hosts.has(url.hostname)
      && !url.username && !url.password && !url.port && !url.hash ? url : null;
  } catch {
    return null;
  }
}

function fileLink(url, fileId) {
  return url.pathname.replace(/\/$/, "") === `/d/${fileId}`
    && (url.hostname === "buzzheavier.com"
      || (url.hostname === "ts.bzzhr.to" && Boolean(url.searchParams.get("v"))));
}

function siteSpec(name, page) {
  return {
    name,
    displayName: name,
    baseUrl: page.origin,
    description: "Read BuzzHeavier links exposed on a public page.",
    operations: [{
      name: "links",
      description: "Read publicly displayed BuzzHeavier links.",
      request: { method: "GET", url: page.href, headers: { accept: "text/html" } },
      slots: [],
      volatile: [],
      trigger: { url: page.href },
      match: { path: page.pathname },
      response: {
        format: "html",
        contentType: "text/html",
        html: { items: BUZZ_LINKS, fields: { url: "@href" } },
      },
      params: [],
      readOnly: true,
      minTier: 1,
      learnedLoggedIn: false,
    }],
  };
}

async function findDownload(release, share, fileId) {
  const home = await mkdtemp(join(tmpdir(), "reka-api-anything-"));
  try {
    process.env.API_ANYTHING_HOME = home;
    process.env.API_ANYTHING_LOCAL_ONLY = "1";
    const sites = join(home, "sites");
    await mkdir(sites);
    for (const [site, page] of [["reka-release", release], ["reka-buzzheavier", share]]) {
      await writeFile(join(sites, `${site}.json`), JSON.stringify(siteSpec(site, page)));
    }
    let api;
    try {
      api = await import("api-anything/host");
    } catch {
      return { code: "setup" };
    }
    try {
      async function links(site, page) {
        const plan = api.planCall(site, "links", {}, { maxTier: 1 });
        if (!plan.ok) return { code: plan.result.class };
        if (!plan.readOnly || plan.signedIn) return { code: "blocked" };
        const result = await api.callPlanned(plan, {
          maxTier: 1,
          timeoutMs: 15_000,
          view: { fields: ["url"], maxChars: 24_000 },
          fetchImpl(input, init) {
            const url = new URL(input instanceof Request ? input.url : input);
            if (url.href !== page.href) throw new Error("Unexpected lookup URL");
            const headers = new Headers(init?.headers);
            headers.delete("authorization");
            headers.delete("cookie");
            headers.delete("referer");
            return fetch(url, { ...init, headers, redirect: "manual", credentials: "omit" });
          },
        });
        if (!result.ok) return { code: result.class };
        return {
          urls: (Array.isArray(result.data) ? result.data : [])
            .map(({ url }) => httpsUrl(url, BUZZ_HOSTS))
            .filter(Boolean),
        };
      }

      const listing = await links("reka-release", release);
      if (!listing.urls) return listing;
      const direct = listing.urls.find((url) => fileLink(url, fileId));
      if (direct) return { url: direct.href };
      if (!listing.urls.some((url) => url.href === share.href)) return { code: "missing" };

      const provider = await links("reka-buzzheavier", share);
      if (!provider.urls) return provider;
      const file = provider.urls.find((url) => fileLink(url, fileId));
      return file ? { url: file.href } : { code: "missing" };
    } finally {
      await api.closeHost();
    }
  } finally {
    await rm(home, { recursive: true, force: true });
  }
}

const release = httpsUrl(process.argv[2], new Set(["steamrip.com", "www.steamrip.com"]));
const share = httpsUrl(process.argv[3], BUZZ_HOSTS);
const fileId = share?.pathname.match(/^\/([a-zA-Z0-9_-]+)\/?$/)?.[1];
try {
  const result = release && share && fileId
    ? await findDownload(release, share, fileId)
    : { code: "input" };
  process.stdout.write(JSON.stringify(result));
} catch {
  process.stdout.write(JSON.stringify({ code: "error" }));
}
