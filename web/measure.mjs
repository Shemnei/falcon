// Run by the offline organization load test, against the production UI.
import { chromium } from "@playwright/test";
import assert from "node:assert/strict";

const base = `http://127.0.0.1:${process.argv[2]}`;
const browser = await chromium.launch({
  executablePath: process.env.FALCON_BROWSER,
});
console.log("Chromium", browser.version());
try {
  const context = await browser.newContext();
  const overview = await context.newPage();
  const storage = await context.newPage();
  const stats = new Map();
  const bodies = [];
  context.on("response", (response) => {
    const path = new URL(response.url()).pathname;
    if (!path.startsWith("/api/") || path === "/api/events") return;
    const stat = stats.get(path) ?? { requests: 0, bytes: 0 };
    stats.set(path, stat);
    stat.requests++;
    bodies.push(
      response
        .request()
        .sizes()
        .then((size) => {
          stat.bytes += size.responseBodySize;
        }),
    );
  });
  const load = async (page, route, locator) => {
    const start = performance.now();
    await page.goto(`${base}/#/${route}`);
    await locator.waitFor({ timeout: 90000 });
    console.log(route, "usable ms", Math.round(performance.now() - start));
  };
  await Promise.all([
    load(overview, "repos/org%2Frepo-0", overview.locator(".work-ref").first()),
    load(
      storage,
      "settings/storage",
      storage.getByText("Up to date", { exact: true }).first(),
    ),
  ]);
  await Promise.all(bodies);
  console.log("initial API", stats);
  assert.equal(stats.get("/api/evidence")?.requests, 1);
  assert.ok(stats.get("/api/delivery/repositories").bytes < 128 * 1024);
  assert.ok(stats.get("/api/sync/jobs").bytes < 64 * 1024);
  stats.clear();
  const concurrent = async (name, endpoint, check) => {
    const times = [];
    let bytes = 0;
    for (let i = 0; i < 10; i++) {
      const start = performance.now();
      const response = await fetch(`${base}/api/${endpoint(i)}`);
      assert.equal(response.status, 200);
      const payload = await response.arrayBuffer();
      times.push(Math.round(performance.now() - start));
      bytes += payload.byteLength;
      check(JSON.parse(new TextDecoder().decode(payload)));
    }
    times.sort((a, b) => a - b);
    console.log(
      name,
      "requests/bytes/p50/p95 ms",
      times.length,
      bytes,
      times[4],
      times[9],
    );
  };
  await Promise.all([
    fetch(`${base}/benchmark`, { method: "POST" }).then((r) =>
      assert.equal(r.status, 200),
    ),
    storage.getByText("Benchmark Failed", { exact: true }).first().waitFor(),
    concurrent(
      "activity",
      (i) =>
        `metrics?start=2026-10-${10 + i}&end=2026-11-${String(8 + i).padStart(2, "0")}&dimension=Pull+requests`,
      (report) => {
        const pulls = report.pull_requests;
        assert.equal(
          Object.values(pulls.repositories).reduce((sum, r) => sum + r.prs, 0),
          pulls.total.prs,
        );
        assert.equal(pulls.total.prs, 250000);
        assert.equal(pulls.rows.length, 50);
      },
    ),
    concurrent(
      "overview",
      () => "delivery/repositories?repo=org%2Frepo-0",
      (report) => {
        const repo = report.repositories[0];
        assert.equal(repo.upcoming.investigation.previous, "v200");
        assert.equal(repo.upcoming.investigation.prs.length, 10);
      },
    ),
    concurrent(
      "matrix",
      () => "delivery/matrix?repo=org%2Frepo-0",
      (report) => assert.equal(report.rows[0].previous, "v200"),
    ),
  ]);
  await overview
    .getByText(/Refreshed integration/)
    .first()
    .waitFor({ timeout: 90000 });
  await storage
    .getByText("Benchmark Succeeded", { exact: true })
    .first()
    .waitFor();
  await Promise.all(bodies);
  console.log("refresh API", stats);
  assert.ok(stats.get("/api/sync/jobs").bytes < 4096);
  assert.equal(stats.get("/api/evidence")?.requests, 1);
  for (const page of [overview, storage]) {
    const session = await context.newCDPSession(page);
    console.log(
      page.url(),
      "JS heap bytes",
      (await session.send("Runtime.getHeapUsage")).usedSize,
    );
  }
} finally {
  await browser.close();
}
