// The table scripts/stats.mjs prints, from the days stored by src/stats.ts.

const flat = (downloads) => Object.entries(downloads).flatMap(([tag, files]) => Object.entries(files).map(([name, count]) => [`${tag} ${name}`, count]));

/** `days`: { "2026-12-22": { checks?, downloads?: { tag: { file: total } } } }. "?" marks what no hourly run could read that day. */
export function statsTable(days) {
  const rows = [["Day (UTC)", "Update checks", "Downloads", "Change per file since the day before"]];
  let before;
  for (const day of Object.keys(days).sort()) {
    const { checks, downloads } = days[day];
    let total = "?";
    let change = "?";
    if (downloads) {
      const files = flat(downloads);
      total = files.reduce((sum, [, count]) => sum + count, 0);
      const old = new Map(before ? flat(before.downloads) : []);
      const changed = files.map(([file, count]) => [file, count - (old.get(file) ?? 0)]).filter(([, by]) => by !== 0);
      change = !before ? "first day" : changed.map(([file, by]) => `${file} ${by > 0 ? "+" : ""}${by}`).join(", ") || "none";
      // The day before has no download numbers: say which day this compares with.
      if (before && Date.parse(day) - Date.parse(before.day) !== 86_400_000) change += ` (since ${before.day})`;
      before = { day, downloads };
    }
    rows.push([day, String(checks ?? "?"), String(total), change]);
  }
  const widths = [0, 1, 2].map((i) => Math.max(...rows.map((row) => row[i].length)));
  return rows.map(([day, checks, total, change]) => [day.padEnd(widths[0]), checks.padStart(widths[1]), total.padStart(widths[2]), change].join("  ")).join("\n");
}
