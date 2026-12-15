import { DataTable, useColumns } from "../components/collection/DataTable";
import { Pagination, pageNumber } from "../components/collection/Pagination";
import { currentParams, patchRoute, itemRoute } from "../navigation";
import { ObjectRecord } from "../components/collection/Record";
import { MarkerType, Position } from "@xyflow/react";
import GraphCanvas from "../GraphCanvas";
import CollectionToolbar, {
  facetToken,
  normalizedToken,
} from "../components/collection/CollectionToolbar";
import { queryTokens } from "../components/collection/SearchFilter";
import { stageName } from "../types";
import { Link2, GitMerge, Waypoints } from "lucide-react";
import { useEvidence } from "./evidence";
import { StatusChip } from "../components/domain/StatusChip";
import { scopeHref, nodeId, deploymentId } from "../objectLinks";
import { ResourceStatus } from "../components/primitives/ResourceStatus";
import type { AppState, Snapshot, Edge } from "../types";
const keyOf = (edge: { from: string; to: string; condition?: string | null }) =>
  JSON.stringify([edge.from, edge.to, edge.condition || null]);

const relations = {
  DependsOn: {
    type: "Dependency",
    forward: "Depends on",
    reverse: "Required by",
    color: "var(--amber)",
    icon: Waypoints,
  },
  Implements: {
    type: "Implementation",
    forward: "Implements",
    reverse: "Implemented by",
    color: "var(--blue)",
    icon: GitMerge,
  },
  Related: {
    type: "Related",
    forward: "Related to",
    reverse: "Related to",
    color: "var(--violet)",
    icon: Link2,
  },
};
const options = (values: string[]) =>
  values.map((value) => ({ value, label: value }));
