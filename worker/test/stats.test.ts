import { env } from "cloudflare:workers";
import { createExecutionContext, createScheduledController, runInDurableObject, waitOnExecutionContext } from "cloudflare:test";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { statsTable } from "../scripts/stats-table.mjs";
import { CACHE_KEY, COUNT_KEY, resetDownloadCount } from "../src/downloads.ts";
import worker from "../src/index.ts";
import { type DailyCount, LATEST_PATH, STATS_PREFIX, storeStats, updateChecks } from "../src/stats.ts";
import raw from "../wrangler.jsonc?raw";
import { ORIGIN } from "./helpers.ts";

// Two daily records: how often the app asked for the latest version, and GitHub's download numbers per release file.
const APP = "ureq/3.1.4";
const FILES = { "v1.1.0": { "Fettle-Setup-1.1.0.exe": 5, "Fettle-1.1.0-portable.zip": 3 } };
const RELEASES = [
  { tag_name: "v1.1.0", draft: false, assets: [{ name: "Fettle-Setup-1.1.0.exe", download_count: 5 }, { name: "Fettle-1.1.0-portable.zip", download_count: 3 }, { name: "SHA256SUMS.txt", download_count: 9 }] },
  { tag_name: "v1.2.0", draft: true, assets: [{ name: "Fettle-Setup-1.2.0.exe", download_count: 100 }] },
];
const at = (iso: string) => Date.parse(iso);
const today = () => new Date().toISOString().slice(0, 10);

type Month = { days: Record<string, { checks?: number; downloads?: Record<string, Record<string, number>> }> };
const month = async (name: string) => ((await env.REPORTS.get(`${STATS_PREFIX}${name}.json`))?.json() as Promise<Month> | undefined) ?? null;
const day = async (name: string) => (await month(name.slice(0, 7)))?.days[name];

/** Runs `use` on the one counter, with days of the test's choosing. */
const counter = <T>(use: (count: DailyCount, state: DurableObjectState) => T | Promise<T>) => runInDurableObject(updateChecks(env), use);
const add = (iso: string, times = 1) =>
  counter(async (count) => {
    for (let i = 0; i < times; i++) await count.add(at(iso));
  });
/** What the counter holds, whatever the day. */
const held = () => counter(async (_, state) => Object.fromEntries(await state.storage.list<number>()));

/** One request through the Worker, with its background work finished. */
async function ask(init: RequestInit = {}, path = LATEST_PATH, bindings: Env = { ...env, ...uncapped } as Env): Promise<Response> {
  const ctx = createExecutionContext();
  const res = await worker.fetch(new Request(ORIGIN + path, init) as Parameters<typeof worker.fetch>[0], bindings, ctx);
  await waitOnExecutionContext(ctx);
  return res;
}
const asApp = (headers: Record<string, string> = {}) => ({ headers: { "user-agent": APP, ...headers } });
const hourly = (bindings: Env = env, time = Date.now()) => worker.scheduled(createScheduledController({ cron: "17 * * * *", scheduledTime: time }), bindings);

/** A counter that can't be reached. */
const uncapped = { CHECK_LIMITER: { limit: async () => ({ success: true }) } };
const broken = { ...env, ...uncapped, DAILY_COUNT: { getByName: () => { throw new Error("no counter"); } } } as unknown as Env;

let fetchSpy: ReturnType<typeof vi.spyOn>;
const github = (body: unknown, status = 200) => fetchSpy.mockImplementation(async () => new Response(JSON.stringify(body), { status }));

beforeEach(async () => {
  resetDownloadCount();
  for (const { key } of (await env.REPORTS.list({ prefix: STATS_PREFIX })).objects) await env.REPORTS.delete(key);
  await env.REPORTS.delete(COUNT_KEY);
  await caches.default.delete(CACHE_KEY);
  await counter((_, state) => state.storage.deleteAll());
  fetchSpy = vi.spyOn(globalThis, "fetch");
  github(RELEASES);
});
afterEach(() => vi.restoreAllMocks());

