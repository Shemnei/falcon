import { ExternalLink } from "lucide-react";
import { safeUrl } from "../api";
import { StatusChip } from "../components/domain/StatusChip";
import type { CheckOutcome, Item } from "../types";

const bucket: Record<CheckOutcome, string> = {
  Failed: "Needs attention",
  Cancelled: "Needs attention",
  Pending: "In progress",
  Passed: "Passed",
  Skipped: "Other outcomes",
};
export default function CheckRuns({ item }: { item: Item }) {
  const runs = item.checks ?? [];
  return (
    <div className="pr-checks">
      {item.head && (
        <p className="field-help">
          Head commit <code>{item.head}</code>
        </p>
      )}
      {item.ci?.outcome === "Empty" && (
        <p className="muted">
          No check runs or commit statuses reported for this commit.
        </p>
      )}
      {item.ci?.outcome === "Unavailable" && (
        <p className="error">Checks unavailable. {item.check_error}</p>
      )}
      {(!item.ci || item.ci.outcome === "Incomplete") && (
        <p className="muted">Checks incomplete. Results may be partial.</p>
      )}
      {["Needs attention", "In progress", "Passed", "Other outcomes"].map(
        (group) => {
          const rows = runs.filter((r) => bucket[r.outcome] === group);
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
                      <small>
                        {r.source === "CommitStatus"
                          ? "Commit status"
                          : "Check run"}
                      </small>
                    </span>
                    <StatusChip
                      domain="ci"
                      value={r.status || "Unknown"}
                      compact
                    />
                    {r.url && safeUrl(r.url) && (
                      <a
                        href={safeUrl(r.url)}
                        target="_blank"
                        rel="noreferrer"
                        aria-label={`Open ${r.name || "check"} ${r.source === "CommitStatus" ? "status" : "run"}`}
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
