import { expect, test } from "@playwright/test";
import { bootstrap, evidenceRoutes, metrics, workspace } from "./fixtures";

test("shared authors link to each profile and unmapped activity stays local to metrics", async ({
  page,
}) => {
  const data = workspace();
  const item = data.data.snapshot.items[3];
  item.raw = { author: { login: "AlEx" } };
  item.author_profiles = ["Alex Morgan", "Team"];
  data.settings.config.users.push({
    name: "Team",
    github: ["ALEX"],
    linear: [],
    jira: [],
  });
  await evidenceRoutes(page, data);
  await page.route("**/api/state", (r) => r.fulfill({ json: bootstrap(data) }));
  await page.route("**/api/metrics?*", (r) => {
    const report = metrics(data);
    report.pull_requests.activity = {
      guest: {
        unmapped: true,
        reviewed: 1,
        rounds: 1,
        timed: 0,
        seconds_per_line: null,
      },
    };
    return r.fulfill({ json: report });
  });
  await page.goto(
    `/#/metrics?start=2026-11-01&item=${encodeURIComponent(item.id)}&full=1`,
  );
  const facts = page.getByLabel("Pull request facts");
  await expect(facts).toContainText("AlEx");
  for (const name of item.author_profiles) {
    const link = facts.getByRole("link", { name, exact: true });
    await expect(link).toBeVisible();
    const params = new URLSearchParams(
      (await link.getAttribute("href"))!.split("?")[1],
    );
    expect(Object.fromEntries(params)).toMatchObject({
      label: name,
      developer: name,
      start: "2026-11-01",
    });
  }
  await page.goto("/#/metrics?tab=Developer");
  await page.getByRole("button", { name: "guest", exact: true }).click();
  const request = page.waitForRequest(
    (r) =>
      r.url().includes("/api/metrics?") &&
      r.url().includes("dimension=Reviews"),
  );
  await page.getByRole("button", { name: /1 submitted reviews/ }).click();
  const params = new URL((await request).url()).searchParams;
  expect(params.get("contributor")).toBe("guest");
  expect(params.has("developer")).toBe(false);
  await page.getByRole("button", { name: "Issues & PRs", exact: true }).click();
  await expect(page).toHaveURL(/#\/work$/);
  await expect(page.getByText("guest", { exact: true })).toHaveCount(0);
});
