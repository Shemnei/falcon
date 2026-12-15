import { useEffect, useRef } from "react";
import ReportTable from "../components/collection/ReportTable";
import { historicalTarget } from "../components/collection/Record";
import { StatusChip } from "../components/domain/StatusChip";
import type { AppState } from "../types";
import ViewTabs from "../components/collection/ViewTabs";
import { SaveViewButton } from "../components/primitives/Buttons";
import {
  Layers,
  Activity,
  Ban,
  MessageSquare,
  X,
  CalendarDays,
} from "lucide-react";
import { request } from "../api";
import { ResourceStatus } from "../components/primitives/ResourceStatus";
import { useResource } from "../useResource";
import { inspectionPatch, itemRoute, patchRoute } from "../navigation";
import Detail from "../work/Detail";
import TrendChart, { Sparkline, seriesColor } from "./TrendChart";
import MetricFilters from "./MetricFilters";
import PullRequests from "./PullRequests";
import {
  breakdowns,
  metricViews,
  metricTab,
  rangeLabel,
  type Timeline,
  type Breakdown,
} from "./report";
import MetricPanel, { PeriodChange } from "./MetricPanel";
import ReviewMetrics from "./ReviewMetrics";
import DeveloperActivity, { DeveloperDetail } from "./DeveloperActivity";
import BreakdownPanel from "./BreakdownPanel";
const fields = ["start", "end", "source", "scope", "status", "kind", "text"];
const date = (value: string) => new Date(value).toLocaleString();

