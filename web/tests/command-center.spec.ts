import {bootstrap,evidenceRoutes,neighborhood} from "./fixtures";
import { expect, test, type Page } from "@playwright/test";
import { delivery, metrics, rows, workspace, workResult } from "./fixtures";

async function setup(page: Page) {
  const data = workspace();
  const items = data.data.snapshot.items;
  await evidenceRoutes(page,data);
  await page.route("**/api/state", (route) => route.fulfill({ json:bootstrap(data)}));
  await page.route("**/api/delivery/repositories*", (route) =>
    route.fulfill({ json: { repositories: [delivery()] } }),
  );
  await page.route("**/api/metrics?*", (route) =>
    route.fulfill({ json: metrics(data) }),
  );
  await page.route("**/api/query", (route) =>
    route.fulfill({
      json: workResult(route.request().postDataJSON().text ? [] : rows(data)),
    }),
  );
  await page.route("**/api/preferences", (route) => {
    const patch = route.request().postDataJSON();
    if (patch.default_view)
      data.settings.preferences.default_view = patch.default_view;
    if (patch.favorite)
      data.settings.preferences.favorites.push(patch.favorite);
    data.settings.revision++;
    return route.fulfill({ json: { settings: data.settings } });
  });
  const palette = page.getByRole("dialog", { name: "Command palette" });
  const input = palette.getByRole("combobox");
  const active = palette.getByRole("option", { selected: true });
  const preview = palette.getByRole("complementary", {
    name: "Result preview",
  });
  async function open(query = "") {
    await page.keyboard.press("ControlOrMeta+k");
    await expect(input).toBeFocused();
    if (query) await input.fill(query);
    if (["#42","#43","@acme/auth","pr:"].includes(query)) await expect(active).toBeVisible();
  }
  return { data, items, palette, input, active, preview, open };
}

test("the palette shortcut survives a pending initial state request",async ({page})=>{
  const {data,input}=await setup(page);
  let release!:()=>void;
  const pending=new Promise<void>(resolve=>{release=resolve;});
  await page.route("**/api/state",async route=>{
    await pending;
    await route.fulfill({json:bootstrap(data)});
  });
  const started=page.waitForRequest("**/api/state");
  await page.goto("/#/work");
  await started;
  await page.keyboard.press("ControlOrMeta+k");
  release();
  await expect(input).toBeFocused();
});

test("ranks identifiers before limits, previews full records and restores nested keyboard selection", async ({
  page,
}) => {
  const { data,items, active, input, preview, open, palette } = await setup(page);
  const target = items[3];
  const full = {
    ...target,
    description: "Inspection preview from the item endpoint",
    raw: { author: { login: "alex" } },
  };
  delete target.raw;
  delete target.description;
  items.unshift(
    ...Array.from({ length: 75 }, (_, n) => ({
      ...items[0],
      id: `late-${n}`,
      key: `acme/platform#43${n}`,
      title: `Inspection ${n}`,
    })),
  );
  await page.route("**/api/item?*", (route) => route.fulfill({ json: {...full,neighborhood:neighborhood(data,[full.id])} }));
  await page.goto("/#/metrics");
  await open("#43");
  await expect(active).toContainText(target.title);
  await expect(preview).toContainText(full.description);
  await expect(preview).toContainText("acme/platform#45");
  await input.fill("implmeent release");
  await expect(active).toContainText(target.title);
  await input.fill("pr:");
  await expect(palette.getByRole("option").nth(12)).toBeVisible();
  for (let n = 0; n < 12; n++) await input.press("ArrowDown");
  const selected = await active.getAttribute("aria-label");
  const list = palette.locator(".palette-list");
  const scroll = await list.evaluate((el) => el.scrollTop);
  expect(scroll).toBeGreaterThan(0);
  await input.press("ArrowRight");
  await input.fill("copy link");
  await expect(active).toContainText("Copy link");
  await input.press("Escape");
  await expect(input).toHaveValue("pr:");
  await expect(active).toHaveAttribute("aria-label", selected!);
  expect(await list.evaluate((el) => el.scrollTop)).toBe(scroll);
  await input.press("Shift+Tab");
  await expect(
    palette.getByRole("button", { name: "All", exact: true }),
  ).toHaveAttribute("aria-pressed", "true");
  await input.fill(target.url + "?diff=split");
  await expect(active).toContainText(target.title);
  await input.press("ArrowRight");
  await input.fill("favorite");
  await input.press("Enter");
  await expect(palette).toBeHidden();
  await open();
  await expect(palette.getByRole("group", { name: "Favorites" })).toContainText(
    target.title,
  );
});

