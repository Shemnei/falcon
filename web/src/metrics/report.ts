import type { Item } from "../types";
export interface GroupCount {
  trend: Trend | null;
  dimension: string;
  label: string;
  current: number | null;
  previous: number | null;
  delta: number | null;
  share: number | null;
}
export interface Trend {
  delta: number;
  percent: number | null;
}
export type Trends = Record<string, Trend>;
export interface Dimension {
  groups: GroupCount[];
  highlights: GroupCount[];
  total: number;
}
interface Distribution {
  median: number | null;
  p90: number | null;
  measured: number;
  eligible: number;
}
interface Totals {
  prs: number;
  opened: number;
  closed: number;
  merged: number;
  opened_coverage: number;
  closed_coverage: number;
  merged_coverage: number;
  additions: number;
  deletions: number;
  lines_coverage: number;
  observed_hours: Record<string, number>;
}
interface Evidence {
  id: string;
  key: string;
  reviewer: string;
  start: string | null;
  submitted: string;
  seconds: number | null;
  changed_lines: number | null;
  seconds_per_line: number | null;
}
export interface Reviews {
  items: Item[];
  rounds: number;
  known_diffs: number;
  changed_lines: number | null;
  weighted: number | null;
  timed: number;
  diffs: {
    id: string;
    key: string;
    added: number | null;
    removed: number | null;
    files: number | null;
    rounds: number;
    reviewers: number;
  }[];
  timing: Record<string, { rows: Evidence[]; distribution: Distribution }>;
  queue_age: Distribution;
  pending: { id: string; key: string; seconds: number | null }[];
}
export interface PrReport {
  total: Totals;
  developers: Record<string, Totals>;
  repositories: Record<string, Totals>;
  rows: {
    item: Item;
    author: string;
    opened: boolean | null;
    closed: boolean | null;
    merged: boolean | null;
    additions: number | null;
    deletions: number | null;
    observed_hours: Record<string, number>;
  }[];
  reviews: Reviews;
  merge_time: Distribution;
  merge_time_by_size: Record<string, Distribution>;
  activity: Record<
    string,
    {
      reviewed: number;
      rounds: number;
      seconds_per_line: number | null;
      timed: number;
    }
  >;
}
export function elapsed(s: number | null | undefined) {
  if (s == null) return "—";
  const m = Math.round(s / 60);
  return m < 60
    ? `${m}m`
    : m < 1440
      ? `${(m / 60).toFixed(1)}h`
      : `${(m / 1440).toFixed(1)}d`;
}
export function rate(v: number | null) {
  return v === null
    ? "—"
    : v > 0 && v < 0.1
      ? "<0.1 s/line"
      : `${v.toLocaleString(undefined, { maximumFractionDigits: 1 })} s/line`;
}
