import { MarkerType, Position } from "@xyflow/react";
import GraphCanvas from "../GraphCanvas";
import type { Entity, Graph } from "./contracts";
import type { RecordTarget } from "../components/collection/Record";

export default function NetworkCanvas({
  graph,
  record,
  edge,
}: {
  graph: Graph;
  record: (node: Entity) => RecordTarget;
  edge: (index: number) => void;
}) {
  const ranks = new Map(Object.entries(graph.depths));
  if (!ranks.size) {
    for (const e of graph.edges) {
      if (!ranks.has(e.from)) ranks.set(e.from, 0);
      if (!ranks.has(e.to)) ranks.set(e.to, ranks.get(e.from)! + 1);
    }
  }
  const rows = new Map<number, number>();
  const nodes = graph.nodes.map((n) => {
    const col = ranks.get(n.id) || 0,
      row = rows.get(col) || 0;
    rows.set(col, row + 1);
    return {
      id: n.id,
      sourcePosition: Position.Right,
      targetPosition: Position.Left,
      position: { x: col * 400, y: row * 112 },
      style: { width: 230 },
      data: {
        target: record(n),
        label: (
          <div className="entity-node">
            <small>{n.kind}</small>
            <strong>{n.label}</strong>
          </div>
        ),
      },
    };
  });
  const edges = graph.edges.map((e, i) => {
    const color =
      e.cycle || e.status === "Blocked"
        ? "var(--red)"
        : e.relation === "Requires"
          ? "var(--amber)"
          : "var(--blue)";
    return {
      id: String(i),
      source: e.from,
      target: e.to,
      label: e.relation + (e.cycle ? " · cycle" : ""),
      markerEnd: { type: MarkerType.ArrowClosed, color },
      style: { stroke: color, strokeWidth: 1.5 },
    };
  });
  return (
    <GraphCanvas
      nodes={nodes}
      edges={edges}
      inspectEdge={(id) => edge(Number(id))}
      legend="Select a node or link to inspect"
    />
  );
}
