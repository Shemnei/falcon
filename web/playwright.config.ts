import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: './tests',
  fullyParallel: false,
  workers: 1,
  timeout: 30000,
  use: {
    baseURL: 'http://127.0.0.1:4318',
    viewport: { width: 1440, height: 1000 },
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
    launchOptions: process.env.FALCON_BROWSER ? { executablePath: process.env.FALCON_BROWSER } : undefined,
  },
  webServer: {
    command: '../target/debug/falcon --no-open',
    port: 4318,
    env: { FALCON_PORT: '4318', FALCON_DATA_DIR: `/tmp/opencode/falcon-e2e-${process.pid}` },
    reuseExistingServer: false,
    timeout: 30000,
  },
});
