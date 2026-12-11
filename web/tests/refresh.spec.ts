import { expect, test, type Page, type Route } from "@playwright/test";
import { workspace, rows, workResult } from "./fixtures";
import type { StateUpdate } from "../src/types";

async function controlledEvents(page: Page) {
  await page.addInitScript(() => {
    Object.defineProperty(window, "EventSource", {
      value: class extends EventTarget {
        constructor() {
          super();
          window.addEventListener("test-change", () =>
            this.dispatchEvent(new Event("change")),
          );
          window.addEventListener("test-progress", (event) =>
            this.dispatchEvent(
              new MessageEvent("progress", {
                data: JSON.stringify((event as CustomEvent).detail),
              }),
            ),
          );
        }
        close() {}
      },
    });
  });
}

async function progress(page: Page, update: StateUpdate) {
  await page.evaluate(
    (update) =>
      window.dispatchEvent(
        new CustomEvent("test-progress", { detail: update }),
      ),
    update,
  );
}

test("server restart epochs invalidate derived resources even when revision counters match", async ({
  page,
}) => {
  let current = workspace();
  let queries = 0;
  let deliveries = 0;
  await controlledEvents(page);
  await page.route("**/api/state", (route) => route.fulfill({ json: current }));
  await page.route("**/api/query", (route) => {
    queries++;
    return route.fulfill({ json: workResult(rows(current)) });
  });
  await page.route("**/api/delivery", (route) => {
    deliveries++;
    return route.fulfill({ json: { repositories: [] } });
  });
  await page.goto("/");
  await expect(
    page.getByRole("button", {
      name: "Improve workspace onboarding",
      exact: true,
    }),
  ).toBeVisible();
  await expect.poll(() => deliveries).toBe(1);
  const previous = structuredClone(current);
  current = structuredClone(current);
  for (const domain of Object.values(current)) domain.epoch++;
  current.data.snapshot.items[0].title = "Updated after server restart";
  current.refresh.status = "Restarted";
  await progress(page, current);
  await expect(
    page.getByRole("button", {
      name: "Updated after server restart",
      exact: true,
    }),
  ).toBeVisible();
  await expect.poll(() => queries).toBe(2);
  await expect.poll(() => deliveries).toBe(2);
  await progress(page, previous);
  await expect(
    page.getByRole("button", {
      name: "Updated after server restart",
      exact: true,
    }),
  ).toBeVisible();
});

for (const order of ["state-last", "save-last"] as const) {
  test(`refresh and preference responses reconcile independently: ${order}`, async ({
    page,
  }) => {
    const data = workspace();
    const id = data.data.snapshot.items[3].id;
    let heldState: Route | undefined;
    let heldSave: Route | undefined;
    let holdState = false;
    let queryCount = 0;
    let deliveryCount = 0;
    await controlledEvents(page);
    await page.route("**/api/state", (route) => {
      if (holdState) {
        heldState = route;
        return;
      }
      return route.fulfill({ json: data });
    });
    await page.route("**/api/query", (route) => {
      queryCount++;
      return route.fulfill({ json: workResult(rows(data)) });
    });
    await page.route("**/api/delivery", (route) => {
      deliveryCount++;
      return route.fulfill({ json: { repositories: [] } });
    });
    await page.route("**/api/preferences", (route) => {
      expect(route.request().postDataJSON()).toEqual({ favorite: id });
      data.settings.preferences.favorites = [id];
      data.settings.revision++;
      if (order === "save-last") {
        heldSave = route;
        return;
      }
      return route.fulfill({ json: { settings: data.settings } });
    });
    await page.goto("/");
    await expect(
      page.getByRole("button", {
        name: "Implement release inspection",
        exact: true,
      }),
    ).toBeVisible();
    const initialQueries = queryCount;
    const initialDeliveries = deliveryCount;
    data.data.revision++;
    data.delivery.revision++;
    data.data.snapshot.items[3].title = "Fresh completed refresh";
    data.refresh = {
      ...data.refresh,
      revision: 2,
      syncing: true,
      status: "Finishing refresh",
    };
    const completedGet = structuredClone(data);
    const favorite = page.getByRole("button", {
      name: "Favorite acme/platform#43",
      exact: true,
    });
    if (order === "state-last") {
      holdState = true;
      await page.evaluate(() => window.dispatchEvent(new Event("test-change")));
      await expect.poll(() => !!heldState).toBe(true);
      await favorite.click();
      await expect(
        page.getByRole("button", {
          name: "Unfavorite acme/platform#43",
          exact: true,
        }),
      ).toBeVisible();
    } else {
      await favorite.click();
      await expect.poll(() => !!heldSave).toBe(true);
    }
    data.refresh = {
      ...data.refresh,
      revision: 3,
      syncing: false,
      status: "Refresh complete · 0 failed",
    };
    await progress(page, { refresh: data.refresh });
    await expect(page.locator(".statusbar")).toContainText("Refresh complete");
    if (order === "state-last") {
      // Settings revision 1 must not veto data/delivery revision 2; refresh 2 must not replace 3.
      await heldState!.fulfill({ json: completedGet });
    } else {
      const savedSettings = structuredClone(data.settings);
      data.settings.revision++;
      data.settings.config.users[0].name = "Newer config";
      data.settings.preferences.views["Newer view"] =
        data.settings.preferences.filter;
      await page.evaluate(() => window.dispatchEvent(new Event("test-change")));
      await expect(
        page.getByRole("button", { name: "Newer config", exact: true }),
      ).toBeVisible();
      // A delayed save must not replace newer settings or any data/refresh domain.
      await heldSave!.fulfill({ json: { settings: savedSettings } });
    }
    await expect(
      page.getByRole("button", {
        name: "Fresh completed refresh",
        exact: true,
      }),
    ).toBeVisible();
    await expect.poll(() => queryCount).toBeGreaterThan(initialQueries);
    await expect.poll(() => deliveryCount).toBeGreaterThan(initialDeliveries);
    await expect(
      page.getByRole("button", {
        name: "Unfavorite acme/platform#43",
        exact: true,
      }),
    ).toBeVisible();
    await expect(
      page.getByRole("button", { name: "Refresh", exact: true }),
    ).toBeEnabled();
    await expect(page.locator(".statusbar")).toContainText("Refresh complete");
    if (order === "save-last") {
      await expect(
        page.getByRole("button", { name: "Newer config", exact: true }),
      ).toBeVisible();
      await expect(
        page.getByRole("button", { name: "Newer view", exact: true }),
      ).toBeVisible();
    }
  });
}

