import { useState, type ReactNode } from "react";
import type { Discovery, Draft, Provider, SyncJob } from "../types";
import CollectionTable from "../CollectionTable";
import type { UpdateDraft } from "./Settings";
import { summarizeJobs } from "./sync";

export default function Scopes({
  provider,
  draft,
  update,
  discovered,
  applied,
  picking,
  togglePicker,
  discoveryControls,
  scanIncomplete,
  values,
  change,
  jobs,
  syncing,
  refresh,
}: {
  provider: Provider;
  draft: Draft;
  update: UpdateDraft;
  discovered: Discovery | null;
  applied: string[];
  picking: boolean;
  togglePicker: () => void;
  discoveryControls: ReactNode;
  scanIncomplete: boolean;
  values: string[];
  change: (values: string[]) => void;
  jobs: SyncJob[];
  syncing: boolean;
  refresh: (
    provider: Provider,
    scopes: string[],
    full?: boolean,
    retryFailed?: boolean,
  ) => void;
}) {
  const [text, setText] = useState("");
  const saved = new Set(applied);
  const refreshable = values.filter((id) => saved.has(id));
  const noun =
    provider === "GitHub"
      ? "repositories"
      : provider === "Jira"
        ? "projects"
        : "teams";
  const names = new Map(discovered?.choices.map((c) => [c.id, c.label]));
  const health = new Map(
    refreshable.map((scope) => [
      scope,
      summarizeJobs(
        jobs.filter((j) => j.source === provider && j.scope === scope),
      ),
    ]),
  );
  const ids = [
    ...new Set([...values, ...(picking ? names.keys() : [])]),
  ].sort();
  const placeholder =
    provider === "GitHub"
      ? "owner/repository"
      : provider === "Jira"
        ? "Project key, e.g. ENG"
        : "Team key, e.g. ENG";
  const add = () => {
    const added = text
      .split(/[\s,;]+/)
      .map((v) =>
        provider === "GitHub"
          ? v
              .replace(/^https:\/\/github\.com\//i, "")
              .replace(/\/$/, "")
              .toLowerCase()
          : v,
      )
      .filter(Boolean);
    change([...new Set([...values, ...added])]);
    setText("");
  };
  return (
    <div className="setting-card">
      <div className="setting-card-title">
        <h3 data-setting="discover" tabIndex={-1}>
          {picking ? "Choose" : "Included"} {noun}
          <span className="badge">{values.length}</span>
        </h3>
        <button
          className="button primary"
          aria-expanded={picking}
          data-setting="scopes"
          onClick={togglePicker}
        >
          {picking ? "Done choosing" : `Add ${noun}`}
        </button>
      </div>
      {picking && (
        <div className="scope-picker">
          {discoveryControls}
          <details>
            <summary>Enter {noun} manually</summary>
            <textarea
              aria-label={`Bulk ${provider} scopes`}
              placeholder={`${placeholder} · One per line or separated by commas`}
              rows={4}
              value={text}
              onChange={(e) => setText(e.target.value)}
            />
            <button className="button" disabled={!text.trim()} onClick={add}>
              Add all to draft
            </button>
          </details>
        </div>
      )}
      <CollectionTable
        label={`${provider} scopes`}
        inclusion
        tracked={!picking}
        emptyMessage={
          picking && scanIncomplete
            ? `No matches in ${discovered?.choices.length || 0} ${noun} scanned so far.`
            : !picking && !values.length
              ? `No ${noun} included yet.`
              : undefined
        }
        entries={ids.map((id) => ({
          id,
          label: names.get(id) || id,
          group: provider === "GitHub" ? id.split("/")[0] : undefined,
          failed: health.get(id)?.failed,
          description:
            values.includes(id) && !saved.has(id)
              ? "Pending · Apply to start tracking"
              : health.get(id)
                ? health.get(id)!.description
                : "Not synced yet",
        }))}
        selected={values}
        change={change}
        extra={(id) =>
          values.includes(id) && (
            <details className="scope-actions">
              <summary aria-label={`Actions for ${id}`}>Actions</summary>
              <div className="scope-row-actions">
                {provider === "GitHub" && values.includes(id) && (
                  <details>
                    <summary>Release branch</summary>
                    <input
                      aria-label={`Release branch for ${id}`}
                      data-setting="branch"
                      placeholder="Default branch"
                      value={draft.config.release_branches[id] || ""}
                      onChange={(e) =>
                        update((d) => {
                          if (e.target.value)
                            d.config.release_branches[id] = e.target.value;
                          else delete d.config.release_branches[id];
                        })
                      }
                    />
                  </details>
                )}
                {values.includes(id) && (
                  <>
                    {saved.has(id) && (
                      <button
                        className="button"
                        disabled={syncing}
                        aria-label={`Refresh ${id}`}
                        onClick={() => refresh(provider, [id])}
                      >
                        Refresh
                      </button>
                    )}
                    <button
                      className="icon-button"
                      aria-label={`Remove ${id}`}
                      onClick={() => change(values.filter((v) => v !== id))}
                    >
                      Remove
                    </button>
                  </>
                )}
              </div>
            </details>
          )
        }
      />
      {!!refreshable.length && (
        <details>
          <summary>Sync actions</summary>
          <div className="button-row">
            <button
              className="button"
              disabled={syncing || !refreshable.length}
              onClick={() => refresh(provider, refreshable)}
              data-setting="refresh"
            >
              Refresh included {provider} scopes
            </button>
            <button
              className="button"
              disabled={syncing || !refreshable.length}
              onClick={() => refresh(provider, refreshable, true)}
              data-setting="full-refresh"
            >
              Full refresh
            </button>
            <button
              className="button"
              data-setting="retry"
              disabled={
                syncing ||
                !jobs.some(
                  (j) =>
                    j.source === provider &&
                    ["Failed", "Partial"].includes(j.state) &&
                    refreshable.includes(j.scope),
                )
              }
              onClick={() =>
                refresh(
                  provider,
                  jobs
                    .filter(
                      (j) =>
                        j.source === provider &&
                        ["Failed", "Partial"].includes(j.state) &&
                        refreshable.includes(j.scope),
                    )
                    .map((j) => j.scope),
                  false,
                  true,
                )
              }
            >
              Retry incomplete
            </button>
          </div>
        </details>
      )}
    </div>
  );
}
