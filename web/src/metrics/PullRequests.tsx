import { ObjectLink, repoHref, developerHref } from "../objectLinks";
import { useState } from "react";
import Table from "../Table";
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
  value === undefined ? "—" : `${value.toFixed(1)}h`;
export default function PullRequests({
  report,
  open,
  trends,
}: {
  report: PrReport;
  trends: Trends;
  open: (id: string) => void;
}) {
  const [group, setGroup] = useState("Pull request");
  const [linesOnly, setLinesOnly] = useState(false);
  return (
    <>
      <p className="coverage">
        Opened/closed/merged use source timestamps within the date range, across
        retained PRs (GitHub’s latest-200 fetch window). Lines are the latest
        observed diff, not committed productivity. Durations estimate time
        between refreshes, clipped to the range; missing observations and
        transitions between refreshes limit accuracy. “—” means unavailable.
        Developer totals attribute work to the PR author.
      </p>
      <div className="metric-grid">
        <MetricPanel
          icon={Timer}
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
            selected={label.startsWith("Lines") ? linesOnly : undefined}
            key={label}
            label={label}
            value={coverage ? value : "—"}
            note={`${coverage}/${report.total.prs} PRs with source data`}
            trend={trends[label] ?? null}
            onClick={
              label.startsWith("Lines")
                ? () => {
                    setGroup("Pull request");
                    setLinesOnly(true);
                  }
                : undefined
            }
          />
        ))}
      </div>
      {Object.keys(report.merge_time_by_size).length > 0 && (
        <section className="chart-panel">
          <h2>Time to merge by diff size</h2>
          <div>
            <Table aria-label="Time to merge by diff size">
              <thead>
                <tr>
                  <th>Changed lines</th>
                  <th>Median</th>
                  <th>P90</th>
                  <th>Measured / merged</th>
                </tr>
              </thead>
              <tbody>
                {["Under 100", "100–499", "500 or more", "Unknown"].map((b) => {
                  const d = report.merge_time_by_size[b];
                  return (
                    d && (
                      <tr key={b}>
                        <td>{b}</td>
                        <td>{elapsed(d.median)}</td>
                        <td>{elapsed(d.p90)}</td>
                        <td>
                          {d.measured}/{d.eligible}
                        </td>
                      </tr>
                    )
                  );
                })}
              </tbody>
            </Table>
          </div>
        </section>
      )}
      <section className="chart-panel">
        <div
          className="view-tabs"
          role="tablist"
          aria-label="PR metric grouping"
        >
          {["Pull request", "Developer", "Repository"].map((name) => (
            <button
              role="tab"
              aria-selected={group === name}
              key={name}
              onClick={() => {
                setGroup(name);
                setLinesOnly(false);
              }}
            >
              {name}
            </button>
          ))}
        </div>
        {linesOnly && (
          <p className="coverage">
            PRs with recorded diff sizes ·{" "}
            <button className="table-title" onClick={() => setLinesOnly(false)}>
              Show all
            </button>
          </p>
        )}
        <div>
          <Table aria-label="Pull request metrics">
            <thead>
              <tr>
                <th>{group}</th>
                <th>Opened</th>
                <th>Closed</th>
                <th>Merged</th>
                <th>Added</th>
                <th>Removed</th>
                <th>Draft time</th>
                <th>In review</th>
                <th>Ready to merge</th>
              </tr>
            </thead>
            <tbody>
              {group === "Pull request"
                ? report.rows
                    .filter(
                      (row) =>
                        !linesOnly ||
                        (row.additions != null && row.deletions != null),
                    )
                    .map((row) => (
                      <tr key={row.item.id}>
                        <td>
                          <button
                            className="table-title"
                            onClick={() => open(row.item.id)}
                          >
                            {row.item.key} · {row.item.title}
                          </button>
                          <small>{row.author}</small>
                        </td>
                        {[row.opened, row.closed, row.merged].map((v, i) => (
                          <td key={i}>{v === null ? "—" : v ? "1" : "0"}</td>
                        ))}
                        <td>{row.additions ?? "—"}</td>
                        <td>{row.deletions ?? "—"}</td>
                        {["Draft", "In review", "Ready to merge"].map(
                          (state) => (
                            <td key={state}>
                              {hours(row.observed_hours[state])}
                            </td>
                          ),
                        )}
                      </tr>
                    ))
                : Object.entries(
                    group === "Developer"
                      ? report.developers
                      : report.repositories,
                  ).map(([name, total]) => (
                    <tr key={name}>
                      <td>
                        {group === "Repository" ? (
                          <ObjectLink kind="repo" href={repoHref(name)}>
                            {name}
                          </ObjectLink>
                        ) : (
                          <ObjectLink kind="person" href={developerHref(name)}>
                            {name}
                          </ObjectLink>
                        )}
                        <small> · {total.prs} PRs</small>
                      </td>
                      <td>{total.opened}</td>
                      <td>{total.closed}</td>
                      <td>{total.merged}</td>
                      <td>{total.lines_coverage ? total.additions : "—"}</td>
                      <td>{total.lines_coverage ? total.deletions : "—"}</td>
                      {["Draft", "In review", "Ready to merge"].map((state) => (
                        <td key={state}>
                          {hours(total.observed_hours[state])}
                        </td>
                      ))}
                    </tr>
                  ))}
            </tbody>
          </Table>
        </div>
        {!report.rows.length && (
          <p className="muted">
            No retained pull requests match these filters.
          </p>
        )}
      </section>
    </>
  );
}
