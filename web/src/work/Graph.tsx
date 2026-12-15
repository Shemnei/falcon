import { MarkerType, Position, type Edge as FlowEdge } from "@xyflow/react";
import GraphCanvas, { type GraphNode } from "../GraphCanvas";
import { workTarget } from "../components/collection/Record";
import { StatusChip } from "../components/domain/StatusChip";
import type { BrowserNode } from "../browser/model";
import type { Edge } from "../types";
import { stageName } from "../types";
import type { Entry } from "./presentation";
import { inspectionPatch, patchRoute } from "../navigation";

export default function Graph({
  entries,
  parent,
  edges,
  select,
  favorite,
  favorites,
}: {
  entries: Entry[];
  parent?: BrowserNode;
  edges: Edge[];
  select: (id: string) => void;
  favorite: (id: string) => void;
  favorites: string[];
}) {
  const items = [
    ...new Map(
      entries
        .flatMap((entry) =>
          entry.type === "work"
            ? [entry.row.item, ...entry.row.children].map((item) => ({
                id: item.id,
                title: item.title,
                subtitle: item.key,
                group:
                  item.id === entry.id
                    ? entry.groups[0]
                    : stageName(item.stage),
                facts: (
                  <>
                    <StatusChip
                      domain="workflow"
                      stage={item.stage}
                      value={item.source_status}
                      compact
                    />
                    <StatusChip domain="ci" value={item.ci} compact />
                  </>
                ),
                target: workTarget(
                  item,
                  select,
                  favorite,
                  favorites.includes(item.id),
                ),
              }))
            : [
                {
                  id: entry.id,
                  title: entry.node.title,
                  subtitle: entry.node.kind,
                  group: entry.groups[0],
                  facts: (
                    <>
                      {entry.node.facts
                        .slice(0, 2)
                        .map((fact) => `${fact.label}: ${fact.value}`)
                        .join(" · ")}
                    </>
                  ),
                  target: entry.target,
                },
              ],
        )
        .map((item) => [item.id, item]),
    ).values(),
  ];
  const groups = [...new Set(items.map((item) => item.group))];
  const positions = new Map<string, number>();
  const nodes: GraphNode[] = items.map((item) => {
    const row = positions.get(item.group) ?? 0;
    positions.set(item.group, row + 1);
    return {
      id: item.id,
      position: {
        x: (groups.indexOf(item.group) + (parent ? 1 : 0)) * 310,
        y: row * 160,
      },
      data: {
        target: item.target,
        label: (
          <div className="graph-node">
            <small>{item.subtitle}</small>
            <strong>{item.title}</strong>
            <span>{item.facts}</span>
          </div>
        ),
      },
      sourcePosition: Position.Right,
      targetPosition: Position.Left,
      style: { width: 250 },
      draggable: false,
    };
  });
  const ids = new Set(items.map((item) => item.id));
  const links: FlowEdge[] = edges
    .filter((edge) => ids.has(edge.from) && ids.has(edge.to))
    .map((edge, index) => ({
      id: `relation:${index}`,
      source: edge.from,
      target: edge.to,
      label: [edge.relation.replace(/([a-z])([A-Z])/g, "$1 $2"), edge.condition]
        .filter(Boolean)
        .join(" "),
      type: "step",
      markerEnd: { type: MarkerType.ArrowClosed },
      style: {
        stroke:
          edge.relation === "DependsOn"
            ? "var(--amber)"
            : edge.relation === "Related"
              ? "var(--muted)"
              : "var(--blue)",
      },
    }));
  if (parent) {
    nodes.unshift({
      id: parent.id,
      position: { x: 0, y: 0 },
      data: {
        label: (
          <div className="graph-node">
            <small>Current level</small>
            <strong>{parent.title}</strong>
          </div>
        ),
      },
      style: { width: 250 },
      draggable: false,
    });
    links.push(
      ...items.map((item) => ({
        id: `contains:${item.id}`,
        source: parent.id,
        target: item.id,
        label: "contains",
        type: "step",
        style: { stroke: "var(--muted)", strokeDasharray: "4 3" },
      })),
    );
  }
  return (
    <GraphCanvas
      nodes={nodes}
      edges={links}
      inspectEdge={(id) => {
        const edge = links.find((link) => link.id === id);
        if (!edge) return;
        if (edge.source === parent?.id)
          items.find((item) => item.id === edge.target)?.target.inspect();
        else
          patchRoute(
            inspectionPatch(edge.source, {
              detailTab: "Relationships",
              "rel.node": edge.target,
              "rel.view": "List",
            }),
          );
      }}
      legend={
        parent ? "Hierarchy & declared relationships" : "Explicit relationships"
      }
    />
  );
}
