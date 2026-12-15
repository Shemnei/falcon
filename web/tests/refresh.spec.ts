import {bootstrap,evidenceRoutes} from "./fixtures";
import { expect, test, type Page, type Route } from "@playwright/test";
import { delivery, workspace, rows, workResult } from "./fixtures";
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

test('failed evidence refresh keeps the last result and retry distinguishes partial coverage',async ({page})=>{
  const data=workspace();
  await controlledEvents(page);
  await page.route('**/api/state',route=>route.fulfill({json:bootstrap(data)}));
  await page.route('**/api/delivery/repositories*',route=>route.fulfill({json:{repositories:[delivery()]}}));
  let step=0;
  await page.route('**/api/evidence',route=>{
    step++;
    if(step===2)return route.fulfill({status:503,json:{error:'Evidence interrupted'}});
    return route.fulfill({json:{...data.data.snapshot,truncated:step===3}});
  });
  await page.goto('/#/repos/acme%2Fplatform');
  const work=page.getByRole('region',{name:'Included work'}).getByRole('button').first();
  await expect(work).toBeVisible();
  data.data.revision++;
  await progress(page,{data:bootstrap(data).data});
  await expect(page.getByRole('alert')).toContainText('Showing the last loaded data');
  await expect(work).toBeVisible();
  await page.getByRole('button',{name:'Retry loading'}).click();
  await expect(page.getByRole('status').filter({hasText:'Showing partial included work'})).toBeVisible();
  await expect(work).toBeVisible();
  await page.getByRole('tab',{name:'Security',exact:true}).click();
  await expect(page.getByText('Showing partial included work',{exact:false})).toHaveCount(0);
  expect(step).toBe(3);
});

test("sync status retains unrelated failures across missed events and resets after reconnect",async ({page})=>{
  const data=workspace();
  await controlledEvents(page);
  data.settings.config.repositories=["acme/platform","acme/api"];
  data.refresh.revision=1;
  data.refresh.job_count=14;
  await page.route("**/api/state",route=>route.fulfill({json:{...bootstrap(data),refresh:data.refresh}}));
  const requests:string[]=[];
  await page.route("**/api/sync/jobs*",route=>{
    const q=new URL(route.request().url()).searchParams;
    requests.push(q.get("since")??"initial");
    const {epoch,revision}=data.refresh;
    const status=(scope:string,description:string,failed=false)=>({source:"GitHub",scope,failed,description});
    const scopes=revision===1?[status("acme/platform","Running"),status("acme/api","Incomplete · timeout",true)]:revision===4?[status("acme/platform","Incomplete · retry",true)]:[status("acme/api","Up to date")];
    return route.fulfill({json:{epoch,revision,reset:revision!==4,total:2,pages:1,scopes,jobs:[]}});
  });
  await page.goto("/#/settings/storage");
  await expect(page.getByText("Incomplete · timeout")).toBeVisible();
  data.refresh.revision=4;
  await page.evaluate(()=>window.dispatchEvent(new Event("test-change")));
  await expect(page.getByRole("button",{name:"Retry 2 incomplete scopes"})).toBeEnabled();
  await expect(page.getByText("Incomplete · timeout")).toBeVisible();
  data.refresh.epoch++;
  data.settings.epoch=data.data.epoch=data.delivery.epoch=data.refresh.epoch;
  data.refresh.revision=0;
  await page.evaluate(()=>window.dispatchEvent(new Event("test-change")));
  await expect(page.getByText("Up to date",{exact:true})).toBeVisible();
  await expect(page.getByText(/Incomplete ·/)).toHaveCount(0);
  expect(requests).toEqual(["initial","1","initial"]);
});