test("later requests and stale SSE cannot veto an earlier response with newer data", async ({
  page,
}) => {
  const data = workspace();
  const old = structuredClone(data);
  let held: Route | undefined;
  let hold = false;
  let queries = 0;
  let deliveries = 0;
  await controlledEvents(page);
  await page.route("**/api/state", (route) => {
    if (hold) {
      held = route;
      hold = false;
      return;
    }
    return route.fulfill({ json: old });
  });
  await page.route("**/api/query", (route) => {
    queries++;
    return route.fulfill({ json: workResult(rows(data)) });
  });
  await page.route("**/api/delivery", (route) => {
    deliveries++;
    return route.fulfill({ json: { repositories: [] } });
  });
  await page.goto("/");
  await expect(
    page.getByRole("button", {
      name: "Implement release inspection",
      exact: true,
    }),
  ).toBeVisible();
  hold = true;
  await page.evaluate(() => window.dispatchEvent(new Event("test-change")));
  await expect.poll(() => !!held).toBe(true);
  old.settings.revision = 5;
  old.settings.preferences.views["Later settings"] =
    old.settings.preferences.filter;
  old.refresh = {
    ...old.refresh,
    revision: 5,
    status: "Newest refresh status",
  };
  await page.evaluate(() => window.dispatchEvent(new Event("test-change")));
  await expect(
    page.getByRole("button", { name: "Later settings", exact: true }),
  ).toBeVisible();
  data.data.revision = 2;
  data.data.snapshot.items[3].title = "Newer data from earlier request";
  const before = queries;
  await held!.fulfill({ json: data });
  await expect(
    page.getByRole("button", {
      name: "Newer data from earlier request",
      exact: true,
    }),
  ).toBeVisible();
  await expect.poll(() => queries).toBeGreaterThan(before);
  await progress(page, {
    refresh: {
      ...old.refresh,
      revision: 4,
      syncing: true,
      status: "Stale SSE",
    },
    settings: data.settings,
  });
  // Flush another old GET after the fresh data has been displayed.
  // Its newer delivery domain proves the response has actually been reconciled.
  const beforeStale = deliveries;
  old.delivery.revision++;
  await page.evaluate(() => window.dispatchEvent(new Event("test-change")));
  await expect.poll(() => deliveries).toBeGreaterThan(beforeStale);
  await expect(page.locator(".statusbar")).toContainText(
    "Newest refresh status",
  );
  await expect(
    page.getByRole("button", { name: "Refresh", exact: true }),
  ).toBeEnabled();
  await expect(
    page.getByRole("button", { name: "Later settings", exact: true }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", {
      name: "Newer data from earlier request",
      exact: true,
    }),
  ).toBeVisible();
});

test("SSE domains arriving before initial state survive boot and initialize the winning filter", async ({
  page,
}) => {
  const data = workspace();
  let held: Route | undefined;
  await controlledEvents(page);
  await page.route("**/api/state", (route) => {
    held = route;
  });
  await page.route("**/api/query", (route) =>
    route.fulfill({ json: workResult(rows(data)) }),
  );
  await page.route("**/api/delivery", (route) =>
    route.fulfill({ json: { repositories: [] } }),
  );
  await page.goto("/");
  await expect.poll(() => !!held).toBe(true);
  const settings = structuredClone(data.settings);
  settings.revision = 2;
  settings.preferences.filter.developer = "Alex Morgan";
  await progress(page, {
    settings,
    refresh: {
      ...data.refresh,
      revision: 3,
      syncing: true,
      status: "Live refresh before boot",
    },
  });
  await held!.fulfill({ json: data });
  await expect(
    page.getByRole("button", { name: "Alex Morgan", exact: true }),
  ).toHaveAttribute("aria-pressed", "true");
  await expect(
    page.getByRole("button", { name: "Refresh", exact: true }),
  ).toBeDisabled();
  await expect(page.locator(".statusbar")).toContainText(
    "Live refresh before boot",
  );
});

