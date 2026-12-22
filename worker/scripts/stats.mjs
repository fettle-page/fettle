// Prints the daily records the Worker keeps in R2 (src/stats.ts): the app's update checks and GitHub's downloads per release file.
// Usage: node scripts/stats.mjs
//        with CLOUDFLARE_API_TOKEN (needs only Workers R2 Storage: Read) and CLOUDFLARE_ACCOUNT_ID in the environment.
import { statsTable } from "./stats-table.mjs";

const PREFIX = "site/stats/";
const { CLOUDFLARE_API_TOKEN: token, CLOUDFLARE_ACCOUNT_ID: account } = process.env;
if (!token || !account) {
  console.error("Set CLOUDFLARE_API_TOKEN and CLOUDFLARE_ACCOUNT_ID first.");
  process.exit(1);
}

/** Reads from the reports bucket through Cloudflare's API. The bucket is in R2's EU jurisdiction, so every request has to say so. */
async function r2(path) {
  const res = await fetch(`https://api.cloudflare.com/client/v4/accounts/${account}/r2/buckets/fettle-reports/objects${path}`, {
    headers: { authorization: `Bearer ${token}`, "cf-r2-jurisdiction": "eu" },
  });
  if (!res.ok) {
    const problem = await res.json().catch(() => null);
    console.error(`Cloudflare answered ${res.status}: ${problem?.errors?.map((e) => e.message).join("; ") || res.statusText}`);
    process.exit(1);
  }
  return res.json();
}

// One small object per month, so one page of 1000 is over 80 years.
const { result } = await r2(`?prefix=${PREFIX}&per_page=1000`);
const months = await Promise.all(result.map(({ key }) => r2(`/${key}`)));
const days = Object.assign({}, ...months.map((month) => month.days));
if (Object.keys(days).length === 0) console.log("Nothing stored yet: the first numbers come with the Worker's next hourly run.");
else console.log(`${statsTable(days)}\n\nEach day's numbers are from its last hourly run; today's are still growing.`);
