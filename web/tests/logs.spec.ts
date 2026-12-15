import { expect, test } from "@playwright/test";

test("settings reads and filters persisted server events", async ({ page }) => {
  await page.goto("/#/settings/logs");
  await expect(page.getByRole("tab", { name: "Logs" })).toHaveAttribute(
    "aria-selected",
    "true",
  );
  await expect(page.locator(".log-file code")).toContainText(
    /falcon\..*\.jsonl/,
  );
  const event = page
    .getByRole("button", { name: "Server starting", exact: true })
    .first();
  await event.click();
  await expect(page.locator(".log-details")).toContainText("timestamp");
  await page.getByRole("button", { name: "Filters", exact: true }).click();
  await page.getByRole("menuitemradio", { name: "ERROR" }).click();
  await expect(event).toHaveCount(0);
});

test("run lookup and event details work in a narrow layout", async ({
  page,
}) => {
  await page.setViewportSize({ width: 650, height: 900 });
  await page.route("**/api/logs", (route) =>
    route.fulfill({
      json: {
        path: "/logs/example.jsonl",
        entries: [
          {
            timestamp: "2026-12-12T10:07:55Z",
            level: "INFO",
            target: "falcon::sync",
            span: { run_id: "8-37", trigger: "manual" },
            fields: { message: "Refresh started", jobs: 0 },
          },
          {
            timestamp: "2026-12-12T10:07:54Z",
            level: "WARN",
            target: "falcon::sync",
            fields: { message: "Refresh interrupted" },
          },
        ],
      },
    }),
  );
  await page.goto("/#/settings/logs");
  await page
    .getByRole("textbox", { name: "Search logs" })
    .or(page.getByRole("combobox", { name: "Search logs" }))
    .fill("8-37");
  await expect(page.getByText("0 jobs", { exact: true })).toBeVisible();
  await expect(page.getByText("Refresh interrupted")).toHaveCount(0);
  await expect(page.locator("th.log-time")).toBeHidden();
  await page.getByRole("button", { name: "Refresh started" }).click();
  await expect(page.locator(".log-details")).toContainText("8-37");
});
