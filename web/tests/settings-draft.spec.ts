import { expect, test, type Page } from "@playwright/test";
import {
  bootstrap,
  evidenceRoutes,
  workspace,
  rows,
  workResult,
} from "./fixtures";

async function setup(page: Page) {
  const data = workspace();
  await evidenceRoutes(page, data);
  await page.route("**/api/state", (r) => r.fulfill({ json: bootstrap(data) }));
  await page.route("**/api/query", (r) =>
    r.fulfill({ json: workResult(rows(data)) }),
  );
  return {
    data,
    name: page.getByLabel("Display name", { exact: true }),
    dialog: page.getByRole("dialog", { name: "Unsaved settings" }),
    work: page.getByRole("button", { name: "Issues & PRs", exact: true }),
  };
}

test("dirty settings survive tabs, sidebar, saved views, keyboard and reload; discard restores the baseline", async ({
  page,
}) => {
  const { name, dialog, work } = await setup(page);
  await page.goto("/#/settings/developers");
  await name.fill("Draft");
  await page.getByLabel("GitHub login", { exact: true }).fill("SAM");
  await page.getByLabel("GitHub login", { exact: true }).press("Enter");
  await expect(page.getByText(/Shared identity with Sam Rivera/)).toBeVisible();
  await page.getByRole("tab", { name: /Saved views/ }).click();
  await page.getByRole("tab", { name: /Developers/ }).click();
  await expect(name).toHaveValue("Draft");
  for (const action of [
    work,
    page.getByRole("button", { name: "Daily standup", exact: true }),
  ]) {
    await action.click();
    await dialog.getByRole("button", { name: "Stay" }).click();
    await expect(name).toHaveValue("Draft");
  }
  await page.getByRole("heading", { name: "Settings", exact: true }).click();
  await page.keyboard.press("g");
  await page.keyboard.press("d");
  await dialog.getByRole("button", { name: "Stay" }).click();
  await expect(page).toHaveURL(/#\/settings\/developers$/);
  const prompt = page.waitForEvent("dialog");
  await page.evaluate(() => setTimeout(() => location.reload(), 0));
  const unload = await prompt;
  expect(unload.type()).toBe("beforeunload");
  await unload.dismiss();
  await expect(name).toHaveValue("Draft");
  await work.click();
  await dialog.getByRole("button", { name: "Discard" }).click();
  await expect(page).toHaveURL(/#\/work$/);
  await page.goBack();
  await expect(name).toHaveValue("Alex Morgan");
});

test("Stay restores Back and Forward history; failed navigation saves keep edits until a successful retry", async ({
  page,
}) => {
  const { data, name, dialog, work } = await setup(page);
  let attempts = 0;
  await page.route("**/api/settings", (r) => {
    if (!attempts++)
      return r.fulfill({ status: 500, json: { error: "Save failed" } });
    data.settings = {
      ...data.settings,
      ...r.request().postDataJSON().draft,
      revision: 2,
    };
    return r.fulfill({ json: bootstrap(data) });
  });
  await page.goto("/#/work");
  await expect(work).toBeVisible();
  await page.evaluate(() => (location.hash = "/settings/developers"));
  await expect(name).toBeVisible();
  await work.click();
  await expect(page).toHaveURL(/#\/work$/);
  await page.goBack();
  await name.fill("Draft");
  await page.goBack();
  await dialog.getByRole("button", { name: "Stay" }).click();
  await expect(page).toHaveURL(/#\/settings\/developers$/);
  await page.goForward();
  const save = dialog.getByRole("button", { name: "Save", exact: true });
  await save.click();
  await expect(dialog.getByRole("alert")).toHaveText("Save failed");
  await dialog.getByRole("button", { name: "Stay" }).click();
  await expect(page).toHaveURL(/#\/settings\/developers$/);
  await expect(name).toHaveValue("Draft");
  await page.goForward();
  await save.click();
  await expect(dialog).toBeHidden();
  await expect(page).toHaveURL(/#\/work$/);
  await page.goBack();
  await expect(name).toHaveValue("Draft");
  await work.click();
  await expect(page).toHaveURL(/#\/work$/);
  await expect(dialog).toBeHidden();
});