test("item refresh updates an open detail progressively and background refresh can be toggled", async ({
  page,
}) => {
  const data = workspace();
  const item = { ...data.data.snapshot.items[0] };
  data.data.snapshot.items[0] = {
    ...item,
    raw: undefined,
    description: undefined,
  };
  await page.addInitScript(() => {
    Object.defineProperty(window, "EventSource", {
      value: class extends EventTarget {
        constructor() {
          super();
          window.addEventListener("test-change", () =>
            this.dispatchEvent(new Event("change")),
          );
        }
        close() {}
      },
    });
  });
  await page.route("**/api/state", (route) => route.fulfill({ json: data }));
  await page.route("**/api/query", (route) =>
    route.fulfill({ json: workResult(rows(data)) }),
  );
  await page.route("**/api/delivery", (route) =>
    route.fulfill({ json: { repositories: [] } }),
  );
  await page.route("**/api/item?*", (route) => route.fulfill({ json: item }));
  let requested: unknown;
  await page.route("**/api/sync", (route) => {
    requested = route.request().postDataJSON();
    data.refresh.syncing = true;
    data.refresh.revision++;
    data.refresh.jobs = [
      {
        item_id: item.id,
        delivery_revoked: false,
        identity: {
          work: { provider: "GitHub" },
          delivery: { release_branch: null },
        },
        source: item.source,
        scope: item.scope,
        state: "Running",
        last_success: null,
        error: null,
      },
    ];
    return route.fulfill({ status: 202 });
  });
  await page.route("**/api/sync/background", async (route) => {
    data.refresh.background_refresh = route.request().postDataJSON();
    data.refresh.revision++;
    await route.fulfill({ status: 204 });
    await page.evaluate(() => window.dispatchEvent(new Event("test-change")));
  });
  await page.goto("/");
  await page.getByRole("button", { name: item.title, exact: true }).click();
  await page
    .getByRole("button", { name: "Refresh this item", exact: true })
    .click();
  await expect.poll(() => requested).toEqual({ item_id: item.id });
  await page.evaluate(() => window.dispatchEvent(new Event("test-change")));
  await expect(
    page.getByRole("button", { name: "Refresh this item" }),
  ).toBeDisabled();
  item.description = "Fresh source content without closing the detail";
  data.refresh.jobs[0].state = "Succeeded";
  data.refresh.syncing = false;
  data.refresh.revision++;
  data.data.revision++;
  await page.evaluate(() => window.dispatchEvent(new Event("test-change")));
  await expect(
    page.getByRole("dialog").getByText(item.description, { exact: true }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Refresh this item" }),
  ).toBeEnabled();
  await page.route("**/api/sync", (route) =>
    route.fulfill({
      status: 409,
      json: { error: "A refresh is already running" },
    }),
  );
  await page.getByRole("button", { name: "Refresh this item" }).click();
  await expect(page.getByRole("alert")).toHaveText(
    "A refresh is already running",
  );
  await expect(
    page.getByRole("dialog").getByText(item.description, { exact: true }),
  ).toBeVisible();
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Settings", exact: true }).click();
  await page
    .getByRole("button", { name: "Storage & sync", exact: true })
    .click();
  const toggle = page.getByRole("checkbox", {
    name: "Gradual Jira / Linear refresh",
  });
  await toggle.check();
  await expect.poll(() => data.refresh.background_refresh).toBe(true);
  await page.evaluate(() => window.dispatchEvent(new Event("test-change")));
  await expect(toggle).toBeChecked();
  await toggle.uncheck();
  await expect.poll(() => data.refresh.background_refresh).toBe(false);
  await page.evaluate(() => window.dispatchEvent(new Event("test-change")));
  await expect(toggle).not.toBeChecked();
  await page.route("**/api/sync/background", (route) =>
    route.fulfill({
      status: 500,
      json: { error: "Could not save background setting" },
    }),
  );
  await toggle.click();
  await expect(page.getByRole("alert")).toHaveText(
    "Could not save background setting",
  );
  await expect(toggle).not.toBeChecked();
  data.refresh.github_refresh = true;
  data.refresh.revision++;
  await page.evaluate(() => window.dispatchEvent(new Event("test-change")));
  const github = page.getByRole("checkbox", {
    name: "Automatic GitHub updates",
    exact: true,
  });
  await expect(github).toBeChecked();
  await page.route("**/api/sync/github", async (route) => {
    data.refresh.github_refresh = route.request().postDataJSON();
    data.refresh.revision++;
    await route.fulfill({ json: {} });
  });
  await github.uncheck();
  await expect.poll(() => data.refresh.github_refresh).toBe(false);
  await page.evaluate(() => window.dispatchEvent(new Event("test-change")));
  await expect(github).not.toBeChecked();
  await expect(toggle).not.toBeChecked();
});
