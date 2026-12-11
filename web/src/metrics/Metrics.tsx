import { useEffect } from "react";
import Table from "../Table";
import type { AppState, Edge, Item } from "../types";
import { Search, Layers, Activity, Ban, MessageSquare } from "lucide-react";
import { request } from "../api";
import { LoadError, Spinner } from "../ui";
import { useResource } from "../useResource";
import { itemRoute, updateRoute } from "../navigation";
import Detail from "../work/Detail";
import TrendChart, { type Point } from "./TrendChart";
import MetricFilters from "./MetricFilters";
import PullRequests from "./PullRequests";
import type { PrReport, Dimension, Trends } from "./report";
import MetricPanel, { PeriodChange } from "./MetricPanel";
import ReviewMetrics from "./ReviewMetrics";
import DeveloperActivity from "./DeveloperActivity";
import SnapshotHighlights from "./SnapshotHighlights";

interface Metric {
  dimension: string;
  label: string;
  items: string[];
}
interface Timeline {
  previous_start: string;
  previous_end: string;
  trends: Trends;
  dimensions: Record<string, Dimension>;
  pull_requests: PrReport;
  metrics: Metric[];
  points: Point[];
  baseline: Point | null;
  observed_at: string | null;
  start: string;
  end: string;
  items: Item[];
  edges: Edge[];
}
const tabs = [
  "Overview",
  "Pull requests",
  "Reviews",
  "Developer",
  "Source",
  "Scope",
  "Status",
  "CI",
];
const fields = ["start", "end", "source", "scope", "status", "kind", "text"];
const date = (value: string) => new Date(value).toLocaleString();

