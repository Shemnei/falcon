import { rate, type PrReport } from "./report";
import Table from "../Table";
export default function DeveloperActivity({ report }: { report: PrReport }) {
  return (
    <section className="chart-panel">
      <h2>Authoring and reviews</h2>
      <p className="coverage">
        Authored PRs use the latest retained diff. Merges and submitted rounds
        use events within the period. Review time per line includes breaks.
      </p>
      {Object.keys(report.activity).length ? (
        <div>
          <Table aria-label="Authoring and reviews">
            <thead>
              <tr>
                {[
                  "Developer",
                  "Authored PRs",
                  "Merged",
                  "Lines added",
                  "Lines removed",
                  "PRs reviewed",
                  "Review rounds",
                  "Review time per line",
                ].map((h) => (
                  <th key={h}>{h}</th>
                ))}
              </tr>
            </thead>
            <tbody>
              {Object.entries(report.activity).map(([name, p]) => {
                const a = report.developers[name];
                return (
                  <tr key={name}>
                    <th scope="row">{name}</th>
                    <td>{a?.prs ?? 0}</td>
                    <td>{a?.merged ?? 0}</td>
                    <td>{a?.lines_coverage ? a.additions : "—"}</td>
                    <td>{a?.lines_coverage ? a.deletions : "—"}</td>
                    <td>{p.reviewed}</td>
                    <td>{p.rounds}</td>
                    <td>
                      {rate(p.seconds_per_line)}
                      <small>
                        {p.timed}/{p.rounds} rounds
                      </small>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </Table>
        </div>
      ) : (
        <p className="muted">No matching PR activity.</p>
      )}
    </section>
  );
}
