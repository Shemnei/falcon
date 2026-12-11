import { useCallback, useEffect, useReducer, useRef, useState } from "react";
import {
  LayoutDashboard,
  Inbox as InboxIcon,
  RefreshCw,
  Sun,
  Moon,
  Settings as SettingsIcon,
  ShieldCheck,
  BarChart3,
  Users,
  Workflow,
  X,
  Plus,
} from "lucide-react";
import { request } from "./api";
import type {
  AppState,
  DeliveryReport,
  Filter,
  SettingsPage,
  StateUpdate,
} from "./types";
import { defaultFilter } from "./types";
import { Avatar, Menu, MenuChoices, Modal, Spinner } from "./ui";
import Workspace from "./work/Workspace";
import Inbox from "./work/Inbox";
import Detail from "./work/Detail";
import Settings, { type SettingsHandle } from "./settings/Settings";
import {
  editRepository,
  settingsRoute,
  settingsSection,
  type RepoAction,
} from "./settings/commands";
import Palette from "./Palette";
import Delivery from "./delivery/Delivery";
import Metrics from "./metrics/Metrics";
import SaveView from "./SaveView";
import { useResource } from "./useResource";
import { itemRoute, updateRoute, workspaceFilter } from "./navigation";
import { ThemeContext, defaultPalette, initialMode } from "./theme";
import { ObjectLink, repoHref } from "./objectLinks";
import { loadedState, stateReducer } from "./state";

function currentLocation() {
  const hash = window.location.hash || "#/work";
  const [path, query] = hash.split("?");
  if (path !== "#/work") return hash;
  const params = new URLSearchParams(query);
  if (!params.has("trail") || params.has("detail")) return hash;
  try {
    const trail = JSON.parse(params.get("trail")!);
    if (
      !Array.isArray(trail) ||
      trail.length !== 2 ||
      trail[0] !== JSON.stringify(["service", "GitHub"])
    )
      return hash;
    const [kind, source, name] = JSON.parse(trail[1]);
    if (kind !== "scope" || source !== "GitHub" || typeof name !== "string")
      return hash;
    const target =
      repoHref(name) +
      (params.has("item")
        ? `&item=${encodeURIComponent(params.get("item")!)}`
        : "");
    return target;
  } catch {
    return hash;
  }
}

