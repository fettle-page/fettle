// Two small daily records, so real use of the app can be seen over time: how many times per UTC day the app asked for the latest version
// (GET /app/latest.json), and GitHub's download numbers per release file. Only the totals are kept: nothing about who asked.
// The app's requests add to today's number in one Durable Object. The hourly Cron Trigger copies it to R2, next to the numbers from
// the GitHub answer it already has for the site's download count, in one JSON object per month: { days: { "2026-12-22": Day } }.
// Read them with worker/scripts/stats.mjs; no page or API shows them.
import { DurableObject } from "cloudflare:workers";

/** The address the app asks for the latest version (apps/windows/src/update.rs); wrangler.jsonc runs the Worker first on it. */
export const LATEST_PATH = "/app/latest.json";

/** Where the months are kept, in the reports bucket but outside the 7d/, 30d/ and 1y/ prefixes, which reports and lifecycle rules use. */
export const STATS_PREFIX = "site/stats/";

/** Downloads so far of each release's files: tag, then file name, then GitHub's total. */
export type FileDownloads = Record<string, Record<string, number>>;
/** One UTC day. A part is missing when no hourly run could read it that day. */
type Day = { checks?: number; downloads?: FileDownloads };
type Month = { days: Record<string, Day> };

const utcDay = (now: number) => new Date(now).toISOString().slice(0, 10);

/**
 * The update checks per UTC day: one number under each day's date ("2026-12-22"), and nothing else.
 * One instance for the whole site. A finished day stays until an hourly run has stored its last number.
 */
export class DailyCount extends DurableObject<Env> {
  async add(now = Date.now()): Promise<void> {
    const day = utcDay(now);
    await this.ctx.storage.put(day, ((await this.ctx.storage.get<number>(day)) ?? 0) + 1);
  }

  /** Every day still held, and always today, so a day without update checks is stored as 0. */
  async counts(now = Date.now()): Promise<Record<string, number>> {
    return { [utcDay(now)]: 0, ...Object.fromEntries(await this.ctx.storage.list<number>()) };
  }

  /** Drops the finished days in `stored`, unless one holds more than was stored. */
  async forget(stored: Record<string, number>, now = Date.now()): Promise<void> {
    const today = utcDay(now);
    for (const [day, count] of await this.ctx.storage.list<number>()) {
      if (day < today && count <= (stored[day] ?? -1)) await this.ctx.storage.delete(day);
    }
  }
}

/** The site's one counter. */
export const updateChecks = (env: Env) => env.DAILY_COUNT.getByName("update-checks");

/** /app/latest.json exactly as the static files answer it, counted in the background when the app got it. */
export async function latestVersion(request: Request, env: Env, ctx: ExecutionContext): Promise<Response> {
  const response = await env.ASSETS.fetch(request);
  // The app's HTTP library names itself like this, so browsers and most bots aren't counted.
  if (request.method === "GET" && response.ok && request.headers.get("user-agent")?.startsWith("ureq/")) ctx.waitUntil(countUpdateCheck(env));
  return response;
}

async function countUpdateCheck(env: Env): Promise<void> {
  try {
    // One limit for everybody, so no address is looked at: a flood of false checks can't use up the Durable Objects' daily allowance,
    // which uploads and passwords need too.
    const { success } = await env.CHECK_LIMITER.limit({ key: "update-checks" });
    if (success) await updateChecks(env).add();
  } catch {
    // Not logged: a log line would be a record of this request. If the counter stays broken, the hourly run fails and Cron Events shows it.
  }
}

/**
 * Stores the update checks of every day the counter holds, and today's downloads per file (null when GitHub didn't answer).
 * Stores all it can, then throws if any part failed. Totals are stored, not additions, so running twice changes nothing.
 */
export async function storeStats(env: Env, downloads: FileDownloads | null, now = Date.now()): Promise<void> {
  const failures: unknown[] = [];
  const days: Record<string, Day> = {};
  try {
    for (const [day, checks] of Object.entries(await updateChecks(env).counts())) days[day] = { checks };
  } catch (e) {
    failures.push(e);
  }
  if (downloads) days[utcDay(now)] = { ...days[utcDay(now)], downloads };

  const stored: Record<string, number> = {};
  for (const month of new Set(Object.keys(days).map((day) => day.slice(0, 7)))) {
    try {
      const saved = await saveMonth(env, month, Object.entries(days).filter(([day]) => day.startsWith(month)));
      for (const [day, { checks }] of Object.entries(saved.days)) if (checks !== undefined) stored[day] = checks;
    } catch (e) {
      failures.push(e);
    }
  }
  if (Object.keys(stored).length) await updateChecks(env).forget(stored).catch((e: unknown) => failures.push(e));
  if (failures.length) throw new Error(`daily numbers: ${failures.map(String).join("; ")}`);
}

/** Merges the days into the month's object and returns it. Written only if nobody changed it meanwhile, or else read and merged again. */
async function saveMonth(env: Env, name: string, days: [string, Day][]): Promise<Month> {
  const key = `${STATS_PREFIX}${name}.json`;
  for (let tries = 0; tries < 5; tries++) {
    const object = await env.REPORTS.get(key);
    const month: Month = object ? await readMonth(key, object) : { days: {} };
    for (const [day, { checks, downloads }] of days) {
      const merged: Day = (month.days[day] ??= {});
      // The count only grows, so the higher number is the later one.
      if (checks !== undefined) merged.checks = Math.max(checks, merged.checks ?? 0);
      if (downloads) merged.downloads = downloads;
    }
    const onlyIf = object ? { etagMatches: object.etag } : new Headers({ "if-none-match": "*" });
    if (await env.REPORTS.put(key, JSON.stringify(month), { onlyIf, httpMetadata: { contentType: "application/json" } })) return month;
  }
  throw new Error(`${key} kept changing`);
}

/** An unreadable month is left as it is rather than replaced, since it may hold a whole month's numbers. */
async function readMonth(key: string, object: R2ObjectBody): Promise<Month> {
  const month = await object.json<Partial<Month> | null>().catch(() => null);
  if (!month?.days || typeof month.days !== "object") throw new Error(`${key} can't be read`);
  return { days: month.days };
}
