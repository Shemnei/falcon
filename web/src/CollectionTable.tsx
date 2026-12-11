import { useState, type ReactNode } from "react";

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
}: {
  label: string;
  entries: CollectionEntry[];
  selected: string[];
  change: (ids: string[]) => void;
  open?: (id: string) => void;
  extra?: (id: string) => ReactNode;
  inclusion?: boolean;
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
      <div className="collection-controls">
        <input
          aria-label={`Search ${label}`}
          placeholder={`Search ${label}…`}
          value={search}
          onChange={(e) => {
            setSearch(e.target.value);
            setPage(0);
          }}
        />
        {groups.length > 1 && (
          <select
            aria-label={`${label} group`}
            value={group}
            onChange={(e) => {
              setGroup(e.target.value);
              setPage(0);
            }}
          >
            <option value="">All groups</option>
            {groups.map((g) => (
              <option key={g}>{g}</option>
            ))}
          </select>
        )}
        <select
          aria-label={`${label} selection`}
          value={mode}
          onChange={(e) => {
            setMode(e.target.value);
            setPage(0);
          }}
        >
          <option value="all">All</option>
          <option value="selected">
            {inclusion ? "Included" : "Selected"}
          </option>
          <option value="unselected">
            {inclusion ? "Available" : "Unselected"}
          </option>
          {inclusion && <option value="failed">Failed</option>}
        </select>
      </div>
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
      <div className="table-wrap">
        <table aria-label={label}>
          <tbody>
            {matches.slice(current * 25, (current + 1) * 25).map((entry) => (
              <tr key={entry.id}>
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
        </table>
        {!matches.length && <p className="field-help">No matches.</p>}
      </div>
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
    </div>
  );
}
