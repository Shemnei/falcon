import {bootstrap,evidenceRoutes} from "./fixtures";
import { expect, test } from '@playwright/test';
import { workspace, delivery, metrics, rows, workResult } from './fixtures';

test('merged workspace moves up and down services, scopes, releases and work in all three views', async ({ page }) => {
  const data = workspace();
  data.settings.config.jira = {base_url:'https://example.atlassian.net',projects:['ENG'],email_env:'JIRA_EMAIL',token_env:'JIRA_TOKEN'};
  data.settings.config.linear = {teams:['PLAT'],token_env:'LINEAR_TOKEN'};
  data.data.snapshot.items.push({...data.data.snapshot.items[0],id:'jira:https://example.atlassian.net:ENG-1',key:'ENG-1',title:'Jira issue',scope:'ENG',source:'Jira',kind:'Ticket'});
  data.data.snapshot.items.push({...data.data.snapshot.items[0],id:'linear:one',key:'PLAT-1',title:'Linear issue',scope:'PLAT',source:'Linear',kind:'Ticket'});
  await evidenceRoutes(page,data);
  await page.route('**/api/state', route => route.fulfill({json:bootstrap(data)}));
  await page.route('**/api/query', route => {
    const ids = route.request().postDataJSON().item_ids as string[] | null;
    return route.fulfill({json:workResult(rows(data).filter(row=>!ids||ids.includes(row.item.id)))});
  });
  await page.route('**/api/preferences', route => {const patch=route.request().postDataJSON();if(patch.filter)data.settings.preferences.filter=patch.filter;data.settings.revision++;return route.fulfill({json:{settings:data.settings}});});
  await page.route('**/api/delivery/repositories*', route => route.fulfill({json:{repositories:[delivery()]}}));
  await page.goto('/#/work');
  await expect(page.getByRole('heading',{name:'Issues & PRs',exact:true})).toBeVisible();
  await expect(page.getByRole('button',{name:'Jira issue',exact:true})).toBeVisible();
  await expect(page.getByRole('button',{name:'Linear issue',exact:true})).toBeVisible();
  await expect(page.getByRole('navigation',{name:'Main navigation'}).getByRole('button',{name:'Items browser',exact:true})).toHaveCount(0);
  await page.getByRole('button',{name:'Browse GitHub acme/platform',exact:true}).first().click();
  await expect(page.getByRole('heading',{name:'acme/platform',exact:true})).toBeVisible();
  await expect(page).toHaveURL(/#\/repos\/acme%2Fplatform\?tab=Overview$/);
  await page.goBack();
  await expect(page.getByRole('heading',{name:'Issues & PRs',exact:true})).toBeVisible();
  await page.getByRole('button',{name:'Browse services',exact:true}).click();
  await page.getByRole('navigation',{name:'Workspace hierarchy'}).getByRole('button',{name:'All scopes',exact:true}).click();
  await expect(page.getByRole('button',{name:'acme/platform',exact:true})).toBeVisible();
  await expect(page.getByRole('button',{name:'ENG',exact:true})).toBeVisible();
  await expect(page.getByRole('button',{name:'PLAT',exact:true})).toBeVisible();
  await page.getByRole('navigation',{name:'Workspace hierarchy'}).getByRole('button',{name:'Services',exact:true}).click();
  await expect(page.getByRole('button',{name:'GitHub',exact:true})).toBeVisible();
  await expect(page.getByRole('button',{name:'Jira',exact:true})).toBeVisible();
  await expect(page.getByRole('button',{name:'Linear',exact:true})).toBeVisible();
  await page.getByRole('tab',{name:'Graph',exact:true}).click();
  await expect(page.locator('.react-flow__node')).toHaveCount(3);
  await page.getByRole('tab',{name:'List',exact:true}).click();
  await page.getByRole('button',{name:/^GitHub repositor/}).click();
  await page.getByRole('complementary',{name:'Inspector'}).getByRole('link',{name:'Open full page'}).click();
  await expect(page.getByRole('tab',{name:'List',exact:true})).toHaveAttribute('aria-selected','true');
  await page.getByRole('button',{name:'acme/platform GitHub',exact:true}).press('Enter');
  await page.getByRole('link',{name:'v1.4.0',exact:true}).click();
  await page.getByRole('tab',{name:'Kanban',exact:true}).click();
  await expect(page.getByRole('heading',{name:'v1.4.0',exact:true})).toBeVisible();
  await expect(page.getByRole('button',{name:'Implement release inspection',exact:true})).toBeVisible();
  await page.getByRole('button',{name:'@acme/auth',exact:true}).click();
  await expect(page.getByRole('complementary', {name:'Inspector'})).toContainText('@acme/auth');
  await expect(page.getByRole('complementary', {name:'Inspector'}).getByText('2.4.1',{exact:true})).toBeVisible();
  await page.keyboard.press('Escape');
  await page.reload();
  await expect(page.getByRole('heading',{name:'v1.4.0',exact:true})).toBeVisible();
  await page.getByRole('tab',{name:'Graph',exact:true}).click();
  await expect(page.locator('.react-flow__node')).toHaveCount(3);
  await page.getByRole('navigation',{name:'Workspace hierarchy'}).getByRole('button',{name:'Services',exact:true}).click();
  await page.getByRole('tab',{name:'List',exact:true}).click();
  await page.getByRole('button',{name:'Jira projects and source work',exact:true}).press('Enter');
  await page.getByRole('button',{name:'ENG Jira',exact:true}).press('Enter');
  await page.getByRole('button',{name:'ENG-1 Jira issue',exact:true}).click();
  await expect(page.getByRole('complementary', {name:'Inspector'})).toContainText('Jira issue');
  await page.keyboard.press('Escape');
  await page.getByRole('navigation',{name:'Workspace hierarchy'}).getByRole('button',{name:'Services',exact:true}).click();
  await page.getByRole('button',{name:'Linear teams and source work',exact:true}).press('Enter');
  await page.getByRole('button',{name:'PLAT Linear',exact:true}).press('Enter');
  await expect(page.getByRole('button',{name:'PLAT-1 Linear issue',exact:true})).toBeVisible();
});

test('overview links to CI outcomes and shares use only CI items', async ({page}) => {
  const data = workspace(), report = metrics(data);
  const passing={dimension:'CI',label:'Passing',current:3,previous:0,delta:3,share:75,trend:{delta:3,percent:null}};
  report.dimensions.CI={total:4,groups:[passing]};
  report.points.at(-1)!.counts.push(
    { dimension: 'Summary', label: 'All work', count: 10 },
    { dimension: 'CI', label: 'Passing', count: 3 },
    { dimension: 'CI', label: 'Unknown', count: 1 },
  );
  await evidenceRoutes(page,data);
  await page.route('**/api/state', route => route.fulfill({ json:bootstrap(data)}));
  await page.route('**/api/metrics?*', route => route.fulfill({ json: report }));
  await page.goto('/#/metrics');
  await expect(page.getByRole('button',{name:/CI Passing 3/})).toContainText('+3 (from zero)');
  await page.getByRole('button', { name: /CI Passing 3/ }).click();
  await expect(page.getByRole('heading', { name: 'CI: Passing' })).toBeVisible();
  await expect(page.getByRole('tab',{name:'Breakdowns'})).toHaveAttribute('aria-selected','true');
  await expect(page.getByRole('tab',{name:'CI',exact:true})).toHaveAttribute('aria-selected','true');
  await expect(page.getByRole('row').filter({ has: page.getByRole('button', { name: 'Passing', exact: true }) })).toContainText('75%');
});

test('trend inspection distinguishes missing days, toggles series and keeps the chosen interval', async ({page}) => {
  const data = workspace(), report = metrics(data);
  report.dimensions.Summary.groups.push({...report.dimensions.Summary.groups[0],label:'All work'});
  for(const point of [...report.points,...report.weekly]) point.counts.push({dimension:'Summary',label:'All work',count:4});
  await evidenceRoutes(page,data);
  await page.route('**/api/state',route=>route.fulfill({json:bootstrap(data)}));
  await page.route('**/api/metrics?*',route=>route.fulfill({json:report}));
  await page.goto('/#/metrics');
  const cursor=page.getByRole('slider',{name:'Inspect observations'});
  await cursor.focus();
  await cursor.press('ArrowLeft');
  await expect(cursor).toHaveAttribute('aria-valuetext',/2026-11-03 UTC · No observation/);
  await cursor.press('ArrowLeft');
  await expect(cursor).toHaveAttribute('aria-valuetext',/Review backlog: 2, All work: 4/);
  const legend=page.locator('.chart-legend');
  await legend.getByRole('button',{name:/All work/}).click();
  await expect(legend.getByRole('button',{name:/Review backlog/})).toBeDisabled();
  await expect(cursor).not.toHaveAttribute('aria-valuetext',/All work/);
  await page.getByRole('tab',{name:'Weekly'}).click();
  await page.reload();
  await expect(page.getByRole('tab',{name:'Weekly'})).toHaveAttribute('aria-selected','true');
  await expect(page.getByText(/One observation available/)).toBeVisible();
  await cursor.focus();
  await expect(cursor).toHaveAttribute('aria-valuetext',/2026-11-04 UTC · Review backlog: 1/);
});

test('metrics charts compare observations, filters reach the API, and historical drilldowns retain their data', async ({page}) => {
  const data = workspace();
  const report = metrics(data);
  report.items = report.items.map(item => ({...item,title:'Historical release inspection'}));
  const requests: URL[] = [];
  await page.route('**/api/preferences', route => { const patch=route.request().postDataJSON(); if(patch.filter)data.settings.preferences.filter=patch.filter;data.settings.revision++;return route.fulfill({json:{settings:data.settings}}); });
  await evidenceRoutes(page,data);
  await page.route('**/api/state',route => route.fulfill({json:bootstrap(data)}));
  await page.route('**/api/metrics?*',route => {requests.push(new URL(route.request().url())); return route.fulfill({json:report});});
  await page.goto('/#/metrics');
  await expect(page.getByRole('img',{name:'Summary counts over time, 2 observations'})).toBeVisible();
  await expect(page.getByRole('cell',{name:'-2',exact:true})).toBeVisible();
  await expect(page.getByRole('button',{name:'Metrics developer',exact:true})).toHaveCount(0);
  await page.getByRole('group',{name:'Developer',exact:true}).getByRole('button',{name:'Alex Morgan',exact:true}).click();
  for(const value of ['GitHub','acme/platform','Review','Pull requests']) {
    await page.getByRole('button',{name:'Filters',exact:true}).click();
    await page.getByRole('menuitemradio',{name:value,exact:true}).click();
  }
  await page.getByRole('button',{name:'Metrics date range',exact:true}).click();
  await page.getByRole('menuitem',{name:'Custom range…',exact:true}).click();
  await page.getByLabel('Metrics from', {exact:true}).fill('2026-11-02');
  await page.getByLabel('Metrics to', {exact:true}).fill('2026-11-05');
  await page.getByRole('button',{name:'Apply range',exact:true}).click();
  await expect.poll(() => requests.at(-1)?.searchParams.get('end')).toBe('2026-11-05');
  const filters = requests.at(-1)!.searchParams;
  expect(Object.fromEntries(filters)).toMatchObject({source:'GitHub',scope:'acme/platform',developer:'Alex Morgan',status:'Review',kind:'PullRequest',start:'2026-11-02',end:'2026-11-05'});
  await page.getByRole('tab',{name:'Developers',exact:true}).click();
  await expect(page.getByRole('img',{name:'Developer counts over time, 2 observations'})).toBeVisible();
  await expect(page.getByRole('tab',{name:'Developers',exact:true})).toHaveAttribute('aria-selected','true');
  await page.getByRole('table').getByRole('button',{name:'Alex Morgan',exact:true}).click();
  await page.getByRole('button',{name:/Historical release inspection/}).click();
  await expect(page.getByRole('complementary', {name:'Inspector'})).toContainText('Historical release inspection');
  await page.getByRole('button',{name:'Open full page',exact:true}).click();
  await expect(page.getByRole('complementary', {name:'Inspector'})).toHaveCount(0);
  await expect(page.getByRole('heading',{name:'Historical release inspection',exact:true})).toBeVisible();
  await page.reload();
  await expect(page.getByRole('heading',{name:'Historical release inspection',exact:true})).toBeVisible();
  await page.getByRole('button',{name:'Back to metrics',exact:true}).click();
  await expect(page.getByRole('tab',{name:'Developers',exact:true})).toHaveAttribute('aria-selected','true');
  await page.getByRole('button',{name:'Clear filters',exact:true}).click();
  await expect(page).toHaveURL(/#\/metrics\?developer=Alex\+Morgan&tab=Developer$/);
  await expect(page.getByRole('button',{name:'Alex Morgan',exact:true}).first()).toHaveAttribute('aria-pressed','true');
  await page.getByRole('button',{name:'All developers',exact:true}).click();
  await expect.poll(() => requests.at(-1)?.searchParams.has('developer')).toBe(false);
  for (const viewport of [{width:1440,height:1000},{width:390,height:844}]) {
    await page.setViewportSize(viewport);
    const before = await page.getByRole('tab',{name:'Developers',exact:true}).boundingBox();
    await page.locator('.analytics-content').evaluate(element => {element.scrollTop=1000;});
    const after = await page.getByRole('tab',{name:'Developers',exact:true}).boundingBox();
    expect(after?.y).toBe(before?.y);
    expect(await page.evaluate(() => document.documentElement.scrollHeight <= innerHeight)).toBe(true);
  }
});
