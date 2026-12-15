import { currentParams, inspectionPatch, patchRoute } from "../navigation";
import { useLayoutEffect, useRef } from "react";
import DurationBars from "./DurationBars";
import ReportTable from "../components/collection/ReportTable";
import { historicalTarget } from "../components/collection/Record";
import {
  Activity,
  FileDiff,
  MessageSquare,
  Timer,
  Clock3,
  CheckCircle2,
  Gauge,
} from "lucide-react";
import { elapsed, rate, type Reviews, type Trends } from "./report";
import MetricPanel, { PeriodChange } from "./MetricPanel";
const measures = [
  ["Lines in reviewed PRs", FileDiff],
  ["Time to first review", MessageSquare],
  ["Request to response", Clock3],
  ["Review duration", Timer],
  ["Time to approval", CheckCircle2],
  ["Review time per line", Gauge],
] as const;
export default function ReviewMetrics({
  report: r,
  observed,
  developer,
  open,
  trends,
  definitions,
}: {
  report: Reviews;
  definitions: Record<string, string>;
  observed: boolean;
  trends: Trends;
  developer: string | null;
  open: (id: string) => void;
}) {
  const measure =
    measures.find(([name]) => name === currentParams().get("measure"))?.[0] ??
    "Review duration";
  const evidence = useRef<HTMLDivElement>(null);
  const reveal = () => {
    evidence.current?.focus({ preventScroll: true });
    evidence.current?.scrollIntoView({ block: "start" });
  };
  useLayoutEffect(() => {
    const params = currentParams();
    if (params.has("measure") && !params.has("item")) reveal();
  }, [measure]);
  const set = (measure: string) => {
    if (measure === currentParams().get("measure")) reveal();
    patchRoute(
      inspectionPatch("", { measure, "timing.page": "", "diffs.page": "" }),
    );
  };
  const diff = measure === measures[0][0],
    weighted = measure === "Review time per line";
  const timing = r.timing[weighted ? "Review duration" : measure];
  const maxWait = r.max_wait;
  const link = (v: { key: string }) => (
    <button className="table-title">{v.key}</button>
  );
  const target = (v: { id: string; key: string }) => historicalTarget(v, open);
  type Round = NonNullable<Reviews["timing"][string]["rows"]>[number];
  return (
    <>
      <section className="chart-panel review-activity">
        <header className="review-heading">
          <div>
            <div className="eyebrow">
              <Activity size={14} />
              {developer || "All developers"}
            </div>
            <h2>Review activity</h2>
          </div>
          <p>
            {r.rounds} submitted reviews · {r.diff_count} unique pull requests
          </p>
        </header>
        {!r.rounds ? (
          <p className="review-empty">
            {observed
              ? "No submitted reviews match this period and reviewer."
              : "No observation in this period to establish review activity."}
          </p>
        ) : (
          <>
            <div className="metric-grid measure-grid">
              {measures.map(([m, Icon]) => {
                const d = r.timing[m]?.distribution;
                const lines = m === measures[0][0],
                  perLine = m === "Review time per line";
                return (
                  <MetricPanel
                    key={m}
                    selected={measure === m}
                    onClick={() => set(m)}
                    icon={Icon}
                    color={
                      lines
                        ? "var(--aqua)"
                        : perLine
                          ? "var(--blue)"
                          : "var(--violet)"
                    }
                    label={m}
                    value={
                      lines
                        ? (r.changed_lines ?? "—")
                        : perLine
                          ? rate(r.weighted)
                          : elapsed(d?.median)
                    }
                    trend={trends[m] ?? null}
                    format={lines ? undefined : perLine ? rate : elapsed}
                    lowerBetter={!lines && !perLine}
                    note={
                      lines
                        ? `${r.known_diffs}/${r.diff_count} PRs with diff data`
                        : perLine
                          ? `Weighted · ${r.timed}/${r.rounds} rounds`
                          : `Median · P90 ${elapsed(d?.p90)} · ${d?.measured ?? 0}/${d?.eligible ?? 0} timed`
                    }
                  />
                );
              })}
            </div>
            <DurationBars
              heading="Review timing"
              rows={measures.flatMap(([label]) =>
                r.timing[label]
                  ? [{ label, distribution: r.timing[label].distribution }]
                  : [],
              )}
            />
            <details className="metric-method">
              <summary>How review time is measured</summary>Each non-author
              submission in the UTC window counts as a round for its reviewer.
              Pending reviews and submissions missing an author, reviewer or
              timestamp are excluded. Each clock ends at submission and includes
              breaks. Missing start times are excluded from the median and P90.
            </details>
            <div
              className="review-evidence"
              tabIndex={-1}
              ref={evidence}
              aria-labelledby="review-measure"
            >
              <h3 id="review-measure">{measure}</h3>
              <p className="muted">
                {definitions[measure]}{" "}
                {diff
                  ? `${r.known_diffs}/${r.diff_count} unique PRs measured.`
                  : weighted
                    ? `${r.timed}/${r.rounds} rounds measured.`
                    : `${timing?.distribution.measured ?? 0}/${timing?.distribution.eligible ?? 0} eligible rounds timed.`}{" "}
                A dash indicates missing evidence.
              </p>
              {!diff && !timing?.rows?.length ? (
                <p className="review-empty">
                  No eligible submissions for this measure.
                </p>
              ) : diff ? (
                <ReportTable
                  name="diffs"
                  label="Review evidence"
                  rows={r.diffs}
                  total={r.diff_count}
                  record={target}
                  columns={[
                    {
                      id: "pr",
                      label: "Pull request",
                      value: (d) => d.key,
                      cell: link,
                    },
                    ...(
                      [
                        "added",
                        "removed",
                        "files",
                        "reviewers",
                        "rounds",
                      ] as const
                    ).map((id) => ({
                      id,
                      label: id[0].toUpperCase() + id.slice(1),
                      value: (d: Reviews["diffs"][number]) => d[id],
                      cell: (d: Reviews["diffs"][number]) => d[id] ?? "—",
                    })),
                  ]}
                />
              ) : (
                <ReportTable<Round>
                  name="timing"
                  label="Review evidence"
                  rows={timing?.rows ?? []}
                  total={timing?.distribution.eligible}
                  record={(e) => ({
                    ...target(e),
                    id: JSON.stringify([e.id, e.reviewer, e.submitted]),
                  })}
                  columns={[
                    {
                      id: "pr",
                      label: "Pull request",
                      value: (e) => e.key,
                      cell: link,
                    },
                    {
                      id: "reviewer",
                      label: "Reviewer",
                      value: (e) => e.reviewer,
                      cell: (e) => e.reviewer,
                    },
                    {
                      id: "start",
                      label: "Start",
                      value: (e) => e.start,
                      cell: (e) =>
                        e.start ? new Date(e.start).toLocaleString() : "—",
                    },
                    {
                      id: "end",
                      label: "Submitted",
                      value: (e) => e.submitted,
                      cell: (e) => new Date(e.submitted).toLocaleString(),
                    },
                    {
                      id: "elapsed",
                      label: "Elapsed",
                      value: (e) => e.seconds,
                      cell: (e) => elapsed(e.seconds),
                    },
                    ...(weighted
                      ? [
                          {
                            id: "size",
                            label: "Changed lines",
                            value: (e: Round) => e.changed_lines,
                            cell: (e: Round) => e.changed_lines ?? "—",
                          },
                          {
                            id: "rate",
                            label: "Time per line",
                            value: (e: Round) => e.seconds_per_line,
                            cell: (e: Round) => rate(e.seconds_per_line),
                          },
                        ]
                      : []),
                  ]}
                />
              )}
            </div>
          </>
        )}
      </section>
      <section className="chart-panel">
        <header className="metric-heading">
          <h2>Pending review requests</h2>
          <PeriodChange trend={trends["Pending review requests"]} lowerBetter />
        </header>
        {!observed ? (
          <p className="coverage">
            No observation in this range to establish the pending queue.
          </p>
        ) : (
          <p className="coverage">
            {r.queue_age.eligible} open PRs at the last observation in range ·
            median wait {elapsed(r.queue_age.median)} · P90{" "}
            {elapsed(r.queue_age.p90)} · {r.queue_age.measured}/
            {r.queue_age.eligible} known starts .{" "}
            {definitions["Pending review requests"]}
          </p>
        )}
        {r.pending.length > 0 && (
          <ReportTable
            name="pending"
            label="Pending review requests"
            rows={r.pending}
            total={r.queue_age.eligible}
            record={target}
            columns={[
              {
                id: "pr",
                label: "Pull request",
                value: (p) => p.key,
                cell: link,
              },
              {
                id: "wait",
                label: "Wait",
                value: (p) => p.seconds,
                cell: (p) => (
                  <>
                    {p.seconds !== null && (
                      <span className="comparison-bar wait-bar">
                        <span
                          style={{ width: `${(100 * p.seconds) / maxWait}%` }}
                        />
                      </span>
                    )}
                    {elapsed(p.seconds)}
                  </>
                ),
              },
            ]}
          />
        )}
      </section>
    </>
  );
}
