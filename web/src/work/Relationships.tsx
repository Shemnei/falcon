import { useState } from "react";
import Table from "../Table";
import { MarkerType, Position } from "@xyflow/react";
import GraphCanvas from "../GraphCanvas";
import CollectionToolbar, {
  facetToken,
  normalizedToken,
} from "../CollectionToolbar";
import { queryTokens } from "./SearchFilter";
import { stageName } from "../types";
import { Link2, GitMerge, Waypoints } from "lucide-react";
import { request } from "../api";
import { StatusChip } from "../StatusChip";
import { scopeHref, nodeId, deploymentId } from "../objectLinks";
import { useResource } from "../useResource";
import { LoadError } from "../ui";
import type { AppState, Deployment, Edge, View } from "../types";

type Result = Pick<Edge, "from" | "to"> & {
  condition: string | null;
  met: boolean;
  deployment: Pick<
    Deployment,
    "id" | "environment" | "sha" | "reference" | "created_at"
  > | null;
};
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
  fullPage,
  params,
  open,
}: {
  id: string;
  data: AppState;
  historical: boolean;
  fullPage: boolean;
  params?: URLSearchParams;
  open: (id: string) => void;
}) {
  const [view, setView] = useState<View>(fullPage ? "Graph" : "List");
  const [query, setQuery] = useState(params ? "type:Dependency" : "");
  const [grouping, setGrouping] = useState("Relationship");
  const [sort, setSort] = useState("Recently updated");
  const [expanded, setExpanded] = useState(
    () => new Set([id, ...(params?.getAll("expand") ?? [])]),
  );
  const [inspected, inspect] = useState<string | null>(null);
  const snapshot = data.data.snapshot;
  const edges = snapshot.edges;
  const resource = useResource(
    !historical &&
      edges.some(
        (e) =>
          e.relation === "DependsOn" &&
          (expanded.has(e.from) || expanded.has(e.to)),
      )
      ? "dependency-graph"
      : null,
    `${data.data.epoch}:${data.data.revision}`,
    (signal) => request<Result[]>("dependency-graph", undefined, "GET", signal),
  );
  const results = new Map(resource.data?.map((e) => [keyOf(e), e]));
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
  const links = rows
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
  const visible = new Set([
    id,
    ...links.flatMap(({ edge }) => [edge.from, edge.to]),
  ]);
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
  const expand = (key: string) =>
    setExpanded((prev) => new Set([...prev, key]));
  const itemLink = (key: string) =>
    items.has(key) ? (
      <button className="table-title" onClick={() => open(key)}>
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
  if (!candidates.length)
    return <p className="muted">No relationships recorded for this item.</p>;
  return (
    <section className="dependency-views">
      <CollectionToolbar
        view={{ label: "Relationship view", view, change: setView }}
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
          change: setGrouping,
          options: options(["Relationship", "Stage", "Scope", "None"]),
        }}
        sort={{
          label: "Relationship ordering",
          value: sort,
          change: setSort,
          options: options(["Recently updated", "Oldest update", "Title"]),
        }}
      />
      {resource.error && (
        <LoadError error={resource.error} retry={resource.retry} />
      )}
      {!links.length ? (
        <p>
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
              select={(key) => {
                expand(key);
                inspect(null);
              }}
              inspectEdge={inspect}
              legend="Item relationships"
            />
          </div>
          <div className="relation-legend">
            {[...new Set(links.map((l) => l.edge.relation))].map((k) => (
              <span key={k}>{badge(k, relations[k].forward)}</span>
            ))}
          </div>
          {selected ? (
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
        <div>
          <Table
            className="work-table"
            aria-label="Relationships"
            controls={false}
          >
            <thead>
              <tr>
                <th>Relationship</th>
                <th>Work item</th>
                <th>Condition / evidence</th>
              </tr>
            </thead>
            {[...new Set(links.map((l) => bucket(l.edge)))].map((name) => (
              <tbody key={name}>
                {grouping !== "None" && (
                  <tr>
                    <th colSpan={3} scope="rowgroup">
                      {name}
                    </th>
                  </tr>
                )}
                {links
                  .filter((l) => bucket(l.edge) === name)
                  .map(({ edge, key }) => (
                    <tr key={key}>
                      <td>{mark(edge)}</td>
                      <td>{summary(edge)}</td>
                      <td>{details(edge)}</td>
                    </tr>
                  ))}
              </tbody>
            ))}
          </Table>
        </div>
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
                    <article key={key} className="work-card">
                      {mark(edge)}
                      {summary(edge)}
                      {details(edge)}
                    </article>
                  ))}
                </section>
              )
            );
          })}
        </div>
      )}
    </section>
  );
}