test("repository picker preserves background data, recents and back navigation", async ({
  page,
}) => {
  const { open, input, palette, active } = await setup(page);
  const requests: string[] = [];
  page.on("request", (req) => {
    if (req.url().includes("delivery/repositories")) requests.push(req.url());
  });
  await page.goto("/#/repos/acme%2Fplatform?tab=Releases");
  await expect(page.getByRole("tab", { name: "Releases" })).toHaveAttribute(
    "aria-selected",
    "true",
  );
  await open("> open repository");
  await input.press("Enter");
  await input.fill("platfrm");
  await input.press("Enter");
  await expect(active).toContainText("Overview");
  await input.press("Backspace");
  await expect(input).toHaveValue("platfrm");
  await input.press("Escape");
  await expect(input).toHaveValue("> open repository");
  await input.fill("release:v1.4.0");
  await expect(active).toContainText("Published release");
  await input.press("Escape");
  await expect(page).toHaveURL(/tab=Releases$/);
  expect(requests.filter((url) => url.includes("?repo="))).toHaveLength(1);
  await page.goto("/#/metrics");
  await page.reload();
  await open();
  await expect(
    palette.getByRole("group", { name: "Recent", exact: true }),
  ).toContainText("acme/platform");
  await input.fill("> clear recent history");
  await input.press("Enter");
  await open();
  await expect(
    palette.getByRole("group", { name: "Recent", exact: true }),
  ).toHaveCount(0);
});

test("delayed delivery evidence respects an explicit selection and query retry keeps exclusions", async ({
  page,
}) => {
  const { open, input, active, palette, items, data } = await setup(page);
  items[0].title = "Update @acme/auth";
  items[1].title = "Investigate @acme/auth";
  let release!: () => void;
  const pending = new Promise<void>((resolve) => {
    release = resolve;
  });
  await page.route("**/api/delivery/repositories?kind=palette*", async (route) => {
    await pending;
    await route.fallback();
  });
  await page.goto("/#/metrics");
  await open("@acme/auth");
  await input.press("ArrowDown");
  await expect(active).toContainText(items[1].title);
  release();
  await expect(palette.getByRole("option").first()).toContainText("v1.4.0");
  await expect(active).toContainText(items[1].title);
  let attempts = 0;
  await page.route("**/api/query", (route) => {
    if (route.request().postDataJSON().text !== "kind:pr ci:failed -is:draft")
      return route.fallback();
    attempts++;
    return attempts === 1
      ? route.fulfill({ status: 503 })
      : route.fulfill({ json: workResult([rows(data)[0]]) });
  });
  await input.fill("pr: ci:failed -is:");
  await palette.getByRole("option", { name: "is:draft" }).click();
  await expect(input).toHaveValue("pr: ci:failed -is:draft");
  await palette
    .getByRole("alert")
    .getByRole("button", { name: "Retry" })
    .click();
  await expect(
    palette.getByRole("option", { name: /Update @acme/ }),
  ).toBeVisible();
  await expect(active).toContainText("Search in Work");
  expect(attempts).toBe(2);
});

