import type { Draft, SettingsPage } from "../types";

export const sections = {
  GitHub: "GitHub",
  Jira: "Jira",
  Linear: "Linear",
  Developers: "Developers",
  Views: "Saved views",
  Storage: "Storage & sync",
  Logs: "Logs",
  Advanced: "Advanced",
} satisfies Record<SettingsPage, string>;
export const settingsRoute = (page: SettingsPage) =>
  `/settings/${page.toLowerCase()}`;
export const settingsSection = (path: string) =>
  (Object.keys(sections) as SettingsPage[]).find(
    (page) => settingsRoute(page) === path,
  ) ?? "GitHub";

export interface SettingCommand {
  page: SettingsPage;
  label: string;
  target: string;
  aliases: string;
}
const command = (
  page: SettingsPage,
  label: string,
  target: string,
  aliases = "",
): SettingCommand => ({ page, label, target, aliases });
export const settingCommands = [
  ...(Object.keys(sections) as SettingsPage[]).map((page) =>
    command(page, `Settings: ${sections[page]}`, ""),
  ),
  ...(["GitHub", "Jira", "Linear"] as const).flatMap((page) => {
    const noun =
      page === "GitHub"
        ? "repositories"
        : page === "Jira"
          ? "projects"
          : "teams";
    return [
      command(
        page,
        "Connection",
        "connection",
        "credentials authentication enable instance URL email token API key check",
      ),
      command(page, `Find ${noun}`, "discover", "scan discover repo scan"),
      command(page, "Check connection", "check"),
      command(page, "Refresh included scopes", "refresh"),
      command(page, "Full refresh", "full-refresh"),
      command(page, "Retry incomplete scopes", "retry"),
      command(
        page,
        `Manage ${noun}`,
        "scopes",
        "included available release branch bulk paste manual refresh retry",
      ),
    ];
  }),
  command(
    "Developers",
    "Manage developer profiles",
    "profiles",
    "add remove name identity mappings GitHub Jira Linear accounts",
  ),
  command(
    "Developers",
    "Import developer profiles",
    "profiles-import",
    "JSON bulk",
  ),
  command("Views", "Startup view", "startup", "default resume"),
  command("Views", "Manage saved views", "saved-views", "rename delete"),
  command("Views", "Save current view", "new-view"),
  command(
    "Storage",
    "Local database path",
    "database",
    "sqlite location storage",
  ),
  command("Storage", "Refresh applied sources", "sync", "synchronize"),
  command(
    "Storage",
    "Automatic GitHub updates",
    "auto-github",
    "background refresh",
  ),
  command(
    "Storage",
    "Gradual Jira / Linear refresh",
    "auto-tickets",
    "background refresh",
  ),
  command(
    "Storage",
    "Scope jobs",
    "jobs",
    "component progress full refresh retry incomplete",
  ),
  command("Storage", "Coverage & retention", "retention", "history"),
  command(
    "Advanced",
    "Import configuration JSON",
    "config-json",
    "import config",
  ),
  command(
    "Advanced",
    "Export configuration JSON",
    "export",
    "export config copy draft",
  ),
  command(
    "GitHub",
    "Release branch override",
    "branch",
    "default branch repository",
  ),
  command("Jira", "Instance URL", "instance"),
  command("Jira", "Atlassian account email", "email"),
  command("Jira", "API token", "token", "save replace credentials"),
  command("Linear", "API key", "token", "save replace credentials"),
  ...(["GitHub", "Jira", "Linear"] as const).map((page) =>
    command(
      "Developers",
      `${page} identities`,
      `identity-${page}`,
      "account mapping login",
    ),
  ),
];

export type RepoAction = "add" | "remove";
export function editRepository(draft: Draft, action: RepoAction, name: string) {
  const repos = draft.config.repositories;
  if (action === "add") {
    if (!repos.some((r) => r.toLowerCase() === name.toLowerCase()))
      repos.push(name);
  } else {
    draft.config.repositories = repos.filter(
      (r) => r.toLowerCase() !== name.toLowerCase(),
    );
    for (const key of Object.keys(draft.config.release_branches))
      if (key.toLowerCase() === name.toLowerCase())
        delete draft.config.release_branches[key];
  }
}
