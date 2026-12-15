import type { UpdateDraft } from "./useSettingsDraft";
import { Menu, MenuChoices } from "../components/primitives/controls";
import { useState } from "react";
import { Bookmark, Trash2, House, ArrowUpRight } from "lucide-react";
import type { Draft, SavedView } from "../types";
import { viewRoute } from "../navigation";
import { destinations } from "../app/sections";
import { Field } from "./Fields";

export function describe({ path, params, filter }: SavedView) {
  const work = path === "/work";
  const title =
    work && (params.trail || params.level)
      ? "Browse services"
      : (destinations.find((d) => d.route === path)?.label ??
        (path.startsWith("/repos/") ? "Repository" : "Work detail"));
  return [
    title,
    params.tab,
    filter?.developer,
    work && filter?.scope,
    work && filter?.view,
    work && filter?.favorites_only && "Favorites",
    work && filter?.include_done && "Includes completed",
    work && filter?.text,
    params.focus,
    params.q,
    params.queue,
    params.view,
  ]
    .filter(Boolean)
    .join(" · ");
}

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
      <div className="setting-card startup-view">
        <Field
          label="Startup view"
          help="Choose what opens when Falcon opens without a link."
        >
          <Menu
            label={draft.preferences.default_view || "Delivery overview"}
            ariaLabel="Startup view"
            setting="startup"
          >
            <MenuChoices
              label="Startup view"
              value={draft.preferences.default_view || ""}
              options={[
                { value: "", label: "Delivery overview" },
                ...Object.keys(draft.preferences.views).map((value) => ({
                  value,
                  label: value,
                })),
              ]}
              onChange={(value) =>
                update((d) => {
                  d.preferences.default_view = value || null;
                })
              }
            />
          </Menu>
        </Field>
      </div>
      <div className="saved-directory">
        {Object.entries(draft.preferences.views).map(([key, view]) => (
          <div className="saved-row" key={key}>
            <div>
              <a
                href={`#${viewRoute(view)}`}
                className="saved-link"
                target="_blank"
                rel="noreferrer"
                aria-label={`Open ${key} in new tab`}
              >
                <Bookmark size={14} /> {key} <ArrowUpRight size={14} />
              </a>
              <p>{describe(view)}</p>
            </div>
            <div className="saved-actions">
              {draft.preferences.default_view === key ? (
                <span className="badge">
                  <House size={13} /> Startup
                </span>
              ) : (
                <button
                  className="icon-button"
                  aria-label={`Set ${key} as startup view`}
                  title="Set as startup view"
                  onClick={() =>
                    update((d) => {
                      d.preferences.default_view = key;
                    })
                  }
                >
                  <House size={15} />
                </button>
              )}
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
        {!Object.keys(draft.preferences.views).length && (
          <p className="field-help">
            Save a view from a collection to keep its filters and display
            settings here.
          </p>
        )}
      </div>
      <div className="setting-card">
        <h3>Save current work filters</h3>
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
                d.preferences.views[key] = {
                  path: "/work",
                  params: {},
                  filter: structuredClone(d.preferences.filter),
                };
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
