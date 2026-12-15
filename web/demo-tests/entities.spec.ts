import { expect, test } from "@playwright/test";

test("trace a ticket through its merged PR, release and production attempt", async ({
  page,
}) => {
  const ticket = "jira:https://falcon-demo.atlassian.example:ENG-102";
  await page.goto(`/#/items/${encodeURIComponent(ticket)}`);
  const implementation = page.getByRole("region", { name: "Implementation" });
  await expect(
    implementation.getByRole("link", { name: "v1.0.0" }),
  ).toBeVisible();
  await implementation
    .getByRole("button", { name: /falcon-demo\/api#41/ })
    .click();
  const history = page.getByRole("region", { name: "Delivery history" });
  await expect(history.getByRole("link", { name: "production" })).toBeVisible();
  await history.getByRole("link", { name: "v1.0.0" }).click();
  const attempts = page.getByRole("region", {
    name: "Deployment attempts at this commit",
  });
  await expect(attempts.getByRole("link", { name: /^Attempt/ })).toHaveCount(2);
  await attempts.getByRole("link", { name: "production" }).click();
  await page
    .getByRole("region", { name: "Deployment history" })
    .getByRole("link", { name: /Attempt · v1.0.0/ })
    .click();
  await page.reload();
  await expect(
    page.getByRole("region", { name: "Deployment attempt" }),
  ).toContainText("Exact release commit");
  const work = page.getByRole("region", { name: "Included work" });
  await expect(work).toContainText("ENG-102");
  await expect(work).toContainText("falcon-demo/api#41");
});

test("repository exposure opens the advisory and its affected release on mobile", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 820 });
  await page.goto("/#/repos/falcon-demo%2Fweb");
  await page
    .getByRole("region", { name: "Security exposure" })
    .getByRole("link", { name: "lodash" })
    .click();
  await expect(
    page.getByRole("heading", { name: "GHSA-demo-web" }),
  ).toBeVisible();
  const exposure = page.getByRole("region", { name: "Release exposure" });
  await expect(exposure.getByText("Affected", { exact: true })).toBeVisible();
  await exposure.getByRole("link", { name: "v1.0.0" }).click();
  await expect(
    page.getByRole("region", { name: "Security exposure" }),
  ).toContainText("Affected");
  await expect(
    page.getByRole("heading", { name: "v1.0.0", exact: true }),
  ).toBeInViewport();
});

test("expanding a filtered relationship list retains the inspector and its previous selection", async ({
  page,
}) => {
  await page.goto("/#/delivery?q=repo%3Aapi");
  await page.getByRole("row").filter({ hasText: "falcon-demo/api" }).click();
  const inspector = page.getByRole("complementary", { name: "Inspector" });
  await inspector
    .getByRole("button", { name: /Expose tenant SSO endpoints/ })
    .first()
    .click();
  await inspector.getByRole("tab", { name: /^Relationships/ }).click();
  const search = page.getByLabel("Filter relationships", { exact: true });
  await search.fill("auth");
  await expect(page).toHaveURL(/rel\.q=auth/);
  const url = page.url();
  await inspector.getByRole("button", { name: "Open full page" }).click();
  await expect(inspector).toHaveCount(0);
  await expect(search).toHaveValue("auth");
  await expect(
    page.getByRole("tab", { name: "List", exact: true }),
  ).toHaveAttribute("aria-selected", "true");
  await page.getByRole("button", { name: "Back to investigation" }).click();
  await expect(page).toHaveURL(url);
  await expect(
    inspector.getByRole("tab", { name: /^Relationships/ }),
  ).toHaveAttribute("aria-selected", "true");
  await inspector.getByRole("button", { name: "Previous inspection" }).click();
  await expect(
    inspector.getByRole("heading", { name: "Release candidate" }),
  ).toBeVisible();
});
