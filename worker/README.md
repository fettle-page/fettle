# Fettle share Worker

One Cloudflare Worker serves the share links:

- `POST /api/reports` takes `{ expires?, password?, report }`. It validates the report against `@fettle/report-schema` (unknown fields are dropped; every text field, number and list has its own limit from the Rust types, and anything outside them is refused with `invalid_report`), stores it in R2 and returns `{ id, url, deleteUrl, deleteToken, expiresAt, locked }`.
  - **Limits:** uploads are capped at 64 KiB (the largest real report is about 4 KB), 10 per minute per IP, and 100 a day (UTC) per IPv4 address or IPv6 /48, counted in a Durable Object (`UploadBudget`) named by a SHA-256 of the address and the day. Share pages (`/r/:id`), `GET /api/reports/:id` and `DELETE /api/reports/:id` share a cap of 60 a minute per IP, and unlock requests at 20 a minute per IP, checked before anything is read from R2.
  - **Expiry:** `7d`, `30d` (default) or `1y`.
- `GET /api/reports/:id` returns `{ report, expiresAt }`. A password-protected report answers `401 password_required` instead.
- `POST /api/reports/:id/unlock` takes `{ password, locale? }` and returns the finished receipt, built here with the Rust brain in that language (`en` unless `locale` is `it`): `{ model, expiresAt }`. Wrong guesses are capped per report at 10 a minute, per visitor (IPv4 address, or IPv6 /48, since one person can easily get a /48) at 20 a day (UTC), and per report at 500 a day across all visitors, counted globally in a Durable Object (`UnlockGuard`). Visitors are stored only as a hash salted with a random key that is replaced, with every count, when the day ends. Past a daily cap the answer is a 429 whose `retry-after` runs to midnight UTC, and the share page says how long that is ("Try again in about 10 hours"). Requests are also capped at 20 a minute per IP. Passwords are 8–128 characters. A right password also returns a 24-hour `pass` and `passExpiresAt` (`UnlockGuard` keeps only a hash); sending `{ pass, locale? }` instead reopens the receipt without counting as a guess and renews the pass for another 24 hours (never past the report's expiry), returning it with its new `passExpiresAt`, so a burst of wrong guesses can't lock out people who already opened it.
- `DELETE /api/reports/:id` deletes a report. It needs `Authorization: Bearer <deleteToken>`.
- `/r/:id` serves the share page (`apps/web`, page `/share`) with Open Graph tags filled in. For a readable report the Worker builds the receipt model once, draws the page with React (`@fettle/web/share-render`) and inlines the model, so the receipt arrives with the HTML and the browser hydrates it. The language comes from `?lang=` or `Accept-Language`. `/r/:id/delete` serves the delete page.
- The share page's CSP allows its inline stylesheet and early theme script by SHA-256; the Worker reads the hashes from the built shell (cached per isolate).

It also fills in the download count on the home and download pages (`src/downloads.ts`): GitHub's own total for the installer and the zip of every published release. A Cron Trigger runs the Worker once an hour (at minute 17); it asks GitHub and stores the count in R2 as `site/download-count.json`. A page reads the count from its isolate's memory (read again from R2 in the background after 10 minutes), or else from its data centre's cache (the Cache API, where a page that read R2 leaves a copy for five minutes, so the data centre's other isolates find it in milliseconds), or else from R2, waiting 300 ms at most (the read then carries on in the background), and never waits on GitHub. If GitHub fails, the last stored count stays and that hourly run is marked failed in the Worker's Cron Events (an expired `GITHUB_TOKEN` shows up there). Before the first hourly run (or if someone deletes it) the object is missing; the first page that finds nothing then asks GitHub in the background and stores the answer, and its own line stays hidden. These pages' ETag is made from the page and the count together, so a browser that has both already gets a short 304 instead of the page, and never keeps an old count. Visitors' browsers never contact GitHub, and nothing about visitors is stored.

## Daily numbers

Two small records show whether the app is really used over time (`src/stats.ts`):

