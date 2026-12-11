import { useState } from "react";
import { Bookmark, Trash2 } from "lucide-react";
import type { Draft } from "../types";
import { Field, type UpdateDraft } from "./Settings";

export default function SavedViews({
  draft,
  update,
}: {
  draft: Draft;
  update: UpdateDraft;
}) {
  const [name, setName] = useState("");
  const [renames, setRenames] = useState<Record<string, string>>({});
  const [error, setError] = useState("");
  return (
    <>
      <p className="section-description">
        Your workspace, arranged your way. Save combinations of filters,
        grouping, and perspective.
      </p>
      <div className="setting-card">
        <Field
          label="Startup view"
          help="Choose what opens when the local server starts."
        >
          <select
            data-setting="startup"
            value={draft.preferences.default_view || ""}
            onChange={(e) =>
              update((d) => {
                d.preferences.default_view = e.target.value || null;
              })
            }
          >
            <option value="">Resume last view</option>
            {Object.keys(draft.preferences.views).map((name) => (
              <option key={name}>{name}</option>
            ))}
          </select>
        </Field>
      </div>
      {Object.entries(draft.preferences.views).map(([key, filter]) => (
        <div className="setting-card" key={key}>
          <div className="setting-card-title">
            <h3>
              <Bookmark size={14} /> {key}
            </h3>
            <button
              className="icon-button danger"
              aria-label={`Delete view ${key}`}
              onClick={() =>
                update((d) => {
                  delete d.preferences.views[key];
                  if (d.preferences.default_view === key)
                    d.preferences.default_view = null;
                })
              }
            >
              <Trash2 size={15} />
            </button>
          </div>
          <p>
            {filter.view} ·{" "}
            {filter.tickets_first ? "Tickets first" : "PRs first"} ·{" "}
            {filter.developer || "All developers"} · grouped by{" "}
            {filter.group.toLowerCase()}
          </p>
          <details>
            <summary>Rename view</summary>
            <div className="input-action">
              <input
                aria-label={`Rename ${key}`}
                data-setting="saved-views"
                value={renames[key] ?? key}
                onChange={(e) =>
                  setRenames({ ...renames, [key]: e.target.value })
                }
              />
              <button
                className="button"
                onClick={() => {
                  const next = (renames[key] ?? key).trim();
                  if (
                    !next ||
                    (next !== key && next in draft.preferences.views)
                  ) {
                    setError("Choose a nonempty, unique view name.");
                    return;
                  }
                  update((d) => {
                    const value = d.preferences.views[key];
                    delete d.preferences.views[key];
                    d.preferences.views[next] = value;
                    if (d.preferences.default_view === key)
                      d.preferences.default_view = next;
                  });
                  setError("");
                }}
              >
                Rename
              </button>
            </div>
          </details>
        </div>
      ))}
      <div className="setting-card">
        <h3>Save current view</h3>
        <div className="input-action">
          <input
            aria-label="New view name"
            data-setting="new-view"
            placeholder="e.g. Daily standup"
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
          <button
            className="button"
            disabled={!name.trim()}
            onClick={() => {
              const key = name.trim();
              if (key in draft.preferences.views) {
                setError("A view with that name already exists.");
                return;
              }
              update((d) => {
                d.preferences.views[key] = structuredClone(
                  d.preferences.filter,
                );
              });
              setName("");
              setError("");
            }}
          >
            Save view
          </button>
        </div>
      </div>
      {error && (
        <p role="alert" className="error">
          {error}
        </p>
      )}
    </>
  );
}