describe("counting the app's update checks", () => {
  it("adds one for each time the app gets the latest version", async () => {
    await ask(asApp());
    await ask(asApp());
    expect(await held()).toEqual({ [today()]: 2 });
  });

  it("doesn't count browsers, bots, HEAD, other addresses or failed answers", async () => {
    await ask({ headers: { "user-agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64)" } });
    await ask({ headers: { "user-agent": "curl/8.9 ureq/3.1.4" } });
    await ask({ headers: { "user-agent": "ureq" } });
    await ask({});
    await ask({ method: "HEAD", ...asApp() });
    await ask({ method: "POST", ...asApp() });
    for (const path of ["/app/latest.json/", "/app/latest", "/app/other.json", "/App/latest.json", "/", "/download"]) await ask(asApp(), path);
    const failing = { ...env, ASSETS: { fetch: async () => new Response("no", { status: 500 }) } } as unknown as Env;
    expect((await ask(asApp(), LATEST_PATH, failing)).status).toBe(500);
    expect(await held()).toEqual({});
  });

  it("answers with exactly what the static files answer", async () => {
    for (const init of [asApp(), {}, { method: "HEAD", ...asApp() }]) {
      const plain = await env.ASSETS.fetch(new Request(ORIGIN + LATEST_PATH, init));
      const res = await ask(init);
      expect(res.status).toBe(plain.status);
      expect([...res.headers]).toEqual([...plain.headers]);
      expect(await res.arrayBuffer()).toEqual(await plain.arrayBuffer());
    }
  });

  it("answers the same when the counter is broken", async () => {
    const plain = await env.ASSETS.fetch(new Request(ORIGIN + LATEST_PATH));
    const rejecting = { ...env, ...uncapped, DAILY_COUNT: { getByName: () => ({ add: () => Promise.reject(new Error("overloaded")) }) } } as unknown as Env;
    for (const bindings of [broken, rejecting]) {
      const res = await ask(asApp(), LATEST_PATH, bindings);
      expect(res.status).toBe(200);
      expect([...res.headers]).toEqual([...plain.headers]);
      expect(await res.text()).toContain('"version"');
    }
  });

  it("stops counting past the cap, still answers, and never says who asked", async () => {
    const keys: string[] = [];
    const full = { ...env, CHECK_LIMITER: { limit: async ({ key }: { key: string }) => (keys.push(key), { success: keys.length <= 2 }) } } as unknown as Env;
    for (const ip of ["203.0.113.1", "203.0.113.2", "203.0.113.3"]) expect((await ask(asApp({ "cf-connecting-ip": ip }), LATEST_PATH, full)).status).toBe(200);
    expect(await held()).toEqual({ [today()]: 2 });
    expect(new Set(keys)).toEqual(new Set(["update-checks"]));
    // The real binding has the same cap as wrangler.jsonc.
    for (let i = 0; i < 40; i++) await ask(asApp(), LATEST_PATH, env);
    const counted = (await held())[today()]!;
    expect(counted).toBeGreaterThan(2);
    expect(counted).toBeLessThanOrEqual(2 + 30);
  });

  it("never waits for the count", async () => {
    const stuck = { ...env, ...uncapped, DAILY_COUNT: { getByName: () => ({ add: () => new Promise(() => {}) }) } } as unknown as Env;
    const res = await worker.fetch(new Request(ORIGIN + LATEST_PATH, asApp()) as Parameters<typeof worker.fetch>[0], stuck, createExecutionContext());
    expect(res.status).toBe(200);
  });

  it("keeps and logs nothing about the request", async () => {
    const lines: string[] = [];
    for (const level of ["log", "info", "warn", "error", "debug"] as const) vi.spyOn(console, level).mockImplementation((...args: unknown[]) => void lines.push(args.map(String).join(" ")));
    const from = asApp({ "cf-connecting-ip": "203.0.113.77", "cf-ipcountry": "IT", "accept-language": "it-IT" });
    await ask(from);
    await ask(from, LATEST_PATH, broken);
    expect(lines).toEqual([]);
    // The counter holds a day and a number, and so does the stored record.
    expect(await held()).toEqual({ [today()]: 1 });
    await storeStats(env, null);
    expect(await month(today().slice(0, 7))).toEqual({ days: { [today()]: { checks: 1 } } });
    expect(lines).toEqual([]);
  });

  it("runs the Worker first on that address, with the counter as a new SQLite class", () => {
    const config = JSON.parse(raw.replace(/^\s*\/\/.*$/gm, ""));
    expect(config.assets.run_worker_first).toContain(LATEST_PATH);
    expect(config.durable_objects.bindings).toContainEqual({ name: "DAILY_COUNT", class_name: "DailyCount" });
    expect(config.migrations.at(-1)).toEqual({ tag: "v3", new_sqlite_classes: ["DailyCount"] });
  });
});