export default function App() {
  const [state, dispatch] = useReducer(stateReducer, {
    domains: {},
    filter: null,
  });
  const data = loadedState(state.domains);
  const storedFilter = state.filter ?? defaultFilter;
  const setFilter = (filter: Filter) => dispatch({ type: "filter", filter });
  const [error, setError] = useState("");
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
  const [palette, setPalette] = useState(false);
  const settingsRef = useRef<SettingsHandle>(null);
  const [jump, setJump] = useState<{
    page: SettingsPage;
    target: string;
  } | null>(null);
  const [savingView, setSavingView] = useState(false);
  const [location, setLocation] = useState(currentLocation);
  const saves = useRef<Promise<unknown>>(Promise.resolve());
  const saveTimer = useRef<ReturnType<typeof setTimeout> | undefined>(
    undefined,
  );
  const path = location.split("?")[0].slice(1);
  const params = new URLSearchParams(location.split("?")[1] || "");
  const settings =
    path === "/settings" || path.startsWith("/settings/")
      ? settingsSection(path)
      : null;
  const page = settings
    ? "settings"
    : path.startsWith("/repos/")
      ? "repository"
      : path.startsWith("/items/")
        ? "item"
        : path === "/metrics"
          ? "metrics"
          : path === "/inbox"
            ? "inbox"
            : "work";
  const decode = (value: string) => {
    try {
      return decodeURIComponent(value);
    } catch {
      return value;
    }
  };
  const repoName = page === "repository" ? decode(path.slice(7)) : null;
  const fullItem = page === "item" ? decode(path.slice(7)) : null;
  const selectedId = params.get("item");
  const previewRepo = params.get("repo");
  const filter =
    page === "work" ? workspaceFilter(storedFilter, params) : storedFilter;
  const delivery = useResource(
    data && (page === "work" || page === "repository" || previewRepo || palette)
      ? "delivery"
      : null,
    `${data?.delivery.epoch}:${data?.delivery.revision}`,
    (signal) =>
      request<{ repositories: DeliveryReport[] }>(
        "delivery",
        undefined,
        "GET",
        signal,
      ),
  );
  const reportError = useCallback((e: unknown) => {
    if (!(e instanceof DOMException && e.name === "AbortError"))
      setError(e instanceof Error ? e.message : String(e));
  }, []);
  const reload = useCallback(async () => {
    try {
      const next = await request<AppState>("state");
      dispatch({ type: "receive", update: next });
    } catch (e) {
      reportError(e);
    }
  }, [reportError]);
  useEffect(() => {
    void reload();
    const events = new EventSource("/api/events");
    events.addEventListener("change", reload);
    events.addEventListener("progress", (event) => {
      const update: StateUpdate = JSON.parse(
        (event as MessageEvent<string>).data,
      );
      dispatch({ type: "receive", update });
    });
    events.addEventListener("open", reload);
    const hash = () => {
      const current = currentLocation();
      if (window.location.hash && window.location.hash !== current)
        history.replaceState(history.state, "", current);
      setLocation(current);
      setJump((j) =>
        j && current.split("?")[0] === `#${settingsRoute(j.page)}` ? j : null,
      );
    };
    hash();
    window.addEventListener("hashchange", hash);
    return () => {
      events.close();
      window.removeEventListener("hashchange", hash);
      clearTimeout(saveTimer.current);
    };
  }, [reload]);
  const navigate = (next: string) => {
    window.location.hash = next;
  };
  const select = (id: string | null) => {
    const next = new URLSearchParams(params);
    next.delete("repo");
    if (id) next.set("item", id);
    else next.delete("item");
    navigate(`${path || "/work"}${next.size ? `?${next}` : ""}`);
  };
  const openItem = (id: string) =>
    navigate(itemRoute({ context: "current", id }));
  const openRepo = (name: string) =>
    navigate(`/repos/${encodeURIComponent(name)}?tab=Overview`);
  const preview = (name: string) => {
    const next = new URLSearchParams(params);
    if (name) next.set("repo", name);
    else next.delete("repo");
    navigate(`${path}?${next}`);
  };
  const savePreferences = (patch: {
    filter?: Filter;
    favorite?: string;
    save_view?: string;
  }) => {
    const save = saves.current.then(async () => {
      const next = await request<Pick<AppState, "settings">>(
        "preferences",
        patch,
        "PUT",
      );
      dispatch({ type: "receive", update: next });
    });
    saves.current = save.catch(() => {});
    return save;
  };
  const favorite = (id: string) =>
    void savePreferences({ favorite: id }).catch(reportError);
  const changeFilter = (patch: Partial<Filter>) => {
    const next = { ...filter, ...patch };
    setFilter(next);
    if (page === "work" && patch.view)
      navigate(updateRoute("/work", params, { view: patch.view }));
    if (
      page === "metrics" &&
      "developer" in patch &&
      patch.developer !== filter.developer
    )
      navigate(
        updateRoute("/metrics", params, {
          label: "",
          item: "",
          full: "",
          developer: "",
        }),
      );
    clearTimeout(saveTimer.current);
    saveTimer.current = setTimeout(() => {
      void savePreferences({ filter: next }).catch(reportError);
    }, 250);
  };
  const openSettings = async (
    section: SettingsPage = "GitHub",
    target = "",
  ) => {
    if (settings) {
      setJump({ page: section, target });
      navigate(settingsRoute(section));
      return;
    }
    clearTimeout(saveTimer.current);
    try {
      await savePreferences({ filter });
      await reload();
      setJump({ page: section, target });
      navigate(settingsRoute(section));
    } catch (error) {
      reportError(error);
    }
  };
  const sync = async () => {
    try {
      await request("sync", {});
      await reload();
    } catch (e) {
      reportError(e);
    }
  };
  const changeRepo = async (action: RepoAction, name: string) => {
    if (settingsRef.current) {
      settingsRef.current.edit(action, name);
      return;
    }
    await saves.current;
    const { settings: s } = await request<AppState>("state");
    const draft = { config: s.config, preferences: s.preferences };
    editRepository(draft, action, name);
    const next = await request<AppState>(
      "settings",
      { epoch: s.epoch, revision: s.revision, draft },
      "PUT",
    );
    dispatch({ type: "receive", update: next });
  };
  useEffect(() => {
    const key = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        setPalette((p) => !p);
      }
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, []);
  if (!data)
    return (
      <div className="boot">
        <img src="/favicon.svg" width="42" />
        <h2>Opening your workspace</h2>
        {error ? (
          <>
            <p className="error">{error}</p>
            <button onClick={reload}>Retry connection</button>
          </>
        ) : (
          <Spinner />
        )}
      </div>
    );
  const active = data.data.snapshot.items.filter(
    (i) => i.stage !== "Done",
  ).length;
  const saveView = () => {
    setSavingView(true);
  };
  const browsing =
    page === "repository" ||
    (page === "work" &&
      (params.has("trail") ||
        ["services", "scopes"].includes(params.get("level") || "")));
  return (
    <ThemeContext.Provider value={theme}>
      <div className="app-shell">
        <aside className="sidebar">
          <div className="brand">
            <img src="/favicon.svg" alt="" />
            <span>Falcon</span>
            <span
              className="local-pill"
              title={
                data.settings.demo_mode
                  ? "Synthetic data; live providers disabled"
                  : "Local workspace"
              }
            >
              {data.settings.demo_mode ? "DEMO" : "LOCAL"}
            </span>
          </div>
          <div className="nav-label">WORKSPACE</div>
          <nav aria-label="Main navigation">
            <button
              className={`nav-item ${page === "work" && !browsing ? "active" : ""}`}
              aria-current={page === "work" && !browsing ? "page" : undefined}
              title="Overview"
              onClick={() => navigate("/work")}
            >
              <LayoutDashboard size={17} /> Overview{" "}
              <span className="nav-count">{active}</span>
            </button>
            <button
              className={`nav-item ${page === "inbox" ? "active" : ""}`}
              aria-current={page === "inbox" ? "page" : undefined}
              title="Inbox"
              onClick={() => navigate("/inbox")}
            >
              <InboxIcon size={17} /> Inbox
            </button>
            <button
              className={`nav-item ${page === "metrics" ? "active" : ""}`}
              aria-current={page === "metrics" ? "page" : undefined}
              title="Metrics"
              onClick={() => navigate("/metrics")}
            >
              <BarChart3 size={17} /> Metrics
            </button>
            <button
              className={`nav-item ${browsing ? "active" : ""}`}
              aria-current={browsing ? "page" : undefined}
              title="Browse services"
              onClick={() => navigate("/work?level=services")}
            >
              <Workflow size={17} /> Browse services
            </button>
          </nav>
          <div className="nav-label">DEVELOPERS</div>
          <div
            className="developer-quick-filter"
            role="group"
            aria-label="Developer"
          >
            <button
              className="avatar-filter"
              aria-label="All developers"
              title="All developers"
              aria-pressed={!filter.developer}
              onClick={() => changeFilter({ developer: null })}
            >
              <Users size={17} />
            </button>
            {data.settings.config.users.slice(0, 5).map((user) => (
              <button
                key={user.name}
                className="avatar-filter"
                aria-label={user.name}
                title={user.name}
                aria-pressed={filter.developer === user.name}
                onClick={() =>
                  changeFilter({
                    developer:
                      filter.developer === user.name ? null : user.name,
                  })
                }
              >
                <Avatar name={user.name} />
              </button>
            ))}
            {data.settings.config.users.length > 5 && (
              <Menu
                label="More"
                ariaLabel="More developers"
                active={data.settings.config.users
                  .slice(5)
                  .some((user) => user.name === filter.developer)}
              >
                <MenuChoices
                  label="developers"
                  value={filter.developer || ""}
                  options={[
                    { value: "", label: "All developers" },
                    ...data.settings.config.users.map((user) => ({
                      value: user.name,
                      label: user.name,
                    })),
                  ]}
                  onChange={(developer) =>
                    changeFilter({ developer: developer || null })
                  }
                />
              </Menu>
            )}
            <button
              className="avatar-filter"
              aria-label="Manage developers"
              title="Manage developers"
              onClick={() => void openSettings("Developers")}
            >
              <Plus size={15} />
            </button>
          </div>
          <div className="nav-label with-action">
            SAVED VIEWS
            <button
              className="icon-button"
              title="Save current view"
              aria-label="Save current view"
              onClick={saveView}
            >
              <Plus size={14} />
            </button>
          </div>
          <nav aria-label="Saved views">
            {Object.entries(data.settings.preferences.views).map(
              ([name, view]) => (
                <button
                  key={name}
                  className="nav-item"
                  title={name}
                  onClick={() => {
                    changeFilter(view);
                    navigate("/work");
                  }}
                >
                  <Workflow size={16} />
                  {name}
                </button>
              ),
            )}
            {Object.keys(data.settings.preferences.views).length === 0 && (
              <p className="sidebar-hint">No saved views yet.</p>
            )}
          </nav>
          <div className="sidebar-bottom">
            <div className="connection-summary">
              <span className="live-dot" />
              {data.settings.config.repositories.length +
                (data.settings.config.jira?.projects.length || 0) +
                (data.settings.config.linear?.teams.length || 0)}{" "}
              {data.settings.demo_mode ? "scopes seeded" : "scopes connected"}
            </div>
            <button
              className={`nav-item${settings ? " active" : ""}`}
              aria-current={settings ? "page" : undefined}
              aria-label="Settings"
              onClick={() => void openSettings()}
            >
              <SettingsIcon size={17} /> Settings{" "}
            </button>
            <div className="local-note">
              <ShieldCheck size={13} />
              {data.settings.demo_mode
                ? "Synthetic data. Live providers disabled."
                : "Local-first. Source systems stay yours."}
            </div>
          </div>
        </aside>
        <main className="main-area">
          <header className="topbar">
            <div className="location-trail">
              <span className="breadcrumb">Workspace</span>
              <span className="slash">/</span>
              <span>
                {repoName ? (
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
                onClick={() => setError("")}
              >
                <X size={16} />
              </button>
            </div>
          )}
          {data.data.snapshot.errors.length > 0 && (
            <details className="source-errors">
              <summary>
                {data.data.snapshot.errors.length} source issue
                {data.data.snapshot.errors.length > 1 ? "s" : ""} · cached data
                may be stale
              </summary>
              {data.data.snapshot.errors.map((e, i) => (
                <p key={i}>{e}</p>
              ))}
            </details>
          )}
          {settings ? (
            <Settings
              ref={settingsRef}
              jump={jump}
              initial={data}
              page={settings}
              onSaved={(next) =>
                dispatch({ type: "receive", update: next, applyFilter: true })
              }
              onSync={sync}
            />
          ) : page === "work" ? (
            <Workspace
              data={data}
              filter={filter}
              changeFilter={changeFilter}
              select={select}
              favorite={favorite}
              openSettings={() => void openSettings()}
              saveView={saveView}
              delivery={delivery}
              params={params}
              navigate={navigate}
              preview={preview}
            />
          ) : page === "inbox" ? (
            <Inbox
              data={data}
              developer={filter.developer}
              select={select}
              attention={params.get("queue") === "attention"}
              setQueue={(attention) =>
                navigate(
                  updateRoute("/inbox", params, {
                    queue: attention ? "attention" : "",
                  }),
                )
              }
            />
          ) : page === "metrics" ? (
            <Metrics
              data={data}
              developer={filter.developer}
              params={params}
              navigate={navigate}
              favorite={favorite}
            />
          ) : fullItem ? (
            <Detail
              key={`${fullItem}:${params.get("view") || ""}`}
              dependencyParams={
                params.get("view") === "dependencies" ? params : undefined
              }
              id={fullItem}
              data={data}
              close={() => navigate("/work")}
              select={openItem}
              favorite={favorite}
              fullPage
              openFull={openItem}
              openRepo={openRepo}
            />
          ) : (
            <Delivery
              resource={delivery}
              data={data}
              favorite={favorite}
              developer={data.settings.config.users.find(
                (user) => user.name === filter.developer,
              )}
              select={select}
              openSettings={() => void openSettings()}
              repoName={repoName!}
              tab={params.get("tab") || "Overview"}
              navigate={navigate}
            />
          )}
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
                : "Ready when you are"}
              <span className="dot-separator">·</span>
              <button onClick={() => setPalette(true)} aria-label="Quick jump">
                Quick jump
              </button>
            </span>
          </footer>
        </main>
        {selectedId && page !== "metrics" && !settings && (
          <Detail
            id={selectedId}
            data={data}
            close={() => select(null)}
            select={select}
            favorite={favorite}
            openFull={openItem}
            openRepo={openRepo}
          />
        )}
        {previewRepo && !selectedId && !settings && (
          <Modal
            title={previewRepo}
            onClose={() => preview("")}
            className="detail-drawer repo-drawer"
          >
            <div className="detail-header">
              <button className="button" onClick={() => openRepo(previewRepo)}>
                Open full page
              </button>
            </div>
            <Delivery
              resource={delivery}
              data={data}
              favorite={favorite}
              developer={data.settings.config.users.find(
                (user) => user.name === filter.developer,
              )}
              select={select}
              openSettings={() => void openSettings()}
              repoName={previewRepo}
              navigate={navigate}
            />
          </Modal>
        )}
        {savingView && (
          <SaveView
            names={Object.keys(data.settings.preferences.views)}
            close={() => setSavingView(false)}
            save={async (name) => {
              clearTimeout(saveTimer.current);
              await savePreferences({ filter, save_view: name });
            }}
          />
        )}
        {palette && (
          <Palette
            open={palette}
            close={() => setPalette(false)}
            data={data}
            reports={delivery.data?.repositories}
            filter={filter}
            changeFilter={changeFilter}
            openItem={openItem}
            navigate={navigate}
            openSettings={openSettings}
            repositories={
              settingsRef.current?.repositories ??
              data.settings.config.repositories
            }
            editRepository={changeRepo}
            draftMode={!!settings}
            sync={sync}
          />
        )}
      </div>
    </ThemeContext.Provider>
  );
}
