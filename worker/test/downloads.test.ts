import { env } from "cloudflare:workers";
import { createScheduledController } from "cloudflare:test";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import raw from "../wrangler.jsonc?raw";
import worker from "../src/index.ts";
import { ageDownloadCount, CACHE_KEY, COUNT_KEY, downloadCount, refreshDownloadCount, resetDownloadCount, withDownloadCount } from "../src/downloads.ts";
import { keyFor, newId } from "../src/ids.ts";
import { call } from "./helpers.ts";

// The download count, as a section of the main download button on the home and download pages: GitHub's own total for the installer and the
// zip of every published release. The Worker asks GitHub once an hour on a schedule and keeps the answer in R2, and pages read
// it from there, so no visitor's page waits on GitHub. Visitors' browsers never contact GitHub, and nothing about who downloaded is stored.
const release = (draft: boolean, assets: [string, number][]) => ({ draft, assets: assets.map(([name, download_count]) => ({ name, download_count })) });
const RELEASES = [
  release(false, [["Fettle-Setup-1.0.0.exe", 5], ["Fettle-1.0.0-portable.zip", 3], ["SHA256SUMS.txt", 3]]),
  release(true, [["Fettle-Setup-1.0.1.exe", 100]]), // a draft isn't out yet
];
const github = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });
let fetchSpy: ReturnType<typeof vi.spyOn>;
const answer = (r: () => Response | Promise<Response>) => fetchSpy.mockImplementation(async () => r());
const askedGitHub = () => fetchSpy.mock.calls.filter(([u]: unknown[]) => String(u).startsWith("https://api.github.com/")).length;
/** The count section: [whole tag, the number shown, the words for screen readers], or null. */
const line = (html: string) => {
  const m = /<span class="dl-count"([^>]*)>[\s\S]*?<span data-download-n[^>]*>([^<]*)<\/span><span class="sr-only" data-download-said>([^<]*)<\/span>/.exec(html);
  return m ? ([m[1]!, m[2]!, m[3]!] as const) : null;
};
const shown = async (path: string) => line(await (await call(path)).text())!.slice(1);
const hidden = (l: ReturnType<typeof line>) => /\shidden(\s|$)/.test(l![0]);
/** What the hourly run would have stored. */
const stored = (count: number) => env.REPORTS.put(COUNT_KEY, JSON.stringify({ count, at: new Date().toISOString() }));
const storedCount = async () => {
  const o = await env.REPORTS.get(COUNT_KEY);
  return o ? ((await o.json()) as { count: number }).count : null;
};
/** Runs the Worker's hourly job, as Cloudflare's Cron Trigger would. */
async function hourly(): Promise<void> {
  await worker.scheduled(createScheduledController({ cron: "17 * * * *", scheduledTime: Date.now() }), env);
}
// GitHub's slow answers are timers made inside the Worker's own request: Workers forbid settling
// one request's promise from another context, such as the test's.
const slowly = (ms: number, body: unknown) => answer(() => new Promise<Response>((r) => setTimeout(() => r(github(body)), ms)));
const pause = (ms: number) => new Promise((r) => setTimeout(r, ms));

beforeEach(async () => {
  resetDownloadCount();
  await env.REPORTS.delete(COUNT_KEY);
  await caches.default.delete(CACHE_KEY);
  fetchSpy = vi.spyOn(globalThis, "fetch");
  answer(() => github(RELEASES));
});
afterEach(() => fetchSpy.mockRestore());

