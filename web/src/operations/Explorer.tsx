import { DataTable, useColumns } from "../components/collection/DataTable";
import { Pagination } from "../components/collection/Pagination";
import CollectionToolbar from "../components/collection/CollectionToolbar";
import { ChoiceGroup } from "../components/primitives/controls";
import { useResource } from "../useResource";
import { request } from "../api";
import { StatusChip } from "../components/domain/StatusChip";
import { repoHref, scopeHref } from "../objectLinks";
import { Section, Line } from "../entities/Layout";
import { Link2, Network, ArrowRight, ArrowLeft } from "lucide-react";
import {
  Loading,
  ResourceStatus,
} from "../components/primitives/ResourceStatus";
import { Inspector } from "../components/workspace/Inspector";
import { ManifestLink, Observation } from "../delivery/EvidenceStatus";
import ViewTabs from "../components/collection/ViewTabs";
import { itemRoute, patchRoute, updateRoute } from "../navigation";
import {
  graphHref,
  type Context,
  type Graph,
  type Entity,
  type Link,
} from "./contracts";
import { lazy, Suspense } from "react";
const NetworkCanvas = lazy(() => import("./NetworkCanvas"));

const identity = (e: Link) =>
  JSON.stringify([e.from, e.to, e.relation, e.evidence]);
