import { expect, test } from "@playwright/test";

test("the seeded release failure links to the external status alongside its passing run", async ({
  page,
}) => {
  const id = encodeURIComponent("github:falcon-demo/auth#31");
  for (const path of [`items/${id}`, `metrics?tab=CI&item=${id}&full=1`]) {
    await page.goto(`/#/${path}`);
    await page
      .getByRole("button", { name: "View checks: Failed: integration tests" })
      .click();
    const checks = page.locator(".pr-checks");
    await expect(
      checks.getByRole("link", { name: "Open integration tests status" }),
    ).toHaveAttribute(
      "href",
      "https://github.com/falcon-demo/auth/pull/31/checks",
    );
    await expect(
      checks.locator(".pr-check").filter({ hasText: "integration tests" }),
    ).toContainText("FAILURE");
    await expect(
      checks.locator(".pr-check").filter({ hasText: "unit tests" }),
    ).toContainText("SUCCESS");
  }
});
