import { Activity, Boxes, Layers, ListChecks, Radar } from "lucide-react";
import type { Dimension } from "./report";
import MetricPanel from "./MetricPanel";

const groups = {
  Source: {
    title: "Source mix",
    description: "Where the observed work comes from",
    icon: Radar,
  },
  Scope: {
    title: "Work by scope",
    description: "Where the largest concentrations of work sit",
    icon: Boxes,
  },
  Status: {
    title: "Workflow stages",
    description: "How work is distributed across stages",
    icon: Layers,
  },
  CI: {
    title: "CI health",
    description:
      "Check outcomes for items with CI data and PRs without a reported result",
    icon: ListChecks,
  },
};

export default function SnapshotHighlights({
  dimension,
  model,
  all,
  observed,
  selected,
  select,
}: {
  dimension: string;
  model: Dimension;
  all: number;
  observed: boolean;
  selected: string;
  select: (dimension: string, label: string) => void;
}) {
  if (!observed || dimension === "Developer") return null;
  const overview = dimension === "Summary";
  const group = groups[dimension as keyof typeof groups];
  const Icon = group?.icon ?? Activity;
  const { total, highlights: cards } = model;
  return (
    <section className="snapshot-highlights">
      <h2>
        <Icon size={18} aria-hidden="true" />
        {group?.title ?? "Snapshot at a glance"}
      </h2>
      <p className="muted small">
        {overview
          ? "Largest group in each dimension at the latest observation."
          : `${group.description}. ${dimension === "CI" ? `${total} items represented in CI out of ${all} observed.` : "Up to four largest groups shown; compare all groups below."}`}
      </p>
      {cards.length ? (
        <div className="metric-grid">
          {cards.map((c) => {
            const share = Math.round(c.share ?? 0);
            return (
              <MetricPanel
                key={`${c.dimension}:${c.label}`}
                selected={!overview && selected === c.label}
                onClick={() => select(c.dimension, c.label)}
                icon={groups[c.dimension as keyof typeof groups].icon}
                label={`${overview ? c.dimension + " " : ""}${c.label || "Unscoped"}`}
                value={c.current}
                trend={c.trend}
                lowerBetter={c.dimension === "CI" && c.label === "Failing"}
                note={`${share}% of ${c.dimension === "CI" ? "CI items" : "work"}`}
              />
            );
          })}
        </div>
      ) : (
        <p className="muted">
          {dimension === "CI"
            ? "No CI items in this observation."
            : "No matching work in this observation."}
        </p>
      )}
    </section>
  );
}