describe("the hourly run's daily numbers", () => {
  it("stores the day's update checks and each release file's downloads", async () => {
    await ask(asApp());
    await hourly();
    expect(await day(today())).toEqual({ checks: 1, downloads: FILES });
    expect(((await (await env.REPORTS.get(COUNT_KEY))!.json()) as { count: number }).count).toBe(8);
    // Both come from one answer.
    expect(fetchSpy).toHaveBeenCalledTimes(1);
  });

  it("stores the same numbers when it runs twice, one after the other or at once", async () => {
    await ask(asApp());
    await ask(asApp());
    await hourly();
    await hourly();
    await Promise.all([hourly(), hourly()]);
    expect(await day(today())).toEqual({ checks: 2, downloads: FILES });
    expect(await held()).toEqual({ [today()]: 2 });
  });

  it("follows the day as it goes on", async () => {
    await ask(asApp());
    await hourly();
    await ask(asApp());
    github([{ tag_name: "v1.1.0", draft: false, assets: [{ name: "Fettle-Setup-1.1.0.exe", download_count: 7 }] }]);
    await hourly();
    expect(await day(today())).toEqual({ checks: 2, downloads: { "v1.1.0": { "Fettle-Setup-1.1.0.exe": 7 } } });
  });

  it("stores a finished day's last count after midnight, even across months, then lets it go", async () => {
    // The Worker and the counter both read this clock.
    vi.useFakeTimers({ toFake: ["Date"] });
    const checkAt = async (iso: string) => {
      vi.setSystemTime(at(iso));
      await ask(asApp());
    };
    const runAt = async (iso: string) => {
      vi.setSystemTime(at(iso));
      await hourly();
    };
    try {
      await checkAt("2027-01-31T22:50:00Z");
      await runAt("2027-01-31T23:17:00Z");
      expect(await day("2027-01-31")).toEqual({ checks: 1, downloads: FILES });
      // Two more before midnight, one after.
      await checkAt("2027-01-31T23:40:00Z");
      await checkAt("2027-01-31T23:59:59.999Z");
      await checkAt("2027-02-01T00:00:00Z");
      expect(await held()).toEqual({ "2027-01-31": 3, "2027-02-01": 1 });
      await runAt("2027-02-01T00:17:00Z");
      expect(await day("2027-01-31")).toEqual({ checks: 3, downloads: FILES });
      expect(await day("2027-02-01")).toEqual({ checks: 1, downloads: FILES });
      expect(await held()).toEqual({ "2027-02-01": 1 });
      // Later runs leave the finished day as it was, and a day without update checks is a 0.
      await runAt("2027-02-02T00:17:00Z");
      expect(await day("2027-01-31")).toEqual({ checks: 3, downloads: FILES });
      expect(await day("2027-02-02")).toEqual({ checks: 0, downloads: FILES });
    } finally {
      vi.useRealTimers();
    }
  });

  it("keeps a finished day until it is stored", async () => {
    await add("2026-01-31T12:00:00Z", 4);
    const noBucket = { ...env, REPORTS: { get: () => Promise.reject(new Error("R2 is down")) } } as unknown as Env;
    await expect(storeStats(noBucket, null)).rejects.toThrow(/R2 is down/);
    expect((await held())["2026-01-31"]).toBe(4);
    await storeStats(env, null);
    expect((await day("2026-01-31"))!.checks).toBe(4);
  });

  it("keeps a count that came in while the day was being stored", async () => {
    await add("2026-01-31T12:00:00Z", 5);
    await counter((count) => count.forget({ "2026-01-31": 4 }));
    expect(await held()).toEqual({ "2026-01-31": 5 });
  });

  it("keeps what another run wrote between reading a month and writing it", async () => {
    // First with no month stored yet, then with one.
    for (const [mine, theirs] of [["2026-01-10", "2026-01-11"], ["2026-01-12", "2026-01-13"]] as const) {
      const key = `${STATS_PREFIX}2026-01.json`;
      let raced = false;
      const get = async (k: string) => {
        const object = await env.REPORTS.get(k);
        if (k === key && !raced) {
          raced = true;
          const days = (await month("2026-01"))?.days ?? {};
          await env.REPORTS.put(key, JSON.stringify({ days: { ...days, [theirs]: { checks: 7 } } }));
        }
        return object;
      };
      const REPORTS = { get, put: (...args: Parameters<R2Bucket["put"]>) => env.REPORTS.put(...args) } as unknown as R2Bucket;
      await add(`${mine}T12:00:00Z`, 2);
      await storeStats({ ...env, REPORTS }, null);
      expect(await day(mine)).toEqual({ checks: 2 });
      expect(await day(theirs)).toEqual({ checks: 7 });
    }
  });

  it("never lowers a stored day", async () => {
    await add("2026-01-31T12:00:00Z", 9);
    await storeStats(env, null);
    await add("2026-01-31T12:00:00Z", 1);
    await storeStats(env, null);
    expect((await day("2026-01-31"))!.checks).toBe(9);
  });

  it("still stores the update checks when GitHub fails, and the run is marked failed", async () => {
    await ask(asApp());
    github({}, 503);
    vi.spyOn(console, "log").mockImplementation(() => {});
    await expect(hourly()).rejects.toThrow(/GitHub/);
    expect(await day(today())).toEqual({ checks: 1 });
  });

  it("still stores the site's download count and the files' numbers when the counter is broken", async () => {
    await expect(hourly(broken)).rejects.toThrow(/no counter/);
    expect(((await (await env.REPORTS.get(COUNT_KEY))!.json()) as { count: number }).count).toBe(8);
    expect(await day(today())).toEqual({ downloads: FILES });
  });

  it("doesn't overwrite a month it can't read, and still stores the others", async () => {
    await env.REPORTS.put(`${STATS_PREFIX}2026-01.json`, "not json {");
    await add("2026-01-31T12:00:00Z", 2);
    await add("2026-02-01T12:00:00Z", 1);
    await expect(storeStats(env, null)).rejects.toThrow(/2026-01/);
    expect(await (await env.REPORTS.get(`${STATS_PREFIX}2026-01.json`))!.text()).toBe("not json {");
    expect((await day("2026-02-01"))!.checks).toBe(1);
    expect((await held())["2026-01-31"]).toBe(2);
  });

  it("keeps the record outside the report prefixes, which have lifecycle rules", () => {
    expect(STATS_PREFIX).toBe("site/stats/");
  });
});

