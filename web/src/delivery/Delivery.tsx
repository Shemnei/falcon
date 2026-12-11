import { StatusChip } from "../StatusChip";
import Table from "../Table";
import MetricPanel from "../metrics/MetricPanel";
import Work from "../work/Work";
import { defaultFilter, type AppState, type Filter } from "../types";
import {
  ArrowUpRight,
  Box,
  CheckCircle2,
  GitBranch,
  GitPullRequest,
  LayoutDashboard,
  Package,
  Rocket,
  ShieldAlert,
  ShieldCheck,
  Timer,
  Waypoints,
} from "lucide-react";
import { safeUrl } from "../api";
import {
  ObjectLink,
  repoHref,
  commitHref,
  releaseHref,
  releaseId,
  scopeHref,
  nodeId,
  dependencyId,
  deploymentId,
} from "../objectLinks";
import type {
  DeliveryReport,
  Developer,
  ReleaseReport,
  Snapshot,
} from "../types";
import { Empty, LoadError, Spinner } from "../ui";
import type { Resource } from "../useResource";
import EvidenceStatus, { evidenceCount } from "./EvidenceStatus";
import { lazy, Suspense, useMemo, useState } from "react";
const PackageGraph = lazy(() => import("./PackageGraph"));

export default function Delivery({
  resource,
  developer,
  data,
  favorite,
  select,
  openSettings,
  repoName,
  tab = "Overview",
  navigate,
}: {
  resource: Resource<{ repositories: DeliveryReport[] }>;
  developer?: Developer;
  data: AppState;
  favorite: (id: string) => void;
  select: (id: string) => void;
  openSettings: () => void;
  repoName: string;
  tab?: string;
  navigate: (path: string) => void;
}) {
  const { snapshot } = data.data;
  const [prFilter, setPrFilter] = useState<Filter>({
    ...defaultFilter,
    view: "List",
    include_done: true,
    tickets_first: false,
  });
  const { loading, error, retry } = resource;
  const reports = resource.data?.repositories ?? [];
  const repo = reports.find((r) => r.name === repoName);
  // Keep the full PR/ticket relationship visible when either side matches.
  const visibleWork = useMemo(() => {
    if (!developer) return null;
    const identities = {
      GitHub: developer.github,
      Linear: developer.linear,
      Jira: developer.jira,
    };
    const matches = new Set(
      snapshot.items
        .filter((item) =>
          item.people.some((person) =>
            identities[item.source].includes(person),
          ),
        )
        .map((item) => item.id),
    );
    const visible = new Set(matches);
    for (const edge of snapshot.edges)
      if (edge.relation === "Implements") {
        if (matches.has(edge.from)) visible.add(edge.to);
        if (matches.has(edge.to)) visible.add(edge.from);
      }
    return visible;
  }, [developer, snapshot]);
  const pullRequests = snapshot.items.filter(
    (item) =>
      item.source === "GitHub" &&
      item.scope === repoName &&
      (!visibleWork || visibleWork.has(item.id)),
  );
  const knownRepo =
    !!repo ||
    data.settings.config.repositories.includes(repoName) ||
    snapshot.items.some(
      (item) => item.source === "GitHub" && item.scope === repoName,
    );
  return (
    <section
      className={`delivery-page${knownRepo ? " repository-detail" : ""}`}
    >
      <div className="page-heading">
        <div>
          <div className="eyebrow">FROM COMMIT TO CUSTOMER</div>
          <h1>
            {repoName}
            <span className="heading-dot" />
          </h1>
          <p>Know what shipped, what’s next, and what needs your attention.</p>
        </div>
        <button
          className="button"
          onClick={() =>
            navigate(
              `/work?trail=${encodeURIComponent(JSON.stringify([JSON.stringify(["service", "GitHub"])]))}`,
            )
          }
        >
          All repositories
        </button>
      </div>
      {knownRepo && (
        <nav className="repo-navigation" aria-label="Repository sections">
          {(
            [
              ["Overview", LayoutDashboard],
              ["Pull requests", GitPullRequest],
              ["Releases", GitBranch],
              ["Environments", Waypoints],
              ["Security", ShieldCheck],
            ] as const
          ).map(([name, Icon]) => (
            <button
              key={name}
              aria-current={tab === name ? "page" : undefined}
              onClick={() => navigate(repoHref(repoName, name))}
            >
              <Icon size={15} />
              {name}
            </button>
          ))}
        </nav>
      )}
      {knownRepo && tab === "Pull requests" ? (
        <div className="repository-tab-content">
          <Work
            embeddedTitle="Pull requests"
            data={data}
            filter={prFilter}
            changeFilter={(patch) =>
              setPrFilter((current) => ({ ...current, ...patch }))
            }
            itemIds={pullRequests.map((item) => item.id)}
            select={select}
            favorite={favorite}
            openSettings={openSettings}
            browseScope={(item) => navigate(scopeHref(item.source, item.scope))}
          />
        </div>
      ) : (
        <>
          {error && <LoadError error={error} retry={retry} />}
          {!repo ? (
            loading ? (
              <div className="loading-state">
                <Spinner />
                Loading delivery data…
              </div>
            ) : error ? null : knownRepo ? (
              <p className="muted">
                Delivery data has not been fetched for this repository.
              </p>
            ) : (
              <Empty
                icon={<Rocket size={30} />}
                title="Repository unavailable"
                action={
                  <button className="button primary" onClick={openSettings}>
                    Connect a repository <ArrowUpRight size={14} />
                  </button>
                }
              >
                Opt into a GitHub repository and refresh to explore
                <br />
                release contents, security exposure, and environments.
              </Empty>
            )
          ) : (
            <>
              <div
                className="repository-tab-content"
                key={`${repo.name}:${tab}`}
              >
                {tab === "Overview" && (
                  <div className="metric-grid delivery-metrics">
                    <MetricPanel
                      icon={Box}
                      label="Published releases"
                      value={evidenceCount(
                        repo.components.releases,
                        repo.releases.length,
                      )}
                      note="Inspected stable releases"
                    />
                    <MetricPanel
                      icon={GitPullRequest}
                      label="Upcoming changes"
                      value={
                        repo.upcoming
                          ? evidenceCount(
                              repo.upcoming.release.pull_requests.status,
                              repo.upcoming.release.pull_requests.value.length,
                            )
                          : "—"
                      }
                      note="PRs on the candidate branch"
                    />
                    <MetricPanel
                      icon={Waypoints}
                      label="Environments"
                      value={evidenceCount(
                        repo.components.deployments,
                        new Set(repo.deployments.map((d) => d.environment))
                          .size,
                      )}
                      note="With reported deployments"
                    />
                    <MetricPanel
                      icon={ShieldAlert}
                      label="Security alerts"
                      value={evidenceCount(
                        repo.components.advisories,
                        repo.advisories.length,
                      )}
                      note="Available Dependabot records"
                    />
                  </div>
                )}
                {tab === "Overview" &&
                  Object.entries(repo.components).map(([label, status]) => (
                    <EvidenceStatus key={label} label={label} status={status} />
                  ))}
                {repo.notes.length > 0 && (
                  <details className="coverage">
                    <summary>Source availability & coverage</summary>
                    {repo.notes.map((note, i) => (
                      <p key={i}>{note}</p>
                    ))}
                  </details>
                )}
                {tab === "Overview" ? (
                  <section
                    aria-label="Release summary"
                    className="repo-summary"
                  >
                    {(
                      [
                        [
                          "Latest published release",
                          repo.releases[0],
                          false,
                          repo.components.releases,
                        ],
                        [
                          "Upcoming release",
                          repo.upcoming,
                          true,
                          repo.components.upcoming,
                        ],
                      ] as const
                    ).map(([label, report, upcoming, status]) => (
                      <article className="setting-card" key={label}>
                        <div className="eyebrow">{label}</div>
                        {report ? (
                          <h2>
                            <ObjectLink
                              kind="release"
                              href={releaseHref(
                                repo.name,
                                report.release.tag,
                                upcoming,
                              )}
                            >
                              {report.release.tag}
                            </ObjectLink>
                          </h2>
                        ) : (
                          <p className="muted">
                            {status.state !== "Fresh"
                              ? "Release data unavailable"
                              : upcoming
                                ? "No branch candidate"
                                : "No published releases"}
                          </p>
                        )}
                      </article>
                    ))}
                  </section>
                ) : tab === "Releases" ? (
                  <div className="release-main">
                    <div className="section-heading">
                      <h2>
                        <Rocket size={17} /> Upcoming release
                      </h2>
                      <span className="badge">Branch candidate</span>
                    </div>
                    <EvidenceStatus
                      label="Upcoming candidate"
                      status={repo.components.upcoming}
                    />
                    {repo.upcoming ? (
                      <>
                        <ReleaseCard
                          visibleWork={visibleWork}
                          report={repo.upcoming}
                          repo={repo}
                          snapshot={snapshot}
                          upcoming
                        />
                        <details className="setting-card">
                          <summary>
                            Dependency changes since latest release{" "}
                            <span className="count">
                              {repo.changes?.length ?? "—"}
                            </span>
                          </summary>
                          {repo.changes === null ? (
                            <p className="muted">
                              Dependency changes unavailable: fresh inventories
                              and release baselines required.
                            </p>
                          ) : repo.changes.length ? (
                            repo.changes.map((change, i) => (
                              <p className="dependency-change" key={i}>
                                {change}
                              </p>
                            ))
                          ) : (
                            <p className="muted">
                              No observed dependency changes.
                            </p>
                          )}
                        </details>
                        {repo.releases[0] && (
                          <div className="unreleased-fixes">
                            {repo.advisories.map((advisory, i) =>
                              repo.upcoming!.exposure[i] === "Unaffected" &&
                              repo.releases[0].exposure[i] === "Affected" ? (
                                <div key={i}>
                                  <CheckCircle2 size={15} />
                                  <ObjectLink
                                    kind="advisory"
                                    href={scopeHref(
                                      "GitHub",
                                      repo.name,
                                      [],
                                      nodeId(
                                        "advisory",
                                        repo.name,
                                        advisory.id,
                                        advisory.package,
                                      ),
                                    )}
                                  >
                                    {advisory.id} · {advisory.package}
                                  </ObjectLink>
                                  <span>Verified fix awaiting release</span>
                                </div>
                              ) : null,
                            )}
                          </div>
                        )}
                      </>
                    ) : repo.components.upcoming.state === "Fresh" ? (
                      <p className="muted">
                        No upcoming release candidate available.
                      </p>
                    ) : null}
                    <div className="section-heading">
                      <h2>
                        <Box size={17} /> Published releases
                      </h2>
                      <span className="count">
                        {evidenceCount(
                          repo.components.releases,
                          repo.releases.length,
                        )}
                      </span>
                    </div>
                    <EvidenceStatus
                      label="Published releases"
                      status={repo.components.releases}
                    />
                    {!repo.releases.length &&
                      repo.components.releases.state === "Fresh" && (
                        <p className="muted">No published releases.</p>
                      )}
                    {repo.releases.map((report) => (
                      <ReleaseCard
                        visibleWork={visibleWork}
                        key={report.release.tag}
                        report={report}
                        repo={repo}
                        snapshot={snapshot}
                      />
                    ))}
                  </div>
                ) : tab === "Environments" ? (
                  <section aria-label="Environments">
                    <EvidenceStatus
                      label="Deployment attempts"
                      status={repo.components.deployments}
                    />
                    <div className="environment-grid">
                      {[
                        ...new Set(repo.deployments.map((d) => d.environment)),
                      ].map((name) => {
                        const deployment = repo.deployments.find(
                          (d) => d.environment === name,
                        )!;
                        const report = repo.releases.find(
                          (r) =>
                            r.release.inventory.status.state === "Fresh" &&
                            r.release.inventory.value.commit === deployment.sha,
                        );
                        return (
                          <article
                            className="setting-card environment"
                            key={name}
                          >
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
                                value={deployment.state || "Unknown"}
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
                                        [
                                          nodeId(
                                            "environment",
                                            repo.name,
                                            name,
                                          ),
                                        ],
                                        deploymentId(repo.name, deployment),
                                      )
                                }
                              >
                                {report?.release.tag || deployment.reference}
                              </ObjectLink>
                            </h2>
                            <div className="attempt-meta">
                              <time dateTime={deployment.created_at}>
                                <Timer size={13} />{" "}
                                {new Date(
                                  deployment.created_at,
                                ).toLocaleString()}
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
                                      report.exposure.filter(
                                        (e) => e === "Affected",
                                      ).length,
                                    )}{" "}
                                    affected alert records
                                  </span>
                                  <span>
                                    {evidenceCount(
                                      repo.components.advisories,
                                      report.exposure.filter(
                                        (e) => e === "Unknown",
                                      ).length,
                                    )}{" "}
                                    unknown
                                  </span>
                                </div>
                              </>
                            ) : (
                              <p className="muted">
                                No exact release-commit match. Release exposure
                                is unknown.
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
                            <details>
                              <summary>Deployment history</summary>
                              {repo.deployments
                                .filter((d) => d.environment === name)
                                .map((d) => (
                                  <div
                                    className="deployment-row"
                                    key={deploymentId(repo.name, d)}
                                  >
                                    <ObjectLink
                                      kind="deployment"
                                      href={scopeHref(
                                        "GitHub",
                                        repo.name,
                                        [
                                          nodeId(
                                            "environment",
                                            repo.name,
                                            name,
                                          ),
                                        ],
                                        deploymentId(repo.name, d),
                                      )}
                                    >
                                      {d.reference}
                                    </ObjectLink>{" "}
                                    <StatusChip
                                      domain="deployment"
                                      value={d.state || "Unknown"}
                                      compact
                                    />{" "}
                                    <time dateTime={d.created_at}>
                                      {new Date(d.created_at).toLocaleString()}
                                    </time>
                                  </div>
                                ))}
                            </details>
                          </article>
                        );
                      })}
                      {!repo.deployments.length &&
                        repo.components.deployments.state === "Fresh" && (
                          <Empty
                            icon={<Waypoints size={28} />}
                            title="No deployment records yet."
                          >
                            Deployment records come from GitHub environments.
                            <br />A passing CI workflow alone is not a
                            deployment.
                          </Empty>
                        )}
                    </div>
                  </section>
                ) : (
                  <div className="security-section">
                    <div className="section-heading">
                      <h2>
                        <ShieldAlert size={17} /> Security advisories
                      </h2>
                      <span className="count">
                        {evidenceCount(
                          repo.components.advisories,
                          repo.advisories.length,
                        )}
                      </span>
                    </div>
                    <EvidenceStatus
                      label="Advisories"
                      status={repo.components.advisories}
                    />
                    <EvidenceStatus
                      label="Published release evidence"
                      status={repo.components.releases}
                    />
                    {repo.advisories.map((advisory, index) => (
                      <details
                        className="advisory-row"
                        key={`${advisory.id}:${index}`}
                      >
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
                              Latest release ·{" "}
                              {repo.releases[0]?.release.tag || "—"}
                            </small>
                            <StatusChip
                              domain="security"
                              value={
                                repo.releases[0]?.exposure[index] || "Unknown"
                              }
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
                              nodeId(
                                "advisory",
                                repo.name,
                                advisory.id,
                                advisory.package,
                              ),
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
                              <strong>
                                {advisory.patched_version || "Unknown"}
                              </strong>
                            </span>
                            <span>
                              First fixed repository release
                              <strong>
                                <ObjectLink
                                  kind="release"
                                  href={
                                    repo.fixes[index]
                                      ? releaseHref(
                                          repo.name,
                                          repo.fixes[index]!,
                                        )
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
                            {repo.releases.map((report) => (
                              <span key={report.release.tag}>
                                <ObjectLink
                                  kind="release"
                                  href={releaseHref(
                                    repo.name,
                                    report.release.tag,
                                  )}
                                >
                                  {report.release.tag}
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
                          Check source availability above. This is not a
                          complete historical vulnerability scan.
                        </Empty>
                      )}
                  </div>
                )}
              </div>
            </>
          )}
        </>
      )}
    </section>
  );
}

function ReleaseCard({
  report,
  visibleWork,
  repo,
  snapshot,
  upcoming = false,
}: {
  report: ReleaseReport;
  visibleWork: Set<string> | null;
  repo: DeliveryReport;
  snapshot: Snapshot;
  upcoming?: boolean;
}) {
  const release = report.release;
  const included = visibleWork
    ? release.pull_requests.value.filter((id) => visibleWork.has(id))
    : release.pull_requests.value;
  const key = releaseId(repo.name, release.tag, upcoming);
  const depHref = (d: Parameters<typeof dependencyId>[1]) =>
    scopeHref("GitHub", repo.name, [key], dependencyId(key, d));
  const [graph, setGraph] = useState(false);
  return (
    <details
      className={`release-card ${upcoming ? "upcoming" : ""}`}
      open={upcoming || undefined}
    >
      <summary>
        <div className="release-icon">
          {upcoming ? <Rocket size={18} /> : <Package size={18} />}
        </div>
        <div>
          <strong>
            <ObjectLink
              href={releaseHref(repo.name, release.tag, upcoming)}
              kind="release"
            >
              {release.tag}
            </ObjectLink>
          </strong>
          <small>
            {upcoming
              ? "Changes already on the release branch"
              : release.published_at
                ? new Date(release.published_at).toLocaleDateString(undefined, {
                    year: "numeric",
                    month: "short",
                    day: "numeric",
                  })
                : "Publication date unknown"}
          </small>
        </div>
        <span className="badge">
          {evidenceCount(
            release.pull_requests.status,
            release.pull_requests.value.length,
          )}{" "}
          PRs
        </span>
        {release.inventory.status.state !== "Fresh" && (
          <span className="badge amber">
            {release.inventory.status.state === "Failed"
              ? "Inventory unavailable / stale"
              : "Inventory not fetched"}
          </span>
        )}
        <span className="release-chevron">⌄</span>
      </summary>
      <div className="release-content">
        <EvidenceStatus
          label="Commit resolution"
          status={release.resolved_commit.status}
        />
        <EvidenceStatus
          label="Dependency inventory"
          status={release.inventory.status}
        />
        <EvidenceStatus
          label="Included work"
          status={release.pull_requests.status}
        />
        {safeUrl(release.url) && (
          <a href={safeUrl(release.url)} target="_blank" rel="noreferrer">
            View source release
            <ArrowUpRight size={12} />
          </a>
        )}
        <code className="commit-sha">
          Resolved commit:{" "}
          <ObjectLink
            kind="commit"
            href={commitHref(repo.name, release.resolved_commit.value.sha)}
          >
            {release.resolved_commit.value.sha || "unavailable"}
          </ObjectLink>
        </code>
        <p className="field-help">
          Inventory commit:{" "}
          <ObjectLink
            kind="commit"
            href={commitHref(repo.name, release.inventory.value.commit)}
          >
            {release.inventory.value.commit || "unavailable"}
          </ObjectLink>
        </p>
        {release.notes.map((note, i) => (
          <p className="field-help" key={i}>
            {note}
          </p>
        ))}
        <h4>Included work</h4>
        {visibleWork &&
          !included.length &&
          release.pull_requests.value.length > 0 && (
            <p className="muted">
              No included work matches the selected developer.
            </p>
          )}
        {included.map((id) => {
          const item = snapshot.items.find((i) => i.id === id);
          const ticketIds = snapshot.edges
            .filter(
              (e) =>
                e.relation === "Implements" && (e.from === id || e.to === id),
            )
            .map((e) => (e.from === id ? e.to : e.from));
          return (
            <div className="included-work" key={id}>
              {item ? (
                <ObjectLink
                  href={`#/items/${encodeURIComponent(id)}`}
                  kind="pr"
                >
                  {item.title} <small>{item.key}</small>
                </ObjectLink>
              ) : (
                <p>{id} · outside cached PR window</p>
              )}
              {snapshot.items
                .filter((i) => ticketIds.includes(i.id) && i.kind === "Ticket")
                .map((ticket) => (
                  <div className="included-ticket" key={ticket.id}>
                    ↳{" "}
                    <ObjectLink
                      kind="ticket"
                      href={`#/items/${encodeURIComponent(ticket.id)}`}
                    >
                      {ticket.key} {ticket.title}
                    </ObjectLink>
                  </div>
                ))}
            </div>
          );
        })}
        {!release.pull_requests.value.length &&
          release.pull_requests.status.state === "Fresh" && (
            <p className="muted">
              No associated PRs available in this comparison.
            </p>
          )}
        <details>
          <summary>
            Internal packages{" "}
            <span className="count">{report.internal.length}</span>
          </summary>
          {report.internal.map((link, i) => (
            <p key={i}>
              <ObjectLink kind="package" href={depHref(link.dependency)}>
                {link.dependency.name} {link.dependency.version}
              </ObjectLink>{" "}
              →{" "}
              {link.repositories.map((name) => (
                <ObjectLink key={name} kind="repo" href={repoHref(name)}>
                  {name}
                </ObjectLink>
              ))}
              {link.repositories.length > 1 && " (ambiguous identity)"}
            </p>
          ))}
        </details>
        <details>
          <summary>
            Dependency evidence{" "}
            <span className="count">
              {release.inventory.value.dependencies.length}
            </span>
          </summary>
          <button
            className="button"
            aria-expanded={graph}
            onClick={() => setGraph(!graph)}
          >
            Package dependency graph
          </button>
          {graph && (
            <Suspense fallback={<Spinner />}>
              <PackageGraph
                release={release}
                repo={repo.name}
                snapshot={snapshot}
              />
            </Suspense>
          )}
          <div>
            <Table aria-label="Delivery evidence">
              <thead>
                <tr>
                  <th scope="col">Package / submodule</th>
                  <th scope="col">Version</th>
                  <th scope="col">Evidence</th>
                </tr>
              </thead>
              <tbody>
                {release.inventory.value.dependencies.map((d, i) => (
                  <tr key={i}>
                    <td>
                      <ObjectLink kind="package" href={depHref(d)}>
                        {d.name}
                      </ObjectLink>
                      <small>{d.ecosystem}</small>
                    </td>
                    <td>
                      <code>{d.version}</code>
                      <small>
                        {d.resolved ? "Resolved" : "Declared / identity hint"}
                      </small>
                    </td>
                    <td>{d.evidence}</td>
                  </tr>
                ))}
              </tbody>
            </Table>
          </div>
        </details>
        <details>
          <summary>Security exposure</summary>
          {repo.advisories.map((advisory, i) => (
            <p key={i}>
              <StatusChip
                domain="security"
                value={report.exposure[i]}
                compact
              />{" "}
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
            </p>
          ))}
          {!repo.advisories.length && (
            <p className="muted">No advisory records available.</p>
          )}
        </details>
      </div>
    </details>
  );
}
