import { ArrowUpRight } from "lucide-react";
import { PeriodChange } from "./MetricPanel";
import type { Breakdown, Timeline } from "./report";
import { seriesColor } from "./TrendChart";

export default function BreakdownPanel({
  report,
  dimension,
  preview = false,
  select,
}: {
  report: Timeline;
  dimension: Breakdown;
  preview?: boolean;
  select: (dimension: Breakdown, label?: string) => void;
}) {
  const { groups, total } = report.dimensions[dimension];
  const limit = preview ? 5 : 8;
  return (
    <section className="chart-panel breakdown-panel">
      <header className="metric-heading">
        <h2>
          {dimension === "CI" ? "CI outcomes" : `By ${dimension.toLowerCase()}`}
        </h2>
        {preview && (
          <button
            className="metric-link"
            onClick={() => select(dimension)}
            aria-label={`View ${dimension} breakdown`}
          >
            Explore <ArrowUpRight size={14} />
          </button>
        )}
      </header>
      <p className="chart-note">
        {report.observed_at
          ? `${total.toLocaleString()} ${dimension === "CI" ? "CI items" : "items"} · latest observation`
          : "No observation"}
        {groups.length > limit && ` · Top ${limit}`}
      </p>
      <div className="breakdown-list">
        {groups.slice(0, limit).map((g, i) => (
          <button key={g.label} onClick={() => select(dimension, g.label)}>
            <span className="bar-label" title={g.label}>
              <span className="sr-only">{dimension} </span>
              {g.label}
            </span>
            <b>{g.current?.toLocaleString() ?? "—"}</b>
            <span className="bar-share">
              {g.share == null ? "—" : `${Math.round(g.share)}%`}
            </span>
            <span className="bar-track">
              <span
                style={{
                  width: `${g.share ?? 0}%`,
                  background: seriesColor(dimension, g.label, i),
                }}
              />
            </span>
            {g.trend && <PeriodChange trend={g.trend} />}
          </button>
        ))}
        {!groups.length && (
          <p className="chart-empty">
            No matching {dimension === "CI" ? "CI items" : "work"}.
          </p>
        )}
      </div>
    </section>
  );
}
