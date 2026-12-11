import { test, expect } from "@playwright/test";

test("review timing and diff size drill down to seeded review evidence", async ({
  page,
}) => {
  await page.goto(
    "/#/metrics?tab=Pull%20requests&start=2026-10-18&end=2026-11-17",
  );
  await expect(
    page.getByRole("heading", { name: "Review activity" }),
  ).toHaveCount(0);
  await page.getByRole("tab", { name: "Reviews", exact: true }).click();
  const section = page
    .locator("section.chart-panel")
    .filter({ has: page.getByRole("heading", { name: "Review activity" }) });
  await expect(
    section.getByRole("button", { name: /Review duration/ }),
  ).toContainText("P90");
  await expect(section.locator("tbody tr").first()).toBeVisible();
  await page.getByRole("button", { name: "Alex Morgan", exact: true }).click();
  await expect(section.locator(".eyebrow")).toHaveText("Alex Morgan");
  const reviewers = section.locator("tbody tr td:nth-child(2)");
  await expect(reviewers.first()).toHaveText("demo-alex");
  expect(new Set(await reviewers.allTextContents())).toEqual(
    new Set(["demo-alex"]),
  );
  const rateCard = section.getByRole("button", {
    name: /Review time per line/,
  });
  await rateCard.click();
  const rate = await rateCard.locator("strong").innerText();
  expect(rate).toMatch(/s\/line/);
  await expect(
    section.getByRole("columnheader", { name: "Changed lines" }),
  ).toBeVisible();
  await section.getByRole("button", { name: /Lines in reviewed PRs/ }).click();
  await expect(
    section.getByRole("columnheader", { name: "Added" }),
  ).toBeVisible();
  await section.locator("tbody button").first().click();
  await expect(page.getByRole("dialog")).toBeVisible();
  await page.keyboard.press("Escape");
  await page.getByRole("tab", { name: "Developer", exact: true }).click();
  const activity = page
    .locator("section.chart-panel")
    .filter({
      has: page.getByRole("heading", { name: "Authoring and reviews" }),
    });
  await expect(activity.locator("tbody tr")).toHaveCount(1);
  await expect(activity.locator("tbody tr")).toContainText("Alex Morgan");
  await expect(activity.locator("tbody tr")).toContainText(rate);
});
