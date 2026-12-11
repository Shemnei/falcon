import { expect, test } from '@playwright/test';
import { workspace, rows, workResult } from './fixtures';

test('40,000 work summaries use server pages and load source details only when opened', async ({ page }) => {
  const data = workspace();
  const base = data.data.snapshot.items[0];
  data.settings.config.repositories = Array.from({ length: 200 }, (_, i) => `org/repo-${i}`);
  data.data.snapshot.items = Array.from({ length: 40000 }, (_, i) => ({ ...base, id: `large-${i}`, key: `PR-${i}`, title: `Large work ${i}`, scope: `org/repo-${i % 200}`, description: undefined, raw: undefined }));
  const allRows = rows(data);
  let details = 0;
  await page.route('**/api/state', route => route.fulfill({ json: data }));
  await page.route('**/api/query', route => {
    const { offset = 0, limit = 100 } = route.request().postDataJSON();
    return route.fulfill({ json: { ...workResult(allRows), offset, limit, rows: allRows.slice(offset, offset + limit) } });
  });
  await page.route('**/api/delivery', route => route.fulfill({ json: { repositories: [] } }));
  await page.route('**/api/item?*', route => {
    details++;
    const id = new URL(route.request().url()).searchParams.get('id');
    const item = data.data.snapshot.items.find(item => item.id === id)!;
    return route.fulfill({ json: { ...item, description: 'Loaded on demand', raw: { comments: [] } } });
  });
  await page.goto('/');
  await expect(page.locator('.work-card')).toHaveCount(100);
  expect(details).toBe(0);
  await page.getByRole('button', { name: 'Next work page', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Large work 100', exact: true })).toBeVisible();
  await expect(page.locator('.work-card')).toHaveCount(100);
  await page.getByRole('button', { name: 'Large work 100', exact: true }).click();
  await expect(page.getByRole('dialog').getByText('Loaded on demand', { exact: true })).toBeVisible();
  expect(details).toBe(1);
});

test('hundreds of scopes and developers stay bounded, searchable and editable during sync', async ({ page }) => {
  const data = workspace();
  const number = (i: number) => String(i).padStart(3, '0');
  data.settings.config.repositories = Array.from({ length: 200 }, (_, i) => `org/repo-${number(i)}`);
  data.settings.config.jira = { base_url: 'https://example.atlassian.net', email_env: 'JIRA_EMAIL', token_env: 'JIRA_TOKEN', projects: Array.from({ length: 200 }, (_, i) => `J${number(i)}`) };
  data.settings.config.linear = { token_env: 'LINEAR_TOKEN', teams: Array.from({ length: 200 }, (_, i) => `L${number(i)}`) };
  data.settings.config.users = Array.from({ length: 200 }, (_, i) => ({ name: `Developer ${number(i)}`, github: [`dev${i}`], jira: [], linear: [] }));
  data.refresh.syncing = true;
  await page.route('**/api/state', route => route.fulfill({ json: data }));
  await page.route('**/api/query', route => route.fulfill({ json: workResult(rows(data)) }));
  await page.route('**/api/delivery', route => route.fulfill({ json: { repositories: [] } }));
  await page.route('**/api/preferences', route => {
    const patch = route.request().postDataJSON();
    if (patch.filter) data.settings.preferences.filter = patch.filter;
    data.settings.revision++;
    return route.fulfill({ json: { settings: data.settings } });
  });
  await page.route('**/api/settings', route => {
    const { draft } = route.request().postDataJSON();
    data.settings.config = draft.config; data.settings.preferences = draft.preferences; data.settings.revision++;
    return route.fulfill({ json: data });
  });
  await page.route('**/api/discover', route => {
    const { cursor } = route.request().postDataJSON();
    const index = Number(cursor || 1);
    return route.fulfill({ json: { choices: Array.from({ length: 100 }, (_, i) => ({ id: `org/available-${number((index - 1) * 100 + i)}`, label: `org/available-${number((index - 1) * 100 + i)}` })), next_cursor: index < 10 ? String(index + 1) : null, message: `Page ${index} of 10` } });
  });
  await page.goto('/');
  await expect(page.locator('.avatar-filter')).toHaveCount(7);
  await page.getByRole('button', { name: 'More developers', exact: true }).click();
  await page.getByLabel('Search developers', { exact: true }).fill('Developer 199');
  await page.getByRole('menuitemradio', { name: 'Developer 199', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Developer 199’s workspace' })).toBeVisible();
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  const settings = page.getByRole('dialog', { name: 'Workspace settings' });
  const repos = settings.getByRole('table', { name: 'GitHub scopes' });
  await expect(repos.getByRole('row')).toHaveCount(25);
  await settings.getByLabel('Search GitHub scopes').fill('repo-19');
  await expect(repos.getByRole('row')).toHaveCount(10);
  await settings.getByRole('button', { name: 'Exclude matching', exact: true }).click();
  expect(data.settings.config.repositories).toHaveLength(200);
  await settings.getByRole('button', { name: 'Discover repositories' }).click();
  await expect(settings.getByText('Page 1 of 10', { exact: true })).toBeVisible();
  for (let i = 2; i <= 10; i++) {
    await settings.getByRole('button', { name: 'Load more scopes' }).click();
    await expect(settings.getByText(`Page ${i} of 10`, { exact: true })).toBeVisible();
  }
  await settings.getByLabel('Search GitHub scopes').fill('available-999');
  await settings.getByRole('button', { name: 'Include all 1 matches', exact: true }).click();
  await settings.getByLabel('Search GitHub scopes').fill('repo-000');
  await settings.getByLabel('Release branch for org/repo-000').fill('release/stable');
  await settings.getByRole('button', { name: 'Jira', exact: true }).click();
  await expect(settings.getByRole('table', { name: 'Jira scopes' }).getByRole('row')).toHaveCount(25);
  await settings.getByText('Paste multiple scopes', { exact: true }).click();
  await settings.getByLabel('Bulk Jira scopes').fill('NEW1, NEW2\nNEW1');
  await settings.getByRole('button', { name: 'Add all to draft' }).click();
  await settings.getByRole('button', { name: 'Linear', exact: true }).click();
  await expect(settings.getByRole('table', { name: 'Linear scopes' }).getByRole('row')).toHaveCount(25);
  await settings.getByLabel('Search Linear scopes').fill('L199');
  await settings.getByRole('button', { name: 'Exclude matching', exact: true }).click();
  await settings.getByRole('button', { name: 'Developers', exact: true }).click();
  await expect(settings.getByRole('table', { name: 'developers' }).getByRole('row')).toHaveCount(25);
  await settings.getByLabel('Search developers', { exact: true }).fill('Developer 19');
  await settings.getByRole('button', { name: 'Select all 10 matches', exact: true }).click();
  await settings.getByRole('button', { name: 'Remove 10 selected', exact: true }).click();
  await expect(settings.getByRole('button', { name: 'Apply changes' })).toBeEnabled();
  await settings.getByRole('button', { name: 'Apply changes' }).click();
  await expect(settings.getByText('Settings saved', { exact: true })).toBeVisible();
  expect(data.settings.config.repositories).toHaveLength(191);
  expect(data.settings.config.release_branches['org/repo-000']).toBe('release/stable');
  expect(data.settings.config.jira!.projects).toHaveLength(202);
  expect(data.settings.config.linear!.teams).toHaveLength(199);
  expect(data.settings.config.users).toHaveLength(190);
  expect(data.settings.preferences.filter.developer).toBeNull();
});
