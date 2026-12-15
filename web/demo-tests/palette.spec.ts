import { expect, test } from "@playwright/test";

test("palette uses live query semantics, delivery evidence and demo restrictions", async ({
  page,
}) => {
  await page.goto("/#/metrics?developer=");
  await page.getByRole("button", { name: "Search or jump to…" }).click();
  const dialog = page.getByRole("dialog", { name: "Command palette" });
  const input = dialog.getByRole("combobox");
  await input.fill("> refresh sources");
  await expect(
    dialog.getByRole("option", { name: "Refresh sources" }),
  ).toBeDisabled();
  await input.press("Enter");
  await expect(dialog).toBeVisible();
  await input.fill("pr: ci:");
  await dialog.getByRole("option", { name: "ci:failed" }).click();
  await expect(input).toHaveValue("pr: ci:failed");
  await expect(
    dialog.getByRole("option", { name: /falcon-demo\/auth#31/ }),
  ).toBeVisible();
  await input.fill("repo:api env:staging");
  await expect(
    dialog.getByRole("option", { name: /falcon-demo\/api/ }).first(),
  ).toBeVisible();
  await input.fill("ticket:SEC-301");
  await expect(
    dialog.getByRole("complementary", { name: "Result preview" }),
  ).toContainText("SEC-301");
  await input.fill("work: is:favorite OR ci:failed");
  await input.press("Enter");
  await expect(page.getByLabel("Filter work", { exact: true })).toHaveValue(
    "is:favorite OR ci:failed",
  );
});
