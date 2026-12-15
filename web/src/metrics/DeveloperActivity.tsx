import { rate, type PrReport } from "./report";
import ReportTable from "../components/collection/ReportTable";
import { ArrowUpRight, GitPullRequest, MessagesSquare } from "lucide-react";

export function DeveloperDetail({
  name,
  report,
  select,
}: {
  name: string;
  report: PrReport;
  select: (tab: string) => void;
}) {
  const author = Object.hasOwn(report.developers, name)
      ? report.developers[name]
      : undefined,
    reviewer = Object.hasOwn(report.activity, name)
      ? report.activity[name]
      : undefined;
  if (!reviewer)
    return (
      <p className="coverage">No matching PR activity for this developer.</p>
    );
  return (
    <div className="person-evidence">
      <button onClick={() => select("Pull requests")}>
        <GitPullRequest size={16} />{" "}
        <span>
          <b>{author?.prs ?? 0} authored PRs</b>
          <small>
            {author && !author.merged_coverage ? "—" : (author?.merged ?? 0)}{" "}
            merged in range
          </small>
        </span>
        <ArrowUpRight size={16} />
      </button>
      <button onClick={() => select("Reviews")}>
        <MessagesSquare size={16} />
        <span>
          <b>{reviewer.rounds} submitted reviews</b>
          <small>
            {reviewer.reviewed} PRs · {reviewer.timed} timed rounds ·{" "}
            {rate(reviewer.seconds_per_line)}
          </small>
        </span>
        <ArrowUpRight size={16} />
      </button>
    </div>
  );
}
export default function DeveloperActivity({
  report,
  select,
}: {
  report: PrReport;
  select: (name: string) => void;
}) {
  return (
    <section className="chart-panel">
      <h2>Authoring and reviews</h2>
      <p className="coverage">
        Select a developer to inspect their work, authored PRs and submitted
        reviews.
      </p>
      {Object.keys(report.activity).length ? (
        <ReportTable
          name="activity"
          label="Authoring and reviews"
          rows={Object.entries(report.activity).map(([name, p]) => {
            const a = report.developers[name];
            return {
              ...p,
              name,
              authored: a?.prs ?? 0,
              merged: a && !a.merged_coverage ? null : (a?.merged ?? 0),
              added: a?.lines_coverage ? a.additions : null,
              removed: a?.lines_coverage ? a.deletions : null,
            };
          })}
          columns={[
            {
              id: "name",
              label: "Developer",
              value: (r) => r.name,
              cell: (r) => (
                <button className="table-title" onClick={() => select(r.name)}>
                  {r.name}
                </button>
              ),
            },
            {
              id: "authored",
              label: "Authored PRs",
              value: (r) => r.authored,
              cell: (r) => r.authored,
            },
            {
              id: "merged",
              label: "Merged",
              value: (r) => r.merged,
              cell: (r) => r.merged ?? "—",
            },
            {
              id: "added",
              label: "Lines added",
              value: (r) => r.added,
              cell: (r) => r.added?.toLocaleString() ?? "—",
            },
            {
              id: "removed",
              label: "Lines removed",
              value: (r) => r.removed,
              cell: (r) => r.removed?.toLocaleString() ?? "—",
            },
            {
              id: "reviewed",
              label: "PRs reviewed",
              value: (r) => r.reviewed,
              cell: (r) => r.reviewed,
            },
            {
              id: "rounds",
              label: "Review rounds",
              value: (r) => r.rounds,
              cell: (r) => r.rounds,
            },
            {
              id: "rate",
              label: "Review time per line",
              value: (r) => r.seconds_per_line,
              cell: (r) => (
                <>
                  {rate(r.seconds_per_line)}
                  <small>
                    {r.timed}/{r.rounds} rounds
                  </small>
                </>
              ),
            },
          ]}
        />
      ) : (
        <p className="muted">No matching PR activity.</p>
      )}
      <details className="metric-method">
        <summary>How activity is attributed</summary>
        Authored PRs use the latest retained diff. Merges and submitted rounds
        use events within the period. Reviewers receive credit for their own
        submissions, independently of authorship. Time per line includes breaks
        and uses only timed rounds with a known, nonzero diff.
      </details>
    </section>
  );
}