test("an edit during a delayed save survives a newer preference update and a stale retry",async ({page})=>{
  const data=workspace();
  await controlledEvents(page);
  await evidenceRoutes(page,data);
  await page.route("**/api/state",r=>r.fulfill({json:bootstrap(data)}));
  let release!:()=>void;
  const pending=new Promise<void>(resolve=>{release=resolve});
  const revisions:number[]=[];
  await page.route("**/api/settings",async r=>{
    const {revision,draft}=r.request().postDataJSON();
    revisions.push(revision);
    if(revisions.length>1) return r.fulfill({status:409,json:{error:"Settings changed since this draft opened"}});
    await pending;
    const next=bootstrap(data);
    next.settings={...next.settings,...draft,revision:2};
    next.settings.config.users[0].name="Committed name";
    return r.fulfill({json:next});
  });
  await page.goto("/#/settings/developers");
  const name=page.getByLabel("Display name",{exact:true});
  await name.fill("First edit");
  const save=page.getByRole("button",{name:"Apply changes"});
  await save.click();
  await expect.poll(()=>revisions.length).toBe(1);
  await name.fill("Second edit");
  const latest=structuredClone(data.settings);
  latest.revision=3;
  latest.preferences.views["Another tab"]=latest.preferences.views["Daily standup"];
  await progress(page,{settings:latest});
  const other=page.getByRole("button",{name:"Another tab"});
  await expect(other).toBeVisible();
  release();
  await expect(save).toBeEnabled();
  await expect(name).toHaveValue("Second edit");
  await save.click();
  await expect(page.getByRole("alert")).toContainText("Settings changed");
  expect(revisions).toEqual([1,2]);
  await expect(other).toBeVisible();
  await expect(name).toHaveValue("Second edit");
  await page.getByRole("button",{name:"Discard changes"}).click();
  await expect(name).toHaveValue("Committed name");
});

