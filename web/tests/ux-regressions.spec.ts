import { expect, test, type Page } from '@playwright/test';
import { delivery, metrics, rows, workspace, workResult } from './fixtures';

async function mockWorkspace(page: Page) {
  const data = workspace();
  const report = delivery();
  await page.route('**/api/state', route => route.fulfill({ json: data }));
  await page.route('**/api/query', route => {
    const ids = route.request().postDataJSON().item_ids as string[] | null;
    return route.fulfill({ json: workResult(rows(data).filter(row => !ids || ids.includes(row.item.id))) });
  });
  await page.route('**/api/delivery', route => route.fulfill({ json: { repositories: [report] } }));
  await page.route('**/api/preferences', route => {
    const patch = route.request().postDataJSON();
    if (patch.filter) data.settings.preferences.filter = patch.filter;
    if (patch.save_view) data.settings.preferences.views[patch.save_view] = patch.filter;
    if (patch.favorite) data.settings.preferences.favorites = data.settings.preferences.favorites.includes(patch.favorite)
      ? data.settings.preferences.favorites.filter(id => id !== patch.favorite) : [...data.settings.preferences.favorites, patch.favorite];
    data.settings.revision++;
    return route.fulfill({ json: { settings: data.settings } });
  });
  return { data, report };
}

test('compact queue, visible filter state and keyboard search persist without stealing input', async ({ page }) => {
  await mockWorkspace(page);
  await page.goto('/');
  await expect(page.getByLabel('Work summary')).toContainText('Active work');
  await expect(page.locator('.work-queue .metric-grid')).toHaveCount(0);
  await page.getByRole('button', { name: 'Display', exact: true }).click();
  await page.getByRole('menuitemcheckbox', { name: 'Compact layout', exact: true }).click();
  await expect(page.locator('.work-queue')).toHaveClass(/compact-queue/);
  await page.reload();
  await expect(page.locator('.work-queue')).toHaveClass(/compact-queue/);
  await page.locator('h1').click();
  await page.keyboard.press('/');
  const search = page.getByLabel('Filter work', { exact: true });
  await expect(search).toBeFocused();
  await search.fill('path');
  await page.keyboard.press('/');
  await expect(search).toHaveValue('path/');
  await search.fill('');
  await page.getByRole('button', { name: 'Filters', exact: true }).click();
  await page.getByRole('menuitemcheckbox', { name: 'Favorites only', exact: true }).click();
  await expect(page.getByLabel('Active work filters')).toContainText('Favorites only');
  await page.getByRole('button', { name: 'Clear filters', exact: true }).click();
  await expect(page.getByLabel('Active work filters')).toHaveCount(0);
  await page.keyboard.press('ControlOrMeta+k');
  const command = page.getByRole('dialog', { name: 'Command palette' }).getByRole('combobox');
  await command.fill('repo');
  await page.keyboard.press('/');
  await expect(command).toHaveValue('repo/');
});

test('table density is shared across work, metrics and settings without shortcut instructions', async ({ page }) => {
  const { data } = await mockWorkspace(page);
  await page.route('**/api/metrics?*', route => route.fulfill({ json: metrics(data) }));
  await page.goto('/');
  await expect(page.getByText('/ to filter', { exact: false })).toHaveCount(0);
  await expect(page.locator('.statusbar kbd')).toHaveCount(0);
  await page.getByRole('button', { name: 'Display', exact: true }).click();
  await page.getByRole('menuitemcheckbox', { name: 'Compact layout', exact: true }).click();
  await page.getByRole('tab', { name: 'List', exact: true }).click();
  await expect(page.getByRole('table', { name: 'Work items', exact: true })).toHaveClass(/data-table-content/);
  await expect(page.locator('.data-table')).toHaveClass(/data-table-compact/);
  await page.getByRole('button', { name: 'Metrics', exact: true }).click();
  await expect(page.getByRole('table', { name: 'Observation comparison' })).toBeVisible();
  await expect(page.locator('.data-table').first()).toHaveClass(/data-table-compact/);
  await page.getByRole('button', { name: 'Observation comparison display', exact: true }).click();
  await page.getByRole('menuitemcheckbox', { name: 'Compact layout', exact: true }).click();
  await expect(page.locator('.data-table').first()).not.toHaveClass(/data-table-compact/);
  await page.reload();
  await expect(page.locator('.data-table').first()).not.toHaveClass(/data-table-compact/);
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Workspace settings' });
  await dialog.getByRole('button', { name: 'Developers', exact: true }).click();
  await expect(dialog.locator('.data-table').first()).toBeVisible();
  await dialog.getByRole('button', { name: /display$/ }).first().click();
  await page.getByRole('menuitemcheckbox', { name: 'Compact layout', exact: true }).click();
  await expect(dialog.locator('.data-table').first()).toHaveClass(/data-table-compact/);
});