function destination(n: Entity) {
  if (["PR", "Issue"].includes(n.kind))
    return "#" + itemRoute({ context: "current", id: n.id });
  if (!n.repo) return graphHref(n.id);
  if (n.kind === "Deployment") return scopeHref("GitHub", n.repo, [], n.id);
  if (n.kind === "Release" || n.kind === "Candidate")
    return scopeHref("GitHub", n.repo, [n.id]);
  return repoHref(n.repo);
}
export function Explorer({
  path,
  params,
  version,
  change,
  page,
  select,
  search,
  data,
}: Context) {
  const blockers = path === "/blockers";
  const root = params.get("root") || "",
    perspective = blockers
      ? "blockers"
      : params.get("perspective") || "services";
  const target = params.get("target") || "",
    direction = params.get("direction") || "both",
    depth = params.get("depth") || "2";
  const table =
    (params.get("view") || (blockers ? "table" : "graph")) === "table";
  const query = new URLSearchParams({
    root,
    perspective,
    direction,
    depth,
    target,
    page: String(page),
    q: params.get("q") || "",
    relation: params.get("relation") || "",
  });
  const resource = useResource(
    query.toString(),
    version,
    (signal) =>
      request<Graph>(`dependencies?${query}`, undefined, "GET", signal),
    params.has("q") ? 150 : 0,
  );
  const { data: g, loading, error } = resource;
  const nodes = new Map(g?.nodes.map((n) => [n.id, n]));
  const id = params.get("inspect") || "";
  const inspect = (inspect: string) => change({ inspect, page: String(page) });
  const node = nodes.get(id),
    edge = g?.edges.find((e) => identity(e) === id);
  const focus = (id: string) =>
    change({ root: id, target: "", q: "", relation: "" });
  const entity = (n: Entity, origin = false) => (
    <Section
      icon={origin ? ArrowRight : ArrowLeft}
      title={n.kind}
      action={
        <a href={destination(n)}>
          {n.repo || ["PR", "Issue"].includes(n.kind)
            ? "Open full page"
            : "Explore links"}
        </a>
      }
    >
      <Line note={n.detail}>
        <strong>{n.label}</strong>
      </Line>
      <div className="ops-actions">
        {["PR", "Issue"].includes(n.kind) && (
          <button className="button" onClick={() => select(n.id)}>
            Inspect work
          </button>
        )}
        {n.repo && n.kind !== "Service" && (
          <a href={repoHref(n.repo)}>{n.repo}</a>
        )}
        {root !== n.id && (
          <button className="button" onClick={() => focus(n.id)}>
            Focus here
          </button>
        )}
        {root && root !== n.id && (
          <button
            className="button"
            onClick={() => change({ target: n.id, q: "" })}
          >
            Show path
          </button>
        )}
        {perspective !== "all" && destination(n) !== graphHref(n.id) && (
          <a href={graphHref(n.id)}>All relationships →</a>
        )}
      </div>
    </Section>
  );
  const evidence = (e: Link) => (
    <Section
      icon={Link2}
      title={e.relation}
      action={<StatusChip domain="delivery" compact value={e.status} />}
    >
      {e.cycle && <span className="cycle">Cycle</span>}
      <p>{e.evidence}</p>
      {e.manifest ? (
        <>
          <ManifestLink {...e.manifest} />
          <Observation
            label="Inventory"
            status={{ state: "Fresh", observed_at: e.manifest.observed_at }}
          />
          <p className="muted small">
            A package identity match does not establish a release requirement.
          </p>
        </>
      ) : (
        <p className="muted small">
          Workspace snapshot:{" "}
          {data.data.snapshot.synced_at
            ? new Date(data.data.snapshot.synced_at).toLocaleString()
            : "Unavailable"}
        </p>
      )}
      {e.relation === "Attempt" && (
        <p>Deployment attempts do not verify live traffic.</p>
      )}
    </Section>
  );
  const columns = useColumns<Link>(path, [
    {
      id: "from",
      label: blockers ? "Blocked work" : "From",
      cell: (e) => (
        <button className="service-name">{nodes.get(e.from)?.label}</button>
      ),
    },
    {
      id: "relation",
      label: blockers ? "Requirement" : "Relationship",
      cell: (e) => (
        <>
          {e.relation} {e.cycle && <span className="cycle">Cycle</span>}
        </>
      ),
    },
    {
      id: "to",
      label: blockers ? "Waiting on" : "To",
      cell: (e) => nodes.get(e.to)?.label,
    },
    {
      id: "status",
      label: "State",
      cell: (e) => <StatusChip domain="delivery" compact value={e.status} />,
    },
    {
      id: "evidence",
      label: "Evidence",
      className: "ops-proof",
      cell: (e) => e.evidence,
    },
  ]);
  const defaults: Record<string, string> = {
    perspective: "services",
    root: "",
    target: "",
    relation: "",
    direction: "both",
    depth: "2",
  };
  const activeFilters = Object.keys(defaults)
    .filter((k) => params.get(k) && params.get(k) !== defaults[k])
    .map((k) => {
      const value = params.get(k)!;
      return {
        label: `${k}: ${nodes.get(value)?.label ?? value}`,
        clear: () =>
          change({
            [k]: "",
            ...(k === "root" ? { target: "", direction: "", depth: "" } : {}),
          }),
      };
    });
  return (
    <>
      <CollectionToolbar
        leading={
          <ViewTabs
            label="Dependency view"
            options={["Graph", "Table"]}
            view={table ? "Table" : "Graph"}
            change={(v) => patchRoute({ view: v.toLowerCase() })}
          />
        }
        search={search}
        loading={loading}
        activeFilters={activeFilters}
        clearFilters={() =>
          change({
            q: "",
            perspective: "",
            root: "",
            target: "",
            relation: "",
            depth: "",
            direction: "",
          })
        }
        display={table && columns.menu}
        filters={
          <>
            {!blockers && (
              <ChoiceGroup
                label="Perspective"
                values={[
                  ["services", "Services"],
                  ["packages", "Packages"],
                  ["work", "Work"],
                  ["all", "All relationships"],
                ]}
                value={perspective}
                change={(perspective) =>
                  change({ perspective, root: "", target: "", relation: "" })
                }
              />
            )}
            <ChoiceGroup
              label="Focus"
              values={[
                ["", "All nodes"],
                ...[
                  ...new Map(
                    [...(g?.roots || []), ...nodes.values()].map((n) => [
                      n.id,
                      n,
                    ]),
                  ).values(),
                ].map((n) => [n.id, n.label] as [string, string]),
              ]}
              value={root}
              change={focus}
            />
            {root && (
              <>
                <ChoiceGroup
                  label="Traversal direction"
                  values={[
                    ["both", "Both directions"],
                    ["upstream", "Outgoing"],
                    ["downstream", "Incoming"],
                  ]}
                  value={direction}
                  change={(direction) => change({ direction, target: "" })}
                />
                <ChoiceGroup
                  label="Traversal depth"
                  values={["1", "2", "3", "4", "6", "8", "12"].map((n) => [
                    n,
                    `${n} hop${n === "1" ? "" : "s"}`,
                  ])}
                  value={depth}
                  change={(depth) => change({ depth })}
                />
              </>
            )}
            <ChoiceGroup
              label="Relationship"
              values={[
                ["", "All link types"],
                ["Cycles", "Cycles only"],
                ...(g?.relations || []),
              ]}
              value={params.get("relation") || ""}
              change={(relation) => change({ relation, target: "" })}
            />
          </>
        }
      />
      <ResourceStatus resource={resource} label="dependencies" />
      <div className="ops-split">
        <div className="ops-content">
          {!g ? null : g.edges.length ? (
            table ? (
              <DataTable
                label="Dependency links"
                columns={columns}
                rows={g.edges}
                record={(e) => ({
                  id: identity(e),
                  identifier: `${e.from} → ${e.to}`,
                  inspect: () => inspect(identity(e)),
                  selected: e === edge,
                  href:
                    "#" +
                    updateRoute(path, params, {
                      view: "graph",
                      inspect: identity(e),
                    }),
                  actions: [
                    { label: "Focus on origin", run: () => focus(e.from) },
                    { label: "Focus on destination", run: () => focus(e.to) },
                  ],
                })}
              />
            ) : (
              <Suspense fallback={<Loading label="graph" />}>
                <NetworkCanvas
                  graph={g}
                  record={(n) => ({
                    id: n.id,
                    identifier: n.label,
                    selected: n === node,
                    inspect: () => inspect(n.id),
                    href: destination(n),
                    actions: [{ label: "Focus here", run: () => focus(n.id) }],
                  })}
                  edge={(i) => inspect(identity(g.edges[i]))}
                />
              </Suspense>
            )
          ) : (
            !error && (
              <div className="ops-empty" role="status">
                <strong>No matching relationships</strong>
                <p>
                  Try a different scope or traversal depth. Missing evidence can
                  leave gaps.
                </p>
              </div>
            )
          )}
        </div>
        {(node || edge) && !params.has("item") && (
          <Inspector
            title={node?.label || "Relationship evidence"}
            close={() => inspect("")}
          >
            <div className="entity-stack">
              {node && (
                <>
                  {entity(node, true)}
                  <Section title="Visible links" icon={Network}>
                    {g?.edges
                      .filter((e) => e.from === id || e.to === id)
                      .map((e, i) => (
                        <button
                          className="node-link"
                          key={i}
                          onClick={() => inspect(identity(e))}
                        >
                          {e.from === id ? "→" : "←"} {e.relation} ·{" "}
                          {nodes.get(e.from === id ? e.to : e.from)?.label}
                        </button>
                      ))}
                  </Section>
                </>
              )}
              {edge && (
                <>
                  {evidence(edge)}
                  {entity(nodes.get(edge.from)!, true)}
                  {entity(nodes.get(edge.to)!)}
                </>
              )}
            </div>
          </Inspector>
        )}
      </div>
      <Pagination
        label="dependency"
        unit="links"
        total={g?.total ?? 0}
        page={page}
        change={(p) => change({ page: String(p) })}
      />
    </>
  );
}
