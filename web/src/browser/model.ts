import type {
  AppState,
  DeliveryReport,
  EvidenceState,
  Item,
  ReleaseReport,
} from "../types";
import { evidenceLabel } from "../delivery/EvidenceStatus";
import {
  nodeId as id,
  releaseId as releaseKey,
  deploymentId,
  dependencyId,
} from "../objectLinks";
import { releaseHref, commitHref } from "../objectLinks";

function availability(...states: EvidenceState[]) {
  const warnings = states.filter((s) => s.state !== "Fresh").map(evidenceLabel);
  return warnings.length ? ` · ${warnings.join(" · ")}` : "";
}

export interface BrowserNode {
  id: string;
  title: string;
  kind:
    | "Service"
    | "Repository"
    | "Project"
    | "Team"
    | "Release"
    | "Environment"
    | "Deployment"
    | "Dependency"
    | "Security advisory"
    | "Ticket"
    | "Pull request";
  group: string;
  subtitle: string;
  facts: {
    label: string;
    value: string | number;
    href?: string;
    linkKind?: "release" | "commit";
  }[];
  children: string[];
  target:
    | { type: "work"; id: string }
    | { type: "browse" }
    | { type: "detail" };
  repository?: string;
  url?: string;
}
const fact = (
  label: string,
  value: string | number,
  href?: string,
  linkKind?: "release" | "commit",
) => ({ label, value, href, linkKind });