test('shared toolbar owns display options and clears settings filters together', async ({ page }) => {
  await mockWorkspace(page);
  await page.goto('/');
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Workspace settings' });
  await dialog.getByRole('button', { name: 'Developers', exact: true }).click();
  const collection = dialog.locator('.collection-manager').first();
  await expect(collection.getByRole('button', { name: /display$/ })).toHaveCount(1);
  await collection.getByRole('button', { name: 'Filters', exact: true }).click();
  await page.getByRole('menuitemradio', { name: 'Selected', exact: true }).click();
  await expect(collection.getByRole('button', { name: 'Remove Selection: selected', exact: true })).toBeVisible();
  await collection.getByRole('combobox').fill('platform');
  await collection.getByRole('button', { name: 'Clear filters', exact: true }).click();
  await expect(collection.getByRole('combobox')).toHaveValue('');
  await expect(collection.getByRole('button', { name: 'Remove Selection: selected', exact: true })).toHaveCount(0);
  await dialog.getByRole('button', { name: 'Close', exact: true }).first().click();
  await page.getByRole('button', { name: 'Implement release inspection', exact: true }).click();
  await page.getByRole('tab', { name: /^Relationships/ }).click();
  const relationships = page.locator('.dependency-views');
  await relationships.getByRole('tab', { name: 'List', exact: true }).click();
  await expect(relationships.getByRole('button', { name: 'Display', exact: true })).toHaveCount(1);
  await relationships.getByRole('button', { name: 'Display', exact: true }).click();
  await expect(page.getByRole('menuitemcheckbox', { name: 'Compact layout', exact: true })).toBeVisible();
  await page.getByRole('menuitemradio', { name: 'None', exact: true }).click();
  await expect(relationships.getByRole('rowgroup').getByRole('columnheader', { name: 'Dependency', exact: true })).toHaveCount(0);
});

test('related items expand explicitly without opening a detail drawer', async ({ page }) => {
  const { data } = await mockWorkspace(page);
  const related = rows(data);
  related[0].children = [data.data.snapshot.items[3]];
  await page.route('**/api/query', route => route.fulfill({ json: workResult(related) }));
  await page.goto('/');
  const details = page.locator('.card-related').first();
  await expect(details).not.toHaveAttribute('open');
  await details.locator('summary').click();
  await expect(details).toHaveAttribute('open', '');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await page.getByRole('tab', { name: 'List', exact: true }).click();
  const listDetails = page.locator('.table-related').first();
  await expect(listDetails).not.toHaveAttribute('open');
  await listDetails.locator('summary').click();
  await expect(listDetails.getByRole('button')).toBeVisible();
});