test("startup actions use draft views and opening work preserves unsaved settings", async ({
  page,
}) => {
  const { open, input, data, palette } = await setup(page);
  await page.route("**/api/settings/validate", (route) =>
    route.fulfill({ json: { draft: route.request().postDataJSON(), overlaps: [] } }),
  );
  await page.goto("/#/settings/views");
  await page.getByLabel("New view name").fill("Draft standup");
  await page.locator('[data-setting="new-view"] + button').click();
  await open("view:Draft standup");
  await input.press("ArrowRight");
  await input.fill("startup");
  await input.press("Enter");
  await expect(palette).toBeHidden();
  const startup = page.getByRole("button", {
    name: "Startup view",
    exact: true,
  });
  await expect(startup).toHaveText("Draft standup");
  expect(data.settings.preferences.default_view).toBeNull();
  await open("#43");
  const tab = page.context().waitForEvent("page");
  await input.press("Enter");
  const work = await tab;
  await expect(work).toHaveURL(/#\/items\/.*%2343$/);
  await work.close();
  await expect(startup).toHaveText("Draft standup");
  await page.getByRole("button", { name: "Discard changes" }).click();
  await expect(startup).toHaveText("Delivery overview");
});

test("saved view startup errors stay actionable, metrics preserve filters and custom range validation", async ({
  page,
}) => {
  const { data, open, input, palette, active } = await setup(page);
  await page.route(
    "**/api/preferences",
    (r) => r.fulfill({ status: 409, json: { error: "Saved view changed" } }),
    { times: 1 },
  );
  await page.goto(
    "/#/metrics?developer=Alex+Morgan&source=GitHub&tab=Developer&label=Alex+Morgan",
  );
  await open("view:daily");
  await input.press("ArrowRight");
  await input.fill("startup");
  await input.press("Enter");
  await expect(palette.getByRole("alert")).toHaveText("Saved view changed");
  await input.press("Enter");
  await expect(palette).toBeHidden();
  expect(data.settings.preferences.default_view).toBe("Daily standup");
  await open("metrics:date range");
  await input.press("Enter");
  await input.fill("custom");
  await input.press("Enter");
  await palette.getByLabel("Metrics from").fill("2024-01-01");
  await palette.getByLabel("Metrics to").fill("2026-11-17");
  const apply = palette.getByRole("button", { name: "Apply range" });
  await expect(apply).toBeDisabled();
  await palette.getByLabel("Metrics from").fill("2026-11-01");
  await apply.click();
  await expect(page).toHaveURL(
    /developer=Alex\+Morgan&source=GitHub&tab=Developer&start=2026-11-01&end=2026-11-17$/,
  );
  await open("person:@sam");
  await input.press("ArrowRight");
  await input.fill("edit profile");
  await expect(active).toContainText("Edit developer profile");
  await input.press("Enter");
  await expect(page.getByLabel("Display name", { exact: true })).toHaveValue(
    "Sam Rivera",
  );
});

test("text selection wins over copy link, and shift enter opens the source", async ({
  page,
  context,
}) => {
  const { open, items, input, palette } = await setup(page);
  await context.grantPermissions(["clipboard-write", "clipboard-read"]);
  await page.goto("/#/metrics");
  await open("#42");
  await input.selectText();
  await input.press("ControlOrMeta+c");
  await expect(palette).toBeVisible();
  await input.press("End");
  await input.press("ControlOrMeta+c");
  await expect(palette).toBeHidden();
  expect(await page.evaluate(() => navigator.clipboard.readText())).toContain(
    `#/items/${encodeURIComponent(items[2].id)}`,
  );
  await page.evaluate(() => {
    window.open = (url) => {
      document.body.dataset.source = String(url);
      return null;
    };
  });
  await open("#42");
  await input.press("Shift+Enter");
  await expect(page.locator("body")).toHaveAttribute(
    "data-source",
    items[2].url,
  );
});

test("mobile taps preview the chosen record and expose scoped actions", async ({
  page,
}) => {
  const { items, palette, input, open, preview } = await setup(page);
  await page.setViewportSize({ width: 375, height: 720 });
  await page.goto("/#/metrics");
  await open("pr:");
  await expect(preview).toBeHidden();
  await palette.getByRole("option", { name: /#43/ }).click();
  await expect(preview).toContainText(items[3].title);
  await palette.getByRole("button", { name: "Actions", exact: true }).click();
  await input.fill("relationships");
  await palette.getByRole("option", { name: "Show relationships" }).click();
  await expect(page).toHaveURL(/#\/items\/.*%2343\?detailTab=Relationships/);
});