export default function Metrics({
  data,
  developer,
  params,
  navigate,
  favorite,
}: {
  data: AppState;
  developer: string | null;
  params: URLSearchParams;
  navigate: (path: string) => void;
  favorite: (id: string) => void;
}) {
  const tab = tabs.includes(params.get("tab") || "")
    ? params.get("tab")!
    : "Overview";
  const dimension = tab === "Overview" ? "Summary" : tab;
  const prHistory = tab === "Reviews" || tab === "Pull requests";
  const label = params.get("label") || "";
  const filterParams = new URLSearchParams();
  if (developer) filterParams.set("developer", developer);
  for (const key of fields) {
    const value = params.get(key);
    if (value) filterParams.set(key, value);
  }
  const query = filterParams.toString();
  const {
    data: report,
    loading,
    error,
    retry,
  } = useResource(query, `${data.data.epoch}:${data.data.revision}`, (signal) =>
    request<Timeline>(`metrics?${query}`, undefined, "GET", signal),
  );
  const change = (patch: Record<string, string>, reset = false) => {
    navigate(
      updateRoute("/metrics", params, {
        ...(reset ? { label: "", item: "", full: "" } : {}),
        ...patch,
      }),
    );
  };
  const openItem = (id: string, full = params.get("full") === "1") =>
    navigate(itemRoute({ context: "history", id, params, full }));
  const baseline =
    report?.baseline ??
    ((report?.points.length ?? 0) > 1 ? report!.points[0] : null);
  const groups = report?.dimensions[dimension]?.groups ?? [];
  const metrics =
    report?.metrics.filter((m) => m.dimension === dimension) ?? [];
  const labels = groups.map((g) => g.label);
  const selected = metrics.find((m) => m.label === label);
  const ids = new Set(selected?.items);
  useEffect(() => {
    if (label && !loading)
      document
        .querySelector(".metric-drilldown")
        ?.scrollIntoView({ block: "start" });
  }, [label, loading, tab]);
  const historicalData = report
    ? {
        ...data,
        data: {
          ...data.data,
          snapshot: {
            ...data.data.snapshot,
            items: prHistory
              ? tab === "Reviews"
                ? report.pull_requests.reviews.items
                : report.pull_requests.rows.map((row) => row.item)
              : report.items,
            edges: report.edges,
            synced_at: report.observed_at || "",
          },
        },
      }
    : data;
  if (params.get("full") === "1" && params.get("item") && report && !error)
    return (
      <Detail
        id={params.get("item")!}
        data={historicalData}
        context={
          prHistory
            ? "Latest retained PR record through the selected range."
            : `Historical observation: ${report.observed_at ? date(report.observed_at) : "Unknown"}`
        }
        backLabel="Back to metrics"
        fullPage
        close={() => change({ item: "", full: "" })}
        select={openItem}
        favorite={favorite}
        openFull={(id) => openItem(id, true)}
        openRepo={(name) =>
          navigate(`/repos/${encodeURIComponent(name)}?tab=Overview`)
        }
      />
    );
  return (
    <section className="metrics-page analytics-page">
      <div className="page-heading">
        <div>
          <div className="eyebrow">DEVELOPMENT & SOURCE HEALTH</div>
          <h1>Metrics</h1>
          <p>Trends and comparisons across recorded source refreshes.</p>
        </div>
      </div>
      <div className="work-toolbar">
        <div className="view-tabs" role="tablist" aria-label="Metric dimension">
          {tabs.map((name) => (
            <button
              key={name}
              role="tab"
              aria-selected={tab === name}
              onClick={() => change({ tab: name }, true)}
            >
              {name}
            </button>
          ))}
        </div>
        <label className="inline-search">
          <Search size={14} />
          <input
            aria-label="Search metrics work"
            value={params.get("text") || ""}
            onChange={(e) => change({ text: e.target.value }, true)}
            placeholder="Filter work…"
          />
        </label>
      </div>
      <MetricFilters
        data={data}
        params={params}
        start={params.get("start") || report?.start || ""}
        end={params.get("end") || report?.end || ""}
        loading={loading}
        observations={report?.points.length || 0}
        change={(patch) => change(patch, true)}
        reset={() => navigate(`/metrics?tab=${tab}`)}
      />
      <div className="analytics-content" key={tab}>
        {error ? (
          <LoadError error={error} retry={retry} />
        ) : loading && !report ? (
          <div className="loading-state">
            <Spinner /> Loading observations…
          </div>
        ) : (
          report && (
            <>
              <p className="coverage">
                Card trends compare with the prior period:{" "}
                {report.previous_start} – {report.previous_end} (UTC).
              </p>
              {tab === "Pull requests" ? (
                <PullRequests
                  report={report.pull_requests}
                  open={openItem}
                  trends={report.trends}
                />
              ) : tab === "Reviews" ? (
                <ReviewMetrics
                  report={report.pull_requests.reviews}
                  trends={report.trends}
                  open={openItem}
                  developer={developer}
                />
              ) : (
                <>
                  <p className="coverage">
                    {report.observed_at
                      ? `Latest observation: ${date(report.observed_at)}.`
                      : "No observations in the selected range."}{" "}
                    {baseline
                      ? `Compared with ${date(baseline.at)}.`
                      : "No comparison observation available."}{" "}
                    Counts describe cached work, not throughput. Daily points
                    use the last recorded refresh; gaps are not zero activity.
                    Current scope configuration and identity mappings apply to
                    history.
                  </p>
                  {tab === "Overview" && (
                    <div className="metric-grid">
                      {groups.map((metric) => {
                        return (
                          <MetricPanel
                            icon={
                              metric.label === "Blocked work"
                                ? Ban
                                : metric.label === "Review backlog"
                                  ? MessageSquare
                                  : metric.label === "Active work"
                                    ? Activity
                                    : Layers
                            }
                            selected={label === metric.label}
                            key={metric.label}
                            onClick={() => change({ label: metric.label })}
                            label={metric.label}
                            value={metric.current ?? "—"}
                            trend={metric.trend}
                            lowerBetter={metric.label === "Blocked work"}
                          />
                        );
                      })}
                    </div>
                  )}
                  <SnapshotHighlights
                    dimension={dimension}
                    model={report.dimensions[dimension]}
                    all={report.dimensions.Summary.total}
                    observed={!!report.observed_at}
                    selected={label}
                    select={(tab, label) => change({ tab, label }, true)}
                  />
                  {tab === "Developer" && report.pull_requests && (
                    <DeveloperActivity report={report.pull_requests} />
                  )}
                  <section className="chart-panel">
                    <h2>
                      {tab === "Overview" ? "Work trends" : `${tab} trends`}
                    </h2>
                    <TrendChart
                      points={report.points}
                      dimension={dimension}
                      labels={labels.slice(0, 8)}
                    />
                    {labels.length > 8 && (
                      <p className="muted small">
                        Chart shows the top 8 current groups. All groups appear
                        below.
                      </p>
                    )}
                  </section>
                  <section className="chart-panel">
                    <h2>Observation comparison</h2>
                    <div>
                      <Table aria-label="Observation comparison">
                        <thead>
                          <tr>
                            <th>{dimension}</th>
                            <th>Comparison</th>
                            <th>Latest</th>
                            <th>Change</th>
                            <th>Previous period trend</th>
                            <th>
                              {tab === "CI"
                                ? "Share of CI items"
                                : "Current share"}
                            </th>
                          </tr>
                        </thead>
                        <tbody>
                          {groups.map(
                            ({
                              label: name,
                              current,
                              previous,
                              delta,
                              trend,
                              share,
                            }) => {
                              return (
                                <tr key={name}>
                                  <td>
                                    <button
                                      className="table-title"
                                      onClick={() => change({ label: name })}
                                    >
                                      {name}
                                    </button>
                                  </td>
                                  <td>{previous ?? "—"}</td>
                                  <td>{current ?? "—"}</td>
                                  <td>
                                    {delta === null
                                      ? "—"
                                      : `${delta > 0 ? "+" : ""}${delta}`}
                                  </td>
                                  <td>
                                    <PeriodChange trend={trend} />
                                  </td>
                                  <td>
                                    <div className="comparison-bar">
                                      <span
                                        style={{
                                          width: `${share ?? 0}%`,
                                        }}
                                      />
                                    </div>
                                    {share !== null
                                      ? `${Math.round(share)}%`
                                      : "—"}
                                  </td>
                                </tr>
                              );
                            },
                          )}
                        </tbody>
                      </Table>
                    </div>
                    {!labels.length && (
                      <p className="muted">No work matches these filters.</p>
                    )}
                    {tab === "Developer" && (
                      <p className="muted small">
                        An item can involve multiple developers, so groups may
                        overlap.
                      </p>
                    )}
                  </section>
                </>
              )}
              {label && (
                <section className="metric-drilldown">
                  <h2>
                    {dimension}: {label}
                  </h2>
                  <p className="muted">
                    {ids.size} items in the latest selected observation
                  </p>
                  <div className="repo-work-list">
                    {report.items
                      .filter((item) => ids.has(item.id))
                      .map((item) => (
                        <button
                          className="relationship"
                          key={item.id}
                          onClick={() => openItem(item.id)}
                        >
                          {item.key} · {item.title}
                          <small> · {item.source_status}</small>
                        </button>
                      ))}
                  </div>
                  {!ids.size && <p>No matching work in this observation.</p>}
                </section>
              )}
            </>
          )
        )}
      </div>
      {params.get("item") && report && !error && (
        <Detail
          id={params.get("item")!}
          data={historicalData}
          context={
            prHistory
              ? "Latest retained PR record through the selected range."
              : `Historical observation: ${report.observed_at ? date(report.observed_at) : "Unknown"}`
          }
          close={() => change({ item: "", full: "" })}
          select={openItem}
          favorite={favorite}
          openFull={(id) => openItem(id, true)}
          openRepo={(name) =>
            navigate(`/repos/${encodeURIComponent(name)}?tab=Overview`)
          }
        />
      )}
    </section>
  );
}
