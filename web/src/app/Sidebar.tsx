import {
  Plus,
  Users,
  Settings as SettingsIcon,
  Bookmark,
  Activity,
} from "lucide-react";
import { Avatar, Menu, MenuChoices } from "../components/primitives/controls";
import type { AppState, Filter, SettingsPage } from "../types";
import { sections } from "./sections";
export function Sidebar({
  page,
  browsing,
  data,
  openSettings,
  navigate,
  changeFilter,
  filter,
  saveView,
  applyView,
}: {
  page: string;
  browsing: boolean;
  data: AppState;
  openSettings: (section?: SettingsPage) => Promise<void>;
  navigate: (route: string) => void;
  changeFilter: (f: Partial<Filter>) => void;
  filter: Filter;
  saveView: () => void;
  applyView: (v: import("../types").SavedView) => void;
}) {
  const settings = page === "settings";
  return (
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
      <div className="sidebar-scroll">
        <nav aria-label="Main navigation">
          {sections.map((section) => (
            <div key={section.name} role="group" aria-label={section.name}>
              <div className="nav-label">{section.name}</div>
              {section.pages.map(({ label, route, icon: Icon }) => {
                const active =
                  route === "/work"
                    ? page === "work" && !browsing
                    : route.includes("?")
                      ? browsing
                      : route === "/delivery"
                        ? page === "delivery"
                        : route === `/${page}`;
                return (
                  <button
                    key={route}
                    title={label}
                    aria-current={active ? "page" : undefined}
                    className={`nav-item ${active ? "active" : ""}`}
                    onClick={() => navigate(route)}
                  >
                    <Icon size={16} />
                    {label}
                  </button>
                );
              })}
            </div>
          ))}
        </nav>
        {["work", "metrics", "inbox", "repository"].includes(page) && (
          <>
            <div className="nav-label">Developers</div>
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
          </>
        )}
        <div className="nav-label with-action">
          Saved views
          <button
            className="icon-button"
            title="Save current view"
            aria-label="Save current view"
            onClick={saveView}
            disabled={settings}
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
                  applyView(view);
                }}
              >
                <Bookmark size={16} />
                {name}
              </button>
            ),
          )}
          {Object.keys(data.settings.preferences.views).length === 0 && (
            <p className="sidebar-hint">No saved views yet.</p>
          )}
        </nav>
      </div>
      <div
        className="sidebar-bottom"
        role="group"
        aria-label="Workspace settings"
      >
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
        <button
          className="nav-item"
          onClick={() => void openSettings("Storage")}
        >
          <Activity size={16} />
          Storage & sync
        </button>
      </div>
    </aside>
  );
}
