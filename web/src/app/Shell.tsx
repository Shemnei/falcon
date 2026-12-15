import type { ReadySession } from "./useSession";
import type { Router } from "./useRouter";
import type { Preferences } from "./usePreferences";
import { useEffect, useState } from "react";
import {
  Search,
  RefreshCw,
  Sun,
  Moon,
  ShieldCheck,
  X,
  PanelLeft,
} from "lucide-react";
import { ColumnsContext } from "../components/collection/Preferences";
import { useRecordKeys } from "../components/collection/Record";
import { IconButton } from "../components/primitives/Buttons";
import { useLocal } from "../components/workspace/useLocal";
import { Sidebar } from "./Sidebar";
import { sections } from "./sections";
import type { useWorkspace } from "./useWorkspace";
import { WorkspacePage } from "./WorkspacePage";
import { useSettingsActions } from "./useSettingsActions";
import { Modal, Spinner } from "../components/primitives/controls";
import Palette from "./Palette";
import { modifier, useRecent } from "./palette/history";
import SaveView from "../components/workspace/SaveView";
import { ThemeContext, defaultPalette, initialMode } from "../theme";
import { ObjectLink, repoHref } from "../objectLinks";
export function Shell({
  shortcuts,
  session,
  route,
  preferences,
}: {
  session: ReadySession;
  shortcuts: ReturnType<typeof useWorkspace>;
  route: Router;
  preferences: Preferences;
}) {
  const { data, error, clearError, sync, refresh } = session;
  const {
    location,
    page,
    path,
    settings,
    settingsRef,
    selectedId,
    fullItem,
    repoName,
    navigate,
    applyView,
    browsing,
    destination,
  } = route;
  const { filter, changeFilter, savePreferences } = preferences;
  const { openSettings, jumpToSettings, changeRepo, startup } =
    useSettingsActions(session, route, preferences);
  const { help, setHelp, palette, setPalette } = shortcuts;
  useRecordKeys();
  const [collapsed, collapse] = useLocal(
    "falcon:sidebar",
    false,
    (v): v is boolean => typeof v === "boolean",
  );
  const [theme, setTheme] = useState(initialMode);
  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    document.documentElement.dataset.palette = defaultPalette;
    try {
      localStorage.setItem("falcon-theme", theme);
    } catch {
      /* Storage may be unavailable. */
    }
  }, [theme]);
  const [notice, setNotice] = useState("");
  useEffect(() => {
    if (!notice) return;
    const timer = setTimeout(() => setNotice(""), 2400);
    return () => clearTimeout(timer);
  }, [notice]);
  const [savingView, setSavingView] = useState(false);
  const recent = useRecent(
    data?.settings.database,
    location,
    fullItem,
    repoName,
  );
  const saveView = () => {
    setSavingView(true);
  };
  return (
    <ThemeContext.Provider value={theme}>
      <ColumnsContext.Provider
        value={{
          layouts: data.settings.preferences.columns,
          save: preferences.saveColumns,
        }}
      >
        <div className={`app-shell${collapsed ? " collapsed" : ""}`}>
          <Sidebar
            {...{
              page,
              browsing,
              data,
              openSettings,
              navigate,
              changeFilter,
              filter,
              saveView,
              applyView,
            }}
          />
          <main className="main-area">
            <header className="topbar">
              <div className="location-trail">
                <IconButton
                  className="sidebar-toggle"
                  label={collapsed ? "Expand sidebar" : "Collapse sidebar"}
                  onClick={() => collapse(!collapsed)}
                >
                  <PanelLeft size={16} />
                </IconButton>
                <span className="breadcrumb">
                  {sections.find((s) =>
                    s.pages.some((p) =>
                      browsing ? p.route.includes("?") : p.route === path,
                    ),
                  )?.name || "Workspace"}
                </span>
                <span className="slash">/</span>
                <span>
                  {browsing && page === "work" ? (
                    "Browse services"
                  ) : destination ? (
                    destination.label
                  ) : repoName ? (
                    <ObjectLink kind="repo" href={repoHref(repoName)}>
                      {repoName}
                    </ObjectLink>
                  ) : settings ? (
                    "Settings"
                  ) : page === "metrics" ? (
                    "Metrics"
                  ) : page === "item" ? (
                    "Work detail"
                  ) : page === "inbox" ? (
                    "Inbox"
                  ) : (
                    "Overview"
                  )}
                </span>
              </div>
              <div className="topbar-actions">
                <button
                  className="jump-button"
                  aria-label="Search or jump to…"
                  aria-haspopup="dialog"
                  aria-keyshortcuts="Control+k Meta+k"
                  onClick={() => setPalette(true)}
                >
                  <Search size={16} />
                  Search Falcon… <kbd>{modifier} K</kbd>
                </button>
                <button
                  className="icon-button"
                  aria-label={`Use ${theme === "dark" ? "light" : "dark"} theme`}
                  onClick={() => setTheme(theme === "dark" ? "light" : "dark")}
                >
                  {theme === "dark" ? <Sun size={17} /> : <Moon size={17} />}
                </button>
                <span className="read-only">
                  <ShieldCheck size={13} /> Read only
                </span>
                <button
                  className="button subtle"
                  disabled={data.refresh.syncing || data.settings.demo_mode}
                  title={
                    data.settings.demo_mode
                      ? "Start a new demo run to regenerate data"
                      : undefined
                  }
                  onClick={sync}
                >
                  {data.refresh.syncing ? <Spinner /> : <RefreshCw size={14} />}{" "}
                  Refresh
                </button>
              </div>
            </header>
            {error && (
              <div className="error-banner" role="alert">
                {error}
                <button
                  className="icon-button"
                  aria-label="Dismiss error"
                  onClick={() => clearError()}
                >
                  <X size={16} />
                </button>
              </div>
            )}
            {data.data.snapshot.errors.length > 0 && (
              <details className="source-errors">
                <summary>
                  {data.data.snapshot.errors.length} source issue
                  {data.data.snapshot.errors.length > 1 ? "s" : ""} · cached
                  data may be stale
                </summary>
                {data.data.snapshot.errors.map(({ source, scope, message }) => (
                  <p key={`${source}:${scope}`}>
                    {source} {scope}: {message}
                  </p>
                ))}
              </details>
            )}
            <WorkspacePage
              {...{ session, route, preferences, openSettings, saveView }}
            />
            <footer className="statusbar">
              <span>
                <span
                  className={`live-dot ${data.refresh.syncing ? "busy" : ""}`}
                />
                {data.refresh.status}
              </span>
              <span>
                {data.data.snapshot.synced_at
                  ? `Last refreshed ${new Date(data.data.snapshot.synced_at).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}`
                  : "No refresh yet"}
                <button
                  onClick={() => setHelp(true)}
                  aria-label="Keyboard shortcuts"
                >
                  ?
                </button>
                <span className="dot-separator">·</span>
                <button
                  onClick={() => setPalette(true)}
                  aria-label="Quick jump"
                >
                  Quick jump
                </button>
              </span>
            </footer>
          </main>
          {help && (
            <Modal title="Keyboard shortcuts" onClose={() => setHelp(false)}>
              <h2>Keyboard shortcuts</h2>
              {[
                [`${modifier} K`, "Command palette"],
                ["Tab / ⇧ Tab", "Switch search category in the palette"],
                ["→ / Esc", "Result actions / back"],
                ["⇧ Enter", "Open selected source"],
                [`${modifier} C`, "Copy selected result link"],
                ["Page Up / Down", "Scroll result preview"],
                ["/", "Focus search"],
                ["J / K", "Next / previous row"],
                ["Space", "Toggle inspector"],
                ["F6", "Switch between collection and inspector"],
                ["Enter", "Open detail"],
                ["Esc", "Close inspector"],
                ["G D", "Delivery"],
                ["G R", "Releases"],
                ["G X", "Dependencies"],
              ].map(([key, label]) => (
                <p className="shortcut" key={key}>
                  {label}
                  <kbd>{key}</kbd>
                </p>
              ))}
            </Modal>
          )}
          {savingView && (
            <SaveView
              names={[...Object.keys(data.settings.preferences.views)]}
              close={() => setSavingView(false)}
              save={preferences.saveView}
            />
          )}
          {notice && (
            <div className="palette-notice" role="status">
              {notice}
            </div>
          )}
          {palette && (
            <Palette
              notify={setNotice}
              recent={recent}
              page={page}
              theme={theme}
              toggleTheme={() => setTheme(theme === "dark" ? "light" : "dark")}
              collapsed={collapsed}
              toggleSidebar={() => collapse(!collapsed)}
              saveView={saveView}
              help={() => setHelp(true)}
              favorite={async (id) => {
                await savePreferences({ favorite: id });
              }}
              startup={startup}
              repoName={repoName}
              selectedId={fullItem ?? selectedId}
              close={() => setPalette(false)}
              data={data}
              views={
                settingsRef.current?.views ?? data.settings.preferences.views
              }
              unsaved={!!settingsRef.current?.dirty}
              filter={filter}
              changeFilter={changeFilter}
              navigate={(route) => {
                if (settingsRef.current?.dirty) {
                  window.open(
                    "#" + route.replace(/^#/, ""),
                    "_blank",
                    "noopener",
                  );
                } else navigate(route);
              }}
              openSettings={jumpToSettings}
              repositories={
                settingsRef.current?.repositories ??
                data.settings.config.repositories
              }
              editRepository={changeRepo}
              draftMode={!!settings}
              sync={refresh}
            />
          )}
        </div>
      </ColumnsContext.Provider>
    </ThemeContext.Provider>
  );
}
