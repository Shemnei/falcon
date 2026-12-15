import {bootstrap,evidenceRoutes} from "./fixtures";
import { expect, test, type Page } from "@playwright/test";
import type { DeliveryReport, EvidenceState } from "../src/types";
import { browserTree } from "../src/browser/model";
import { delivery, workspace, rows, workResult } from "./fixtures";

const failed = (error: string, cached = true): EvidenceState => ({
  state: "Failed",
  error,
  last_success: cached ? "2026-11-04T12:00:00Z" : null,
});

async function install(page: Page, report: DeliveryReport) {
  const data = workspace();
  await evidenceRoutes(page,data);
  await page.route("**/api/state", (route) => route.fulfill({ json:bootstrap(data)}));
  await page.route("**/api/query", (route) =>
    route.fulfill({ json: workResult(rows(data)) }),
  );
  await page.route("**/api/delivery/repositories*", (route) =>
    route.fulfill({ json: { repositories: [report] } }),
  );
  return data;
}

test("partial delivery jobs resume without resetting successful components", async ({
  page,
}) => {
  const data = await install(page, delivery());
  data.jobs = [
    {
      source: "GitHub",
      scope: "acme/platform",
      state: "Partial",
      last_success: "2026-11-04T12:00:00Z",
      error: "advisories: alerts forbidden",
    },
  ];
  data.jobs[0].github = {
    component: "Advisories",
    next_due: 0,
    cursor: {
      initialized: false,
      target: null,
      page: 3,
      fetched: 50,
      started: "2026-11-04T12:00:00Z",
    },
  };
  await page.route("**/api/preferences", (route) => {
    data.settings.revision++;
    return route.fulfill({ json: { settings: data.settings } });
  });
  let refresh: unknown;
  await page.route("**/api/sync", (route) => {
    refresh = route.request().postDataJSON();
    return route.fulfill({ status: 202, body: "" });
  });
  await page.goto("/#/work");
  await page.getByRole("button", { name: "Settings", exact: true }).click();
  await page
    .getByRole("tab", { name: "Storage & sync", exact: true })
    .click();
  await expect(
    page.getByText("Incomplete · Advisories: advisories: alerts forbidden"),
  ).toBeVisible();
  await page.getByText("Component progress", { exact: true }).click();
  await expect(page.getByText("Advisories:", { exact: true })).toBeVisible();
  await expect(page.getByText(/page 3 · 50 fetched/)).toBeVisible();
  await page
    .getByRole("button", {
      name: "Retry 1 incomplete scopes",
      exact: true,
    })
    .click();
  await expect
    .poll(() => refresh)
    .toEqual({
      scopes: [{ source: "GitHub", scope: "acme/platform" }],
      full: false,
      retry_failed: true,
    });
});

test("delivery preserves visible cached components and distinguishes failed inventory from no changes", async ({
  page,
}) => {
  const report = delivery();
  report.components.advisories = failed("alerts forbidden");
  report.components.deployments = failed("deployment timeout");
  report.deployments[0].outcome = "Stale";
  for (const entry of [report.upcoming!, ...report.releases]) {
    entry.investigation.coverage = {...entry.investigation.coverage, advisories:report.components.advisories, deployments:report.components.deployments, affected:0, unknown:1};
    entry.matches = [[]];
  }
  report.upcoming!.release.inventory.status = failed("blob timeout");
  report.upcoming!.exposure = ["Unknown"];
  report.releases[0].exposure = ["Unknown"];
  report.upcoming!.investigation.changes = null;
  await install(page, report);
  await page.goto("/#/repos/acme%2Fplatform?tab=Environments");
  await expect(
    page.getByRole("alert").filter({ hasText: "alerts forbidden" }),
  ).toContainText("Stale");
  await expect(
    page.getByRole("alert").filter({ hasText: "deployment timeout" }),
  ).toContainText("cached evidence retained");
  await expect(
    page.getByRole("heading", { name: "production", exact: true }),
  ).toBeVisible();
  await page.locator('.repo-navigation').getByRole("tab", { name: "Releases", exact: true }).click();
  await expect(
    page.getByRole("alert").filter({ hasText: "blob timeout" }),
  ).toBeVisible();
  await page
    .getByText("Dependency changes since latest release", { exact: false })
    .click();
  await expect(
    page.getByText(
      "Dependency changes unavailable: fresh inventories and release baselines required.",
    ),
  ).toBeVisible();
  await expect(page.getByText("No observed dependency changes.")).toHaveCount(
    0,
  );
  await expect(
    page.locator(".release-card").filter({ hasText: "v1.4.0" }),
  ).toBeVisible();
  await page.locator('.repo-navigation').getByRole("tab", { name: "Security", exact: true }).click();
  await page.locator(".advisory-row > summary").first().click();
  await expect(page.getByRole("link", { name: "GHSA-test" })).toBeVisible();
  await expect(page.getByText("No available security alerts.")).toHaveCount(0);
});

