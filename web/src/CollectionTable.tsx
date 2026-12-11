import { useState, type ReactNode } from "react";
import Table from "./Table";
import CollectionToolbar from "./CollectionToolbar";
import { MenuChoices } from "./ui";

export interface CollectionEntry {
  id: string;
  label: string;
  description?: string;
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
  extra?: (id: string) => ReactNode;
  inclusion?: boolean;
  tracked?: boolean;
  emptyMessage?: string;
}) {
  const [search, setSearch] = useState("");
  const [group, setGroup] = useState("");
  const [mode, setMode] = useState("all");
  const [page, setPage] = useState(0);
  const chosen = new Set(selected);
  const groups = [
    ...new Set(entries.map((e) => e.group).filter((g): g is string => !!g)),
  ].sort();
  const matches = entries.filter(
    (e) =>
      (!group || e.group === group) &&
      `${e.label} ${e.id} ${e.description || ""}`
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
          placeholder: `Search ${label}…`,
          value: search,
          change: (value) => {
            setSearch(value);
            setPage(0);
          },
          suggestions: [],
          guide: "collection",
        }}
        filters={
          <>
            {groups.length > 1 && (
              <>
                <div className="menu-label">GROUP</div>
                <MenuChoices
                  label={`${label} group`}
                  value={group}
                  onChange={(value) => {
                    setGroup(value);
                    setPage(0);
                  }}
                  options={[
                    { value: "", label: "All groups" },
                    ...groups.map((value) => ({ value, label: value })),
                  ]}
                />
              </>
            )}
            <div className="menu-label">SELECTION</div>
            <MenuChoices
              label={`${label} selection`}
              value={mode}
              onChange={(value) => {
                setMode(value);
                setPage(0);
              }}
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
                  clear: () => {
                    setGroup("");
                    setPage(0);
                  },
                },
              ]
            : []),
          ...(mode !== "all"
            ? [
                {
                  label: `Selection: ${mode}`,
                  clear: () => {
                    setMode("all");
                    setPage(0);
                  },
                },
              ]
            : []),
        ]}
        clearFilters={() => {
          setSearch("");
          setGroup("");
          setMode("all");
          setPage(0);
        }}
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
        <Table aria-label={label} controls={false}>
          <tbody>
            {matches.slice(current * 25, (current + 1) * 25).map((entry) => (
              <tr key={entry.id}>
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
        <div className="collection-controls">
          <button
            className="button"
            aria-label={`Previous ${label} page`}
            disabled={!current}
            onClick={() => setPage(current - 1)}
          >
            Previous
          </button>
          <span className="muted">
            {matches.length ? current * 25 + 1 : 0}–
            {Math.min((current + 1) * 25, matches.length)} of {matches.length}
          </span>
          <button
            className="button"
            aria-label={`Next ${label} page`}
            disabled={(current + 1) * 25 >= matches.length}
            onClick={() => setPage(current + 1)}
          >
            Next
          </button>
        </div>
      )}
    </div>
  );
}
