import { useLayoutEffect, useRef, useState } from "react";
import ViewTabs from "../components/collection/ViewTabs";
import { currentParams, patchRoute } from "../navigation";
import type { Point, Timeline } from "./report";

const palette = [
  "blue",
  "violet",
  "aqua",
  "amber",
  "green",
  "orange",
  "red",
  "muted",
];
const tones = new Map(
  Object.entries({
    "Active work": "blue",
    "Blocked work": "amber",
    "All work": "aqua",
    "Review backlog": "violet",
    Backlog: "muted",
    Ready: "amber",
    "In progress": "blue",
    Review: "violet",
    Done: "green",
    Passing: "green",
    Failing: "red",
    Pending: "amber",
    Incomplete: "muted",
    Unavailable: "amber",
    Unknown: "muted",
    GitHub: "blue",
    Jira: "aqua",
    Linear: "violet",
  }),
);
export const seriesColor = (dimension: string, label: string, index: number) =>
  `var(--${(!["Developer", "Scope"].includes(dimension) && tones.get(label)) || palette[index % palette.length]})`;
const day = 86400000;
const dayOf = (value: string) => Math.floor(Date.parse(value) / day);
const dateLabel = new Intl.DateTimeFormat(undefined, {
  timeZone: "UTC",
  month: "short",
  day: "numeric",
});

// Position by UTC calendar bucket, never by row number: gaps must stay visible.
function timeline(report: Timeline, weekly: boolean) {
  const step = weekly ? 7 : 1;
  const bucket = (date: string) => {
    const n = dayOf(date);
    return weekly ? n - ((new Date(n * day).getUTCDay() + 6) % 7) : n;
  };
  const start = bucket(report.start);
  const last = (bucket(report.end) - start) / step;
  const points = weekly ? report.weekly : report.points;
  const indices = points.map((p) => (bucket(p.at) - start) / step);
  return {
    points,
    indices,
    last,
    date: (i: number) => Math.max(dayOf(report.start), start + i * step) * day,
  };
}
function values(points: Point[], dimension: string, label: string) {
  return points.map(
    (p) =>
      p.counts.find((c) => c.dimension === dimension && c.label === label)
        ?.count ?? 0,
  );
}
function line(
  indices: number[],
  counts: number[],
  x: (i: number) => number,
  y: (v: number) => number,
) {
  return indices
    .map(
      (i, k) =>
        `${k && i === indices[k - 1] + 1 ? "L" : "M"}${x(i)},${y(counts[k])}`,
    )
    .join(" ");
}
export function Sparkline({
  report,
  label,
  color,
}: {
  report: Timeline;
  label: string;
  color: string;
}) {
  const { indices, points, last } = timeline(report, false);
  if (points.length < 2) return null;
  const counts = values(points, "Summary", label);
  const min = Math.min(...counts),
    max = Math.max(...counts);
  const x = (i: number) => 3 + (90 * i) / last;
  const y = (v: number) =>
    min === max ? 15 : 26 - (22 * (v - min)) / (max - min);
  return (
    <svg className="metric-spark" viewBox="0 0 96 30" aria-hidden="true">
      <path
        d={line(indices, counts, x, y)}
        fill="none"
        stroke={color}
        strokeWidth="1.8"
        strokeLinejoin="round"
      />
      {indices.map(
        (i, k) =>
          (k === indices.length - 1 ||
            (indices[k - 1] !== i - 1 && indices[k + 1] !== i + 1)) && (
            <circle
              key={i}
              cx={x(i)}
              cy={y(counts[k])}
              r={k === indices.length - 1 ? 2.6 : 1.6}
              fill={color}
            />
          ),
      )}
    </svg>
  );
}

