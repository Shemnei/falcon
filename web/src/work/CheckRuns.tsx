import { ExternalLink } from "lucide-react";
import { safeUrl } from "../api";
import { StatusChip } from "../StatusChip";
import type { checks } from "./content";

const bucket = (status: string) => {
  switch (status.toUpperCase()) {
    case "FAILURE":
    case "ERROR":
    case "CANCELLED":
    case "TIMED_OUT":
    case "ACTION_REQUIRED":
    case "STARTUP_FAILURE":
      return "Needs attention";
    case "PENDING":
    case "IN_PROGRESS":
    case "QUEUED":
    case "WAITING":
    case "REQUESTED":
    case "EXPECTED":
      return "In progress";
    case "SUCCESS":
      return "Passed";
    default:
      return "Other outcomes";
  }
};
export default function CheckRuns({
  runs,
}: {
  runs: ReturnType<typeof checks>;
}) {
  if (!runs.length)
    return (
      <p className="muted">No check runs recorded for this pull request.</p>
    );
  return (
    <div className="pr-checks">
      {["Needs attention", "In progress", "Passed", "Other outcomes"].map(
        (group) => {
          const rows = runs.filter((r) => bucket(r.status) === group);
          return (
            rows.length > 0 && (
              <section key={group}>
                <h3>
                  {group} <span className="count">{rows.length}</span>
                </h3>
                {rows.map((r, i) => (
                  <div className="pr-check" key={i}>
                    <span>
                      <strong>{r.name || "Unnamed check"}</strong>
                      {r.workflow && <small>{r.workflow}</small>}
                    </span>
                    <StatusChip
                      domain="ci"
                      value={r.status || "Unknown"}
                      compact
                    />
                    {safeUrl(r.url) && (
                      <a
                        href={safeUrl(r.url)}
                        target="_blank"
                        rel="noreferrer"
                        aria-label={`Open ${r.name || "check"} run`}
                      >
                        <ExternalLink size={15} />
                      </a>
                    )}
                  </div>
                ))}
              </section>
            )
          );
        },
      )}
    </div>
  );
}
