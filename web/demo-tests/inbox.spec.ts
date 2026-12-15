import { expect, test } from "@playwright/test";

test("inbox opens seeded review and attention items without losing the queue", async ({
  page,
}) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Inbox", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Inbox" })).toBeVisible();
  await expect(page.locator(".inbox-page tbody tr").first()).toBeVisible();
  await page.getByRole("tab", { name: /Needs attention/ }).click();
  const search = page.getByRole("textbox", { name: "Search inbox" });
  await page
    .getByLabel("Search inbox", { exact: true })
    .fill('reason:"Failed CI"');
  const row = page.locator(".inbox-page tbody tr").first();
  await expect(row).toContainText("Failed CI");
  await row.getByRole("button").click();
  await expect(page.getByRole('complementary', {name:'Inspector'})).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByLabel("Search inbox", { exact: true })).toHaveValue(
    'reason:"Failed CI"',
  );
  await expect(page).toHaveURL(/queue=attention/);
});
