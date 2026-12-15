import type { DeliveryReport, ReleaseReport } from "../types";
import { ShieldAlert, ShieldCheck, ArrowUpRight } from "lucide-react";
import { safeUrl } from "../api";
import { ObjectLink, scopeHref, nodeId, releaseHref } from "../objectLinks";
import { StatusChip } from "../components/domain/StatusChip";
import { Empty } from "../components/primitives/controls";
import { HistoryPages } from "./history";
import EvidenceStatus, {
  evidenceCount,
  Observation,
  VersionEvidence,
} from "./EvidenceStatus";
export function Security({ repo }: { repo: DeliveryReport }) {
  return (
    <div className="security-section">
      <div className="section-heading">
        <h2>
          <ShieldAlert size={17} /> Security advisories
        </h2>
        <span className="count">
          {evidenceCount(repo.components.advisories, repo.advisories.length)}
        </span>
      </div>
      <EvidenceStatus label="Advisories" status={repo.components.advisories} />
      {repo.components.advisories.state === "Fresh" && (
        <Observation
          label="Advisories"
          status={repo.components.advisories}
          empty={!repo.advisories.length}
        />
      )}
      <EvidenceStatus
        label="Published release evidence"
        status={repo.components.releases}
      />
      <HistoryPages repo={repo} />
      {repo.advisories.map((advisory, index) => (
        <details className="advisory-row" key={`${advisory.id}:${index}`}>
          <summary>
            <span className="advisory-identity">
              <strong>{advisory.package}</strong>
              <small>{advisory.id}</small>
            </span>
            <StatusChip
              domain="security"
              value={advisory.severity || "Unknown"}
              compact
            />
            <span>
              <small>
                Latest release · {repo.releases[0]?.release.tag || "—"}
              </small>
              <StatusChip
                domain="security"
                value={repo.releases[0]?.exposure[index] || "Unknown"}
                compact
              />
            </span>
            <span>
              <small>First verified fix</small>
              {repo.fixes[index] || "Not verified"}
            </span>
            <span className="disclosure-arrow" aria-hidden="true">
              ⌄
            </span>
          </summary>
          <div className="advisory-detail">
            <ObjectLink
              kind="advisory"
              href={scopeHref(
                "GitHub",
                repo.name,
                [],
                nodeId("advisory", repo.name, advisory.id, advisory.package),
              )}
            >
              {advisory.package}
            </ObjectLink>
            <a
              className="object-link"
              href={safeUrl(advisory.url)}
              target="_blank"
              rel="noreferrer"
            >
              {advisory.id}
              <ArrowUpRight size={13} />
            </a>
            <div className="advisory-facts">
              <span>
                Vulnerable range
                <strong>{advisory.vulnerable_range}</strong>
              </span>
              <span>
                Upstream patch
                <strong>{advisory.patched_version || "Unknown"}</strong>
              </span>
              <span>
                First fixed repository release
                <strong>
                  <ObjectLink
                    kind="release"
                    href={
                      repo.fixes[index]
                        ? releaseHref(repo.name, repo.fixes[index]!)
                        : undefined
                    }
                  >
                    {repo.fixes[index] || "Not verified"}
                  </ObjectLink>
                </strong>
              </span>
              <span>
                Source status
                <StatusChip
                  domain="security"
                  value={advisory.state || "Unknown"}
                  compact
                />
              </span>
            </div>
            <div className="release-exposures">
              {repo.published.map((report) => (
                <span key={report.tag}>
                  <ObjectLink
                    kind="release"
                    href={releaseHref(repo.name, report.tag)}
                  >
                    {report.tag}
                  </ObjectLink>{" "}
                  <StatusChip
                    domain="security"
                    value={report.exposure[index]}
                    compact
                  />
                </span>
              ))}
            </div>
          </div>
        </details>
      ))}
      {!repo.advisories.length &&
        repo.components.advisories.state === "Fresh" && (
          <Empty
            icon={<ShieldCheck size={28} />}
            title="No available security alerts."
          >
            Check source availability above. This is not a complete historical
            vulnerability scan.
          </Empty>
        )}
    </div>
  );
}
export function ReleaseExposure({
  report,
  repo,
}: {
  report: ReleaseReport;
  repo: DeliveryReport;
}) {
  return (
    <details>
      <summary>Security exposure</summary>
      {repo.advisories.map((advisory, i) => (
        <div key={i}>
          <StatusChip domain="security" value={report.exposure[i]} compact />{" "}
          <ObjectLink
            kind="advisory"
            href={scopeHref(
              "GitHub",
              repo.name,
              [],
              nodeId("advisory", repo.name, advisory.id, advisory.package),
            )}
          >
            {advisory.id} · {advisory.package}
          </ObjectLink>
          <VersionEvidence
            repo={repo.name}
            commit={report.investigation.coverage.inventory_commit}
            matches={report.matches[i]}
          />
        </div>
      ))}
      {!repo.advisories.length && (
        <p className="muted">No advisory records available.</p>
      )}
    </details>
  );
}