describe("the download count", () => {
  it("counts the installer and the zip of published releases, not the checksums or drafts", async () => {
    await refreshDownloadCount(env);
    expect(await storedCount()).toBe(8);
  });

  it("asks GitHub as fettle.page, with the read-only token when there is one", async () => {
    await refreshDownloadCount({ ...env, GITHUB_TOKEN: "t0ken" });
    const [url, init] = fetchSpy.mock.calls[0]! as [string, RequestInit];
    expect(url).toBe("https://api.github.com/repos/fettle-page/fettle/releases?per_page=100");
    const headers = new Headers(init.headers);
    expect(headers.get("user-agent")).toBe("fettle.page");
    expect(headers.get("authorization")).toBe("Bearer t0ken");
    await refreshDownloadCount({ ...env, GITHUB_TOKEN: undefined });
    expect(new Headers((fetchSpy.mock.calls[1]! as [string, RequestInit])[1].headers).get("authorization")).toBeNull();
  });

  it("shows on the home page's download button, in each language", async () => {
    await stored(8);
    const en = line(await (await call("/")).text());
    expect(hidden(en)).toBe(false);
    expect(en![1]).toBe("8");
    expect(en![2]).toBe("8 downloads");
    expect(line(await (await call("/it")).text())![2]).toBe("8 download");
  });

  it("shows on the download pages, with each language's thousands separator", async () => {
    await stored(1234);
    expect(await shown("/download")).toEqual(["1,234", "1,234 downloads"]);
    expect(await shown("/it/download")).toEqual(["1.234", "1.234 download"]);
  });

  it("says 1 download, not 1 downloads", async () => {
    await stored(1);
    expect(await shown("/")).toEqual(["1", "1 download"]);
    expect(await shown("/it/download")).toEqual(["1", "1 download"]);
  });

  it("shows the count on a fresh isolate's first page, even when GitHub is slow", async () => {
    await stored(8);
    slowly(1500, RELEASES);
    const started = Date.now();
    expect(await shown("/")).toEqual(["8", "8 downloads"]);
    expect(Date.now() - started).toBeLessThan(1200);
    expect(askedGitHub()).toBe(0);
  });

  it("never asks GitHub on a visitor's request once the count is stored", async () => {
    await stored(8);
    await call("/");
    await call("/it/download");
    resetDownloadCount();
    await call("/download");
    expect(askedGitHub()).toBe(0);
  });

  it("keeps the count in memory, and reads it again in the background when it's old", async () => {
    await stored(8);
    expect(await shown("/")).toEqual(["8", "8 downloads"]);
    await stored(20);
    expect(await shown("/")).toEqual(["8", "8 downloads"]);
    ageDownloadCount();
    expect(await shown("/")).toEqual(["8", "8 downloads"]);
    await vi.waitFor(async () => expect(await shown("/")).toEqual(["20", "20 downloads"]));
  });

  it("keeps the count in memory when the stored one goes missing", async () => {
    await stored(8);
    expect(await shown("/")).toEqual(["8", "8 downloads"]);
    await env.REPORTS.delete(COUNT_KEY);
    ageDownloadCount();
    expect(await shown("/")).toEqual(["8", "8 downloads"]);
    await pause(100);
    expect(await shown("/download")).toEqual(["8", "8 downloads"]);
    expect(askedGitHub()).toBe(0);
  });

  it("the hourly run asks GitHub and stores the count for every isolate", async () => {
    await hourly();
    expect(askedGitHub()).toBe(1);
    expect(await storedCount()).toBe(8);
    resetDownloadCount();
    expect(await shown("/")).toEqual(["8", "8 downloads"]);
  });

  it("the hourly run keeps the last count when GitHub fails, and is marked failed", async () => {
    await stored(5);
    answer(() => github({ message: "bad credentials" }, 401));
    await expect(hourly()).rejects.toThrow(/GitHub/);
    expect(await storedCount()).toBe(5);
  });

  it("is set to run hourly", () => {
    const config = JSON.parse(raw.replace(/^\s*\/\/.*$/gm, ""));
    expect(config.triggers).toEqual({ crons: ["17 * * * *"] });
  });

  it("keeps the count where no report or lifecycle rule can reach it", () => {
    // Reports live under 7d/, 30d/ and 1y/, and only those prefixes have lifecycle rules (README).
    expect(COUNT_KEY).toMatch(/^site\//);
    for (const ttl of ["7d", "30d", "1y"] as const) {
      for (let i = 0; i < 50; i++) expect(keyFor(newId(ttl))).toMatch(new RegExp(`^${ttl}/`));
    }
  });

  it("before the first hourly run, the first visitor's page doesn't wait and the count is fetched in the background", async () => {
    slowly(1500, RELEASES);
    const started = Date.now();
    const first = line(await (await call("/")).text());
    expect(Date.now() - started).toBeLessThan(1200);
    expect(hidden(first)).toBe(true);
    await vi.waitFor(async () => expect(await storedCount()).toBe(8), { timeout: 5000 });
    resetDownloadCount();
    expect(await shown("/")).toEqual(["8", "8 downloads"]);
  });

  it("before the first hourly run, visitors who arrive together ask GitHub once", async () => {
    slowly(300, RELEASES);
    await Promise.all([call("/"), call("/download"), call("/it")]);
    await pause(600);
    expect(askedGitHub()).toBe(1);
  });

  it("leaves the line out when nothing is stored and GitHub doesn't answer, and the page still works", async () => {
    for (const fail of [() => github({ message: "rate limited" }, 403), () => github({}, 500), () => { throw new TypeError("network"); }, () => github({ not: "a list" })]) {
      resetDownloadCount();
      answer(fail);
      const res = await call("/");
      expect(res.status).toBe(200);
      const l = line(await res.text());
      expect(hidden(l)).toBe(true);
      expect([l![1], l![2]]).toEqual(["", ""]);
      await pause(50);
      expect(await storedCount()).toBeNull();
    }
  });

  it("after a failed ask, waits before asking GitHub again", async () => {
    answer(() => github({}, 500));
    await call("/");
    await pause(50);
    await call("/download");
    await pause(50);
    expect(askedGitHub()).toBe(1);
  });

  it("leaves the line out when the stored count is unreadable", async () => {
    answer(() => github({}, 500));
    await env.REPORTS.put(COUNT_KEY, "not json {");
    const res = await call("/");
    expect(res.status).toBe(200);
    expect(hidden(line(await res.text()))).toBe(true);
  });

  // An R2 bucket whose reads take three seconds, as the EU bucket might from a data centre far away on a bad day.
  const slowBucket = { get: () => new Promise((r) => setTimeout(() => r(null), 3000)) } as unknown as R2Bucket;

  it("gives up on a slow read of the stored count rather than keep the page waiting", async () => {
    const started = Date.now();
    expect(await downloadCount({ ...env, REPORTS: slowBucket })).toBeNull();
    // About 300 ms at most, as before the count was kept in R2.
    expect(Date.now() - started).toBeLessThan(600);
  });

  it("a fresh isolate finds the count in its data centre's cache, without waiting on R2", async () => {
    await hourly();
    resetDownloadCount();
    const started = Date.now();
    expect(await downloadCount({ ...env, REPORTS: slowBucket })).toBe(8);
    expect(Date.now() - started).toBeLessThan(200);
  });

  it("a page that read the count from R2 leaves it in the cache for the data centre's other isolates", async () => {
    await stored(8);
    expect(await shown("/")).toEqual(["8", "8 downloads"]);
    await vi.waitFor(async () => expect(await caches.default.match(CACHE_KEY)).toBeTruthy());
    resetDownloadCount();
    expect(await downloadCount({ ...env, REPORTS: slowBucket })).toBe(8);
  });

  it("keeps the cached count for a few minutes only, so each hour's count soon reaches every data centre", async () => {
    await hourly();
    const cached = await caches.default.match(CACHE_KEY);
    expect(cached?.headers.get("cache-control")).toBe("max-age=300");
  });

  describe("a browser that already has the page", () => {
    const PAGES = ["/", "/it", "/download", "/it/download"];
    const etag = (res: Response) => res.headers.get("etag")!;
    const again = (path: string, tag: string, init: RequestInit = {}) => call(path, { ...init, headers: { "if-none-match": tag } });
    /** The hourly run finds this many downloads. */
    const recount = async (count: number) => {
      answer(() => github([release(false, [["Fettle-Setup-1.0.0.exe", count]])]));
      await hourly();
    };
    /** The site's files, but always this page with this ETag (or none). */
    const site = (tag: string | null) => {
      const headers = { "content-type": "text/html", ...(tag === null ? {} : { etag: tag }) };
      return { ...env, ASSETS: { fetch: async () => new Response("<p>a page</p>", { headers }) } as unknown as Fetcher };
    };
    const ask = (from: Env, tag?: string) => withDownloadCount(new Request("https://fettle.page/", tag === undefined ? {} : { headers: { "if-none-match": tag } }), from);

    it.each(PAGES)("isn't sent %s again while the page and the count are the same", async (path) => {
      await stored(8);
      const first = await call(path);
      expect(first.status).toBe(200);
      expect(etag(first)).toMatch(/^W\/"[^",]+-8"$/);
      expect(await first.text()).toContain("data-download-count");
      const second = await again(path, etag(first));
      expect(second.status).toBe(304);
      expect(await second.text()).toBe("");
      expect(etag(second)).toBe(etag(first));
      for (const name of ["cache-control", "content-security-policy", "x-content-type-options", "referrer-policy", "permissions-policy", "vary"]) {
        expect(second.headers.get(name), name).toBe(first.headers.get(name));
      }
      expect(second.headers.get("cache-control")).toBe("public, max-age=0, must-revalidate");
      expect(second.headers.get("content-security-policy")).toContain("default-src 'self'");
      expect(second.headers.get("content-length")).toBeNull();
    });

    it.each(PAGES)("gets %s whole, with the new count, when the count has changed", async (path) => {
      await stored(8);
      const first = await call(path);
      await recount(9);
      const second = await again(path, etag(first));
      expect(second.status).toBe(200);
      expect(etag(second)).toMatch(/-9"$/);
      expect(line(await second.text())![1]).toBe("9");
      expect((await again(path, etag(second))).status).toBe(304);
    });

    it("gets the page whole when the count becomes known, and when it's no longer known", async () => {
      answer(() => github({}, 500));
      const without = await call("/");
      expect(hidden(line(await without.text()))).toBe(true);
      expect((await again("/", etag(without))).status).toBe(304);
      // 0 is a count too, not the same as none.
      await recount(0);
      const zero = await again("/", etag(without));
      expect(zero.status).toBe(200);
      expect(line(await zero.text())![1]).toBe("0");
      answer(() => github({}, 500));
      resetDownloadCount();
      await caches.default.delete(CACHE_KEY);
      await env.REPORTS.delete(COUNT_KEY);
      const lost = await again("/", etag(zero));
      expect(lost.status).toBe(200);
      expect(hidden(line(await lost.text()))).toBe(true);
      expect(etag(lost)).toBe(etag(without));
    });

    it("gets the page whole when the page has changed and the count hasn't", async () => {
      await stored(8);
      const first = await ask(site('"one"'));
      expect(etag(first)).toBe('W/"one-8"');
      expect((await ask(site('W/"one"'), etag(first))).status).toBe(304);
      const second = await ask(site('"two"'), etag(first));
      expect(second.status).toBe(200);
      expect(etag(second)).toBe('W/"two-8"');
      expect(await second.text()).toBe("<p>a page</p>");
    });

    it("gets no ETag and always the whole page when the page itself has none", async () => {
      await stored(8);
      for (const tag of [undefined, '"-8"', '"null-8"', "*"]) {
        const res = await ask(site(null), tag);
        expect(res.status).toBe(200);
        expect(res.headers.get("etag")).toBeNull();
      }
    });

    it("may name its copy with or without W/, in a list, or as *", async () => {
      await stored(8);
      const weak = etag(await call("/"));
      const strong = weak.slice(2);
      for (const tag of [weak, strong, `"other", ${weak}`, `W/"other",${strong} , "third"`, `, ${strong},`, "*", " * "]) {
        expect((await again("/", tag)).status, tag).toBe(304);
      }
    });

    it("gets the page whole when it names another copy, or nothing readable", async () => {
      await stored(8);
      const strong = etag(await call("/")).slice(2);
      const pageOnly = strong.replace(/-8"$/, '"');
      for (const tag of ['"other"', 'W/"other", "third"', pageOnly, `W/${pageOnly}`, strong.slice(1, -1), strong.slice(0, -1), `w/${strong}`, `W/ ${strong}`, `x${strong}`, strong.replace("-8", "-80"), '"*"', "**", "", ",", "W/", '"']) {
        const res = await again("/", tag);
        expect(res.status, tag).toBe(200);
        expect(line(await res.text())![1]).toBe("8");
      }
    });

    it("gets the page whole when it only says when its copy was made", async () => {
      await stored(8);
      const since = new Date(Date.now() + 86_400_000).toUTCString();
      const res = await call("/", { headers: { "if-modified-since": since } });
      expect(res.status).toBe(200);
      expect(line(await res.text())![1]).toBe("8");
      expect((await call("/", { headers: { "if-modified-since": since, "if-none-match": '"other"' } })).status).toBe(200);
    });

    it("gets no ETag from a HEAD request, which doesn't wait for the count", async () => {
      await stored(8);
      const tag = etag(await call("/"));
      for (const init of [{ method: "HEAD" }, { method: "HEAD", headers: { "if-none-match": tag } }]) {
        const res = await call("/", init);
        expect(res.status).toBe(200);
        expect(res.headers.get("etag")).toBeNull();
        expect(await res.text()).toBe("");
      }
      resetDownloadCount();
      await caches.default.delete(CACHE_KEY);
      const started = Date.now();
      await withDownloadCount(new Request("https://fettle.page/", { method: "HEAD" }), { ...site('"one"'), REPORTS: slowBucket });
      expect(Date.now() - started).toBeLessThan(200);
    });
  });

  it("runs the Worker first only on the four pages that show it (and the API, share pages, the open-a-report pages, the app's update check and redirects)", () => {
    const config = JSON.parse(raw.replace(/^\s*\/\/.*$/gm, ""));
    expect(config.assets.run_worker_first).toEqual(["/api/*", "/r/*", "/", "/it", "/download", "/it/download", "/open", "/it/open", "/app/latest.json", "/*/", "/*.html"]);
  });
});