function scale(high: number) {
  const unit = 10 ** Math.max(0, Math.floor(Math.log10(Math.max(high, 1) / 4)));
  const step =
    ([1, 2, 2.5, 5, 10].find(
      (n) => Number.isInteger(n * unit) && n * unit * 5 >= high,
    ) ?? 10) * unit;
  const ticks = Array.from(
    { length: Math.max(1, Math.ceil(high / step)) + 1 },
    (_, i) => i * step,
  );
  return { ticks, ceiling: ticks.at(-1)! };
}
export default function TrendChart({
  report,
  dimension,
  labels,
}: {
  report: Timeline;
  dimension: string;
  labels: string[];
}) {
  const weekly = currentParams().get("interval") === "weekly";
  const { points, indices, last, date } = timeline(report, weekly);
  const plot = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(640);
  const [cursor, setCursor] = useState<number | null>(null);
  const [hidden, setHidden] = useState<string[]>([]);
  useLayoutEffect(() => {
    const observer = new ResizeObserver(([entry]) =>
      setWidth(Math.max(160, Math.floor(entry.contentRect.width))),
    );
    if (plot.current) observer.observe(plot.current);
    return () => observer.disconnect();
  }, []);
  const series = labels.slice(0, 8).map((label, i) => ({
    label,
    counts: values(points, dimension, label),
    color: seriesColor(dimension, label, i),
  }));
  const visible = series.filter((s) => !hidden.includes(s.label));
  const { ticks, ceiling } = scale(
    Math.max(0, ...visible.flatMap((s) => s.counts)),
  );
  const left = String(ceiling).length * 8 + 14,
    right = width - 12,
    bottom = width < 440 ? 154 : 194;
  const x = (i: number) =>
    last ? left + ((right - left) * i) / last : (left + right) / 2;
  const y = (n: number) => bottom - ((bottom - 12) * n) / ceiling;
  const divisions = Math.min(
    last,
    Math.max(1, Math.floor((right - left) / 92)),
  );
  const active =
    cursor === null ? (indices.at(-1) ?? 0) : Math.min(last, cursor);
  const index = indices.indexOf(active);
  const readout =
    index < 0
      ? "No observation"
      : visible.map((s) => `${s.label}: ${s.counts[index]}`).join(", ");
  const stamp =
    points[index]?.at.slice(0, 10) ??
    new Date(date(active)).toISOString().slice(0, 10);
  return (
    <section className="chart-panel trend-panel">
      <header className="metric-heading">
        <h2>{dimension === "Summary" ? "Work" : dimension} trends</h2>
        <ViewTabs
          label="Observation interval"
          view={weekly ? "Weekly" : "Daily"}
          options={["Daily", "Weekly"]}
          change={(interval) => {
            setCursor(null);
            patchRoute({ interval: interval === "Weekly" ? "weekly" : "" });
          }}
        />
      </header>
      <div className="chart-legend">
        {series.map((s) => (
          <button
            key={s.label}
            aria-pressed={!hidden.includes(s.label)}
            disabled={visible.length === 1 && visible.includes(s)}
            onClick={() =>
              setHidden(
                hidden.includes(s.label)
                  ? hidden.filter((l) => l !== s.label)
                  : [...hidden, s.label],
              )
            }
          >
            <i style={{ background: s.color }} />
            {s.label} <b>{s.counts.at(-1)?.toLocaleString()}</b>
          </button>
        ))}
      </div>
      <div className="trend-plot" ref={plot}>
        {points.length && labels.length ? (
          <>
            <svg
              width="100%"
              height={bottom + 32}
              role="img"
              aria-label={`${dimension} counts over time, ${points.length} ${points.length === 1 ? "observation" : "observations"}`}
            >
              {ticks.map((t) => (
                <g key={t}>
                  <line
                    x1={left}
                    x2={right}
                    y1={y(t)}
                    y2={y(t)}
                    stroke="var(--line)"
                    strokeDasharray={t ? "3 4" : undefined}
                  />
                  <text x={left - 9} y={y(t) + 4} textAnchor="end">
                    {t}
                  </text>
                </g>
              ))}
              {Array.from({ length: divisions + 1 }, (_, i) => {
                const pos = divisions ? Math.round((i * last) / divisions) : 0;
                return (
                  <text
                    key={i}
                    x={x(pos)}
                    y={bottom + 23}
                    textAnchor={
                      !divisions
                        ? "middle"
                        : i === 0
                          ? "start"
                          : i === divisions
                            ? "end"
                            : "middle"
                    }
                  >
                    {dateLabel.format(date(pos))}
                  </text>
                );
              })}
              {visible.map((s) => (
                <g key={s.label}>
                  <path
                    d={line(indices, s.counts, x, y)}
                    fill="none"
                    stroke={s.color}
                    strokeWidth="2.3"
                    strokeLinejoin="round"
                  />
                  {indices.map(
                    (i, k) =>
                      (points.length < 45 ||
                        i === cursor ||
                        i !== indices[k - 1] + 1 ||
                        i !== indices[k + 1] - 1) && (
                        <circle
                          key={i}
                          cx={x(i)}
                          cy={y(s.counts[k])}
                          r={i === cursor ? 5 : 3}
                          fill={s.color}
                          stroke="var(--panel)"
                        />
                      ),
                  )}
                </g>
              ))}
              {cursor !== null && (
                <line
                  x1={x(active)}
                  x2={x(active)}
                  y1="8"
                  y2={bottom}
                  stroke="var(--muted)"
                  strokeDasharray="4 3"
                />
              )}
            </svg>
            <input
              type="range"
              className="chart-cursor"
              aria-label="Inspect observations"
              min={0}
              max={last}
              value={active}
              aria-valuetext={`${stamp} UTC · ${readout}`}
              style={{ left, width: right - left, height: bottom }}
              onFocus={() => setCursor(active)}
              onBlur={() => setCursor(null)}
              onChange={(e) => setCursor(Number(e.target.value))}
              onPointerMove={(e) => {
                const rect = e.currentTarget.getBoundingClientRect();
                setCursor(
                  Math.round(
                    Math.min(
                      1,
                      Math.max(0, (e.clientX - rect.left) / rect.width),
                    ) * last,
                  ),
                );
              }}
              onPointerLeave={(e) => {
                if (e.pointerType === "mouse") setCursor(null);
              }}
              onKeyDown={(e) => {
                if (e.key === "Escape") e.currentTarget.blur();
              }}
            />
            {cursor !== null && (
              <div
                className="chart-readout"
                style={
                  active > last / 2
                    ? { right: width - x(active) + 8 }
                    : { left: x(active) + 8 }
                }
              >
                <strong>{stamp} UTC</strong>
                {index < 0
                  ? "No observation"
                  : visible.map((s) => (
                      <span key={s.label}>
                        <i style={{ background: s.color }} />
                        {s.label}
                        <b>{s.counts[index].toLocaleString()}</b>
                      </span>
                    ))}
              </div>
            )}
          </>
        ) : (
          <p className="chart-empty">No matching observations to plot.</p>
        )}
      </div>
      <p className="chart-note">
        {points.length === 1
          ? "One observation available. More refreshes are needed to show a trend."
          : `Last refresh per ${weekly ? "ISO week" : "day"} · UTC`}
        {points.length < last + 1 && " · Gaps indicate missing observations"}
        {labels.length > 8 && " · Top 8 current groups"}
      </p>
    </section>
  );
}