test('card surfaces, avatar filters, search chips and persisted theme work together', async ({ page }) => {
  const { data } = await mockWorkspace(page);
  await page.goto('/');
  const card = page.locator('.work-card').filter({ has: page.getByRole('button', { name: 'Implement release inspection', exact: true }) });
  await card.locator('.card-footer').click();
  await expect(page.getByRole('dialog')).toBeVisible();
  await expect(page.getByRole('link', { name: 'Open in GitHub' })).toBeVisible();
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Alex Morgan', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Alex Morgan', exact: true })).toHaveAttribute('aria-pressed', 'true');
  await expect.poll(() => data.settings.preferences.filter.developer).toBe('Alex Morgan');
  const search = page.getByLabel('Filter work', { exact: true });
  await search.fill('source:GitHub is:draft');
  await expect(page.getByRole('button', { name: 'Remove is:draft', exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Remove is:draft', exact: true }).click();
  await expect(search).toHaveValue('source:GitHub');
  await search.fill('source:');
  await expect(page.locator('datalist option[value="source:Linear"]')).toHaveCount(1);
  await expect(page.getByRole('button', { name: /Search anything/ })).toHaveCount(0);
  if (await page.getByRole('button', { name: 'Use light theme' }).count()) await page.getByRole('button', { name: 'Use light theme' }).click();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
  await page.reload();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
  await page.getByRole('button', { name: 'Use dark theme' }).click();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
});

test('PR metric groups show lines, event counts, duration coverage and source details', async ({ page }) => {
  const { data } = await mockWorkspace(page);
  const item = data.data.snapshot.items[3];
  const totals = { prs: 1, opened: 1, closed: 0, merged: 0, opened_coverage:1,closed_coverage:1,merged_coverage:1, additions: 25, deletions: 7, lines_coverage: 1, observed_hours: { Draft: 2, 'In review': 3 } };
  const report=metrics(data);
  await page.route('**/api/metrics?*', route => route.fulfill({ json: { ...report, pull_requests: { ...report.pull_requests,total: totals, developers: { Alex: totals }, repositories: { 'acme/platform': totals }, rows: [{ item, author: 'alex', opened: true, closed: false, merged: false, additions: 25, deletions: 7, observed_hours: totals.observed_hours }] } } }));
  await page.goto('/#/metrics?tab=Pull%20requests');
  await expect(page.getByRole('cell', { name: '2.0h', exact: true })).toBeVisible();
  await page.getByRole('tab', { name: 'Developer', exact: true }).last().click();
  await expect(page.getByRole('cell', { name: 'Alex · 1 PRs', exact: true })).toBeVisible();
  await page.getByRole('tab', { name: 'Repository', exact: true }).click();
  await expect(page.getByRole('cell', { name: 'acme/platform · 1 PRs', exact: true })).toBeVisible();
  await page.getByRole('tab', { name: 'Pull request', exact: true }).click();
  await page.getByRole('button', { name: `${item.key} · ${item.title}`, exact: true }).click();
  await expect(page.getByRole('dialog', { name: item.title, exact: true })).toBeVisible();
});

test('failed view saves preserve the draft, retry, and save the URL-selected view', async ({ page }) => {
  const { data } = await mockWorkspace(page);
  let fail = true;
  await page.route('**/api/preferences', route => fail
    ? route.fulfill({ status: 503, json: { error: 'Storage unavailable' } })
    : route.fallback());
  await page.goto('/#/work?view=Graph');
  await expect(page.locator('.react-flow__node')).toHaveCount(7);
  await page.getByRole('button', { name: 'Save current view', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Save view', exact: true });
  await dialog.getByLabel('View name').fill('Graph review');
  await dialog.getByRole('button', { name: 'Save view', exact: true }).click();
  await expect(dialog.getByRole('alert')).toHaveText('Storage unavailable');
  await expect(dialog.getByLabel('View name')).toHaveValue('Graph review');
  expect(data.settings.preferences.views['Graph review']).toBeUndefined();
  fail = false;
  await dialog.getByRole('button', { name: 'Save view', exact: true }).click();
  await expect(dialog).toHaveCount(0);
  expect(data.settings.preferences.views['Graph review'].view).toBe('Graph');
});

test('only favorite changes requery work; unrelated saves and previews share derived data', async ({ page }) => {
  await mockWorkspace(page);
  let queries = 0, deliveries = 0;
  page.on('request', request => {
    if (request.url().endsWith('/api/query')) queries++;
    if (request.url().endsWith('/api/delivery')) deliveries++;
  });
  await page.goto('/');
  await expect(page.getByRole('button', { name: 'Implement release inspection', exact: true })).toBeVisible();
  await expect.poll(() => deliveries).toBe(1);
  const initialQueries = queries;
  await page.keyboard.press('ControlOrMeta+k');
  await expect(page.getByRole('dialog', { name: 'Command palette' })).toBeVisible();
  await page.keyboard.press('Escape');
  await page.waitForTimeout(400);
  expect(queries).toBe(initialQueries);
  await page.getByRole('button', { name: 'Favorite acme/platform#43', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Unfavorite acme/platform#43', exact: true })).toBeVisible();
  await expect.poll(() => queries).toBe(initialQueries + 1);
  await page.getByRole('button', { name: 'Save current view', exact: true }).click();
  const save = page.getByRole('dialog', { name: 'Save view', exact: true });
  await save.getByLabel('View name').fill('Favorite workspace');
  await save.getByRole('button', { name: 'Save view', exact: true }).click();
  await expect(save).toHaveCount(0);
  // Observe past the query and preference debounce windows.
  await page.waitForTimeout(400);
  expect(queries).toBe(initialQueries + 1);
  expect(deliveries).toBe(1);
  await page.getByRole('navigation', { name: 'Workspace hierarchy' }).getByRole('button', { name: 'All scopes', exact: true }).click();
  await page.getByRole('button', { name: 'Preview acme/platform', exact: true }).click();
  await expect(page.getByRole('dialog', { name: 'acme/platform', exact: true })).toBeVisible();
  expect(deliveries).toBe(1);
});

test('global palette opens current work from historical metrics without refetching for favorites', async ({ page }) => {
  const { data } = await mockWorkspace(page);
  const report = metrics(data);
  report.items = report.items.map(item => ({ ...item, title: 'Historical release inspection' }));
  let requests = 0;
  await page.route('**/api/metrics?*', route => { requests++; return route.fulfill({ json: report }); });
  await page.goto('/#/metrics');
  await page.getByRole('button', { name: /Review backlog/ }).first().click();
  await page.getByRole('button', { name: /Historical release inspection/ }).click();
  await page.getByRole('button', { name: 'Favorite', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Unfavorite', exact: true })).toBeVisible();
  expect(requests).toBe(1);
  await page.keyboard.press('Escape');
  await page.keyboard.press('ControlOrMeta+k');
  await page.getByRole('dialog', { name: 'Command palette' }).getByRole('combobox').fill('Improve workspace onboarding');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/#\/items\//);
  await expect(page.getByRole('heading', { name: 'Improve workspace onboarding', exact: true })).toBeVisible();
  await expect(page.getByText(/Historical observation:/)).toHaveCount(0);
});

test('quick jump opens repositories and nested entities by keyboard', async ({ page }) => {
  await mockWorkspace(page);
  await page.goto('/#/metrics');
  const search = page.getByRole('dialog', { name: 'Command palette' }).getByRole('combobox');
  await page.keyboard.press('Control+k');
  await search.fill('acme/platform');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/#\/repos\/acme%2Fplatform\?tab=Overview$/);
  await page.keyboard.press('Control+k');
  await search.fill('@acme/auth');
  await expect(page.getByRole('option', { name: /@acme\/auth.*v1\.4\.0/ })).toBeVisible();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('dialog', { name: '@acme/auth' })).toBeVisible();
});

test('failed work loading is retryable and never presented as no matching work', async ({ page }) => {
  await mockWorkspace(page);
  let fail = true;
  await page.route('**/api/query', route => fail
    ? route.fulfill({ status: 503, json: { error: 'Query unavailable' } }) : route.fallback());
  await page.goto('/');
  await expect(page.getByRole('alert')).toContainText('Query unavailable');
  await expect(page.getByText('A little breathing room.')).toHaveCount(0);
  fail = false;
  await page.getByRole('button', { name: 'Retry loading', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Implement release inspection', exact: true })).toBeVisible();
  await expect(page.getByRole('alert')).toHaveCount(0);
});

test('failed delivery loading offers retry instead of reconnecting a repository', async ({ page }) => {
  await mockWorkspace(page);
  let fail = true;
  await page.route('**/api/delivery', route => fail
    ? route.fulfill({ status: 503, json: { error: 'Delivery unavailable' } }) : route.fallback());
  await page.goto('/#/repos/acme%2Fplatform?tab=Releases');
  await expect(page.getByRole('alert')).toContainText('Delivery unavailable');
  await expect(page.getByRole('button', { name: 'Connect a repository' })).toHaveCount(0);
  fail = false;
  await page.getByRole('button', { name: 'Retry loading', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Upcoming release', exact: true })).toBeVisible();
});

test('historical details cannot reuse another query result after a failed request', async ({ page }) => {
  const { data } = await mockWorkspace(page);
  const report = metrics(data);
  let fail = false;
  await page.route('**/api/metrics?*', route => route.fulfill(fail
    ? { status: 503, json: { error: 'History unavailable' } } : { json: report }));
  await page.goto(`/#/metrics?item=${encodeURIComponent(report.items[0].id)}&full=1`);
  await expect(page.getByRole('heading', { name: report.items[0].title, exact: true })).toBeVisible();
  fail = true;
  await page.evaluate(() => { window.location.hash += '&start=2026-01-01'; });
  await expect(page.getByRole('alert')).toContainText('History unavailable');
  await expect(page.getByRole('heading', { name: report.items[0].title, exact: true })).toHaveCount(0);
  fail = false;
  await page.getByRole('button', { name: 'Retry loading', exact: true }).click();
  await expect(page.getByRole('heading', { name: report.items[0].title, exact: true })).toBeVisible();
});

test('deployment and dependency deep links survive reordered source results', async ({ page }) => {
  const { report } = await mockWorkspace(page);
  await page.goto('/#/work?level=scopes');
  await page.getByRole('button', { name: 'acme/platform', exact: true }).click();
  await page.getByRole('button', { name: 'Environments', exact: true }).click();
  await page.getByRole('link', { name: 'production', exact: true }).click();
  await page.getByRole('button', { name: 'v1.4.0', exact: true }).click();
  const deploymentUrl = page.url();
  report.deployments.unshift({ ...report.deployments[0], id: 102, reference: 'new-deployment', sha: 'new', created_at: '2026-11-05T10:00:00Z' });
  await page.reload();
  await expect(page.getByRole('heading', { name: 'v1.4.0', exact: true })).toBeVisible();
  await expect(page).toHaveURL(deploymentUrl);
  await page.getByRole('article').getByRole('button', { name: 'v1.4.0', exact: true }).click();
  await page.getByRole('button', { name: '@acme/auth', exact: true }).click();
  const dependencyUrl = page.url();
  report.releases[0].release.inventory.value.dependencies.unshift({ ecosystem: 'npm', name: 'different-package', version: '1.0.0', resolved: true, evidence: 'bun.lock' });
  await page.reload();
  await expect(page.getByRole('dialog', { name: '@acme/auth', exact: true })).toBeVisible();
  await expect(page).toHaveURL(dependencyUrl);
});

test('a bookmarked GitHub scope opens the canonical repo even without delivery data', async ({ page }) => {
  await mockWorkspace(page);
  await page.route('**/api/delivery', route => route.fulfill({ json: { repositories: [] } }));
  const trail = JSON.stringify([JSON.stringify(['service', 'GitHub']), JSON.stringify(['scope', 'GitHub', 'acme/platform'])]);
  await page.goto(`/#/work?${new URLSearchParams({ trail })}`);
  await expect(page).toHaveURL(/#\/repos\/acme%2Fplatform\?tab=Overview$/);
  await page.getByRole('button', { name: 'Pull requests', exact: true }).click();
  await expect(page.locator('.work-table tbody tr').first()).toBeVisible();
});

test('menus expose radio and checkbox selection semantics', async ({ page }) => {
  await mockWorkspace(page);
  await page.goto('/');
  await page.getByRole('button', { name: 'Display', exact: true }).click();
  await expect(page.getByRole('menuitemradio', { name: 'Pull requests first', exact: true })).toHaveAttribute('aria-checked', 'true');
  await page.getByRole('menuitemradio', { name: 'Tickets first', exact: true }).click();
  await page.getByRole('button', { name: 'Display', exact: true }).click();
  await expect(page.getByRole('menuitemradio', { name: 'Tickets first', exact: true })).toHaveAttribute('aria-checked', 'true');
  await expect(page.getByRole('menuitemradio', { name: 'Pull requests first', exact: true })).toHaveAttribute('aria-checked', 'false');
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Filters', exact: true }).click();
  await expect(page.getByRole('menuitemcheckbox', { name: 'Show completed', exact: true })).toHaveAttribute('aria-checked', 'true');
});

test('source refresh revalidates data while retaining the current board', async ({ page }) => {
  const { data } = await mockWorkspace(page);
  let finishRefresh!: () => void;
  const refreshing = new Promise<void>(resolve => { finishRefresh = resolve; });
  await page.route('**/api/query', async route => {
    if (data.data.revision > 1) await refreshing;
    return route.fallback();
  });
  await page.route('**/api/sync', route => {
    data.settings.revision++;
    data.data.revision++;
    data.data.snapshot.items[3].title = 'Updated release inspection';
    return route.fulfill({ status: 202 });
  });
  await page.goto('/');
  await expect(page.getByRole('button', { name: 'Implement release inspection', exact: true })).toBeVisible();
  const revalidation = page.waitForRequest(request => request.url().endsWith('/api/query'));
  await page.getByRole('button', { name: 'Refresh', exact: true }).click();
  await revalidation;
  await expect(page.getByRole('button', { name: 'Implement release inspection', exact: true })).toBeVisible();
  await expect(page.getByText('Loading work…', { exact: true })).toHaveCount(0);
  finishRefresh();
  await expect(page.getByRole('button', { name: 'Updated release inspection', exact: true })).toBeVisible();
});