test("first-fetch failure is unavailable, successful empty is fresh, and not-fetched stays distinct", async ({
  page,
}) => {
  const report = delivery();
  report.releases = [];
  report.upcoming = null;
  report.deployments = [];
  report.advisories = [];
  report.fixes = [];
  report.components = {
    releases: failed("release timeout", false),
    advisories: failed("alerts forbidden", false),
    deployments: { state: "NotFetched" },
    upcoming: { state: "NotFetched" },
  };
  await install(page, report);
  await page.goto("/#/repos/acme%2Fplatform?tab=Security");
  await expect(
    page.getByRole("alert").filter({ hasText: "alerts forbidden" }),
  ).toContainText("no successful observation");
  await expect(page.getByText("No available security alerts.")).toHaveCount(0);
  await page
    .locator(".repo-navigation")
    .getByRole("tab", { name: "Overview" })
    .click();
  await expect(
    page.getByRole("status").filter({ hasText: "deployments:" }),
  ).toContainText("Not fetched");
  await expect(
    page
      .locator(".delivery-metrics .metric")
      .filter({ hasText: "Security alerts" })
      .locator("strong"),
  ).toHaveText("—");
  for (const name of [
    "releases",
    "advisories",
    "deployments",
    "upcoming",
  ] as const)
    report.components[name] = {
      state: "Fresh",
      observed_at: "2026-11-05T12:00:00Z",
    };
  await page.reload();
  await expect(page.getByRole("alert")).toHaveCount(0);
  await expect(
    page
      .locator(".delivery-metrics .metric")
      .filter({ hasText: "Security alerts" })
      .locator("strong"),
  ).toHaveText("00");
  await page.locator('.repo-navigation').getByRole("tab", { name: "Security", exact: true }).click();
  await expect(page.getByText("No available security alerts.")).toBeVisible();
});

test("hierarchy carries collection and inventory errors through release and dependency nodes", () => {
  const report = delivery();
  report.components.releases = failed("release timeout");
  report.components.advisories = failed("alerts forbidden");
  report.releases[0].release.inventory.status = failed("blob timeout");
  const tree = browserTree(workspace(), [report]);
  const nodes = [...tree.nodes.values()];
  const release = nodes.find(
    (n) => n.kind === "Release" && n.title === "v1.4.0",
  )!;
  expect(release.subtitle).toContain("release timeout");
  expect(release.subtitle).toContain("blob timeout");
  expect(
    release.facts.find((f) => f.label === "Inventory status")?.value,
  ).toContain("Stale");
  const dependency = nodes.find(
    (n) => n.kind === "Dependency" && release.children.includes(n.id),
  )!;
  expect(dependency.subtitle).toContain("blob timeout");
  expect(
    dependency.facts.find((f) => f.label === "Inventory commit")?.value,
  ).toBe("abc123");
  expect(nodes.find((n) => n.kind === "Security advisory")?.subtitle).toContain(
    "alerts forbidden",
  );
});

test("failed discovery leaves candidate comparisons visible but unconfirmed", async ({ page }) => {
  const report = delivery();
  report.components.releases = failed("release timeout");
  for (const entry of [report.upcoming!, ...report.releases]) {
    entry.investigation.membership_status = report.components.releases;
    entry.investigation.cached_prs = entry.investigation.prs!;
    entry.investigation.prs = null;
  }
  const data = await install(page, report);
  await page.goto("/#/repos/acme%2Fplatform?tab=Releases");
  const card = page.locator(".release-card.upcoming");
  await expect(card.getByText("Cached comparison")).toBeVisible();
  await expect(card.getByRole("alert")).toContainText("release timeout");
  await expect(card.locator(".included-work")).toContainText("Implement release inspection");
  const tree = browserTree(bootstrap(data), [report], [], data.data.snapshot);
  const candidate = [...tree.nodes.values()].find((n) => n.kind === "Release" && n.title === "main")!;
  expect(candidate.subtitle).toContain("release timeout");
  expect(candidate.children.some((id) => tree.nodes.get(id)?.kind === "Pull request")).toBe(false);
});

test("resolved commit and retained inventory provenance remain distinct", async ({
  page,
}) => {
  const report = delivery();
  const candidate = report.upcoming!.release;
  candidate.resolved_commit.value.sha = "current-resolved-sha";
  candidate.inventory.value.commit = "retained-inventory-sha";
  candidate.inventory.status = failed("current commit blob unavailable");
  await install(page, report);
  await page.goto("/#/repos/acme%2Fplatform?tab=Releases");
  const card = page.locator(".release-card.upcoming");
  await expect(
    card.getByText("Resolved commit: current-resolved-sha"),
  ).toBeVisible();
  await expect(
    card.getByText("Inventory commit: retained-inventory-sha"),
  ).toBeVisible();
  await expect(card.getByRole("alert")).toContainText(
    "current commit blob unavailable",
  );
  const tree = browserTree(workspace(), [report]);
  const release = [...tree.nodes.values()].find(
    (n) => n.kind === "Release" && n.title === "main",
  )!;
  expect(release.facts.find((f) => f.label === "Resolved commit")?.value).toBe(
    "current-resolved-sha",
  );
  expect(release.facts.find((f) => f.label === "Inventory commit")?.value).toBe(
    "retained-inv",
  );
  candidate.resolved_commit.status = failed("ref no longer accessible");
  await page.reload();
  await expect(
    card.getByRole("alert").filter({ hasText: "Commit resolution" }),
  ).toContainText("cached evidence retained");
  const stale = [...browserTree(workspace(), [report]).nodes.values()].find(
    (n) => n.kind === "Release" && n.title === "main",
  )!;
  expect(stale.subtitle).toContain("ref no longer accessible");
});
