import { useEffect, useState } from "react";
import type { AppState } from "../types";
import { request } from "../api";
import CollectionTable from "../CollectionTable";

export default function SyncStatus({ data }: { data: AppState }) {
  const [selected, setSelected] = useState<string[]>([]);
  const [error, setError] = useState("");
  const [sending, setSending] = useState(false);
  const [background, setBackground] = useState(data.refresh.background_refresh);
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
  const jobs = new Map(
    data.refresh.jobs
      .filter((job) => !job.item_id)
      .map((job) => [key(job), job]),
  );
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
  const refresh = async (ids: string[], full = false) => {
    setError("");
    setSending(true);
    try {
      await request("sync", {
        scopes: scopes.filter((s) => ids.includes(key(s))),
        full,
      });
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setSending(false);
    }
  };
  const failed = scopes
    .filter((scope) =>
      ["Failed", "Partial"].includes(jobs.get(key(scope))?.state ?? ""),
    )
    .map(key);
  return (
    <div className="setting-card">
      <h3>Scope jobs</h3>
      <label>
        <input
          type="checkbox"
          checked={background}
          disabled={sending}
          onChange={toggleBackground}
        />{" "}
        Gradual background refresh
      </label>
      <p className="field-help">
        Saved immediately. Refreshes one scope every 30 seconds while idle,
        rotating through all sources. Turning off stops future jobs; the current
        job finishes. Delivery uses explicit full refresh.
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
          onClick={() => refresh(failed, true)}
        >
          Retry {failed.length} incomplete scopes (full)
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
          const job = jobs.get(key(scope));
          return {
            id: key(scope),
            label: scope.scope,
            group: scope.source,
            failed: job?.state === "Failed" || job?.state === "Partial",
            description: `${job?.state || "Not synced"} · ${job?.error || (job?.last_success ? `Last success ${new Date(job.last_success).toLocaleString()}` : "No successful refresh")}`,
          };
        })}
      />
    </div>
  );
}
