import { useEffect, useState } from "react";
import type { Discovery, Draft, Provider, SyncJob } from "../types";
import CollectionTable from "../CollectionTable";
import type { UpdateDraft } from "./Settings";

export default function Scopes({
  provider,
  draft,
  update,
  discovered,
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
  values: string[];
  change: (values: string[]) => void;
  jobs: SyncJob[];
  syncing: boolean;
  refresh: (provider: Provider, scopes: string[], full?: boolean) => void;
}) {
  const [text, setText] = useState("");
  const [known, setKnown] = useState(values);
  useEffect(() => {
    setKnown((current) => {
      const ids = new Set(current);
      return values.every((value) => ids.has(value))
        ? current
        : [...new Set([...current, ...values])];
    });
  }, [values]);
  const names = new Map(discovered?.choices.map((c) => [c.id, c.label]));
  const health = new Map(
    jobs.filter((j) => j.source === provider).map((j) => [j.scope, j]),
  );
  const ids = [...new Set([...known, ...values, ...names.keys()])].sort();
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
      <h3>
        Included{" "}
        {provider === "GitHub"
          ? "repositories"
          : provider === "Jira"
            ? "projects"
            : "teams"}
      </h3>
      <p>
        Changes stay in this draft until Apply. Bulk actions affect every
        matching result, across pages.
      </p>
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
      <details>
        <summary>Paste multiple scopes</summary>
        <textarea
          aria-label={`Bulk ${provider} scopes`}
          placeholder="One identifier per line, or separated by commas"
          rows={4}
          value={text}
          onChange={(e) => setText(e.target.value)}
        />
        <button className="button" disabled={!text.trim()} onClick={add}>
          Add all to draft
        </button>
      </details>
      <CollectionTable
        label={`${provider} scopes`}
        inclusion
        entries={ids.map((id) => ({
          id,
          label: names.get(id) || id,
          group: provider === "GitHub" ? id.split("/")[0] : undefined,
          failed: ["Failed", "Partial"].includes(health.get(id)?.state ?? ""),
          description: health.get(id)
            ? `${health.get(id)!.state} · ${health.get(id)!.error || (health.get(id)!.last_success ? `last success ${new Date(health.get(id)!.last_success!).toLocaleString()}` : "not synced yet")}`
            : "Not synced yet",
        }))}
        selected={values}
        change={change}
        extra={(id) => (
          <div className="scope-row-actions">
            {provider === "GitHub" && values.includes(id) && (
              <input
                aria-label={`Release branch for ${id}`}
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
            )}
            {values.includes(id) && (
              <>
                <button
                  className="button"
                  disabled={syncing}
                  aria-label={`Refresh ${id}`}
                  onClick={() => refresh(provider, [id])}
                >
                  Refresh
                </button>
                <button
                  className="icon-button"
                  aria-label={`Remove ${id}`}
                  onClick={() => change(values.filter((v) => v !== id))}
                >
                  ×
                </button>
              </>
            )}
          </div>
        )}
      />
      <div className="button-row">
        <button
          className="button"
          disabled={syncing || !values.length}
          onClick={() => refresh(provider, values)}
        >
          Refresh included {provider} scopes
        </button>
        <button
          className="button"
          disabled={syncing || !values.length}
          onClick={() => refresh(provider, values, true)}
        >
          Full refresh{provider === "GitHub" ? " + delivery" : ""}
        </button>
        <button
          className="button"
          disabled={
            syncing ||
            !jobs.some(
              (j) =>
                j.source === provider &&
                ["Failed", "Partial"].includes(j.state) &&
                values.includes(j.scope),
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
                    values.includes(j.scope),
                )
                .map((j) => j.scope),
              true,
            )
          }
        >
          Retry incomplete (full)
        </button>
      </div>
      <small>
        Refresh uses applied scopes. Apply newly included scopes before
        refreshing.{" "}
        {provider === "GitHub" &&
          "Blank release branch uses the repository default."}
      </small>
      {discovered && <p className="field-help">{discovered.message}</p>}
    </div>
  );
}