- **Update checks:** how many times per UTC day the app got `/app/latest.json`. The Worker runs first on that address, returns the static file's answer unchanged, and adds one in the background to that day's number in a Durable Object (`DailyCount`, one instance). Only successful GET requests whose User-Agent starts with `ureq/` (the app's HTTP library) count, so browsers and most bots don't. At most 30 a minute are counted in each data centre, whoever asks, so a flood of false checks can't use up the Durable Objects' daily allowance; the app gets its answer either way. Nothing about the request is kept or logged: no address, country, User-Agent, version or time of day. It is a number of checks, not of people: the app asks once when first opened and then at most once a day by default (or hourly or weekly, if the user chose so).
- **Downloads:** GitHub's total so far for each published release's installer and zip (tag, file name, number), from the answer the hourly run already gets for the download count. Checksums and drafts are left out, as in that count.

The hourly run writes both to R2, one object per month: `site/stats/2026-12.json` holds `{ "days": { "2026-12-22": { "checks": 12, "downloads": { "v1.1.0": { "Fettle-Setup-1.1.0.exe": 5 } } } } }`. It stores totals, so running twice changes nothing. The first run after midnight UTC stores the finished day's last update checks, and only then does the Durable Object drop that day. A day's downloads are those of its last run (23:17 UTC). If GitHub fails, the update checks are still stored, and the other way round; the run is marked failed in Cron Events either way.

No page or API shows the numbers. To read them, with `CLOUDFLARE_API_TOKEN` (Workers R2 Storage: Read is enough) and `CLOUDFLARE_ACCOUNT_ID` in the environment:

```sh
node worker/scripts/stats.mjs     # one line per day: update checks, downloads, and the change per file since the day before
```

## How it stores things

- **IDs** are one letter for the expiry (`w`, `m`, `y`) followed by 16 random characters.
- **R2 keys** are `<expiry>/<id>`. The other keys, `site/download-count.json` (the download count) and `site/stats/<month>.json` (the daily numbers), sit outside the report prefixes, so no report or lifecycle rule can touch them.
- **Custom metadata** holds the expiry, a SHA-256 hash of the delete token and, for protected reports, a hash of the password: PBKDF2 over an HMAC-SHA256 of it keyed with the `PASSWORD_PEPPER` secret, marked `pwV: "2"`. Links made before 1.0.4 keep their plain PBKDF2 hash, with no `pwV`, and still open with it; any other `pwV` opens nothing (404). Neither the token nor the password is stored.
- **Expiry** is checked by the Worker on every read; R2 lifecycle rules only clean up afterwards.
- **URLs** are built from the request's own origin, so the code has no domain in it.

## Local development

```sh
npm run dev:share                 # builds apps/web (the whole site), then runs wrangler dev on http://localhost:8787
node worker/scripts/seed.mjs      # uploads a test report and prints its links
node worker/scripts/seed.mjs --password hunter22
node worker/scripts/seed.mjs --file target/scan.json   # a report saved by fettle-collect
npm test -w @fettle/worker        # runs in workerd with local R2 and rate limiting
```

The worker's tests run on vitest 5, like the other workspaces, with vitest's module cache turned off (`fsModuleCache: false` in `vitest.config.ts`). With the cache on, `@cloudflare/vitest-plugin` 1.13.2 fails to load most test files with "SyntaxError: Invalid or unexpected token" (checked 2026-12-22 on Windows, which CI also uses). Try removing the setting when a newer plugin is out.

R2 and the rate limiters are simulated locally; nothing touches a Cloudflare account.

Uploads need the `ADDRESS_PEPPER` secret, and share passwords need `PASSWORD_PEPPER` (see Deploy); without them they answer 503 `unavailable`. For `wrangler dev`, put the lines `ADDRESS_PEPPER=<any long random text>` and `PASSWORD_PEPPER=<other long random text>` in `worker/.dev.vars` (git-ignored). The tests set their own.

## Cloudflare setup (done 2026-10-10)

- R2 bucket `fettle-reports`, in the **EU jurisdiction** (shared receipts stay in EU data centres). Lifecycle rules delete `7d/` after 7 days, `30d/` after 30 days and `1y/` after 365 days. The Worker also refuses expired links on every read; the rules only clean up. Keep any new rule to those prefixes: `site/` holds the download count and the daily numbers.
- Rate limiters have their own `namespace_id`s (unique across the account). They count per data centre, so they only bound cost; the global password cap is `UnlockGuard`.
- The Worker serves only on the custom domain `fettle.page` (attached on deploy). `workers_dev` and preview URLs are off.
- Zone `fettle.page`: full (strict) TLS, minimum TLS 1.2, HTTP/3, Early Hints, and browser cache left to the site's own headers. Everything that rewrites HTML or adds scripts or cookies is off: email obfuscation, Rocket Loader, automatic HTTPS rewrites, Bot Fight Mode, Web Analytics and Speed Brain. Turning any of them on would break the strict CSP or the site's no-cookies promise.
- `www.fettle.page` redirects (301) to `https://fettle.page` with an edge redirect rule.
- Mail is Fastmail (MX, SPF, DKIM and a monitor-only DMARC record, each commented in the DNS).

## Deploy

`npm run deploy -w @fettle/worker` (it rebuilds the site, then runs `wrangler deploy`). The deploy also sets the hourly Cron Trigger from `wrangler.jsonc`. A deploy that adds a Durable Object class (a new entry under `migrations`) can't be rolled back to a version from before it.

Secrets, set once with `wrangler secret put <name>` (each put redeploys):
- `ADDRESS_PEPPER` (required): long random text, mixed into the name of each address's daily upload budget so the name can't be worked back to an IP. Without it, uploads are refused (503) and a loud `address_pepper_missing` line is logged. Changing it only resets that day's upload counts.
- `PASSWORD_PEPPER` (required for share passwords): other long random text, mixed into every new share password's hash, so a copy of the stored reports isn't enough to start guessing passwords. Without it, uploads with a password and password unlocks of links made since 1.0.4 are refused (503), without counting as a guess, and a loud `password_pepper_missing` line is logged; links without a password, older links and 24-hour passes keep working. Never change or lose it: links made with the old value could no longer be opened with their password.
- `GITHUB_TOKEN` (optional): a read-only token for the download count.

Deploy the site with each app release: `/app/latest.json` follows `published` in `apps/web/src/release.ts`.