test("scope failures identify the source in Work and Storage and clear on recovery", async ({ page }) => {
  const data = workspace();
  data.data.snapshot.errors = [
    { source: "GitHub", scope: "acme/platform", message: "Rate limited" },
  ];
  await controlledEvents(page);
  await evidenceRoutes(page, data);
  await page.route("**/api/state", (route) => route.fulfill({ json: bootstrap(data) }));
  await page.route("**/api/query", (route) => route.fulfill({ json: workResult(rows(data)) }));
  await page.goto("/#/work");
  const warning = page.getByText("1 source issue · cached data may be stale");
  const message = "GitHub acme/platform: Rate limited";
  await warning.click();
  await expect(page.getByText(message, { exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Settings", exact: true }).click();
  await page.getByRole("tab", { name: "Storage & sync", exact: true }).click();
  await page.getByText("Coverage & retention", { exact: true }).click();
  await expect(page.locator("p.error").filter({ hasText: message })).toBeVisible();
  data.data.snapshot.errors = [];
  data.data.revision++;
  await progress(page, { data: bootstrap(data).data });
  await expect(warning).toHaveCount(0);
  await expect(page.getByText(message, { exact: true })).toHaveCount(0);
});

test("server restart epochs invalidate derived resources even when revision counters match", async ({
  page,
}) => {
  const current = workspace();
  let queries = 0;
  let deliveries = 0;
  await controlledEvents(page);
  await evidenceRoutes(page,current);
  await page.route("**/api/state", (route) => route.fulfill({ json:bootstrap(current)}));
  await page.route("**/api/query", (route) => {
    queries++;
    return route.fulfill({ json: workResult(rows(current)) });
  });
  await page.route("**/api/delivery/repositories*", (route) => {
    deliveries++;
    return route.fulfill({ json: { repositories: [] } });
  });
  await page.goto("/#/work");
  await expect(
    page.getByRole("button", {
      name: "Improve workspace onboarding",
      exact: true,
    }),
  ).toBeVisible();
  await expect.poll(() => deliveries).toBe(0);
  const previous = structuredClone(bootstrap(current));
  current.data.snapshot.items[0].title = "Updated after server restart";
  current.refresh.status = "Restarted";
  for (const domain of [current.data, current.delivery, current.settings, current.refresh]) domain.epoch++;
  await progress(page, bootstrap(current));
  await expect(
    page.getByRole("button", {
      name: "Updated after server restart",
      exact: true,
    }),
  ).toBeVisible();
  await expect.poll(() => queries).toBe(2);
  await expect.poll(() => deliveries).toBe(0);
  await progress(page, previous);
  await expect(
    page.getByRole("button", {
      name: "Updated after server restart",
      exact: true,
    }),
  ).toBeVisible();
});

test("an open palette refreshes release status when only PR checks change", async ({
  page,
}) => {
  const state = workspace();
  const repo = delivery();
  await controlledEvents(page);
  await evidenceRoutes(page,state);
  await page.route("**/api/state", (route) => route.fulfill({ json:bootstrap(state)}));
  await page.route("**/api/delivery/repositories?kind=palette*", (route) =>
    route.fulfill({ json: { repositories: [repo] } }),
  );
  const pr = state.data.snapshot.items[3];
  await page.goto(`/#/items/${encodeURIComponent(pr.id)}`);
  await expect(page.getByRole("heading", { name: pr.title })).toBeVisible();
  await page.keyboard.press("ControlOrMeta+k");
  await page.getByRole("combobox").fill("release:v1.4.0");
  const preview = page.getByRole("complementary", { name: "Result preview" });
  await expect(preview.getByTitle("Delivery: Affected")).toBeVisible();
  pr.ci = { outcome: "Failed", total: 1, failures: ["integration tests"] };
  state.data.revision++;
  repo.releases[0].investigation.checks = [pr.id];
  repo.releases[0].investigation.status = "Checks failed";
  await progress(page, { data: bootstrap(state).data });
  await expect(preview.getByTitle("Delivery: Checks failed")).toBeVisible();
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
    await evidenceRoutes(page,data);
    await page.route("**/api/state", (route) => {
      if (holdState) {
        heldState = route;
        return;
      }
      return route.fulfill({ json:bootstrap(data)});
    });
    await page.route("**/api/query", (route) => {
      queryCount++;
      return route.fulfill({ json: workResult(rows(data)) });
    });
    await page.route("**/api/delivery/repositories*", (route) => {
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
    await page.goto("/#/work");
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
      await heldState!.fulfill({ json:bootstrap(completedGet)});
    } else {
      const savedSettings = structuredClone(data.settings);
      data.settings.revision++;
      data.settings.config.users[0].name = "Newer config";
      data.settings.preferences.views["Newer view"] = {
        path: "/work",
        params: {},
        filter: data.settings.preferences.filter,
      };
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
    await expect.poll(() => deliveryCount).toBe(initialDeliveries);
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
  await evidenceRoutes(page,data);
  await page.route("**/api/state", (route) => {
    if (hold) {
      held = route;
      hold = false;
      return;
    }
    return route.fulfill({ json:bootstrap(old)});
  });
  await page.route("**/api/query", (route) => {
    queries++;
    return route.fulfill({ json: workResult(rows(data)) });
  });
  await page.route("**/api/delivery/repositories*", (route) => {
    deliveries++;
    return route.fulfill({ json: { repositories: [] } });
  });
  await page.goto("/#/work");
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
  old.settings.preferences.views["Later settings"] = {
    path: "/work",
    params: {},
    filter: old.settings.preferences.filter,
  };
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
  await held!.fulfill({ json:bootstrap(data)});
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
  await expect.poll(() => deliveries).toBe(beforeStale);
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
  await evidenceRoutes(page,data);
  await page.route("**/api/state", (route) => {
    held = route;
  });
  await page.route("**/api/query", (route) =>
    route.fulfill({ json: workResult(rows(data)) }),
  );
  await page.route("**/api/delivery/repositories*", (route) =>
    route.fulfill({ json: { repositories: [] } }),
  );
  await page.goto("/#/work");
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
  await held!.fulfill({ json:bootstrap(data)});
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
  await evidenceRoutes(page,data);
  await page.route("**/api/state", (route) => route.fulfill({ json:bootstrap(data)}));
  await page.route("**/api/query", (route) =>
    route.fulfill({ json: workResult(rows(data)) }),
  );
  await page.route("**/api/delivery/repositories*", (route) =>
    route.fulfill({ json: { repositories: [] } }),
  );
  await page.route("**/api/item?*", (route) => route.fulfill({ json: item }));
  let requested: unknown;
  await page.route("**/api/sync", (route) => {
    requested = route.request().postDataJSON();
    data.refresh.syncing = true;
    data.refresh.revision++;
    data.jobs = [
      {
        item_id: item.id,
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
  await page.goto("/#/work");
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
  data.jobs[0].state = "Succeeded";
  data.refresh.syncing = false;
  data.refresh.revision++;
  data.data.revision++;
  await page.evaluate(() => window.dispatchEvent(new Event("test-change")));
  await expect(
    page
      .getByRole("complementary", { name: "Inspector" })
      .getByText(item.description, { exact: true }),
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
    page
      .getByRole("complementary", { name: "Inspector" })
      .getByText(item.description, { exact: true }),
  ).toBeVisible();
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Settings", exact: true }).click();
  await page.getByRole("tab", { name: "Storage & sync", exact: true }).click();
  const toggle = page.getByRole("switch", {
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
  const github = page.getByRole("switch", {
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
