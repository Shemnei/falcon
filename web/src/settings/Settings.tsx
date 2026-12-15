import ViewTabs from "../components/collection/ViewTabs";
import { useEffect, type Ref } from "react";
import { useSettingsDraft, type SettingsHandle } from "./useSettingsDraft";
import { sections, settingsRoute } from "./commands";
import { Advanced } from "./Advanced";
import type { AppState, SettingsPage } from "../types";
import {
  Braces,
  Check,
  Database,
  GitPullRequest,
  Layers,
  CircleSlash,
  ScrollText,
  Save,
  Settings2,
  Users,
} from "lucide-react";
import { Modal, Spinner } from "../components/primitives/controls";
import { ResourceStatus } from "../components/primitives/ResourceStatus";
import { useJobs } from "../useJobs";
import Sources from "./Sources";
import Developers from "./Developers";
import SavedViews from "./SavedViews";
import SyncStatus from "./SyncStatus";
import Logs from "./Logs";

const pages = [
  { name: "GitHub", icon: GitPullRequest },
  { name: "Jira", icon: Layers },
  { name: "Linear", icon: CircleSlash },
  { name: "Developers", icon: Users },
  { name: "Views", icon: Settings2 },
  { name: "Storage", icon: Database },
  { name: "Logs", icon: ScrollText },
  { name: "Advanced", icon: Braces },
] as const;
const area = (page: SettingsPage) => {
  if (["GitHub", "Jira", "Linear"].includes(page)) return "Sources";
  if (page === "Developers" || page === "Views") return "Workspace";
  return "System";
};
export default function Settings({
  initial,
  page,
  ref,
  jump,
  onSaved,
  onLeave,
  onSync,
}: {
  initial: AppState;
  page: SettingsPage;
  ref: Ref<SettingsHandle>;
  jump: { page: SettingsPage; target: string; person?: string } | null;
  onSaved: (state: AppState) => void;
  onLeave: (route: string | null) => void;
  onSync: () => void;
}) {
  const {
    draft,
    changed,
    totals,
    saving,
    validating,
    validation,
    invalid,
    overlaps,
    added,
    removed,
    destination,
    dirty,
    saved,
    error,
    discards,
    update,
    apply,
    stay,
    discard,
    refresh,
  } = useSettingsDraft(initial, ref, onSaved, onLeave);
  const jobs = useJobs(
    initial.refresh,
    page === "Storage"
      ? ""
      : area(page) === "Sources"
        ? `?source=${page}`
        : null,
  );
  useEffect(() => {
    if (!jump || jump.page !== page || !jump.target) return;
    const node =
      document.querySelector<HTMLElement>(`[data-setting="${jump.target}"]`) ??
      document.querySelector<HTMLElement>(
        page === "Developers"
          ? '[data-setting="profiles"]'
          : page === "Views"
            ? '[data-setting="new-view"]'
            : jump.target === "branch"
              ? '[data-setting="scopes"]'
              : '[data-setting="connection"]',
      );
    if (!node) return;
    for (
      let ancestor = node.parentElement;
      ancestor;
      ancestor = ancestor.parentElement
    )
      if (ancestor instanceof HTMLDetailsElement) ancestor.open = true;
    node.focus();
    node.scrollIntoView({ block: "nearest" });
  }, [jump, page]);
  return (
    <section className="settings-page" aria-label="Workspace settings">
      {destination && (
        <Modal title="Unsaved settings" onClose={stay}>
          <h2>Save changes before leaving Settings?</h2>
          <p>Changes across all settings tabs will be saved together.</p>
          {(error || validation) && (
            <p role="alert" className="error">
              {error || validation}
            </p>
          )}
          <div className="button-row">
            <button className="button" onClick={stay}>
              Stay
            </button>
            <button
              className="button"
              disabled={saving}
              onClick={() => onLeave(destination)}
            >
              Discard
            </button>
            <button
              className="button primary"
              disabled={saving || validating || !!validation}
              onClick={apply}
            >
              {saving && <Spinner />} Save
            </button>
          </div>
        </Modal>
      )}
      <div className="settings-layout">
        <header className="settings-head">
          <h1>Settings</h1>
          <ViewTabs
            className="settings-nav"
            group={area}
            label="Settings sections"
            id="settings-tab"
            panel={() => "settings-panel"}
            view={page}
            options={pages.map((entry) => entry.name)}
            change={(name) => {
              location.hash = settingsRoute(name);
            }}
            render={(name) => {
              const Icon = pages.find((entry) => entry.name === name)!.icon;
              return (
                <>
                  <Icon size={15} />
                  {sections[name]}
                  {changed.has(name) && (
                    <span
                      className="draft-dot"
                      aria-hidden="true"
                      title="Unsaved changes"
                    />
                  )}
                  {totals[name] !== undefined && (
                    <span aria-hidden="true" className="settings-total">
                      {totals[name]}
                    </span>
                  )}
                </>
              );
            }}
          />
        </header>
        <div
          key={page}
          id="settings-panel"
          className="settings-scroll"
          role="tabpanel"
          aria-labelledby={`settings-tab-${page}`}
          data-page={page}
        >
          <h2>{sections[page]}</h2>
          <ResourceStatus resource={jobs} label="sync status" />
          {validation && invalid === page && (
            <p className="error validation-note" role="alert">
              {validation}
            </p>
          )}
          {(["GitHub", "Jira", "Linear"] as string[]).includes(page) ? (
            <Sources
              key={page}
              provider={page as "GitHub" | "Jira" | "Linear"}
              scan={
                jump?.page === page && jump.target === "discover" ? jump : null
              }
              draft={draft}
              update={update}
              environment={initial.settings.environment}
              demo={initial.settings.demo_mode}
              applied={initial.settings.config}
              jobs={jobs.data?.scopes ?? []}
              syncing={initial.refresh.syncing}
              refresh={refresh}
            />
          ) : page === "Developers" ? (
            <Developers
              key={discards}
              overlaps={overlaps}
              jump={jump?.page === "Developers" ? jump : null}
              draft={draft}
              update={update}
              demo={initial.settings.demo_mode}
            />
          ) : page === "Views" ? (
            <SavedViews key={discards} draft={draft} update={update} />
          ) : page === "Logs" ? (
            <Logs />
          ) : page === "Storage" ? (
            <>
              <SyncStatus
                data={initial}
                jobs={jobs.data?.scopes ?? []}
                onSync={onSync}
              />
              <div className="setting-card">
                <h3>Local database</h3>
                <code
                  data-setting="database"
                  tabIndex={-1}
                  className="database-path"
                >
                  {initial.settings.database}
                </code>
                <div className="storage-stats">
                  <span>
                    <strong>{initial.data.snapshot.item_count}</strong> work
                    items
                  </span>
                  <span>
                    <strong>{initial.data.snapshot.repository_count}</strong>{" "}
                    repositories
                  </span>
                </div>
              </div>
              <details className="setting-card">
                <summary data-setting="retention">Coverage & retention</summary>
                <p>
                  All GitHub PRs, stable releases and deployments are backfilled
                  automatically. Component progress shows incomplete coverage.
                  Jira comments follow search coverage; Linear fetches up to 100
                  comments per ticket.
                </p>
                <p>
                  Historical observations remain locally stored. There is no
                  automatic retention limit.
                </p>
                {initial.data.snapshot.errors.map(
                  ({ source, scope, message }) => (
                    <p className="error" key={`${source}:${scope}`}>
                      {source} {scope}: {message}
                    </p>
                  ),
                )}
                <p>
                  Repository-specific coverage notes are available on the
                  repository detail page. Normal GitHub refresh updates work and
                  delivery in independent batches. Full refresh restarts
                  reconciliation; retry resumes incomplete work without
                  resetting successful components.
                </p>
              </details>
            </>
          ) : (
            <Advanced draft={draft} update={update} />
          )}
        </div>
      </div>
      {(dirty || saved || error || validation) && (
        <footer className="settings-footer">
          {(error || (validation && invalid !== page)) && (
            <p role="alert" className="error settings-error">
              {error || validation}
              {!error && invalid && (
                <a href={`#${settingsRoute(invalid)}`}>
                  {" "}
                  Review {sections[invalid]} →
                </a>
              )}
            </p>
          )}
          <div className="settings-footer-row">
            <span role="status" className={dirty ? "amber" : "muted"}>
              {saved && !dirty ? (
                <>
                  <Check size={14} /> Settings saved
                </>
              ) : dirty ? (
                added || removed ? (
                  `${added} ${added === 1 ? "scope" : "scopes"} added · ${removed} removed`
                ) : (
                  "Unsaved changes"
                )
              ) : (
                "All changes saved"
              )}
            </span>
            {dirty && (
              <button className="button" disabled={saving} onClick={discard}>
                Discard changes
              </button>
            )}
            {dirty && (
              <button
                className="button primary"
                disabled={!dirty || validating || !!validation || saving}
                onClick={apply}
              >
                {saving ? <Spinner /> : <Save size={14} />} Apply changes
              </button>
            )}
          </div>
        </footer>
      )}
    </section>
  );
}