describe("the read script's table", () => {
  it("shows each day's checks, downloads and the change per file since the day before", () => {
    const setup = (n: number, zip = 3) => ({ "v1.1.0": { "Fettle-Setup-1.1.0.exe": n, "Fettle-1.1.0-portable.zip": zip } });
    const table = statsTable({
      "2026-12-24": { checks: 4, downloads: { ...setup(9), "v1.2.0": { "Fettle-Setup-1.2.0.exe": 2 } } },
      "2026-12-22": { checks: 12, downloads: setup(5) },
      "2026-12-23": { checks: 0, downloads: setup(5) },
      "2026-12-25": { checks: 7 },
      "2026-12-26": { downloads: { ...setup(8), "v1.2.0": { "Fettle-Setup-1.2.0.exe": 2 } } },
    });
    expect(table.split("\n").map((l: string) => l.trim().split(/ {2,}/))).toEqual([
      ["Day (UTC)", "Update checks", "Downloads", "Change per file since the day before"],
      ["2026-12-22", "12", "8", "first day"],
      ["2026-12-23", "0", "8", "none"],
      ["2026-12-24", "4", "14", "v1.1.0 Fettle-Setup-1.1.0.exe +4, v1.2.0 Fettle-Setup-1.2.0.exe +2"],
      ["2026-12-25", "7", "?", "?"],
      ["2026-12-26", "?", "13", "v1.1.0 Fettle-Setup-1.1.0.exe -1 (since 2026-12-24)"],
    ]);
  });
});
