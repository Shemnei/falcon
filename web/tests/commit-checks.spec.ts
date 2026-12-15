import { expect, test } from "@playwright/test";
import { bootstrap, evidenceRoutes, metrics, workspace } from "./fixtures";
import type { CheckRow, CiSummary } from "../src/types";

test("the failed status opens its evidence in current and historical details", async ({
  page,
}) => {
  const data = workspace();
  const item = data.data.snapshot.items[3];
  const id = encodeURIComponent(item.id);
  const external: CheckRow = {
    source: "CommitStatus",
    name: "external CI",
    status: "ERROR",
    outcome: "Failed",
    url: "https://ci.example/job/123",
  };
  item.ci = { outcome: "Failed", total: 1, failures: [external.name] };
  item.checks = [external];
  item.head = "current-B";
  const historical = structuredClone(data);
  const old = historical.data.snapshot.items[3];
  old.head = "historical-A";
  old.checks!.push({
    source: "CheckRun",
    name: "unit",
    status: "SUCCESS",
    outcome: "Passed",
    url: null,
  });
  old.ci!.total = 2;
  await evidenceRoutes(page, data);
  await page.route("**/api/state", (r) => r.fulfill({ json: bootstrap(data) }));
  await page.route("**/api/metrics?*", (r) =>
    r.fulfill({ json: metrics(historical) }),
  );
  for (const [path, head, count] of [
    [`items/${id}`, item.head, 1],
    [`metrics?item=${id}&full=1`, old.head, 2],
  ] as const) {
    await page.goto(`/#/${path}`);
    await page
      .getByRole("button", { name: "View checks: Failed: external CI" })
      .click();
    const checks = page.locator(".pr-checks");
    await expect(checks).toContainText(head);
    await expect(checks.locator(".pr-check")).toHaveCount(count);
    await expect(checks).toContainText("Commit status");
    await expect(
      checks.getByRole("link", { name: "Open external CI status" }),
    ).toHaveAttribute("href", external.url!);
  }
});

test("non-passing and missing checks retain distinct summaries and drilldowns", async ({
  page,
}) => {
  const data = workspace();
  const cases: [CiSummary["outcome"], string, string][] = [
    ["Pending", "Pending", "QUEUED"],
    ["Cancelled", "Cancelled", "CANCELLED"],
    ["Skipped", "Skipped / neutral", "NEUTRAL"],
    ["Incomplete", "Checks incomplete", "Results may be partial"],
    ["Unavailable", "Checks unavailable", "API unreachable"],
    ["Empty", "No checks", "No check runs or commit statuses"],
  ];
  for (const [i, [outcome, , text]] of cases.entries()) {
    const item = data.data.snapshot.items[i];
    item.checks =
      outcome === "Empty" || outcome === "Unavailable"
        ? []
        : [
            {
              source: "CheckRun",
              name: "unit",
              status: outcome === "Incomplete" ? "SUCCESS" : text,
              outcome: outcome === "Incomplete" ? "Passed" : outcome,
              url: null,
            },
          ];
    item.ci = { outcome, total: item.checks.length, failures: [] };
    if (outcome === "Unavailable") item.check_error = text;
  }
  await evidenceRoutes(page, data);
  await page.route("**/api/state", (r) => r.fulfill({ json: bootstrap(data) }));
  for (const [i, [outcome, label, text]] of cases.entries()) {
    await page.goto(
      `/#/items/${encodeURIComponent(data.data.snapshot.items[i].id)}`,
    );
    await page
      .getByRole("button", { name: `View checks: ${label}`, exact: true })
      .click();
    await expect(page.locator(".pr-checks")).toContainText(text);
    if (outcome === "Incomplete")
      await expect(page.locator(".pr-check")).toContainText("SUCCESS");
  }
});
