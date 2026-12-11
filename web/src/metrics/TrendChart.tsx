export interface Count {
  dimension: string;
  label: string;
  count: number;
}
export interface Point {
  at: string;
  counts: Count[];
}
export const countAt = (
  point: Point | undefined | null,
  dimension: string,
  label: string,
) =>
  point?.counts.find((c) => c.dimension === dimension && c.label === label)
    ?.count ?? 0;
const colors = [
  "var(--blue)",
  "var(--amber)",
  "var(--green)",
  "var(--violet)",
  "var(--aqua)",
  "var(--red)",
  "var(--orange)",
  "var(--text)",
];

export default function TrendChart({
  points,
  dimension,
  labels,
}: {
  points: Point[];
  dimension: string;
  labels: string[];
}) {
  if (!points.length)
    return (
      <div className="chart-empty">
        No observations in this date range. Refresh sources to begin recording
        history.
      </div>
    );
  const times = points.map((p) => new Date(p.at).getTime());
  const min = times[0],
    max = times[times.length - 1];
  const ceiling = Math.max(
    1,
    ...points.flatMap((p) =>
      labels.map((label) => countAt(p, dimension, label)),
    ),
  );
  const x = (index: number) =>
    min === max ? 350 : 55 + ((times[index] - min) / (max - min)) * 590;
  const y = (count: number) => 220 - (count / ceiling) * 185;
  return (
    <div className="trend-chart">
      <svg
        viewBox="0 0 700 270"
        role="img"
        aria-label={`${dimension} counts over time, ${points.length} observations`}
      >
        <title>{dimension} counts at recorded refreshes</title>
        {[0, 0.25, 0.5, 0.75, 1].map((fraction) => (
          <g key={fraction}>
            <line
              x1="55"
              x2="645"
              y1={y(ceiling * fraction)}
              y2={y(ceiling * fraction)}
              stroke="var(--line)"
              strokeDasharray="3 4"
            />
            <text x="44" y={y(ceiling * fraction) + 4} textAnchor="end">
              {Math.round(ceiling * fraction)}
            </text>
          </g>
        ))}
        {labels.map((label, index) => (
          <g key={label}>
            <polyline
              fill="none"
              stroke={colors[index % colors.length]}
              strokeWidth="2.5"
              strokeDasharray={[undefined, "7 3", "2 3", "8 3 2 3"][index % 4]}
              points={points
                .map((p, i) => `${x(i)},${y(countAt(p, dimension, label))}`)
                .join(" ")}
            />
            {points.map((point, i) => (
              <circle
                key={point.at}
                cx={x(i)}
                cy={y(countAt(point, dimension, label))}
                r={points.length > 60 ? 2 : 4}
                fill={colors[index % colors.length]}
              >
                <title>
                  {label}: {countAt(point, dimension, label)} ·{" "}
                  {new Date(point.at).toLocaleString()}
                </title>
              </circle>
            ))}
          </g>
        ))}
        <text x="55" y="251">
          {new Date(points[0].at).toLocaleDateString()}
        </text>
        {points.length > 1 && (
          <text x="645" y="251" textAnchor="end">
            {new Date(points[points.length - 1].at).toLocaleDateString()}
          </text>
        )}
      </svg>
      <div className="chart-legend">
        {labels.map((label, i) => (
          <span key={label}>
            <i style={{ background: colors[i % colors.length] }} />
            {label}{" "}
            <b>{countAt(points[points.length - 1], dimension, label)}</b>
          </span>
        ))}
      </div>
      {points.length === 1 && (
        <p className="muted small">
          One observation available. More refreshes are needed to show a trend.
        </p>
      )}
    </div>
  );
}
