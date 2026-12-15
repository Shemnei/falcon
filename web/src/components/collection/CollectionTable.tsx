import type { ReactNode } from "react";
import { currentParams, patchRoute } from "../../navigation";
import Table from "./Table";
import { Pagination, pageNumber } from "./Pagination";
import CollectionToolbar from "./CollectionToolbar";
import { MenuChoices } from "../primitives/controls";

export interface CollectionEntry {
  id: string;
  label: string;
  description?: string;
  keywords?: string;
  group?: string;
  failed?: boolean;
}

/** Bounded rendering; selection always belongs to the whole collection, not a page. */
export default function CollectionTable({
  label,
  entries,
  selected,
  change,
  open,
  current: currentId,
  extra,
  inclusion = false,
  emptyMessage = "No matches.",
  tracked = false,
}: {
  label: string;
  entries: CollectionEntry[];
  selected: string[];
  change: (ids: string[]) => void;
  open?: (id: string) => void;
  current?: string;
  extra?: (id: string) => ReactNode;
  inclusion?: boolean;
  tracked?: boolean;
  emptyMessage?: string;
}) {
  const params = currentParams();
  const scope = label.toLowerCase().replaceAll(" ", "-");
  const search = params.get(`${scope}.q`) || "";
  const group = params.get(`${scope}.group`) || "";
  const mode = params.get(`${scope}.selection`) || "all";
  const page = pageNumber(params.get(`${scope}.page`));
  const update = (patch: Record<string, string>) =>
    patchRoute(
      Object.fromEntries(
        Object.entries({ page: "", ...patch }).map(([key, value]) => [
          `${scope}.${key}`,
          value,
        ]),
      ),
      "q" in patch,
    );
  const chosen = new Set(selected);
  const groups = [
    ...new Set(entries.map((e) => e.group).filter((g): g is string => !!g)),
  ].sort();
  const matches = entries.filter(
    (e) =>
      (!group || e.group === group) &&
      `${e.label} ${e.id} ${e.description || ""} ${e.keywords || ""}`
        .toLowerCase()
        .includes(search.toLowerCase()) &&
      (mode === "all" ||
        (mode === "selected"
          ? chosen.has(e.id)
          : mode === "failed"
            ? e.failed
            : !chosen.has(e.id))),
  );
  const current = Math.min(
    page,
    Math.max(0, Math.ceil(matches.length / 25) - 1),
  );
  const matching = new Set(matches.map((e) => e.id));
  return (
    <div className="collection-manager">
      <CollectionToolbar
        label={label}
        displayLabel={`${label} display`}
        search={{
          label: `Search ${label}`,
          placeholder: "Search…",
          value: search,
          change: (q) => update({ q }),
          suggestions: [],
          guide: "collection",
        }}
        filters={
          <>
            {groups.length > 1 && (
              <>
                <div className="menu-label">Group</div>
                <MenuChoices
                  label={`${label} group`}
                  value={group}
                  onChange={(group) => update({ group })}
                  options={[
                    { value: "", label: "All groups" },
                    ...groups.map((value) => ({ value, label: value })),
                  ]}
                />
              </>
            )}
            <div className="menu-label">Selection</div>
            <MenuChoices
              label={`${label} selection`}
              value={mode}
              onChange={(selection) =>
                update({ selection: selection === "all" ? "" : selection })
              }
              options={[
                { value: "all", label: "All" },
                {
                  value: "selected",
                  label: inclusion ? "Included" : "Selected",
                },
                {
                  value: "unselected",
                  label: inclusion ? "Available" : "Unselected",
                },
                ...(inclusion ? [{ value: "failed", label: "Failed" }] : []),
              ]}
            />
          </>
        }
        activeFilters={[
          ...(group
            ? [
                {
                  label: `Group: ${group}`,
                  clear: () => update({ group: "" }),
                },
              ]
            : []),
          ...(mode !== "all"
            ? [
                {
                  label: `Selection: ${mode}`,
                  clear: () => update({ selection: "" }),
                },
              ]
            : []),
        ]}
        clearFilters={() => update({ q: "", group: "", selection: "" })}
      />
      {!tracked && (
        <div className="collection-controls">
          <button
            className="button"
            disabled={!matches.length}
            onClick={() => change([...new Set([...selected, ...matching])])}
          >
            {inclusion ? "Include" : "Select"} all {matches.length} matches
          </button>
          <button
            className="button"
            disabled={!matches.some((e) => chosen.has(e.id))}
            onClick={() => change(selected.filter((id) => !matching.has(id)))}
          >
            {inclusion ? "Exclude" : "Clear"} matching
          </button>
          <span className="muted">
            {selected.length} {inclusion ? "included" : "selected"} ·{" "}
            {entries.length} total
          </span>
        </div>
      )}
      <div>
        <Table aria-label={label}>
          <tbody>
            {matches.slice(current * 25, (current + 1) * 25).map((entry) => (
              <tr
                key={entry.id}
                data-failed={entry.failed}
                data-current={currentId === entry.id}
              >
                {!tracked && (
                  <td className="collection-check">
                    <input
                      type="checkbox"
                      aria-label={`${inclusion ? "Include" : "Select"} ${entry.label}`}
                      checked={chosen.has(entry.id)}
                      onChange={(e) =>
                        change(
                          e.target.checked
                            ? [...selected, entry.id]
                            : selected.filter((id) => id !== entry.id),
                        )
                      }
                    />
                  </td>
                )}
                <td>
                  {open ? (
                    <button
                      className="table-title"
                      aria-current={currentId === entry.id || undefined}
                      onClick={() => open(entry.id)}
                    >
                      {entry.label}
                    </button>
                  ) : (
                    <span>{entry.label}</span>
                  )}
                  {entry.description && <small>{entry.description}</small>}
                </td>
                {extra && <td>{extra(entry.id)}</td>}
              </tr>
            ))}
          </tbody>
        </Table>
        {!matches.length && <p className="field-help">{emptyMessage}</p>}
      </div>
      {matches.length > 25 && (
        <Pagination
          page={current}
          label={label}
          size={25}
          total={matches.length}
          change={(page) => update({ page: String(page) })}
          unit="entries"
        />
      )}
    </div>
  );
}