/** Presentation tree over the canonical cached work and server delivery reports. */
export function browserTree(data: AppState, reports: DeliveryReport[]) {
  const nodes = new Map<string, BrowserNode>();
  const byId = new Map(data.data.snapshot.items.map((item) => [item.id, item]));
  const byScope = new Map<string, Item[]>();
  const byRepo = new Map(reports.map((report) => [report.name, report]));
  const implementations = new Map<string, string[]>();
  for (const item of data.data.snapshot.items) {
    const key = `${item.source}:${item.scope}`;
    const items = byScope.get(key) || [];
    items.push(item);
    byScope.set(key, items);
  }
  for (const edge of data.data.snapshot.edges)
    if (edge.relation === "Implements") {
      for (const [from, to] of [
        [edge.from, edge.to],
        [edge.to, edge.from],
      ]) {
        if (!byId.has(to)) continue;
        const links = implementations.get(from) || [];
        links.push(to);
        implementations.set(from, links);
      }
    }
  const add = (node: BrowserNode) => {
    nodes.set(node.id, node);
    return node.id;
  };
  const work = (item: Item) =>
    add({
      id: id("work", item.id),
      title: item.title,
      kind: item.kind === "Ticket" ? "Ticket" : "Pull request",
      group: item.stage === "InProgress" ? "In progress" : item.stage,
      subtitle: item.key,
      children: [],
      target: { type: "work", id: item.id },
      facts: [
        fact("Status", item.source_status),
        fact("People", item.people.join(", ") || "Unassigned"),
        fact("CI", item.ci || "Unknown"),
        fact(
          "Updated",
          item.updated_at
            ? new Date(item.updated_at).toLocaleDateString()
            : "Unknown",
        ),
      ],
    });
  data.data.snapshot.items.forEach(work);
  const roots: string[] = [];
  for (const source of ["GitHub", "Jira", "Linear"] as const) {
    const scopes =
      source === "GitHub"
        ? data.settings.config.repositories
        : source === "Jira"
          ? (data.settings.config.jira?.projects ?? [])
          : (data.settings.config.linear?.teams ?? []);
    const items = data.data.snapshot.items.filter(
      (item) => item.source === source,
    );
    const scopeKind =
      source === "GitHub"
        ? "Repository"
        : source === "Jira"
          ? "Project"
          : "Team";
    const children: string[] = [];
    for (const scope of scopes) {
      const scoped = byScope.get(`${source}:${scope}`) || [];
      const report = source === "GitHub" ? byRepo.get(scope) : undefined;
      const scopeChildren = scoped.map((item) => id("work", item.id));
      const releaseNode = (entry: ReleaseReport, upcoming: boolean) => {
        const release = entry.release;
        const collection =
          report!.components[upcoming ? "upcoming" : "releases"];
        const warning = availability(
          collection,
          release.resolved_commit.status,
          release.inventory.status,
          release.pull_requests.status,
        );
        const releaseId = releaseKey(scope, release.tag, upcoming);
        const included = release.pull_requests.value.flatMap((key) => {
          const item = byId.get(key);
          if (!item) return [];
          const linked = implementations.get(key) || [];
          return [id("work", key), ...linked.map((key) => id("work", key))];
        });
        const dependencies = release.inventory.value.dependencies.map(
          (dependency) =>
            add({
              id: dependencyId(releaseId, dependency),
              target: { type: "detail" },
              title: dependency.name,
              subtitle: `${dependency.ecosystem} · ${dependency.version}${availability(collection, release.inventory.status)}`,
              kind: "Dependency",
              group: dependency.resolved
                ? "Resolved dependencies"
                : "Unresolved dependencies",
              children: [],
              facts: [
                fact("Release evidence", evidenceLabel(collection)),
                fact(
                  "Inventory status",
                  evidenceLabel(release.inventory.status),
                ),
                fact(
                  "Inventory commit",
                  release.inventory.value.commit || "Unknown",
                  commitHref(scope, release.inventory.value.commit),
                  "commit",
                ),
                fact("Version", dependency.version),
                fact("Ecosystem", dependency.ecosystem),
                fact("Evidence", dependency.evidence),
                fact(
                  "Resolution",
                  dependency.resolved ? "Resolved" : "Unresolved",
                ),
              ],
            }),
        );
        return add({
          id: releaseId,
          title: release.tag,
          subtitle:
            (upcoming ? "Upcoming branch candidate" : "Published release") +
            warning,
          kind: "Release",
          target: { type: "browse" },
          group: upcoming ? "Upcoming" : "Releases",
          children: [...new Set([...included, ...dependencies])],
          repository: scope,
          url: release.url,
          facts: [
            fact("Release evidence", evidenceLabel(collection)),
            fact(
              "Commit resolution",
              evidenceLabel(release.resolved_commit.status),
            ),
            fact("Included PRs", release.pull_requests.value.length),
            fact(
              "Included work status",
              evidenceLabel(release.pull_requests.status),
            ),
            fact("Inventory status", evidenceLabel(release.inventory.status)),
            fact("Dependencies", release.inventory.value.dependencies.length),
            fact(
              "Inventory commit",
              release.inventory.value.commit.slice(0, 12) || "Unknown",
              commitHref(scope, release.inventory.value.commit),
              "commit",
            ),
            fact(
              "Resolved commit",
              release.resolved_commit.value.sha || "Unknown",
              commitHref(scope, release.resolved_commit.value.sha),
              "commit",
            ),
            fact(
              "Published",
              release.published_at
                ? new Date(release.published_at).toLocaleDateString()
                : "Not published",
            ),
            fact(
              "Affected alerts",
              entry.exposure.filter((e) => e === "Affected").length,
            ),
            fact("Coverage", release.notes.join(" · ") || "Fetched evidence"),
          ],
        });
      };
      if (report) {
        const releases = report.releases.map((entry) =>
          releaseNode(entry, false),
        );
        scopeChildren.push(...releases);
        if (report.upcoming)
          scopeChildren.push(releaseNode(report.upcoming, true));
        for (const environment of new Set(
          report.deployments.map((d) => d.environment),
        )) {
          const deployments = report.deployments.filter(
            (d) => d.environment === environment,
          );
          const latest = deployments[0];
          const history = deployments.map((deployment) => {
            const matching = report.releases.find(
              (r) =>
                r.release.inventory.status.state === "Fresh" &&
                r.release.inventory.value.commit === deployment.sha,
            );
            return add({
              // Old persisted observations lack source IDs. Their immutable fields
              // provide a stable identity until the next source refresh.
              id: deploymentId(scope, deployment),
              target: { type: matching ? "browse" : "detail" },
              title: deployment.reference || deployment.sha.slice(0, 12),
              kind: "Deployment",
              group: deployment.state || "Unknown",
              subtitle:
                (deployment.created_at
                  ? new Date(deployment.created_at).toLocaleString()
                  : "Unknown date") +
                availability(report.components.deployments),
              children: matching
                ? [id("release", scope, "published", matching.release.tag)]
                : [],
              url: deployment.url,
              facts: [
                fact(
                  "Deployment evidence",
                  evidenceLabel(report.components.deployments),
                ),
                fact("Environment", environment),
                fact("State", deployment.state || "Unknown"),
                fact(
                  "Commit",
                  deployment.sha,
                  commitHref(scope, deployment.sha),
                  "commit",
                ),
                fact(
                  "Release",
                  matching?.release.tag || "No exact commit match",
                  matching && releaseHref(scope, matching.release.tag),
                  "release",
                ),
              ],
            });
          });
          scopeChildren.push(
            add({
              id: id("environment", scope, environment),
              title: environment,
              kind: "Environment",
              target: { type: "browse" },
              group: "Environments",
              subtitle:
                "Latest reported deployment" +
                availability(report.components.deployments),
              children: history,
              repository: scope,
              facts: [
                fact(
                  "Deployment evidence",
                  evidenceLabel(report.components.deployments),
                ),
                fact("Reference", latest.reference),
                fact("State", latest.state || "Unknown"),
                fact("Attempts", deployments.length),
                fact(
                  "Commit",
                  latest.sha.slice(0, 12),
                  commitHref(scope, latest.sha),
                  "commit",
                ),
              ],
            }),
          );
        }
        for (const advisory of report.advisories) {
          scopeChildren.push(
            add({
              id: id("advisory", scope, advisory.id, advisory.package),
              title: advisory.id,
              subtitle:
                advisory.package + availability(report.components.advisories),
              kind: "Security advisory",
              target: { type: "detail" },
              group: "Security",
              children: [],
              url: advisory.url,
              facts: [
                fact(
                  "Advisory evidence",
                  evidenceLabel(report.components.advisories),
                ),
                fact("Severity", advisory.severity),
                fact("State", advisory.state),
                fact("Vulnerable range", advisory.vulnerable_range),
                fact("Patched version", advisory.patched_version || "Unknown"),
              ],
            }),
          );
        }
      }
      children.push(
        add({
          id: id("scope", source, scope),
          title: scope,
          kind: scopeKind,
          target: { type: "browse" },
          group: scopeKind === "Repository" ? "Repositories" : `${scopeKind}s`,
          subtitle:
            source +
            (report ? availability(...Object.values(report.components)) : ""),
          children: scopeChildren,
          repository: source === "GitHub" ? scope : undefined,
          facts: [
            fact("Work items", scoped.length),
            fact("Active", scoped.filter((i) => i.stage !== "Done").length),
            fact(
              "In review",
              scoped.filter((i) => i.stage === "Review").length,
            ),
            ...(source === "GitHub"
              ? [
                  fact(
                    "Latest release",
                    report?.releases[0]?.release.tag || "Not fetched",
                    report?.releases[0] &&
                      releaseHref(scope, report.releases[0].release.tag),
                    "release",
                  ),
                  ...Object.entries(report?.components ?? {}).map(
                    ([label, status]) =>
                      fact(`${label} evidence`, evidenceLabel(status)),
                  ),
                  fact(
                    "Candidate",
                    report?.upcoming?.release.tag || "Not fetched",
                    report?.upcoming
                      ? releaseHref(scope, report.upcoming.release.tag, true)
                      : undefined,
                    "release",
                  ),
                  fact(
                    "Environments",
                    new Set(report?.deployments.map((d) => d.environment)).size,
                  ),
                ]
              : []),
          ],
        }),
      );
    }
    roots.push(
      add({
        id: id("service", source),
        title: source,
        kind: "Service",
        target: { type: "browse" },
        group: scopes.length ? "Connected services" : "Not configured",
        subtitle: `${source === "GitHub" ? "repositories" : `${scopeKind.toLowerCase()}s`} and source work`,
        children,
        facts: [
          fact(`${scopeKind}s`, scopes.length),
          fact("Work items", items.length),
          fact("Active", items.filter((i) => i.stage !== "Done").length),
          fact(
            "Last refresh",
            data.data.snapshot.synced_at
              ? new Date(data.data.snapshot.synced_at).toLocaleString()
              : "Never",
          ),
        ],
      }),
    );
  }
  return { nodes, roots };
}
