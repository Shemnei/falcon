import { useEffect, useState } from "react";
import type { AppState } from "../types";
import { request } from "../api";
import CollectionTable from "../CollectionTable";
import { summarizeJobs } from "./sync";

export default function SyncStatus({ data }: { data: AppState }) {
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
  const key = (scope: { source: string; scope: string }) =>
    JSON.stringify([scope.source, scope.scope]);
  const jobsFor = (scope: { source: string; scope: string }) =>
    data.refresh.jobs.filter((job) => !job.item_id && key(job) === key(scope));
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
      await request("sync", {
        scopes: scopes.filter((s) => ids.includes(key(s))),
        full,
        retry_failed,
      });
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setSending(false);
    }
  };
  const failed = scopes
    .filter((scope) => summarizeJobs(jobsFor(scope)).failed)
    .map(key);
  return (
    <div className="setting-card">
      <h3 data-setting="jobs" tabIndex={-1}>
        Scope jobs
      </h3>
      <label>
        <input
          type="checkbox"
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
        Enabled by default. Loads all GitHub history in resumable batches, then
        updates work, releases, deployments and security independently. Turning
        off pauses future GitHub jobs.
      </p>
      <label>
        <input
          type="checkbox"
          checked={background}
          data-setting="auto-tickets"
          disabled={sending}
          onChange={toggleBackground}
        />{" "}
        Gradual Jira / Linear refresh
      </label>
      <p className="field-help">
        Saved immediately. Refreshes one scope every 30 seconds while idle,
        rotating through Jira and Linear. Turning off stops future jobs; the
        current job finishes. GitHub has its own automatic updates switch above.
      </p>
      <p>{data.refresh.status}</p>
      <div className="button-row">
        <button
          className="button"
          disabled={data.refresh.syncing || sending || !selected.length}
          onClick={() => refresh(selected)}
        >
          Refresh selected
        </button>
        <button
          className="button"
          disabled={data.refresh.syncing || sending || !selected.length}
          onClick={() => refresh(selected, true)}
        >
          Full refresh selected
        </button>
        <button
          className="button"
          disabled={data.refresh.syncing || sending || !failed.length}
          onClick={() => refresh(failed, false, true)}
        >
          Retry {failed.length} incomplete scopes
        </button>
      </div>
      {error && (
        <p role="alert" className="error">
          {error}
        </p>
      )}
      <CollectionTable
        label="sync jobs"
        selected={selected}
        change={setSelected}
        entries={scopes.map((scope) => {
          const job = summarizeJobs(jobsFor(scope));
          return {
            id: key(scope),
            label: scope.scope,
            group: scope.source,
            failed: job.failed,
            description: job.description,
          };
        })}
        extra={(id) => (
          <>
            {failed.includes(id) && (
              <button
                className="button"
                disabled={data.refresh.syncing || sending}
                onClick={() => refresh([id], false, true)}
              >
                Retry this scope
              </button>
            )}
            <details>
              <summary>Component progress</summary>
              {data.refresh.jobs
                .filter(
                  (job) =>
                    !job.item_id &&
                    key(job) === id &&
                    job.state !== "Superseded",
                )
                .map((job) => (
                  <p key={job.github?.component || job.source}>
                    <strong>{job.github?.component || job.source}:</strong>{" "}
                    {job.state}
                    {job.github?.cursor.started
                      ? ` · ${job.github.cursor.target || `page ${job.github.cursor.page} · ${job.github.cursor.fetched} fetched`}`
                      : ""}
                    {job.error ? ` · ${job.error}` : ""}
                  </p>
                ))}
            </details>
          </>
        )}
      />
    </div>
  );
}
