import { useState } from "react";
import type { AppState, DeliveryReport } from "../types";
import { ArrowUpRight, Waypoints, Timer } from "lucide-react";
import { safeUrl } from "../api";
import {
  ObjectLink,
  commitHref,
  scopeHref,
  nodeId,
  releaseHref,
  deploymentId,
} from "../objectLinks";
import { StatusChip } from "../components/domain/StatusChip";
import { Empty } from "../components/primitives/controls";
import { ResourceStatus } from "../components/primitives/ResourceStatus";
import EvidenceStatus, { evidenceCount } from "./EvidenceStatus";
import { HistoryPages, useRepository } from "./history";
export function Deployments({
  data,
  repo,
}: {
  data: AppState;
  repo: DeliveryReport;
}) {
  return (
    <section aria-label="Environments">
      <EvidenceStatus
        label="Deployment attempts"
        status={repo.components.deployments}
      />
      <div className="environment-grid">
        {[...new Set(repo.deployments.map((d) => d.environment))].map(
          (name) => {
            const deployment = repo.deployments.find(
              (d) => d.environment === name,
            )!;
            const report = repo.releases.find(
              (r) => r.release.tag === deployment.release_tag,
            );
            return (
              <article className="setting-card environment" key={name}>
                <div className="setting-card-title">
                  <h3>
                    <Waypoints size={17} />
                    <ObjectLink
                      kind="deployment"
                      href={scopeHref("GitHub", repo.name, [
                        nodeId("environment", repo.name, name),
                      ])}
                    >
                      {name}
                    </ObjectLink>
                  </h3>
                  <StatusChip
                    domain="deployment"
                    value={deployment.outcome}
                    compact
                  />
                </div>
                <small>LATEST REPORTED ATTEMPT</small>
                <h2>
                  <ObjectLink
                    kind={report ? "release" : "deployment"}
                    href={
                      report
                        ? releaseHref(repo.name, report.release.tag)
                        : scopeHref(
                            "GitHub",
                            repo.name,
                            [nodeId("environment", repo.name, name)],
                            deploymentId(repo.name, deployment),
                          )
                    }
                  >
                    {report?.release.tag ||
                      deployment.reference ||
                      deployment.sha.slice(0, 12) ||
                      "Attempt"}
                  </ObjectLink>
                </h2>
                <div className="attempt-meta">
                  <time dateTime={deployment.created_at}>
                    <Timer size={13} />{" "}
                    {new Date(deployment.created_at).toLocaleString()}
                  </time>
                  <ObjectLink
                    kind="commit"
                    href={commitHref(repo.name, deployment.sha)}
                  >
                    {deployment.sha.slice(0, 12)}
                  </ObjectLink>
                </div>
                <EvidenceStatus
                  label="Release match"
                  status={repo.components.releases}
                />
                {report ? (
                  <>
                    <EvidenceStatus
                      label="Exposure evidence"
                      status={repo.components.advisories}
                    />
                    <div className="exposure-summary">
                      <span className="rose">
                        {evidenceCount(
                          repo.components.advisories,
                          report.investigation.coverage.affected,
                        )}{" "}
                        affected alert records
                      </span>
                      <span>
                        {evidenceCount(
                          repo.components.advisories,
                          report.investigation.coverage.unknown,
                        )}{" "}
                        unknown
                      </span>
                    </div>
                  </>
                ) : (
                  <p className="muted">
                    No exact release-commit match. Release exposure is unknown.
                  </p>
                )}
                {safeUrl(deployment.url) && (
                  <a
                    href={safeUrl(deployment.url)}
                    target="_blank"
                    rel="noreferrer"
                  >
                    Open environment <ArrowUpRight size={13} />
                  </a>
                )}
                <DeploymentHistory data={data} repo={repo} name={name} />
              </article>
            );
          },
        )}
        {!repo.deployments.length &&
          repo.components.deployments.state === "Fresh" && (
            <Empty
              icon={<Waypoints size={28} />}
              title="No deployment records yet."
            >
              Deployment records come from GitHub environments.
              <br />A passing CI workflow alone is not a deployment.
            </Empty>
          )}
      </div>
    </section>
  );
}
function DeploymentHistory({
  data,
  repo,
  name,
}: {
  data: AppState;
  repo: DeliveryReport;
  name: string;
}) {
  const [open, setOpen] = useState(false);
  const [page, setPage] = useState(0);
  const history = useRepository(
    data,
    open
      ? new URLSearchParams({
          repo: repo.name,
          kind: "deployments",
          environment: name,
          page: String(page),
        })
      : null,
  );
  const result = history.data?.repositories[0];
  return (
    <details onToggle={(e) => setOpen(e.currentTarget.open)}>
      <summary>Deployment history · {repo.environment_counts[name]}</summary>
      <ResourceStatus resource={history} label="deployment history" />
      {result && <HistoryPages repo={result} change={setPage} attempts />}
      {result?.deployments.map((d) => (
        <div className="deployment-row" key={deploymentId(repo.name, d)}>
          <ObjectLink
            kind="deployment"
            href={scopeHref(
              "GitHub",
              repo.name,
              [nodeId("environment", repo.name, name)],
              deploymentId(repo.name, d),
            )}
          >
            {d.reference || d.sha.slice(0, 12) || "Attempt"}
          </ObjectLink>{" "}
          <StatusChip domain="deployment" value={d.outcome} compact />{" "}
          <time dateTime={d.created_at}>
            {new Date(d.created_at).toLocaleString()}
          </time>
        </div>
      ))}
    </details>
  );
}
