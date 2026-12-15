import type { ReactNode } from "react";
import type { LucideIcon } from "lucide-react";
import type { Trend } from "./report";

const number = (n: number) =>
  n.toLocaleString(undefined, { maximumFractionDigits: 1 });
export function PeriodChange({
  trend,
  lowerBetter = false,
  format = number,
}: {
  trend?: Trend | null;
  lowerBetter?: boolean;
  format?: (n: number) => string;
}) {
  if (!trend)
    return <small className="metric-change">No period comparison</small>;
  const { delta, percent } = trend,
    sign = delta > 0 ? "+" : delta < 0 ? "−" : "";
  const tone =
    delta === 0
      ? ""
      : lowerBetter
        ? delta < 0
          ? "good"
          : "bad"
        : delta > 0
          ? "up"
          : "down";
  return (
    <small className={`metric-change ${tone}`}>
      {delta === 0
        ? "Unchanged"
        : `${sign}${format(Math.abs(delta))}${percent === null ? " (from zero)" : ` (${sign}${number(Math.abs(percent))}%)`}`}{" "}
      <span className="period-caption">vs prior period</span>
    </small>
  );
}
export default function MetricPanel({
  label,
  icon: Icon,
  value,
  note,
  trend,
  lowerBetter,
  format,
  selected,
  sparkline,
  color,
  onClick,
}: {
  label: string;
  icon: LucideIcon;
  value: ReactNode;
  note?: ReactNode;
  trend?: Trend | null;
  lowerBetter?: boolean;
  format?: (n: number) => string;
  selected?: boolean;
  sparkline?: ReactNode;
  color?: string;
  onClick?: () => void;
}) {
  const Tag = onClick ? "button" : "div";
  return (
    <Tag
      className={`metric${selected ? " selected" : ""}`}
      onClick={onClick}
      aria-pressed={onClick ? selected : undefined}
    >
      <span className="metric-top">
        <Icon size={15} color={color} aria-hidden="true" />
        {label}
      </span>
      <strong>{typeof value === "number" ? number(value) : value}</strong>
      {sparkline}
      {note && <small>{note}</small>}
      {trend !== undefined && (
        <PeriodChange trend={trend} lowerBetter={lowerBetter} format={format} />
      )}
    </Tag>
  );
}
