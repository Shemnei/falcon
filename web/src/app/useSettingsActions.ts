import type { ReadySession } from "./useSession";
import type { Router } from "./useRouter";
import type { Preferences } from "./usePreferences";
import { editRepository, type RepoAction } from "../settings/commands";
import type { AppState, SettingsPage } from "../types";
import { request } from "../api";

/** Palette edits use the mounted draft; outside the editor they use a fresh CAS baseline. */
export function useSettingsActions(
  session: ReadySession,
  route: Router,
  preferences: Preferences,
) {
  const { reload, receive, reportError } = session;
  const { settings, settingsRef, showSettings } = route;
  const jumpToSettings = async (
    section: SettingsPage = "GitHub",
    target = "",
    person?: string,
  ) => {
    if (!settings) {
      await preferences.flushFilter();
      await reload();
    }
    showSettings(section, target, person);
  };
  const openSettings = (section?: SettingsPage) =>
    jumpToSettings(section).catch(reportError);
  const changeRepo = async (action: RepoAction, name: string) => {
    if (settingsRef.current) {
      settingsRef.current.edit(action, name);
      return;
    }
    await preferences.pending();
    const { settings: s } = await request<AppState>("state");
    const draft = { config: s.config, preferences: s.preferences };
    editRepository(draft, action, name);
    const next = await request<AppState>(
      "settings",
      { epoch: s.epoch, revision: s.revision, draft },
      "PUT",
    );
    receive(next);
  };
  const startup = async (name: string) => {
    if (settingsRef.current) settingsRef.current.startup(name);
    else await preferences.savePreferences({ default_view: name });
  };
  return { jumpToSettings, openSettings, changeRepo, startup };
}
