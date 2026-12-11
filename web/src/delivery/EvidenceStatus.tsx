import type { EvidenceState } from "../types";

export function evidenceCount(status: EvidenceState, count: number): string {
  return status.state === "Fresh" ||
    (status.state === "Failed" && status.last_success !== null)
    ? count.toString().padStart(2, "0")
    : "—";
}

export function evidenceLabel(status: EvidenceState): string {
  switch (status.state) {
    case "NotFetched":
      return "Not fetched";
    case "Fresh":
      return `Fresh · ${status.observed_at}`;
    case "Failed":
      return `${status.last_success ? `Stale · cached evidence retained (last success ${status.last_success})` : "Unavailable · no successful observation"}: ${status.error}`;
  }
}

export default function EvidenceStatus({
  label,
  status,
}: {
  label: string;
  status: EvidenceState;
}) {
  if (status.state === "Fresh") return null;
  return (
    <p
      role={status.state === "Failed" ? "alert" : "status"}
      className={`evidence-notice ${status.state === "Failed" ? "error" : "muted"}`}
    >
      <strong>{label}:</strong> {evidenceLabel(status)}. Automatic GitHub
      updates fill missing evidence; use Refresh or Retry incomplete to try
      again now.
    </p>
  );
}