export default function Relationships({
  id,
  data,
  historical,
  initial,
  fullPage,
  params,
  open,
}: {
  id: string;
  data: AppState;
  historical: boolean;
  initial: Snapshot;
  fullPage: boolean;
  params?: URLSearchParams;
  open: (id: string) => void;
}) {
  const route = currentParams();
  const view = route.get("rel.view") || (fullPage ? "Graph" : "List");
  const query = route.get("rel.q") ?? (params ? "type:Dependency" : "");
  const grouping = route.get("rel.group") || "Relationship",
    sort = route.get("rel.sort") || "Recently updated";
  const setQuery = (q: string) =>
    patchRoute({ "rel.q": q || (params ? " " : ""), "rel.page": "" }, true);
  const expanded = new Set([
    id,
    ...(params?.getAll("expand") ?? []),
    ...(route.get("rel.expand") || "")
      .split(",")
      .filter(Boolean)
      .map(decodeURIComponent),
  ]);
  const inspected = route.get("rel.edge");
  const inspectedNode = route.get("rel.node");
  const inspect = (key: string) =>
    patchRoute({ "rel.edge": key, "rel.node": "" });
  const resource = useEvidence(
    data,
    !historical && expanded.size > 1 ? [...expanded] : [],
    false,
  );
  const snapshot = resource.data ?? initial;
  const edges = snapshot.edges;
  const results = new Map(snapshot.results?.map((e) => [keyOf(e), e]));
  const items = new Map(snapshot.items.map((item) => [item.id, item]));
  const title = (key: string) => items.get(key)?.key ?? key;
  const adjacent = new Map<string, Edge[]>();
  for (const edge of edges)
    for (const key of new Set([edge.from, edge.to])) {
      if (!adjacent.has(key)) adjacent.set(key, []);
      adjacent.get(key)!.push(edge);
    }
  const depths = new Map([[id, 0]]);
  for (const [current, depth] of depths) {
    if (!expanded.has(current)) continue;
    for (const edge of adjacent.get(current) ?? []) {
      const outgoing = edge.from === current;
      const other = outgoing ? edge.to : edge.from;
      if (!depths.has(other)) depths.set(other, depth + (outgoing ? 1 : -1));
    }
  }
  const candidates = edges
    .filter((e) => depths.has(e.from) && depths.has(e.to))
    .map((edge, index) => ({ edge, key: `${keyOf(edge)}:${index}` }));
  const otherId = (e: Edge) => (e.to === id ? e.from : e.to);
  const relation = (e: Edge) =>
    relations[e.relation][e.to === id ? "reverse" : "forward"];
  const badge = (type: Edge["relation"], label: string) => {
    const { icon: Icon, color } = relations[type];
    return (
      <span className="relationship-mark" style={{ color }}>
        <Icon size={14} />
        {label}
      </span>
    );
  };
  const mark = (e: Edge) => badge(e.relation, relation(e));
  const fields = (e: Edge) => {
    const item = items.get(otherId(e));
    const result = e.relation === "DependsOn" && results.get(keyOf(e));
    return {
      type: relations[e.relation].type,
      relation: relation(e),
      kind: item ? (item.kind === "Ticket" ? "Ticket" : "PR") : "Unknown",
      stage: item ? stageName(item.stage) : "Unknown",
      status: item?.source_status || "Unknown",
      source: item?.source || "Unknown",
      scope: item?.scope || "Unknown",
      condition: e.condition || "None",
      result:
        e.relation !== "DependsOn"
          ? "Not applicable"
          : result
            ? result.met
              ? "Satisfied"
              : "Not satisfied"
            : "Unknown",
    };
  };
  const rows = candidates.map((link) => ({
    ...link,
    fields: fields(link.edge),
    item: items.get(otherId(link.edge)),
  }));
  const facets: Record<string, string[]> = {};
  for (const row of rows)
    for (const [k, v] of Object.entries(row.fields)) {
      const values = (facets[k] ??= []);
      if (!values.includes(v)) values.push(v);
    }
  const terms: string[] = [];
  const criteria = new Map<string, string[]>();
  for (const token of queryTokens(query)) {
    const t = normalizedToken(token);
    const colon = t.indexOf(":");
    if (colon > 0 && Object.hasOwn(facets, t.slice(0, colon))) {
      const field = t.slice(0, colon);
      criteria.set(field, [...(criteria.get(field) || []), t.slice(colon + 1)]);
    } else terms.push(t);
  }
  const bucket = (e: Edge) =>
    grouping === "Relationship"
      ? relation(e)
      : grouping === "Stage"
        ? fields(e).stage
        : grouping === "Scope"
          ? fields(e).scope
          : "All connections";
  const matches = rows
    .filter(({ edge, fields: f }) => {
      const text = [
        edge.evidence,
        ...[edge.from, edge.to].flatMap((k) => [title(k), items.get(k)?.title]),
        ...Object.values(f),
      ]
        .join(" ")
        .toLowerCase();
      return (
        terms.every((t) => text.includes(t)) &&
        Object.entries(f).every(
          ([k, v]) =>
            !criteria.has(k) || criteria.get(k)!.includes(v.toLowerCase()),
        )
      );
    })
    .sort((a, b) => {
      const groupOrder = bucket(a.edge).localeCompare(bucket(b.edge));
      if (groupOrder) return groupOrder;
      const name = (a.item?.title || otherId(a.edge)).localeCompare(
        b.item?.title || otherId(b.edge),
      );
      return sort === "Title"
        ? name
        : ((Date.parse(a.item?.updated_at || "") || 0) -
            (Date.parse(b.item?.updated_at || "") || 0)) *
            (sort === "Oldest update" ? 1 : -1) || name;
    });
  const page = Math.min(
    pageNumber(route.get("rel.page")),
    Math.max(0, Math.ceil(matches.length / 50) - 1),
  );
  const links = matches.slice(page * 50, page * 50 + 50);
  const visible = new Set([
    id,
    ...links.flatMap(({ edge }) => [edge.from, edge.to]),
  ]);
  const expand = (key: string) =>
    patchRoute({
      "rel.expand": [...new Set([...expanded, key])]
        .map(encodeURIComponent)
        .join(","),
      "rel.edge": "",
      "rel.node": key,
    });
  const itemHref = (key: string) =>
    "#" +
    itemRoute(
      historical
        ? { context: "history", params: route, id: key, full: true }
        : { context: "current", id: key },
    );
  const positions = new Map<number, number>();
  const nodes = [...visible].map((key) => {
    const col = depths.get(key)!;
    const row = positions.get(col) ?? 0;
    positions.set(col, row + 1);
    const item = items.get(key);
    return {
      id: key,
      position: { x: col * 360, y: row * 160 },
      sourcePosition: Position.Right,
      targetPosition: Position.Left,
      style: { width: 240 },
      data: {
        target: {
          id: key,
          identifier: title(key),
          selected: inspectedNode === key,
          inspect: () => expand(key),
          dismiss: () => inspect(""),
          href: itemHref(key),
          source: item?.url,
        },
        label: (
          <div className="graph-node">
            {key === id && <small>Current item</small>}
            <strong>{title(key)}</strong>
            <span>{item?.title ?? "External or unavailable"}</span>
            {item && (
              <StatusChip
                domain="workflow"
                stage={item.stage}
                value={item.source_status}
                compact
              />
            )}
          </div>
        ),
      },
    };
  });
  const itemLink = (key: string) =>
    items.has(key) ? (
      <button
        className="table-title"
        onClick={(e) => {
          e.stopPropagation();
          open(key);
        }}
      >
        {title(key)} · {items.get(key)!.title}
      </button>
    ) : (
      <span>{key} · External or unavailable</span>
    );
  const summary = (e: Edge) => {
    const other = otherId(e);
    const item = items.get(other);
    return (
      <>
        {e.from !== id && e.to !== id && (
          <>
            {itemLink(e.from)} {e.relation === "Related" ? "—" : "→"}{" "}
          </>
        )}
        {itemLink(other)}
        {item && (
          <StatusChip
            compact
            domain="workflow"
            stage={item.stage}
            value={item.source_status}
          />
        )}
      </>
    );
  };
  const evidence = (e: Edge) => {
    const result =
      e.relation === "DependsOn" ? results.get(keyOf(e)) : undefined;
    const deployment = result?.deployment;
    const repo = items.get(e.to)?.scope;
    return (
      <>
        <p>{e.evidence || "No source evidence recorded."}</p>
        {deployment && repo && (
          <a
            className="object-link"
            href={scopeHref(
              "GitHub",
              repo,
              [nodeId("environment", repo, deployment.environment)],
              deploymentId(repo, deployment),
            )}
          >
            Inspect deployment {deployment.sha.slice(0, 12)}
          </a>
        )}
      </>
    );
  };
  const condition = (e: Edge) => (
    <>
      {e.condition || (e.relation === "DependsOn" ? "Dependency" : "Evidence")}
      {e.relation === "DependsOn" && results.has(keyOf(e)) && (
        <> · {results.get(keyOf(e))!.met ? "Satisfied" : "Not satisfied"}</>
      )}
    </>
  );
  const details = (e: Edge) => (
    <details>
      <summary>{condition(e)}</summary>
      {evidence(e)}
    </details>
  );
  const selected = links.find((l) => l.key === inspected)?.edge;
  const columns = useColumns<(typeof rows)[number]>("relationships", [
    { id: "relation", label: "Relationship", cell: (r) => mark(r.edge) },
    { id: "work", label: "Work item", cell: (r) => summary(r.edge) },
    {
      id: "evidence",
      label: "Condition / evidence",
      cell: (r) => details(r.edge),
    },
  ]);
  const record = ({ key, edge }: { key: string; edge: Edge }) => {
    const target = otherId(edge);
    return {
      id: key,
      identifier: title(target),
      href: itemHref(target),
      selected: key === inspected || (!inspected && target === inspectedNode),
      dismiss: () => inspect(""),
      inspect: () => open(target),
      source: items.get(target)?.url,
    };
  };
  if (!candidates.length)
    return <p className="muted">No relationships recorded for this item.</p>;
  return (
    <section className="dependency-views">
      <CollectionToolbar
        display={view === "List" && columns.menu}
        view={{
          label: "Relationship view",
          view: view === "Graph" || view === "Kanban" ? view : "List",
          change: (v) => patchRoute({ "rel.view": v }),
        }}
        search={{
          value: query,
          change: setQuery,
          label: "Filter relationships",
          placeholder: "Search relationships…",
          hint: "Search items or evidence, or use field:value",
          guide: "relationships",
          suggestions: Object.entries(facets).flatMap(([k, vs]) =>
            vs.map((v) => facetToken(k, v)),
          ),
        }}
        facets={facets}
        facetLabel={(field, value) => {
          const entry = (Object.keys(relations) as Edge["relation"][]).find(
            (k) =>
              field === "type"
                ? relations[k].type === value
                : field === "relation" &&
                  [relations[k].forward, relations[k].reverse].includes(value),
          );
          return entry ? badge(entry, value) : value;
        }}
        group={{
          label: "Relationship grouping",
          value: grouping,
          change: (v) => patchRoute({ "rel.group": v, "rel.page": "" }),
          options: options(["Relationship", "Stage", "Scope", "None"]),
        }}
        sort={{
          label: "Relationship ordering",
          value: sort,
          change: (v) => patchRoute({ "rel.sort": v, "rel.page": "" }),
          options: options(["Recently updated", "Oldest update", "Title"]),
        }}
      />
      {snapshot.truncated && (
        <p role="status" className="coverage">
          Showing the first 1,000 relationships. Open a linked item to explore
          further.
        </p>
      )}
      <ResourceStatus resource={resource} label="relationships" />
      {!links.length &&
      (resource.error || resource.loading) ? null : !links.length ? (
        <p role="status">
          No matching relationships.{" "}
          <button className="table-title" onClick={() => setQuery("")}>
            Clear filters
          </button>
        </p>
      ) : view === "Graph" ? (
        <>
          <div className="object-graph">
            <GraphCanvas
              nodes={nodes}
              edges={links.map(({ edge, key }) => ({
                id: key,
                source: edge.from,
                target: edge.to,
                label: relations[edge.relation].forward,
                markerEnd:
                  edge.relation === "Related"
                    ? undefined
                    : { type: MarkerType.ArrowClosed },
                style: {
                  stroke: relations[edge.relation].color,
                },
              }))}
              inspectEdge={inspect}
              legend="Item relationships"
            />
          </div>
          <div className="relation-legend">
            {[...new Set(links.map((l) => l.edge.relation))].map((k) => (
              <span key={k}>{badge(k, relations[k].forward)}</span>
            ))}
          </div>
          {inspectedNode && visible.has(inspectedNode) ? (
            <div className="dependency-inspector">
              {itemLink(inspectedNode)}
              <p>
                {items.get(inspectedNode)?.source_status} ·{" "}
                {adjacent.get(inspectedNode)?.length ?? 0} connections
              </p>
            </div>
          ) : selected ? (
            <div className="dependency-inspector">
              <strong>
                {title(selected.from)} · {relations[selected.relation].forward}{" "}
                · {title(selected.to)}
              </strong>
              <p>{condition(selected)}</p>
              {evidence(selected)}
            </div>
          ) : (
            <p className="muted">
              Select an item to expand its relationships, or a connection to
              inspect its evidence.
            </p>
          )}
        </>
      ) : view === "List" ? (
        <DataTable
          label="Relationships"
          className="work-table"
          columns={columns}
          rows={links}
          group={grouping === "None" ? undefined : (r) => bucket(r.edge)}
          record={record}
        />
      ) : (
        <div className="board dependency-board">
          {[...new Set(links.map(({ edge }) => bucket(edge)))].map((name) => {
            const members = links.filter(({ edge }) => bucket(edge) === name);
            return (
              members.length > 0 && (
                <section key={name} className="board-column">
                  <div className="column-title">
                    <h3>{name}</h3>
                    <span className="column-count">{members.length}</span>
                  </div>
                  {members.map(({ key, edge }) => (
                    <ObjectRecord key={key} target={record({ key, edge })}>
                      <article className="work-card">
                        {mark(edge)}
                        {summary(edge)}
                        {details(edge)}
                      </article>
                    </ObjectRecord>
                  ))}
                </section>
              )
            );
          })}
        </div>
      )}
      {matches.length > 50 && (
        <Pagination
          label="relationships"
          unit="links"
          total={matches.length}
          page={page}
          change={(p) => patchRoute({ "rel.page": String(p) })}
        />
      )}
    </section>
  );
}
