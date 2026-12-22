import type { Facts } from "@fettle/report-schema";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { Receipt } from "../src/Receipt.tsx";
import { model, nvme, ok, status, storage, startup } from "./helpers/report.ts";

const uptime = (seconds: number, locale = "en") => {
  const facts: Facts = { windows: ok({ uptime_seconds: seconds }) };
  const windows = model(facts, locale).sections.find((s) => s.id === "windows");
  return windows?.details[0]?.rows.find((r) => r.label.startsWith(locale === "en" ? "Since" : "Dall"))?.value;
};

describe("receipt details", () => {
  it("uptime under an hour, one hour, and plural hours read naturally", () => {
    expect(uptime(1200)).toBe("under an hour");
    expect(uptime(3600)).toBe("1 hour");
    expect(uptime(7200)).toBe("2 hours");
    expect(uptime(1200, "it")).toBe("meno di un'ora");
    expect(uptime(3600, "it")).toBe("1 ora");
  });

  it("each details fold is named after its section for screen readers", () => {
    const html = renderToStaticMarkup(<Receipt model={model({ storage: storage([nvme(3)]), startup: startup(3) })} />);
    expect(html).toMatch(/<summary>details<span class="sr-only">: Storage<\/span><\/summary>/);
    expect(html).toMatch(/<summary>details<span class="sr-only">: Startup<\/span><\/summary>/);
  });

  it("the receipt is labelled by its summary heading, not a repeated aria-label", () => {
    const html = renderToStaticMarkup(<Receipt model={model({ storage: storage([nvme(3)]) })} />);
    expect(html).not.toMatch(/<article[^>]*aria-label=/);
    const id = /<article[^>]*aria-labelledby="([^"]+)"/.exec(html)?.[1];
    expect(id).toBeTruthy();
    expect(html).toContain(`<h2 id="${id}">`);
  });

  it("a partial scan is stamped as partial, not checked", () => {
    const m = model({ storage: status("failed") });
    expect(m.tone).toBe("partial");
    expect(m.labels.stamp).toBe("Partial");
    expect(model({ storage: status("failed") }, "it").labels.stamp).toBe("Parziale");
    expect(model({ storage: storage([nvme(3)]) }).labels.stamp).toBe("Checked");
  });

  it("draws the devices, crashes and network sections with their lines and details", () => {
    const facts: Facts = {
      devices: ok({ items: [{ name: "Example Controller", code: 28 }] }),
      crashes: ok({ blue_screens: 2, unexpected_shutdowns: 1, last: "2026-10-01", days: 30 }),
      network: ok({ adapters: [{ name: "Example NIC", kind: "ethernet" as const, link_mbps: 100 }] }),
    };
    const html = renderToStaticMarkup(<Receipt model={model(facts)} />);
    const ids = [...html.matchAll(/data-section="([a-z]+)"/g)].map((m) => m[1]);
    expect(ids.slice(-3)).toEqual(["devices", "crashes", "network"]);
    expect(html).toContain("Windows has a problem with Example Controller.");
    expect(html).toContain('<p class="group-title">Example Controller</p>');
    // A note can carry a next step too, drawn like any other.
    expect(html).toContain("Try another cable first.");
    expect(renderToStaticMarkup(<Receipt model={model({})} />)).not.toMatch(/data-section="(devices|crashes|network)"/);
  });
});