export default function Metrics({
  data,
  developer,
  changeDeveloper,
  params,
  navigate,
  favorite,
  saveView,
}: {
  data: AppState;
  developer: string | null;
  changeDeveloper: (name: string | null) => void;
  params: URLSearchParams;
  navigate: (path: string) => void;
  saveView: () => void;
  favorite: (id: string) => void;
}) {
  const breakdown = breakdowns.find((name) => name === params.get("tab"));
  const view = breakdown
    ? "Breakdowns"
    : (metricViews.find((name) => metricTab(name) === params.get("tab")) ??
      "Overview");
  const tab = breakdown ?? metricTab(view);
  const dimension = tab === "Overview" ? "Summary" : tab;
  const prHistory = tab === "Reviews" || tab === "Pull requests";
  const contributor =
    prHistory && !developer ? params.get("contributor") : null;
  const label = prHistory ? "" : params.get("label") || "";
  const filterParams = new URLSearchParams();
  if (developer) filterParams.set("developer", developer);
  if (contributor) filterParams.set("contributor", contributor);
  for (const key of fields) {
    const value = params.get(key);
    if (value) filterParams.set(key, value);
  }
  filterParams.set("dimension", dimension);
  if (label) filterParams.set("label", label);
  for (const [key, value] of params)
    if (
      ["item", "measure", "prMeasure"].includes(key) ||
      /^(drill|pulls|timing|diffs|pending)\.(sort|desc|page)$/.test(key)
    )
      filterParams.set(key, value);
  const query = filterParams.toString();
  const resource = useResource(
    query,
    `${data.data.epoch}:${data.data.revision}`,
    (signal) => request<Timeline>(`metrics?${query}`, undefined, "GET", signal),
    params.has("text") ? 150 : 0,
  );
  const { data: report, loading } = resource;
  const drilldown = useRef<HTMLElement>(null);
  const revealEvidence = () => {
    drilldown.current?.focus({ preventScroll: true });
    drilldown.current?.scrollIntoView({ block: "start" });
  };
  const change = (patch: Record<string, string>, reset = false) => {
    if (label && patch.label === label && !params.has("item")) revealEvidence();
    const clear: Record<string, string> = {};
    if (reset || "label" in patch) clear["drill.page"] = "";
    if (reset)
      for (const key of params.keys())
        if (key.endsWith(".page")) clear[key] = "";
    patchRoute(
      {
        ...clear,
        ...inspectionPatch("", { label: reset ? "" : label, full: "" }),
        ...patch,
      },
      "text" in patch,
    );
  };
  const selectGroup = (tab: Breakdown, label = "") =>
    change({ tab, label }, true);
  const openItem = (id: string, full = params.get("full") === "1") =>
    navigate(itemRoute({ context: "history", id, params, full }));
  const baseline =
    report?.baseline ??
    ((report?.points.length ?? 0) > 1 ? report!.points[0] : null);
  const groups = report?.dimensions[dimension]?.groups ?? [];
  const unmapped =
    tab === "Developer" && report?.pull_requests?.activity[label]?.unmapped;
  const labels = groups.map((g) => g.label);
  const full = params.get("full") === "1";
  const item = params.get("item");
  useEffect(() => {
    if (label && report && !full) {
      if (item) drilldown.current?.scrollIntoView({ block: "start" });
      else revealEvidence();
    }
  }, [label, !!report, tab, full]);
  const detail = item && report && (
    <Detail
      id={item}
      data={data}
      history={report.detail}
      context={
        prHistory
          ? `Latest retained PR record through the selected range. Observed: ${report.detail_observed_at ? date(report.detail_observed_at) : "Unavailable"}`
          : `Historical observation: ${report.observed_at ? date(report.observed_at) : "Unknown"}`
      }
      backLabel="Back to metrics"
      fullPage={full}
      close={() => change({ item: "", full: "" })}
      select={openItem}
      favorite={favorite}
      openFull={(id) => openItem(id, true)}
      openRepo={(name) =>
        navigate(`/repos/${encodeURIComponent(name)}?tab=Overview`)
      }
    />
  );
  if (full && detail) return detail;
  return (
    <section className="metrics-page analytics-page">
      <div className="page-heading">
        <div>
          <h1>Metrics</h1>
          <p>Workload, pull requests and reviews across recorded refreshes.</p>
        </div>
        <SaveViewButton save={saveView} />
      </div>
      <ViewTabs
        label="Metrics views"
        options={metricViews}
        view={view}
        change={(name) => {
          if (name !== view)
            change({ tab: metricTab(name), contributor: "" }, true);
        }}
      />
      <MetricFilters
        data={data}
        params={params}
        start={params.get("start") || report?.start || ""}
        end={params.get("end") || report?.end || ""}
        loading={loading}
        developer={{
          value: contributor ?? developer,
          names: data.settings.config.users.map((u) => u.name),
          change: changeDeveloper,
        }}
        change={(patch) => change(patch, true)}
        reset={() =>
          change(Object.fromEntries(fields.map((k) => [k, ""])), true)
        }
      />
      <div className="analytics-content" key={view}>
        <ResourceStatus resource={resource} label="observations" />
        {report && (
          <>
            <div className="metric-context">
              <span>
                <CalendarDays size={14} />
                <strong>
                  {rangeLabel(report.start, report.end, true)} UTC
                </strong>
                <span className="observed-days">
                  {report.points.length} observed{" "}
                  {report.points.length === 1 ? "day" : "days"}
                </span>
              </span>
              <span>
                Prior period:{" "}
                {rangeLabel(report.previous_start, report.previous_end, true)}{" "}
                UTC
              </span>
              <details>
                <summary>How to read these metrics</summary>
                <p>
                  {prHistory
                    ? "Counts use retained GitHub records. Durations show elapsed seconds, minutes, hours or days. P90 is the 90th percentile of measured durations. A dash means unavailable."
                    : "Counts describe cached items, not throughput. Each day or ISO week uses its last refresh. Trends compare the last observations of equal UTC windows. The comparison column uses the baseline shown below."}{" "}
                  Current scopes and identity mappings apply to history. Gaps do
                  not mean zero activity.
                </p>
                {Object.entries(report.definitions).map(([name, text]) => (
                  <p key={name}>
                    <strong>{name}:</strong> {text}
                  </p>
                ))}
              </details>
            </div>
            {report.pull_requests && (
              <p className="coverage">
                {!report.observed_at &&
                  "No observations in this window. Missing data does not establish zero activity. "}
                {report.pull_requests.through
                  ? `Latest retained snapshot: ${date(report.pull_requests.through)}.`
                  : "No retained PR snapshot available."}
              </p>
            )}
            {tab === "Pull requests" ? (
              <PullRequests
                definitions={report.definitions}
                report={report.pull_requests!}
                open={openItem}
                trends={report.trends!}
              />
            ) : tab === "Reviews" ? (
              <ReviewMetrics
                definitions={report.definitions}
                report={report.pull_requests!.reviews!}
                observed={!!report.observed_at}
                trends={report.trends!}
                open={openItem}
                developer={contributor ?? developer}
              />
            ) : (
              <>
                {breakdown && (
                  <ViewTabs
                    label="Breakdown"
                    options={breakdowns}
                    view={breakdown}
                    change={selectGroup}
                  />
                )}
                {tab === "Developer" && (
                  <DeveloperActivity
                    report={report.pull_requests!}
                    select={(label) => change({ label })}
                  />
                )}
                {!report.observed_at ? (
                  <section className="chart-panel chart-empty">
                    <h2>No observations in the selected range.</h2>
                    <p>
                      Choose dates with recorded refreshes to see workload and
                      comparisons.
                    </p>
                  </section>
                ) : (
                  <>
                    {tab === "Overview" && (
                      <div className="metric-grid">
                        {groups.map((metric, i) => {
                          const color = seriesColor(dimension, metric.label, i);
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
                              color={color}
                              sparkline={
                                <Sparkline
                                  report={report}
                                  label={metric.label}
                                  color={color}
                                />
                              }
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
                    <div
                      className={tab === "Developer" ? "" : "snapshot-charts"}
                    >
                      <TrendChart
                        key={JSON.stringify([dimension, labels])}
                        report={report}
                        dimension={dimension}
                        labels={labels}
                      />
                      {tab !== "Developer" && (
                        <BreakdownPanel
                          report={report}
                          dimension={breakdown ?? "Status"}
                          preview={!breakdown}
                          select={selectGroup}
                        />
                      )}
                    </div>
                    {tab === "Overview" && (
                      <div className="snapshot-mix">
                        {breakdowns
                          .filter((d) => d !== "Status")
                          .map((d) => (
                            <BreakdownPanel
                              key={d}
                              report={report}
                              dimension={d}
                              preview
                              select={selectGroup}
                            />
                          ))}
                      </div>
                    )}
                    <section className="chart-panel">
                      <h2>Observation comparison</h2>
                      {report.observed_at && (
                        <p className="coverage">
                          Latest observation: {date(report.observed_at)}.{" "}
                          {baseline
                            ? `Compared with ${date(baseline.at)}.`
                            : "No comparison observation available."}
                        </p>
                      )}
                      <ReportTable
                        name="comparison"
                        label="Observation comparison"
                        rows={groups}
                        columns={[
                          {
                            id: "name",
                            label: dimension,
                            value: (r) => r.label,
                            cell: (r) => (
                              <button
                                className="table-title"
                                onClick={() => change({ label: r.label })}
                              >
                                {r.label}
                              </button>
                            ),
                          },
                          {
                            id: "previous",
                            label: "Comparison",
                            value: (r) => r.previous,
                            cell: (r) => r.previous ?? "—",
                          },
                          {
                            id: "current",
                            label: "Latest",
                            value: (r) => r.current,
                            cell: (r) => r.current ?? "—",
                          },
                          {
                            id: "delta",
                            label: "Change",
                            value: (r) => r.delta,
                            cell: (r) =>
                              r.delta === null
                                ? "—"
                                : `${r.delta > 0 ? "+" : ""}${r.delta}`,
                          },
                          {
                            id: "trend",
                            label: "Previous period trend",
                            value: (r) => r.trend?.delta ?? null,
                            cell: (r) => <PeriodChange trend={r.trend} />,
                          },
                          {
                            id: "share",
                            label:
                              tab === "CI"
                                ? "Share of CI items"
                                : "Current share",
                            value: (r) => r.share,
                            cell: (r) => (
                              <>
                                <div className="comparison-bar">
                                  <span style={{ width: `${r.share ?? 0}%` }} />
                                </div>
                                {r.share !== null
                                  ? `${Math.round(r.share)}%`
                                  : "—"}
                              </>
                            ),
                          },
                        ]}
                      />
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
              </>
            )}
            {label && (
              <section
                ref={drilldown}
                tabIndex={-1}
                aria-labelledby="evidence-heading"
                className="metric-drilldown chart-panel"
              >
                <header className="metric-heading">
                  <h2 id="evidence-heading">
                    {dimension}: {label}
                  </h2>
                  <button
                    className="button subtle"
                    aria-label="Close evidence"
                    onClick={() => change({ label: "" })}
                  >
                    <X size={16} />
                  </button>
                </header>
                {!unmapped && (
                  <p className="coverage">
                    {
                      report.definitions[
                        dimension === "Summary" ? label : dimension
                      ]
                    }{" "}
                    {report.observed_at && (
                      <>
                        Observed {date(report.observed_at)} · {report.matching}{" "}
                        of {report.dimensions[dimension].total} eligible items.
                      </>
                    )}
                  </p>
                )}
                {tab === "Developer" && (
                  <DeveloperDetail
                    name={label}
                    report={report.pull_requests!}
                    select={(tab) =>
                      change(
                        {
                          tab,
                          developer: unmapped ? "" : label,
                          contributor: unmapped ? label : "",
                          prGroup: "",
                          prMeasure: "",
                          measure: "",
                        },
                        true,
                      )
                    }
                  />
                )}
                {unmapped ? (
                  <p className="muted">
                    This GitHub account has no developer profile. Its activity
                    is shown separately from workload groups.
                  </p>
                ) : null}
                {!unmapped && report.matching > 0 && (
                  <ReportTable
                    name="drill"
                    label="Observation work"
                    rows={report.items}
                    total={report.matching}
                    record={(item) => historicalTarget(item, openItem)}
                    unit="items"
                    columns={[
                      {
                        id: "work",
                        label: "Work item",
                        value: (item) => item.title,
                        cell: (item) => (
                          <button className="table-title">
                            <small>{item.key}</small>
                            <span title={item.title}>{item.title}</span>
                          </button>
                        ),
                      },
                      {
                        id: "scope",
                        label: "Scope",
                        value: (item) => item.scope,
                        cell: (item) => item.scope,
                      },
                      {
                        id: "status",
                        label: "Status",
                        value: (item) => item.source_status,
                        cell: (item) => (
                          <StatusChip
                            compact
                            domain="workflow"
                            value={item.source_status}
                            stage={item.stage}
                          />
                        ),
                      },
                    ]}
                  />
                )}
                {!unmapped && report.observed_at && !report.matching && (
                  <p>No matching work in this observation.</p>
                )}
              </section>
            )}
          </>
        )}
      </div>
      {detail}
    </section>
  );
}
