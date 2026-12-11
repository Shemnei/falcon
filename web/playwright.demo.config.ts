import { defineConfig } from "@playwright/test";
import base from "./playwright.config";

export default defineConfig({
  ...base,
  testDir: "./demo-tests",
  use: { ...base.use, baseURL: "http://127.0.0.1:4319" },
  webServer: {
    command:
      "../target/debug/falcon --demo --no-open --seed 42 --at 2026-11-17",
    port: 4319,
    env: { FALCON_PORT: "4319" },
    reuseExistingServer: false,
    timeout: 30000,
  },
});
