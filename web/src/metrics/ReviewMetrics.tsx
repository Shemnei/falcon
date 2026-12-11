import { useState } from "react";
import Table from "../Table";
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
  developer,
  open,
  trends,
}: {
  report: Reviews;
  trends: Trends;
  developer: string | null;
  open: (id: string) => void;
}) {
  const [measure, set] = useState<string>("Review duration");
  const diff = measure === measures[0][0],
    weighted = measure === "Review time per line";
  const timing = r.timing[weighted ? "Review duration" : measure];
  const link = (v: { id: string; key: string }) => (
    <button className="table-title" onClick={() => open(v.id)}>
      {v.key}
    </button>
  );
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
            {r.rounds} submitted reviews · {r.diffs.length} pull requests
          </p>
        </header>
        {!r.rounds ? (
          <p className="review-empty">
            No submitted reviews match this period and reviewer.
          </p>
        ) : (
          <>
            <div className="metric-grid">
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
                        ? `${r.known_diffs}/${r.diffs.length} PRs with diff data`
                        : perLine
                          ? `Weighted · ${r.timed}/${r.rounds} rounds`
                          : `Median · P90 ${elapsed(d?.p90)} · ${d?.measured ?? 0}/${d?.eligible ?? 0} timed`
                    }
                  />
                );
              })}
            </div>
            <div className="review-evidence">
              <h3>{measure}</h3>
              <p className="muted">
                {diff
                  ? "Latest observed diff, counted once per reviewed PR."
                  : weighted
                    ? "Elapsed seconds divided by changed lines across timed rounds, using the latest observed PR diff."
                    : "Elapsed time includes breaks; missing evidence is shown as —."}
              </p>
              <div>
                <Table aria-label="Review evidence">
                  <thead>
                    <tr>
                      {(diff
                        ? [
                            "Pull request",
                            "Added",
                            "Removed",
                            "Files",
                            "Reviewers",
                            "Rounds",
                          ]
                        : [
                            "Pull request",
                            "Reviewer",
                            "Start",
                            "Submitted",
                            "Elapsed",
                            ...(weighted
                              ? ["Changed lines", "Time per line"]
                              : []),
                          ]
                      ).map((h) => (
                        <th key={h} scope="col">
                          {h}
                        </th>
                      ))}
                    </tr>
                  </thead>
                  <tbody>
                    {diff
                      ? r.diffs.map((d) => (
                          <tr key={d.id}>
                            <td>{link(d)}</td>
                            <td>{d.added ?? "—"}</td>
                            <td>{d.removed ?? "—"}</td>
                            <td>{d.files ?? "—"}</td>
                            <td>{d.reviewers}</td>
                            <td>{d.rounds}</td>
                          </tr>
                        ))
                      : timing?.rows.map((e, i) => (
                          <tr key={i}>
                            <td>{link(e)}</td>
                            <td>{e.reviewer}</td>
                            <td>
                              {e.start
                                ? new Date(e.start).toLocaleString()
                                : "—"}
                            </td>
                            <td>{new Date(e.submitted).toLocaleString()}</td>
                            <td>{elapsed(e.seconds)}</td>
                            {weighted && (
                              <>
                                <td>{e.changed_lines ?? "—"}</td>
                                <td>{rate(e.seconds_per_line)}</td>
                              </>
                            )}
                          </tr>
                        ))}
                  </tbody>
                </Table>
              </div>
            </div>
          </>
        )}
      </section>
      <section className="chart-panel">
        <h2>Pending review requests</h2>
        <PeriodChange trend={trends["Pending review requests"]} />
        <p className="coverage">
          {r.pending.length} open PRs at the last observation in range · median
          wait {elapsed(r.queue_age.median)} · {r.queue_age.measured}/
          {r.queue_age.eligible} known starts
        </p>
        {r.pending.map((p) => (
          <div key={p.id}>
            {link(p)} · {elapsed(p.seconds)}
          </div>
        ))}
      </section>
    </>
  );
}
