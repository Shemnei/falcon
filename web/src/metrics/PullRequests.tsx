import { ObjectLink, repoHref, developerHref } from "../objectLinks";
import { useLayoutEffect, useRef } from "react";
import ViewTabs from "../components/collection/ViewTabs";
import { currentParams, inspectionPatch, patchRoute } from "../navigation";
import DurationBars from "./DurationBars";
import { historicalTarget } from "../components/collection/Record";
import ReportTable from "../components/collection/ReportTable";
import { elapsed, type PrReport, type Trends } from "./report";
import MetricPanel from "./MetricPanel";
import {
  Timer,
  GitPullRequest,
  GitPullRequestClosed,
  GitMerge,
  Diff,
} from "lucide-react";

const hours = (value: number | undefined) =>
  value === undefined
    ? "—"
    : `${value.toLocaleString(undefined, { minimumFractionDigits: 1, maximumFractionDigits: 1 })}h`;
const states = ["Draft", "In review", "Ready to merge"];
const groupings = ["Pull request", "Developer", "Repository"];
export default function PullRequests({
  report,
  open,
  trends,
  definitions,
}: {
  report: PrReport;
  definitions: Record<string, string>;
  trends: Trends;
  open: (id: string) => void;
}) {
  const params = currentParams();
  const group =
    groupings.find((g) => g === params.get("prGroup")) ?? groupings[0];
  const measure = group === "Pull request" ? params.get("prMeasure") || "" : "";
  const evidence = useRef<HTMLElement>(null);
  const setGroup = (prGroup: string, prMeasure = "") =>
    patchRoute(inspectionPatch("", { prGroup, prMeasure, "pulls.page": "" }));
  const reveal = () => {
    evidence.current?.focus({ preventScroll: true });
    evidence.current?.scrollIntoView({ block: "start" });
  };
  useLayoutEffect(() => {
    if (measure && !currentParams().has("item")) reveal();
  }, [measure]);
  const select = (name: string) => {
    if (name === measure) reveal();
    setGroup("Pull request", name);
  };
  const observed = report.total.observed_hours;
  const band = report.merge_time_by_size[measure];
  const maxHours = Math.max(1, ...Object.values(observed));
  const records =
    group === "Pull request"
      ? report.rows!.map((r) => ({
          name: r.item.key,
          item: r.item,
          description: r.author || "Unknown author",
          opened: r.opened === null ? null : Number(r.opened),
          closed: r.closed === null ? null : Number(r.closed),
          merged: r.merged === null ? null : Number(r.merged),
          duration: r.merge_seconds,
          added: r.additions,
          removed: r.deletions,
          time: r.observed_hours,
        }))
      : Object.entries(
          group === "Developer" ? report.developers : report.repositories,
        ).map(([name, r]) => ({
          name,
          item: null,
          description: ` · ${r.prs} PRs`,
          opened: r.opened_coverage ? r.opened : null,
          closed: r.closed_coverage ? r.closed : null,
          merged: r.merged_coverage ? r.merged : null,
          duration: null,
          added: r.lines_coverage ? r.additions : null,
          removed: r.lines_coverage ? r.deletions : null,
          time: r.observed_hours,
        }));
  type Row = (typeof records)[number];
  return (
    <>
      <div className="metric-grid measure-grid">
        <MetricPanel
          icon={Timer}
          color="var(--violet)"
          selected={measure === "Time to merge"}
          onClick={() => select("Time to merge")}
          label="Time to merge"
          value={elapsed(report.merge_time.median)}
          note={`Median · P90 ${elapsed(report.merge_time.p90)} · ${report.merge_time.measured}/${report.merge_time.eligible} merged PRs`}
          trend={trends["Time to merge"] ?? null}
          lowerBetter
          format={elapsed}
        />
        {(
          [
            ["Opened", report.total.opened, report.total.opened_coverage],
            [
              "Closed (including merged)",
              report.total.closed,
              report.total.closed_coverage,
            ],
            ["Merged", report.total.merged, report.total.merged_coverage],
            [
              "Lines added",
              report.total.lines_coverage ? report.total.additions : "—",
              report.total.lines_coverage,
            ],
            [
              "Lines removed",
              report.total.lines_coverage ? report.total.deletions : "—",
              report.total.lines_coverage,
            ],
          ] as const
        ).map(([label, value, coverage]) => (
          <MetricPanel
            icon={
              label === "Opened"
                ? GitPullRequest
                : label === "Merged"
                  ? GitMerge
                  : label.startsWith("Closed")
                    ? GitPullRequestClosed
                    : Diff
            }
            color={
              label === "Merged"
                ? "var(--violet)"
                : label === "Lines added"
                  ? "var(--green)"
                  : label === "Lines removed"
                    ? "var(--red)"
                    : "var(--blue)"
            }
            selected={measure === label}
            key={label}
            label={label}
            value={coverage ? value : "—"}
            note={`${coverage}/${report.total.prs} PRs with source data`}
            trend={trends[label] ?? null}
            onClick={() => select(label)}
          />
        ))}
      </div>
      <div className="snapshot-charts">
        <section className="chart-panel">
          <DurationBars
            select={select}
            heading="Time to merge by diff size"
            rows={["Under 100", "100–499", "500 or more", "Unknown"].flatMap(
              (size) => {
                const distribution = report.merge_time_by_size[size];
                return distribution ? [{ label: size, distribution }] : [];
              },
            )}
          />
          <p className="chart-note">
            Creation to merge · grouped by changed lines
          </p>
        </section>
        <section className="chart-panel">
          <h2>Observed state hours</h2>
          {states.map((state, i) => (
            <button
              type="button"
              className="state-hours"
              key={state}
              onClick={() => select(state)}
            >
              <span>{state}</span>
              <b>{hours(observed[state])}</b>
              <span className="bar-track">
                <span
                  style={{
                    width: `${(100 * (observed[state] ?? 0)) / maxHours}%`,
                    background: `var(--${["muted", "violet", "green"][i]})`,
                  }}
                />
              </span>
              <small>
                {report.state_counts[state] ?? 0}/{report.total.prs} PRs
              </small>
            </button>
          ))}
          <p className="chart-note">
            Estimated between refreshes. Select a state to inspect contributing
            PRs.
          </p>
        </section>
      </div>
      <section
        ref={evidence}
        tabIndex={-1}
        aria-labelledby="pr-measure"
        className="chart-panel pr-evidence"
      >
        <header className="metric-heading">
          <h2 id="pr-measure">{measure || "Pull request evidence"}</h2>
          <ViewTabs
            label="PR metric grouping"
            options={groupings}
            view={group}
            change={setGroup}
          />
        </header>
        {measure && (
          <p className="coverage">
            {definitions[band ? "Time to merge" : measure]}{" "}
            {band && `${band.measured}/${band.eligible} timed. `}
            {states.includes(measure) &&
              "Intervals end at the next observation, clipped to the selected dates. Closed PRs and failed scopes contribute no hours for that interval. "}
            {report.matching} matching PRs ·{" "}
            <button className="table-title" onClick={() => setGroup(group)}>
              Show all
            </button>
          </p>
        )}
        <ReportTable<Row>
          name="pulls"
          label="Pull request metrics"
          rows={records}
          total={group === "Pull request" ? report.matching : undefined}
          record={
            group === "Pull request"
              ? (r) => historicalTarget(r.item!, open)
              : undefined
          }
          columns={[
            {
              id: "name",
              label: group,
              value: (r) => r.name,
              cell: (r) => (
                <>
                  {r.item ? (
                    <button className="table-title">
                      <span title={r.item.title}>
                        {r.name} · {r.item.title}
                      </span>
                    </button>
                  ) : (
                    <ObjectLink
                      kind={group === "Repository" ? "repo" : "person"}
                      href={
                        group === "Repository"
                          ? repoHref(r.name)
                          : developerHref(r.name, params)
                      }
                    >
                      {r.name}
                    </ObjectLink>
                  )}
                  <small>{r.description}</small>
                </>
              ),
            },
            ...(group === "Pull request"
              ? [
                  {
                    id: "duration",
                    label: "Time to merge",
                    value: (r: Row) => r.duration,
                    cell: (r: Row) => elapsed(r.duration),
                  },
                ]
              : []),
            ...(
              ["opened", "closed", "merged", "added", "removed"] as const
            ).map((id) => ({
              id,
              label: id[0].toUpperCase() + id.slice(1),
              value: (r: Row) => r[id],
              cell: (r: Row) => r[id]?.toLocaleString() ?? "—",
            })),
            ...states.map((id) => ({
              id,
              label: id === "Draft" ? "Draft time" : id,
              value: (r: Row) => r.time[id] ?? null,
              cell: (r: Row) => hours(r.time[id]),
            })),
          ]}
        />
        {!records.length && (
          <p className="muted">
            No retained pull requests match this selection.
          </p>
        )}
        <details className="metric-method">
          <summary>How PRs are measured</summary>Events use source timestamps
          within the range and are attributed to the author. Lines use the
          latest retained diff. Falcon backfills GitHub PRs in resumable
          batches. Counts and diffs may be incomplete while backfill is in
          progress. State hours are estimates clipped to the range; transitions
          between refreshes can be missed. A dash means unavailable.
        </details>
      </section>
    </>
  );
}
