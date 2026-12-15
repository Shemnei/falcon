import { useState, type ReactNode } from "react";
import type { Discovery, Draft, Provider, ScopeStatus } from "../types";
import CollectionTable from "../components/collection/CollectionTable";
import type { UpdateDraft } from "./useSettingsDraft";
import {
  GitBranch,
  Plus,
  Check,
  Ellipsis,
  RefreshCw,
  Trash2,
} from "lucide-react";
import * as Menu from "@radix-ui/react-dropdown-menu";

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
  jobs: ScopeStatus[];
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
  const included = new Set(values);
  const refreshable = values.filter((id) => saved.has(id));
  const noun =
    provider === "GitHub"
      ? "repositories"
      : provider === "Jira"
        ? "projects"
        : "teams";
  const names = new Map(discovered?.choices.map((c) => [c.id, c.label]));
  const health = new Map(jobs.map((job) => [job.scope, job]));
  const ids = [
    ...new Set([...values, ...(picking ? names.keys() : [])]),
  ].sort();
  const incomplete = refreshable.filter((id) => health.get(id)?.failed);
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
    <div className="setting-card scope-manager" data-picking={picking}>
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
          {picking ? <Check size={15} /> : <Plus size={15} />}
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
            included.has(id) && !saved.has(id)
              ? "Pending · Apply to start tracking"
              : saved.has(id)
                ? (health.get(id)?.description ?? "Not synced")
                : "Not synced yet",
        }))}
        selected={values}
        change={change}
        extra={(id) =>
          included.has(id) && (
            <div className="scope-row-actions">
              {provider === "GitHub" && (
                <label
                  className="release-branch"
                  title="Release branch override"
                >
                  <GitBranch size={14} />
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
                </label>
              )}
              {health.get(id)?.failed && (
                <button
                  className="button"
                  disabled={syncing}
                  onClick={() => refresh(provider, [id], false, true)}
                >
                  Retry
                </button>
              )}
              <Menu.Root>
                <Menu.Trigger
                  className="icon-button"
                  aria-label={`Actions for ${id}`}
                >
                  <Ellipsis size={16} />
                </Menu.Trigger>
                <Menu.Portal>
                  <Menu.Content className="menu" align="end" sideOffset={4}>
                    {saved.has(id) && (
                      <Menu.Item
                        className="menu-item"
                        disabled={syncing}
                        aria-label={`Refresh ${id}`}
                        onSelect={() => refresh(provider, [id])}
                      >
                        <RefreshCw size={14} /> Refresh
                      </Menu.Item>
                    )}
                    <Menu.Item
                      className="menu-item danger"
                      aria-label={`Remove ${id}`}
                      onSelect={() => change(values.filter((v) => v !== id))}
                    >
                      <Trash2 size={14} /> Remove
                    </Menu.Item>
                  </Menu.Content>
                </Menu.Portal>
              </Menu.Root>
            </div>
          )
        }
      />
      {!!refreshable.length && (
        <div className="button-row sync-tools">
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
            disabled={syncing || !incomplete.length}
            onClick={() => refresh(provider, incomplete, false, true)}
          >
            Retry incomplete ({incomplete.length})
          </button>
        </div>
      )}
    </div>
  );
}
