import { Fragment, useEffect, useState } from "react";
import { ChevronRight, Copy, FileText, RotateCw } from "lucide-react";
import CollectionToolbar from "../components/collection/CollectionToolbar";
import Table from "../components/collection/Table";
import { MenuChoices } from "../components/primitives/controls";
import { request } from "../api";
import { currentParams, patchRoute } from "../navigation";
import { Pagination, pageNumber } from "../components/collection/Pagination";

interface Entry {
  timestamp: string;
  level: string;
  target: string;
  fields: { message: string; [key: string]: unknown };
  span?: Record<string, unknown>;
}
type Recent = { path: string | null; entries: Entry[] };
const levels = ["All", "ERROR", "WARN", "INFO", "DEBUG", "TRACE"].map(
  (value) => ({ value, label: value === "All" ? "All levels" : value }),
);
const text = (value: unknown) =>
  typeof value === "string" ? value : JSON.stringify(value);
const clock = new Intl.DateTimeFormat(undefined, {
  hour: "2-digit",
  minute: "2-digit",
  second: "2-digit",
});

export default function Logs() {
  const [data, setData] = useState<Recent>();
  const params = currentParams();
  const level = params.get("level") || "All",
    search = params.get("q") || "";
  const setLevel = (level: string) =>
    patchRoute({ level: level === "All" ? "" : level, page: "" });
  const [expanded, setExpanded] = useState<number | null>(null);
  const [revision, setRevision] = useState(0);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [copyStatus, setCopyStatus] = useState("");
  useEffect(() => {
    const abort = new AbortController();
    setError("");
    setLoading(true);
    request<Recent>("logs", undefined, "GET", abort.signal)
      .then((result) => {
        if (!abort.signal.aborted) {
          setExpanded(null);
          setData(result);
        }
      })
      .catch((e) => {
        if (!abort.signal.aborted) setError(e.message);
      })
      .finally(() => {
        if (!abort.signal.aborted) setLoading(false);
      });
    return () => abort.abort();
  }, [revision]);
  const needle = search.toLowerCase().trim();
  const rows = (data?.entries ?? [])
    .map((entry, index) => ({ entry, index }))
    .filter(
      ({ entry }) =>
        (level === "All" || entry.level === level) &&
        (!needle || JSON.stringify(entry).toLowerCase().includes(needle)),
    );
  const page = Math.min(
    pageNumber(params.get("page")),
    Math.max(0, Math.ceil(rows.length / 50) - 1),
  );
  return (
    <section className="setting-card log-browser" aria-label="Server events">
      <div className="setting-card-title">
        <h3>
          Recent events <span className="badge">{rows.length}</span>
        </h3>
        <button
          className="button"
          disabled={loading}
          onClick={() => setRevision((n) => n + 1)}
        >
          <RotateCw size={14} /> Reload logs
        </button>
      </div>
      <CollectionToolbar
        label="Logs"
        displayLabel="Log display"
        loading={loading}
        search={{
          value: search,
          change: (q) => patchRoute({ q, page: "" }, true),
          label: "Search logs",
          placeholder: "Search message, run ID, or source…",
          suggestions: [],
          guide: "collection",
          hint: "Search recent events and their fields",
        }}
        filters={
          <>
            <div className="menu-label">Severity</div>
            <MenuChoices
              label="Severity"
              value={level}
              options={levels}
              onChange={setLevel}
            />
          </>
        }
        activeFilters={
          level === "All"
            ? []
            : [{ label: level, clear: () => setLevel("All") }]
        }
        clearFilters={() => patchRoute({ q: "", level: "", page: "" })}
      />
      {error && (
        <p role="alert" className="error">
          {error}
        </p>
      )}
      <Table aria-label="Recent server events" className="log-table">
        <thead>
          <tr>
            <th className="log-time">Time</th>
            <th className="log-level">Level</th>
            <th>Event</th>
            <th className="log-run">Run</th>
          </tr>
        </thead>
        <tbody>
          {rows.slice(page * 50, page * 50 + 50).map(
            ({
              entry: {
                timestamp,
                level,
                target,
                span,
                fields: { message, ...fields },
              },
              index,
            }) => {
              const open = expanded === index;
              const details = { timestamp, source: target, ...span, ...fields };
              return (
                <Fragment key={index}>
                  <tr>
                    <td className="log-time">
                      <time
                        dateTime={timestamp}
                        title={new Date(timestamp).toLocaleString()}
                      >
                        {clock.format(new Date(timestamp))}
                      </time>
                    </td>
                    <td>
                      <span className="log-severity" data-level={level}>
                        {level}
                      </span>
                    </td>
                    <td>
                      <button
                        className="log-event"
                        aria-expanded={open}
                        onClick={() => setExpanded(open ? null : index)}
                      >
                        <ChevronRight size={14} />
                        <span>{message}</span>
                      </button>
                      {typeof fields.jobs === "number" && (
                        <span className="log-summary">
                          {fields.jobs} {fields.jobs === 1 ? "job" : "jobs"}
                        </span>
                      )}
                    </td>
                    <td className="log-run">{String(span?.run_id ?? "—")}</td>
                  </tr>
                  {open && (
                    <tr>
                      <td colSpan={4}>
                        <dl className="log-details">
                          {Object.entries(details).map(([k, v]) => (
                            <Fragment key={k}>
                              <dt>{k}</dt>
                              <dd>{text(v)}</dd>
                            </Fragment>
                          ))}
                        </dl>
                      </td>
                    </tr>
                  )}
                </Fragment>
              );
            },
          )}
          {!rows.length && (
            <tr>
              <td colSpan={4} className="muted">
                {loading
                  ? "Loading logs…"
                  : error && !data
                    ? "Events unavailable."
                    : data?.entries.length
                      ? "No matching recent events."
                      : "No events recorded yet."}
              </td>
            </tr>
          )}
        </tbody>
      </Table>
      {rows.length > 50 && (
        <Pagination
          page={page}
          total={rows.length}
          label="logs"
          unit="events"
          change={(p) => patchRoute({ page: String(p) })}
        />
      )}
      {data?.path && (
        <footer className="log-file">
          <FileText size={14} />
          <code title={data.path}>{data.path.split(/[/\\]/).pop()}</code>
          <button
            className="button subtle"
            onClick={async () => {
              try {
                await navigator.clipboard.writeText(data.path!);
                setCopyStatus("Copied");
              } catch {
                setCopyStatus(data.path!);
              }
            }}
          >
            <Copy size={13} /> Copy path
          </button>
          <span role="status">{copyStatus}</span>
        </footer>
      )}
    </section>
  );
}
