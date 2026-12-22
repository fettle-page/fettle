// Types `exports` from "cloudflare:workers" as this Worker's own module (wrangler types leaves it empty).
declare namespace Cloudflare {
  interface GlobalProps {
    mainModule: typeof import("../src/index.ts");
  }
}

// Plain JavaScript, run by Node (scripts/stats.mjs).
declare module "*/stats-table.mjs" {
  export function statsTable(days: Record<string, object>): string;
}

declare module "*?raw" {
  const text: string;
  export default text;
}
