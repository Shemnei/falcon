import { expect, test } from "@playwright/test";

test("developer-filtered membership agrees in the matrix, inspector and repository", async ({ page, request }) => {
  const query = new URLSearchParams({repo:"falcon-demo/api",developer:"Alex Morgan"});
  const matrix = await (await request.get(`/api/delivery/matrix?${query}`)).json();
  const row = matrix.rows[0];
  expect(row.prs).toContain("github:falcon-demo/api#42");
  const details = await (await request.get(`/api/delivery/repositories?${query}`)).json();
  const investigation = details.repositories[0].upcoming.investigation;
  for (const field of ["prs", "tickets", "checks", "requirements", "status", "coverage", "gaps"]) {
    expect(investigation[field]).toEqual(row[field]);
  }
  await page.goto("/#/delivery?service=falcon-demo%2Fapi&developer=Alex+Morgan");
  await page.getByRole("row").filter({hasText:"falcon-demo/api"}).click();
  const inspector = page.getByRole("complementary", {name:"Inspector"});
  const included = inspector.locator("details").filter({hasText:"Included work"});
  await included.locator("summary").click();
  await expect(included.locator(".evidence-count")).toHaveText(String(row.prs.length + row.tickets.length));
  await expect(included.getByRole("button")).toHaveCount(row.prs.length + row.tickets.length);
  const labels = await included.getByRole("button").allTextContents();
  await inspector.getByRole("link",{name:"Open full page"}).click();
  const work = page.getByRole("region",{name:"Included work"});
  await expect(work.getByRole("button")).toHaveText(labels);
});

test("delivery keyboard inspection, saved scope and drilldown", async ({
  page,
}) => {
  await page.goto("/");
  const matrix = page.getByRole("table", { name: "Delivery matrix" });
  await expect(matrix.getByRole("row")).toHaveCount(4);
  await page.keyboard.press("j");
  await page.keyboard.press("Space");
  const inspector = page.getByRole("complementary", { name: "Inspector" });
  await expect(inspector).toContainText("falcon-demo/api");
  await expect(inspector).toContainText("Incomplete evidence");
  const divider = inspector.getByRole('separator', {name:'Resize inspector'});
  await divider.press('ArrowLeft');
  await expect(divider).toHaveAttribute('aria-valuenow', '536');
  await inspector.getByRole('button', {name:/Expose tenant SSO endpoints/}).first().click();
  await expect(inspector).toHaveCount(1);
  await expect(inspector.locator('.detail-key')).toHaveText('falcon-demo/api#42');
  await expect(divider).toHaveAttribute('aria-valuenow', '536');
  await inspector.getByRole('button', {name:'Previous inspection'}).click();
  await expect(inspector).toContainText('Incomplete evidence');
  await page.keyboard.press("Escape");
  await expect(inspector).toHaveCount(0);
  await page.keyboard.press("/");
  await page.keyboard.type("repo:web");
  await expect(matrix.getByRole("row")).toHaveCount(2);
  await page.getByRole("button", { name: "Save view", exact: true }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("textbox").fill("Frontend delivery");
  await dialog.getByRole("button", { name: "Save view" }).click();
  await page.goto("/#/releases");
  await expect(matrix.getByRole("row")).toHaveCount(10);
  await page.reload();
  await page
    .getByRole("button", { name: "Frontend delivery", exact: true })
    .click();
  await matrix.getByRole("button", { name: /falcon-demo\/web/ }).click();
  await expect(divider).toHaveAttribute('aria-valuenow', '536');
  await inspector.getByRole("link", { name: "Trace dependencies" }).click();
  await expect(
    page.getByRole("heading", { name: "Dependencies" }),
  ).toBeVisible();
  await page.getByRole("tab", { name: "Table", exact: true }).click();
  await expect(
    page.getByRole("table", { name: "Dependency links" }),
  ).toContainText("Includes");
});

test("deployment inspection prioritizes attempts and discloses the full evidence on demand", async ({ page }) => {
  await page.setViewportSize({width:1280, height:720});
  await page.goto('/#/deployments');
  await page.getByRole('row').filter({hasText:'falcon-demo/api'}).click();
  const panel = page.getByRole('complementary', {name:'Inspector'});
  await expect(panel.getByRole('heading').first()).toHaveText('Latest deployment attempts');
  await expect(page.getByRole('columnheader', {name:'staging'})).toBeInViewport({ratio:1});
  await expect(page.getByRole('button', {name:'Storage & sync',exact:true})).toBeInViewport({ratio:1});
  await expect(panel.getByRole('link',{name:'production'})).toBeVisible();
  await expect(panel.getByText('Evidence', {exact:true})).toHaveCount(2);
  await panel.getByText('Evidence', {exact:true}).first().click();
  await expect(panel.getByText(/description: depends-on: falcon-demo\/auth#31/)).toBeVisible();
  await panel.getByRole('button',{name:'Show 4 more'}).click();
  await expect(panel.getByText('Check or merge failure')).toBeVisible();
  await panel.getByRole('button',{name:'Show less'}).click();
  await expect(panel.getByText('Check or merge failure')).not.toBeVisible();
  await expect(panel.getByRole('link',{name:'Explore inventory →'})).not.toBeVisible();
  await panel.locator('summary').filter({hasText:'Dependency changes'}).click();
  await expect(panel.getByRole('link',{name:'Explore inventory →'})).toBeVisible();
  await page.goto('/#/security?kind=published');
  await page.getByRole('row').filter({hasText:'Affected'}).first().click();
  await expect(panel.getByRole('heading').first()).toHaveText('Security advisories');
});

test("service links expose package evidence and work cycles are independently filterable", async ({
  page,
}) => {
  await page.goto("/#/dependencies?view=table");
  const links = page.getByRole("table", { name: "Dependency links" });
  await links.getByRole("row").filter({ hasText: "Consumes" }).first().click();
  const inspector = page.getByRole("complementary", { name: "Inspector" });
  await expect(inspector).toContainText("bun.lock");
  await expect(inspector).toContainText("Identity match");
  for(const name of ['Work','Cycles only']){
    await page.getByRole('button',{name:'Filters',exact:true}).click();
    await page.getByRole('menuitemradio',{name,exact:true}).click();
  }
  await expect(links).toContainText("ENG-103");
  await expect(links).toContainText("APP-202");
  await page.goto("/#/deployments");
  const row = page.getByRole("row").filter({ hasText: "falcon-demo/web" });
  await expect(row).toContainText("failure");
  await expect(row).toContainText("success");
  await page.goto("/#/security?kind=published");
  await expect(
    page.getByRole("table", { name: "Delivery matrix" }),
  ).toContainText("Affected");
});
