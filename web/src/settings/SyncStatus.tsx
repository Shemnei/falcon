import { useEffect, useState } from "react";
import type { AppState, ScopeStatus } from "../types";
import { request } from "../api";
import CollectionTable from "../components/collection/CollectionTable";
import { scopeKey } from "./sync";
import { useJobs } from "../useJobs";
import { ResourceStatus } from "../components/primitives/ResourceStatus";

export default function SyncStatus({
  data,
  jobs,
  onSync,
}: {
  data: AppState;
  jobs: ScopeStatus[];
  onSync: () => void;
}) {
  const [selected, setSelected] = useState<string[]>([]);
  const [error, setError] = useState("");
  const [sending, setSending] = useState(false);
  const [background, setBackground] = useState(data.refresh.background_refresh);
  const [github, setGithub] = useState(data.refresh.github_refresh);
  useEffect(
    () => setGithub(data.refresh.github_refresh),
    [data.refresh.github_refresh],
  );
  useEffect(
    () => setBackground(data.refresh.background_refresh),
    [data.refresh.background_refresh],
  );
  const scopes = [
    ...data.settings.config.repositories.map((scope) => ({
      source: "GitHub",
      scope,
    })),
    ...(data.settings.config.jira?.projects || []).map((scope) => ({
      source: "Jira",
      scope,
    })),
    ...(data.settings.config.linear?.teams || []).map((scope) => ({
      source: "Linear",
      scope,
    })),
  ];
  const groups = new Map(jobs.map((job) => [scopeKey(job), job]));
  const entries = scopes.map((scope) => {
    const id = scopeKey(scope);
    const { failed, description } = groups.get(id) ?? {
      failed: false,
      description: "Not synced",
    };
    return { id, label: scope.scope, group: scope.source, failed, description };
  });
  const toggleBackground = async () => {
    const enabled = !background;
    setBackground(enabled);
    setSending(true);
    setError("");
    try {
      await request("sync/background", enabled, "PUT");
    } catch (e) {
      setBackground(data.refresh.background_refresh);
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setSending(false);
    }
  };
  const refresh = async (ids: string[], full = false, retry_failed = false) => {
    setError("");
    setSending(true);
    try {
      const requested = new Set(ids);
      await request("sync", {
        scopes: scopes.filter((s) => requested.has(scopeKey(s))),
        full,
        retry_failed,
      });
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setSending(false);
    }
  };
  const failed = entries
    .filter((entry) => entry.failed)
    .map((entry) => entry.id);
  const disabled = data.refresh.syncing || sending || data.settings.demo_mode;
  return (
    <div className="setting-card">
      <div className="setting-card-title">
        <div>
          <h3>{data.refresh.status}</h3>
          <small>
            Last refreshed:{" "}
            {data.data.snapshot.synced_at
              ? new Date(data.data.snapshot.synced_at).toLocaleString()
              : "Never"}
          </small>
        </div>
        <button
          data-setting="sync"
          className="button"
          disabled={disabled}
          onClick={onSync}
        >
          Refresh applied sources
        </button>
      </div>
      {error && (
        <p role="alert" className="error">
          {error}
        </p>
      )}
      <details className="sync-schedule" open>
        <summary>Automatic updates · changes take effect immediately</summary>
        <label>
          <input
            type="checkbox"
            role="switch"
            checked={github}
            data-setting="auto-github"
            disabled={sending || data.settings.demo_mode}
            onChange={async (event) => {
              const enabled = event.target.checked;
              setGithub(enabled);
              setSending(true);
              setError("");
              try {
                await request("sync/github", enabled, "PUT");
              } catch (e) {
                setGithub(data.refresh.github_refresh);
                setError(e instanceof Error ? e.message : String(e));
              } finally {
                setSending(false);
              }
            }}
          />{" "}
          Automatic GitHub updates
        </label>
        <p className="field-help">
          Enabled by default. Loads all GitHub history in resumable batches,
          then updates work, releases, deployments and security independently.
          Turning off pauses future GitHub jobs.
        </p>
        <label>
          <input
            type="checkbox"
            role="switch"
            checked={background}
            data-setting="auto-tickets"
            disabled={sending || data.settings.demo_mode}
            onChange={toggleBackground}
          />{" "}
          Gradual Jira / Linear refresh
        </label>
        <p className="field-help">
          Every five minutes while idle, Falcon rotates through up to eight
          GitHub repositories and one ticket scope. Turning off stops future
          ticket jobs; the current job finishes. GitHub has its own automatic
          updates switch above.
        </p>
      </details>
      <h3 data-setting="jobs" tabIndex={-1}>
        Scope jobs
      </h3>
      <div className="button-row sync-tools">
        <button
          className="button"
          disabled={disabled || !selected.length}
          onClick={() => refresh(selected)}
        >
          Refresh selected
        </button>
        <button
          className="button"
          disabled={disabled || !selected.length}
          onClick={() => refresh(selected, true)}
        >
          Full refresh selected
        </button>
        <button
          className="button"
          disabled={disabled || !failed.length}
          onClick={() => refresh(failed, false, true)}
        >
          Retry {failed.length} incomplete scopes
        </button>
      </div>
      <CollectionTable
        label="sync jobs"
        selected={selected}
        change={setSelected}
        entries={entries}
        extra={(id) => (
          <>
            {failed.includes(id) && (
              <button
                className="button"
                disabled={disabled}
                onClick={() => refresh([id], false, true)}
              >
                Retry this scope
              </button>
            )}
            <ComponentProgress
              key={id}
              refresh={data.refresh}
              scope={groups.get(id)}
            />
          </>
        )}
      />
    </div>
  );
}

function ComponentProgress({
  refresh,
  scope,
}: {
  refresh: AppState["refresh"];
  scope?: ScopeStatus;
}) {
  const [open, setOpen] = useState(false);
  const [page, setPage] = useState(0);
  const jobs = useJobs(
    refresh,
    scope && open
      ? `?${new URLSearchParams({ source: scope.source, scope: scope.scope, page: String(page) })}`
      : null,
  );
  return (
    <details onToggle={(event) => setOpen(event.currentTarget.open)}>
      <summary>Component progress</summary>
      <ResourceStatus resource={jobs} label="component progress" />
      {jobs.data?.jobs.map((job) => (
        <p key={job.slot}>
          <strong>{job.github?.component || job.source}:</strong> {job.state}
          {job.github?.cursor.started
            ? ` · ${job.github.cursor.target || `page ${job.github.cursor.page} · ${job.github.cursor.fetched} fetched`}`
            : ""}
          {job.error ? ` · ${job.error}` : ""}
        </p>
      ))}
      {jobs.data && (jobs.data.pages > 1 || page > 0) && (
        <div className="button-row">
          <button
            className="button"
            disabled={!page}
            onClick={() => setPage(page - 1)}
          >
            Previous components
          </button>
          <button
            className="button"
            disabled={page + 1 >= jobs.data.pages}
            onClick={() => setPage(page + 1)}
          >
            Next components
          </button>
        </div>
      )}
    </details>
  );
}
