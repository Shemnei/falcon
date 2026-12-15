import { expect, test } from '@playwright/test';

test('palette edits tracked repositories directly or in the open settings draft', async ({page,request}) => {
  const repo = 'palette-test/example';
  const palette = page.getByRole('dialog',{name:'Command palette'});
  const input = palette.getByRole('combobox');
  const command = async (label:string) => {
    await page.keyboard.press('ControlOrMeta+k');
    await input.fill(label);
    await palette.getByRole('option',{name:label,exact:true}).click();
  };
  const tracked = async () => (await (await request.get('/api/state')).json()).settings.config.repositories;
  await page.goto('/#/work');
  await expect(page.getByRole('button',{name:'Settings',exact:true})).toBeVisible();
  await command('Add GitHub repository');
  await input.fill('https://github.com/Palette-test/Example/');
  await palette.getByRole('option',{name:`Add ${repo}`,exact:true}).click();
  await expect(palette).toBeHidden();
  expect(await tracked()).toContain(repo);
  await command('Storage & sync: Local database path');
  await expect(page.locator('.database-path')).toBeFocused();
  await command('Remove GitHub repository');
  await input.fill('palette-test');
  await palette.getByRole('option',{name:`Remove ${repo}`}).click();
  await expect(page.getByRole('button',{name:'Apply changes'})).toBeEnabled();
  expect(await tracked()).toContain(repo);
  await page.getByRole('button',{name:'Discard changes'}).click();
  await page.getByRole('button',{name:/^Issues & PRs/}).click();
  await command('Remove GitHub repository');
  await input.fill(repo);
  await input.press('Enter');
  await expect(palette).toBeHidden();
  expect(await tracked()).not.toContain(repo);
});
