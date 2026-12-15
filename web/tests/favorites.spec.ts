import {bootstrap,evidenceRoutes} from "./fixtures";
import { expect, test } from "@playwright/test";
import { rows, workspace, workResult } from "./fixtures";

// These are explicit server-result fixtures, not a client-side search parser.
const cases = [
  { text: "is:favorite", negative: false, alternative: false },
  { text: 'is:"favorite"', negative: false, alternative: false },
  { text: '"is:favorite"', negative: false, alternative: false },
  { text: '-is:"favorite"', negative: true, alternative: false },
  {
    text: 'is:"favorite" OR "Improve workspace onboarding"',
    negative: false,
    alternative: true,
  },
  {
    text: '-is:"favorite" OR "Improve workspace onboarding"',
    negative: true,
    alternative: true,
  },
  { text: "", negative: false, alternative: false },
];

for (const scenario of cases) {
  test(`favorite changes requery ${scenario.text || "favorites_only"} without stale cards`, async ({
    page,
  }) => {
    const data = workspace();
    const target = data.data.snapshot.items[3];
    const other = data.data.snapshot.items[0];
    data.data.snapshot.items = scenario.alternative
      ? [target, other]
      : [target];
    data.settings.preferences.filter.text = scenario.text;
    data.settings.preferences.filter.favorites_only = !scenario.text;
    data.settings.preferences.favorites = scenario.negative ? [] : [target.id];
    let queries = 0;
    await evidenceRoutes(page,data);
    await page.route("**/api/state", (route) => route.fulfill({ json:bootstrap(data)}));
    await page.route("**/api/delivery/repositories*", (route) =>
      route.fulfill({ json: { repositories: [] } }),
    );
    await page.route("**/api/item?*", (route) =>
      route.fulfill({ json: target }),
    );
    await page.route("**/api/query", (route) => {
      const query = route.request().postDataJSON();
      expect(query.text).toBe(scenario.text);
      expect(query.favorites_only).toBe(!scenario.text);
      queries++;
      const favorite = data.settings.preferences.favorites.includes(target.id);
      const selected = rows(data).filter(
        (row) => row.item.id === other.id || favorite !== scenario.negative,
      );
      return route.fulfill({ json: workResult(selected) });
    });
    await page.route("**/api/preferences", (route) => {
      const patch = route.request().postDataJSON();
      expect(patch).toEqual({ favorite: target.id });
      data.settings.preferences.favorites =
        data.settings.preferences.favorites.includes(target.id)
          ? []
          : [target.id];
      data.settings.revision++;
      return route.fulfill({ json: { settings: data.settings } });
    });
    await page.goto("/#/work");
    const card = page.locator(".work-card").filter({
      has: page.getByRole("button", { name: target.title, exact: true }),
    });
    await expect(card).toBeVisible();
    const before = queries;
    await card
      .getByRole("button", {
        name: `${scenario.negative ? "Favorite" : "Unfavorite"} ${target.key}`,
        exact: true,
      })
      .click();
    await expect.poll(() => queries).toBe(before + 1);
    await expect(card).toHaveCount(0);
    await expect(page.locator(".work-card")).toHaveCount(
      scenario.alternative ? 1 : 0,
    );
    await expect(page.getByRole('navigation', {name:'work pagination'})).toHaveText(
      scenario.alternative ? '1 item' : '0 items',
    );

    // Toggle back through the palette; the removed item must reappear too.
    await page.keyboard.press("ControlOrMeta+k");
    await page
      .getByRole("dialog", { name: "Command palette" }).getByRole("combobox")
      .fill(target.title);
    await page.keyboard.press("Enter");
    await page
      .getByRole("button", {
        name: scenario.negative ? "Unfavorite" : "Favorite",
        exact: true,
      })
      .click();
    await expect(
      page.getByRole("button", {
        name: scenario.negative ? "Favorite" : "Unfavorite",
        exact: true,
      }),
    ).toBeVisible();
    await page.getByRole("button", { name: "Issues & PRs", exact: false }).click();
    await expect(card).toBeVisible();
  });
}
