import { expect, test } from "@playwright/test";

test("zoom keeps the delivery inspector readable and keyboard dismissal restores its row", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/");
  const service = page.getByRole("row").filter({ hasText: "falcon-demo/api" });
  await service.press("Space");
  const panel = page.getByRole("complementary", { name: "Inspector" });
  await panel
    .getByRole("separator", { name: "Resize inspector" })
    .press("ArrowLeft");
  await page.evaluate(() => (document.documentElement.style.zoom = "2"));
  await expect(
    panel.getByRole("button", { name: "Close inspector" }),
  ).toBeInViewport();
  await expect
    .poll(() => panel.evaluate((el) => el.clientWidth))
    .toBeGreaterThanOrEqual(450);
  await page.keyboard.press("Escape");
  await expect(service).toBeFocused();
});

test("return from a cross-service blocker to the same relationship and scroll position", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1250, height: 690 });
  await page.goto("/");
  const nav = page.getByRole("navigation", { name: "Main navigation" });
  await expect(nav.getByRole("group").first()).toHaveAccessibleName("Delivery");
  await expect(
    nav
      .getByRole("group", { name: "Dependencies & security" })
      .getByRole("button", { name: "Blockers" }),
  ).toBeVisible();
  await page
    .getByRole("button", { name: "Cross-service dependencies" })
    .press("Enter");
  const api = page.locator('[data-record="github:falcon-demo/api#42"]');
  await api.press("Space");
  const panel = page.getByRole("complementary", { name: "Inspector" });
  await expect(panel.locator(".detail-key")).toHaveText("falcon-demo/api#42");
  await expect(page.locator(".react-flow__minimap")).toBeHidden();
  await page.keyboard.press("F6");
  await expect(
    panel.getByRole("link", { name: "Open in GitHub" }),
  ).toBeFocused();
  await panel.getByRole("tab", { name: "Overview" }).press("End");
  const relationships = panel.getByRole("tab", { name: /Relationships/ });
  const blocker = panel
    .getByRole("row")
    .filter({ hasText: "auth#31" })
    .filter({ hasText: "@merged" });
  await expect(blocker).toContainText("Not satisfied");
  const before = page.url();
  const position = () =>
    panel.evaluate((el) => [
      el.querySelector(".detail-body")?.scrollTop,
      el.querySelector(".table-wrap")?.scrollLeft,
    ]);
  await blocker.focus();
  await panel.evaluate((el) => {
    el.querySelector(".detail-body")!.scrollTop = 149;
    el.querySelector(".table-wrap")!.scrollLeft = 220;
  });
  await expect.poll(position).toEqual([149, 220]);
  await page.keyboard.press("Space");
  await panel
    .getByRole("button", { name: /View checks: Failed/ })
    .press("Enter");
  await expect(
    panel.getByRole("link", { name: "Open integration tests status" }),
  ).toHaveAttribute(
    "href",
    "https://github.com/falcon-demo/auth/pull/31/checks",
  );
  await panel
    .getByRole("button", { name: "Previous inspection" })
    .press("Enter");
  await expect(page).toHaveURL(before);
  await expect(relationships).toHaveAttribute("aria-selected", "true");
  await expect(api).toHaveAttribute("aria-selected", "true");
  await expect(blocker).toBeFocused();
  await expect.poll(position).toEqual([149, 220]);
  await page.keyboard.press("Escape");
  await expect(api).toBeFocused();
  await page.goto(before);
  await page.reload();
  await expect(blocker).toContainText("Not satisfied");
});

test("package matches and advisory exposure link to the observed manifest commit", async ({
  page,
}) => {
  await page.goto("/#/dependencies?view=table");
  await page.getByRole("row").filter({ hasText: "Consumes" }).first().click();
  const panel = page.getByRole("complementary", { name: "Inspector" });
  await expect(panel).toContainText("does not establish a release requirement");
  await expect(panel).toContainText("Inventory: Fresh");
  await expect(panel.getByRole("link", { name: /bun.lock/ })).toHaveAttribute(
    "href",
    /falcon-demo\/web\/blob\/[0-9a-f]{40}\/bun.lock$/,
  );
  await page.goto("/#/security?kind=published");
  await page
    .getByRole("row")
    .filter({ has: page.getByText("Affected", { exact: true }) })
    .filter({ hasText: "lodash" })
    .first()
    .click();
  await expect(panel).toContainText("Resolved 4.17.20");
  await expect(panel).toContainText("Vulnerable: <4.17.21");
  await expect(
    panel.getByRole("link", { name: "GHSA-demo-web" }),
  ).toHaveAttribute("href", "https://example.invalid/advisories/demo-web");
  const sha = await panel
    .locator('.release-refs a[href*="/commit/"]')
    .innerText();
  await expect(panel.getByRole("link", { name: /bun.lock/ })).toHaveAttribute(
    "href",
    new RegExp(`/blob/${sha}[a-f0-9]+/bun.lock$`),
  );
});

test("PR state hours and size bands open their own historical evidence", async ({
  page,
}) => {
  await page.goto(
    "/#/metrics?tab=Pull+requests&start=2026-10-18&end=2026-11-17&developer=",
  );
  await page.getByRole("button", { name: /Ready to merge.*PRs/ }).click();
  const evidence = page.locator(".pr-evidence");
  await expect(evidence).toContainText("passing CI and CLEAN");
  await expect(evidence).toContainText("5 matching PRs");
  await expect(evidence.locator("tbody tr")).toHaveCount(5);
  await page.getByRole("button", { name: "100–499" }).click();
  await expect(evidence).toContainText("1/1 timed");
  await expect(evidence.locator("tbody tr")).toHaveCount(1);
  await evidence.locator("tbody tr").first().click();
  const panel = page.getByRole("complementary", { name: "Inspector" });
  await expect(panel).toContainText(/Observed: .*2026/);
  await expect(
    panel.getByRole("link", { name: "Open in GitHub" }),
  ).toHaveAttribute("href", /\/pull\/\d+$/);
  await page.goto("/#/metrics?tab=Reviews&start=2031-02-01&end=2031-02-14");
  await expect(
    page.getByText(/Missing data does not establish zero activity/),
  ).toBeVisible();
});
