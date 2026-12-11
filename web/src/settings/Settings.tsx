import { useEffect, useImperativeHandle, useState, type Ref } from "react";
import {
  sections,
  settingsRoute,
  editRepository,
  type RepoAction,
} from "./commands";
import {
  Braces,
  Check,
  Database,
  GitPullRequest,
  Layers,
  Save,
  Settings2,
  Users,
  X,
} from "lucide-react";
import type { AppState, Draft, SettingsPage, Provider } from "../types";
import { request } from "../api";
import { Spinner } from "../ui";
import Sources from "./Sources";
import Developers from "./Developers";
import SavedViews from "./SavedViews";
import SyncStatus from "./SyncStatus";
import "./settings.css";

const pages = [
  { name: "GitHub", icon: GitPullRequest, label: "GitHub" },
  { name: "Jira", icon: Layers, label: "Jira" },
  { name: "Linear", icon: Layers, label: "Linear" },
  { name: "Developers", icon: Users, label: "Developers" },
  { name: "Views", icon: Settings2, label: "Saved views" },
  { name: "Storage", icon: Database, label: "Storage & sync" },
  { name: "Advanced", icon: Braces, label: "Advanced" },
] as const;
export interface SettingsHandle {
  repositories: string[];
  edit: (action: RepoAction, name: string) => void;
}
export type UpdateDraft = (update: (draft: Draft) => void) => void;
export default function Settings({
  initial,
  page,
  ref,
  jump,
  onSaved,
  onSync,
}: {
  initial: AppState;
  page: SettingsPage;
  ref: Ref<SettingsHandle>;
  jump: { page: SettingsPage; target: string } | null;
  onSaved: (state: AppState) => void;
  onSync: () => void;
}) {
  const [draft, setDraft] = useState<Draft>(() =>
    structuredClone({
      config: initial.settings.config,
      preferences: initial.settings.preferences,
    }),
  );
  const [baseline, setBaseline] = useState(() => JSON.stringify(draft));
  const [revision, setRevision] = useState(initial.settings.revision);
  const [epoch, setEpoch] = useState(initial.settings.epoch);
  const [error, setError] = useState("");
  const [validation, setValidation] = useState("");
  const [validating, setValidating] = useState(true);
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState(false);
  const dirty = JSON.stringify(draft) !== baseline;
  const previous: Draft = JSON.parse(baseline);
  const scopes = (d: Draft) => [
    ...d.config.repositories.map((s) => `GitHub:${s}`),
    ...(d.config.jira?.projects || []).map((s) => `Jira:${s}`),
    ...(d.config.linear?.teams || []).map((s) => `Linear:${s}`),
  ];
  const before = new Set(scopes(previous)),
    after = new Set(scopes(draft));
  const added = [...after].filter((s) => !before.has(s)).length;
  const removed = [...before].filter((s) => !after.has(s)).length;
  const refresh = async (
    provider: Provider,
    scopes: string[],
    full = false,
    retry_failed = false,
  ) => {
    setError("");
    try {
      await request("sync", {
        scopes: scopes.map((scope) => ({ source: provider, scope })),
        full,
        retry_failed,
      });
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  const update: UpdateDraft = (fn) => {
    setSaved(false);
    setDraft((current) => {
      const next = structuredClone(current);
      fn(next);
      return next;
    });
  };
  useImperativeHandle(ref, () => ({
    repositories: draft.config.repositories,
    edit(action, name) {
      if (saving)
        throw new Error("Settings are being saved. Try again shortly.");
      update((d) => editRepository(d, action, name));
    },
  }));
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
  useEffect(() => {
    setValidating(true);
    const abort = new AbortController();
    const timer = setTimeout(() => {
      request("settings/validate", draft, "POST", abort.signal)
        .then(() => setValidation(""))
        .catch((e) => {
          if (!abort.signal.aborted) setValidation(e.message);
        })
        .finally(() => {
          if (!abort.signal.aborted) setValidating(false);
        });
    }, 180);
    return () => {
      clearTimeout(timer);
      abort.abort();
    };
  }, [draft]);
  const apply = async () => {
    setSaving(true);
    setError("");
    try {
      const result = await request<AppState>(
        "settings",
        { epoch, revision, draft },
        "PUT",
      );
      setRevision(result.settings.revision);
      setEpoch(result.settings.epoch);
      setBaseline(JSON.stringify(draft));
      onSaved(result);
      setSaved(true);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setSaving(false);
    }
  };
  return (
    <section className="settings-page" aria-label="Workspace settings">
      <header className="settings-head">
        <h1>Workspace settings</h1>
        <div
          className="settings-tabs"
          role="tablist"
          aria-label="Settings sections"
        >
          {pages.map((entry, i) => (
            <a
              key={entry.name}
              id={`settings-tab-${entry.name}`}
              role="tab"
              aria-selected={entry.name === page}
              tabIndex={entry.name === page ? 0 : -1}
              aria-controls="settings-panel"
              href={`#${settingsRoute(entry.name)}`}
              onKeyDown={(e) => {
                const index = {
                  ArrowRight: (i + 1) % pages.length,
                  ArrowLeft: (i + pages.length - 1) % pages.length,
                  Home: 0,
                  End: pages.length - 1,
                }[e.key];
                if (index === undefined) return;
                e.preventDefault();
                const next = document.getElementById(
                  `settings-tab-${pages[index].name}`,
                );
                next?.focus();
                next?.click();
              }}
            >
              <entry.icon size={16} />
              {sections[entry.name]}
            </a>
          ))}
        </div>
      </header>
      <div
        key={page}
        id="settings-panel"
        className="settings-scroll"
        role="tabpanel"
        aria-labelledby={`settings-tab-${page}`}
      >
        <h2>{pages.find((p) => p.name === page)?.label}</h2>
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
            jobs={initial.refresh.jobs.filter((job) => !job.item_id)}
            syncing={initial.refresh.syncing}
            refresh={refresh}
          />
        ) : page === "Developers" ? (
          <Developers draft={draft} update={update} />
        ) : page === "Views" ? (
          <SavedViews draft={draft} update={update} />
        ) : page === "Storage" ? (
          <>
            <p className="section-description">
              Your source data is cached locally for a fast, focused workspace.
            </p>
            <SyncStatus data={initial} />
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
                  <strong>{initial.data.snapshot.items.length}</strong> work
                  items
                </span>
                <span>
                  <strong>{initial.data.snapshot.repositories.length}</strong>{" "}
                  repositories
                </span>
              </div>
            </div>
            <div className="setting-card">
              <h3>Synchronization</h3>
              <p>{initial.refresh.status}</p>
              <small>
                Last refreshed: {initial.data.snapshot.synced_at || "Never"}
              </small>
              <button
                data-setting="sync"
                className="button"
                disabled={initial.refresh.syncing}
                onClick={onSync}
              >
                {initial.refresh.syncing ? <Spinner /> : null}Refresh applied
                sources
              </button>
              <p className="field-help">
                Uses saved settings, including when this draft has unsaved
                changes.
              </p>
            </div>
            <div className="setting-card">
              <h3 data-setting="retention" tabIndex={-1}>
                Coverage & retention
              </h3>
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
              {initial.data.snapshot.errors.map((error, i) => (
                <p className="error" key={i}>
                  {error}
                </p>
              ))}
              <p>
                Repository-specific coverage notes are available on the
                repository detail page. Normal GitHub refresh updates work and
                delivery in independent batches. Full refresh restarts
                reconciliation; retry resumes incomplete work without resetting
                successful components.
              </p>
            </div>
          </>
        ) : (
          <Advanced draft={draft} update={update} />
        )}
      </div>
      {(dirty || saved || error || validation) && (
        <footer className="settings-footer">
          {(error || validation) && (
            <p role="alert" className="error settings-error">
              {error || validation}
            </p>
          )}
          <div className="settings-footer-row">
            <span className={dirty ? "amber" : "muted"}>
              {saved ? (
                <>
                  <Check size={14} /> Settings saved
                </>
              ) : dirty ? (
                added || removed ? (
                  `${added} added · ${removed} removed`
                ) : (
                  "Unsaved changes"
                )
              ) : (
                "All changes saved"
              )}
            </span>
            {dirty && (
              <button
                className="button"
                disabled={saving}
                onClick={() => {
                  setDraft(previous);
                  setError("");
                }}
              >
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

export function Field({
  label,
  help,
  children,
}: {
  label: string;
  help?: string;
  children: React.ReactNode;
}) {
  return (
    <label className="field">
      <span>{label}</span>
      {children}
      {help && <small>{help}</small>}
    </label>
  );
}
export function StringList({
  values,
  onChange,
  placeholder,
}: {
  values: string[];
  onChange: (values: string[]) => void;
  placeholder: string;
}) {
  const [text, setText] = useState("");
  const add = () => {
    const value = text.trim();
    if (value && !values.includes(value)) onChange([...values, value]);
    setText("");
  };
  return (
    <>
      <div className="selected-values">
        {values.map((value) => (
          <span className="selected-value" key={value}>
            {value}
            <button
              className="icon-button"
              aria-label={`Remove ${value}`}
              onClick={() => onChange(values.filter((v) => v !== value))}
            >
              <X size={12} />
            </button>
          </span>
        ))}
      </div>
      <div className="input-action">
        <input
          aria-label={placeholder}
          placeholder={placeholder}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              add();
            }
          }}
        />
        <button className="button" disabled={!text.trim()} onClick={add}>
          Add
        </button>
      </div>
    </>
  );
}
function Advanced({ draft, update }: { draft: Draft; update: UpdateDraft }) {
  const [exported, setExported] = useState("");
  const [text, setText] = useState("");
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");
  const importConfig = async () => {
    try {
      const config = JSON.parse(text);
      const candidate: Draft = { ...draft, config };
      const validated = await request<{ draft: Draft }>(
        "settings/validate",
        candidate,
      );
      update((d) => {
        d.config = validated.draft.config;
        for (const view of [
          d.preferences.filter,
          ...Object.values(d.preferences.views),
        ])
          if (
            view.developer &&
            !d.config.users.some((u) => u.name === view.developer)
          )
            view.developer = null;
      });
      setError("");
      setMessage("Imported into the draft. Apply changes to save.");
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  return (
    <>
      <p className="section-description">
        Import and export connection configuration. Tokens and local favorites
        are never included.
      </p>
      <div className="setting-card">
        <h3>Export workspace configuration</h3>
        <div className="button-row">
          <button
            className="button"
            onClick={() => setExported(JSON.stringify(draft.config, null, 2))}
            data-setting="export"
          >
            Export draft
          </button>
          <button
            className="button"
            disabled={!exported}
            onClick={() => {
              navigator.clipboard
                .writeText(exported)
                .then(() => setMessage("Copied to clipboard."))
                .catch(() =>
                  setError(
                    "Clipboard unavailable. Select and copy the text manually.",
                  ),
                );
            }}
          >
            Copy JSON
          </button>
        </div>
        {exported && (
          <textarea
            readOnly
            aria-label="Exported configuration"
            className="code-editor"
            value={exported}
            rows={8}
          />
        )}
      </div>
      <details className="setting-card">
        <summary>Import configuration</summary>
        <textarea
          className="code-editor"
          aria-label="Configuration JSON"
          data-setting="config-json"
          placeholder="Paste configuration JSON here…"
          rows={18}
          value={text}
          onChange={(e) => setText(e.target.value)}
        />
        <button
          className="button"
          disabled={!text.trim()}
          onClick={importConfig}
        >
          Import into draft
        </button>
      </details>
      {error && (
        <p role="alert" className="error">
          {error}
        </p>
      )}
      {message && <p className="field-help">{message}</p>}
    </>
  );
}
