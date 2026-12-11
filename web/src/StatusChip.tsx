import {
  Circle,
  CircleCheck,
  CircleDashed,
  CircleDot,
  CircleX,
  GitPullRequest,
  TriangleAlert,
} from "lucide-react";
import { stageName, type Stage } from "./types";

const icons = {
  neutral: CircleDashed,
  ready: Circle,
  active: CircleDot,
  review: GitPullRequest,
  good: CircleCheck,
  warning: TriangleAlert,
  bad: CircleX,
};
type Tone = keyof typeof icons;
const stages: Record<Stage, Tone> = {
  Backlog: "neutral",
  Ready: "ready",
  InProgress: "active",
  Review: "review",
  Done: "good",
};
const checks: Record<string, Tone> = {
  success: "good",
  passed: "good",
  failed: "bad",
  failure: "bad",
  error: "bad",
  timed_out: "bad",
  action_required: "bad",
  startup_failure: "bad",
  stale: "bad",
  pending: "active",
  queued: "active",
  in_progress: "active",
  waiting: "active",
  cancelled: "warning",
  blocked: "warning",
};
const states: Record<
  "ci" | "deployment" | "merge" | "security",
  Record<string, Tone>
> = {
  ci: checks,
  deployment: checks,
  merge: {
    clean: "good",
    merged: "good",
    dirty: "bad",
    conflicting: "bad",
    blocked: "warning",
    behind: "warning",
    unstable: "warning",
    draft: "neutral",
    has_hooks: "active",
  },
  security: {
    high: "bad",
    critical: "bad",
    affected: "bad",
    medium: "warning",
    moderate: "warning",
    low: "neutral",
    unaffected: "good",
    fixed: "good",
    open: "warning",
  },
};
const names = {
  workflow: "Status",
  ci: "CI",
  deployment: "Deployment",
  merge: "Merge",
  security: "Security",
};
type Props = (
  | { domain: "workflow"; stage: Stage; value?: string }
  | { domain: keyof typeof states; value: string | null | undefined }
) & { compact?: boolean };

export function StatusChip(props: Props) {
  const { domain, compact } = props;
  const value =
    props.value?.trim() ||
    (domain === "workflow" ? stageName(props.stage) : "");
  if (!value) return null;
  const key = value.toLowerCase();
  let tone: Tone =
    domain === "workflow"
      ? stages[props.stage]
      : (states[domain][key] ?? "neutral");
  if (domain === "ci") {
    if (/^failed:/.test(key)) tone = "bad";
    else if (/^\d+ checks? passed$/.test(key)) tone = "good";
    else if (/^\d+ pending\b/.test(key)) tone = "active";
    else if (/^\d+ cancelled$/.test(key)) tone = "warning";
  }
  const Icon = icons[tone];
  return (
    <span
      className={`status-chip tone-${tone}${compact ? " compact" : ""}`}
      title={`${names[domain]}: ${value}`}
    >
      <Icon size={13} aria-hidden="true" />
      {!compact && domain !== "workflow" && <small>{names[domain]}</small>}
      {value}
    </span>
  );
}
