import { expect, test } from "@playwright/test";

test("queue shortcuts narrow all pages and survive saving and reopening a view", async ({
  page,
}) => {
  const queue =
    "/#/work?view=Kanban&group=Stage&developer=&text=&scope=&favorites_only=0&tickets_first=0&include_done=1";
  await page.goto(`${queue}&page=1`);
  const summary = page.getByRole("group", { name: "Work summary" });
  const review = summary.getByRole("button", { name: /^In review/ });
  const progress = summary.getByRole("button", { name: /^In progress/ });
  const pagination = page.getByRole("navigation", { name: "work pagination" });
  await expect(pagination).toContainText("101–");
  const total = Number(await review.locator("strong").innerText());
  const otherCount = await progress.locator("strong").innerText();
  await review.click();
  await expect(page).toHaveURL(/focus=review/);
  await expect(page).not.toHaveURL(/page=/);
  await expect(pagination).toHaveText(`${total} items`);
  await expect(page.locator(".column-title h2")).toHaveText(["Review"]);
  await expect(progress.locator("strong")).toHaveText(otherCount);
  await page
    .getByRole("button", { name: "Save current view", exact: true })
    .click();
  const dialog = page.getByRole("dialog", { name: "Save view" });
  await dialog.getByLabel("View name").fill("Review queue");
  await dialog.getByRole("button", { name: "Save view" }).click();
  await review.click();
  await expect(review).toHaveAttribute("aria-pressed", "false");
  await page.getByRole("button", { name: "Review queue", exact: true }).click();
  await expect(review).toHaveAttribute("aria-pressed", "true");
  await expect(pagination).toHaveText(`${total} items`);
  await page.goto(`${queue}&focus=review&page=1`);
  await expect(page).not.toHaveURL(/page=/);
  await expect(review).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator(".queue-card")).toHaveCount(total);
  await page.getByRole("button", { name: "Clear filters" }).click();
  await expect(page).not.toHaveURL(/focus=/);
  await expect(page.getByLabel("Active work filters")).toHaveCount(0);
  await expect(page.locator(".column-title h2")).toHaveText([
    "Backlog",
    "Ready",
    "In progress",
    "Review",
  ]);
});

test("follow a cached ticket prerequisite to deployment evidence", async ({
  page,
  request,
}) => {
  const items=await (await request.post("/api/palette",{headers:{"X-Falcon-Request":"1"},data:{text:"SEC-301"}})).json();
  const ticket = items.find(
    (i: { key: string }) => i.key === "SEC-301",
  );
  await page.goto(`/#/items/${encodeURIComponent(ticket.id)}`);
  await page.getByRole("tab", { name: /^Relationships/ }).click();
  const views = page.getByRole("tablist", { name: "Relationship view" });
  await views.getByRole("tab", { name: "Graph" }).click();
  await page
    .locator(".react-flow__node")
    .filter({ hasText: "OPS-401" })
    .click();
  await views.getByRole("tab", { name: "List" }).click();
  const row = page
    .getByRole("row")
    .filter({ hasText: "@deployed(staging)" })
    .filter({ hasText: "OPS-401" });
  await row.locator("summary").click();
  const evidence = row.getByRole("link", { name: /^Inspect deployment/ });
  const sha = (await evidence.innerText()).split(" ").at(-1)!;
  await evidence.click();
  const attempt = page.getByRole("region", { name: "Deployment attempt" });
  await expect(attempt.getByRole("link", { name: "staging" })).toBeVisible();
  await expect(
    attempt.getByText(new RegExp(`^${sha}[0-9a-f]{28}$`)),
  ).toBeVisible();
});

// No browser response mocks: the server seeds a fresh SQLite database each run.
test("Rust-seeded work, dependencies, details, delivery, and history reach the UI", async ({
  page,
  request,
}) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.goto("/");
  await expect(page.getByText("DEMO", { exact: true })).toBeVisible();
  await expect(page.getByText("7 scopes seeded")).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Refresh", exact: true }),
  ).toBeDisabled();

  const state = await (await request.get("/api/state")).json();
  expect(state.settings.demo_mode).toBe(true);
  expect(state.data.snapshot.items).toBeUndefined();
  const scopes=await (await request.get("/api/scopes")).json();
  expect(
    new Set(scopes.filter((s:{total:number})=>s.total>0).map((s: { source: string }) => s.source)),
  ).toEqual(new Set(["GitHub", "Jira", "Linear"]));
  const database = state.settings.database;
  expect(database).toContain("demo-runs/");

  await page
    .getByRole("button", { name: "Cross-service dependencies", exact: true })
    .click();
  await expect(
    page.getByRole("tab", { name: "Graph", exact: true }),
  ).toHaveAttribute("aria-selected", "true");
  await expect(page.locator(".react-flow__node").first()).toBeVisible();
  await expect(page.locator(".react-flow__edge").first()).toBeAttached();
  await expect(
    page
      .getByText("Roll out organization SSO across the platform", {
        exact: true,
      })
      .first(),
  ).toBeVisible();
  const query = await request.post("/api/query", {
    data: { text: '"Dependency lab"', tickets_first: true, include_done: true },
    headers: { "X-Falcon-Request": "1" },
  });
  const result = await query.json();
  expect(result.total).toBeLessThan(30);
  expect(
    result.rows.some((row: { children: unknown[] }) => row.children.length > 1),
  ).toBe(true);

  await page.goto("/#/items/github%3Afalcon-demo%2Fweb%2352");
  await expect(
    page.getByRole("heading", {
      name: "Wire organization login into the workspace",
      exact: true,
    }),
  ).toBeVisible();
  await page.getByRole("tab", { name: /^Comments/ }).click();
  const mentionedTicket = page
    .locator(".comment")
    .getByRole("link", { name: "SEC-301", exact: true })
    .first();
  await expect(mentionedTicket).toBeVisible();
  await mentionedTicket.click();
  await expect(page.locator(".detail-key")).toHaveText("SEC-301");
  await page.goto("/#/repos/falcon-demo%2Fweb?tab=Releases");
  await expect(
    page.getByRole("heading", { name: "Upcoming release", exact: true }),
  ).toBeVisible();
  await expect(page.getByText("v1.1.0", { exact: true }).first()).toBeVisible();
  const candidate = page.locator(".release-card.upcoming");
  await candidate
    .locator("summary")
    .filter({ hasText: "Dependency evidence" })
    .click();
  await candidate
    .getByRole("link", { name: "Package dependency graph" })
    .click();
  await page.locator(".react-flow__node").filter({ hasText: "lodash" }).click();
  const pkg = page
    .getByRole("complementary", { name: "Inspector" })
    .getByRole("region", { name: "Package" });
  await expect(pkg).toContainText("lodash");
  await expect(pkg).toContainText("npm");

  await page.goto("/#/metrics?start=2026-10-18&end=2026-11-17");
  await expect(
    page.getByRole("img", {
      name: /Summary counts over time, \d+ observations/,
    }),
  ).toBeVisible();
  await page.getByRole("tab", { name: "Pull requests", exact: true }).click();
  await expect(page.getByText("Opened", { exact: true }).first()).toBeVisible();
  await page.reload();
  await expect(page.getByText("DEMO", { exact: true })).toBeVisible();
  expect(
    (await (await request.get("/api/state")).json()).settings.database,
  ).toBe(database);
  expect(errors).toEqual([]);
});
