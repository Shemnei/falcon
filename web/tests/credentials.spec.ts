import { expect, test } from '@playwright/test';

test('Jira credentials are write-only, site-bound, replaceable, and independent of the draft', async ({page,request}) => {
  await page.goto('/#/settings/jira');
  await page.getByRole('checkbox',{name:'Enabled'}).check();
  const site = 'https://credential-test.atlassian.net';
  await page.getByLabel('Instance URL').fill(site);
  const token = page.getByLabel('Jira API token',{exact:true});
  await page.getByLabel('Atlassian account email').fill('sample@example.invalid');
  await token.fill('synthetic-token-one');
  await page.getByRole('button',{name:'Save credentials'}).click();
  await expect(page.getByRole('button',{name:'Forget credentials'})).toBeVisible();
  await expect(token).toHaveValue('');
  const state = await (await request.get('/api/state')).text();
  expect(state).not.toContain('synthetic-token-one');
  expect(state).not.toContain('sample@example.invalid');
  expect(JSON.parse(state).settings.config.jira).toBeNull();
  await page.getByLabel('Instance URL').fill('https://different.atlassian.net');
  await expect(page.getByRole('button',{name:'Forget credentials'})).toHaveCount(0);
  await page.getByLabel('Instance URL').fill(site);
  await expect(page.getByRole('button',{name:'Forget credentials'})).toBeVisible();
  await page.getByLabel('Atlassian account email').fill('sample@example.invalid');
  await token.fill('synthetic-token-two');
  await page.getByRole('button',{name:'Replace credentials'}).click();
  await expect(token).toHaveValue('');
  await page.getByRole('button',{name:'Forget credentials'}).click();
  await expect(page.getByRole('button',{name:'Save credentials'})).toBeVisible();
});
