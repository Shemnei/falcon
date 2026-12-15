import { elapsed, type Distribution } from "./report";

export default function DurationBars({
  heading,
  rows,
  select,
}: {
  heading: string;
  rows: { label: string; distribution: Distribution }[];
  select?: (label: string) => void;
}) {
  const max = Math.max(
    1,
    ...rows.map(({ distribution }) => distribution.p90 ?? 0),
  );
  return (
    <section className="duration-bars">
      <header className="metric-heading">
        <h2>{heading}</h2>
        <div className="duration-key">
          <i />
          Median
          <i />
          P90
        </div>
      </header>
      {rows.length ? (
        rows.map(({ label, distribution: d }) => (
          <div className="duration-row" key={label}>
            <span>
              {select ? (
                <button className="table-title" onClick={() => select(label)}>
                  {label}
                </button>
              ) : (
                label
              )}
            </span>
            <span className="bar-track">
              <span style={{ width: `${(100 * (d.p90 ?? 0)) / max}%` }} />
              <span style={{ width: `${(100 * (d.median ?? 0)) / max}%` }} />
            </span>
            <b>
              <span className="sr-only">Median </span>
              {elapsed(d.median)}
            </b>
            <span>
              <span className="sr-only">P90 </span>
              {elapsed(d.p90)}
            </span>
            <small>
              {d.measured}/{d.eligible} timed
            </small>
          </div>
        ))
      ) : (
        <p className="chart-empty">No merged PRs in this period.</p>
      )}
    </section>
  );
}
