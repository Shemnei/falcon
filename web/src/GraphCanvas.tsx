import {
  Background,
  Controls,
  MiniMap,
  ReactFlow,
  type Node,
  type Edge,
} from "@xyflow/react";
import "@xyflow/react/dist/style.css";
import { useContext, useState } from "react";
import { ThemeContext } from "./theme";

export default function GraphCanvas({
  nodes,
  edges,
  select,
  inspectEdge,
  legend,
}: {
  nodes: Node[];
  edges: Edge[];
  select: (id: string) => void;
  inspectEdge?: (id: string) => void;
  legend: string;
}) {
  const theme = useContext(ThemeContext);
  const [focus, setFocus] = useState<string | null>(null);
  const active = nodes.some((node) => node.id === focus) ? focus : null;
  const neighbors = new Set([active]);
  for (const edge of edges) {
    if (edge.source === active) neighbors.add(edge.target);
    if (edge.target === active) neighbors.add(edge.source);
  }
  return (
    <div className="graph-canvas">
      <div className="graph-legend">
        <strong>{legend}</strong>
        <span>
          {nodes.length} nodes · {edges.length} links
        </span>
      </div>
      <ReactFlow
        key={nodes.map((n) => n.id).join(",")}
        nodes={
          active
            ? nodes.map((node) => ({
                ...node,
                className:
                  node.id === active
                    ? "graph-focus"
                    : neighbors.has(node.id)
                      ? ""
                      : "graph-dim",
              }))
            : nodes
        }
        edges={
          active
            ? edges.map((edge) => ({
                ...edge,
                className:
                  edge.source === active || edge.target === active
                    ? "graph-link-focus"
                    : "graph-dim",
              }))
            : edges
        }
        onNodeClick={(_, node) => {
          setFocus(node.id);
          select(node.id);
        }}
        onPaneClick={() => setFocus(null)}
        onEdgeClick={
          inspectEdge ? (_, edge) => inspectEdge(edge.id) : undefined
        }
        fitView
        fitViewOptions={{ padding: 0.25 }}
        minZoom={0.25}
        maxZoom={1.5}
        colorMode={theme === "light" ? "light" : "dark"}
        nodesConnectable={false}
        defaultEdgeOptions={{ type: "step" }}
        proOptions={{ hideAttribution: true }}
      >
        <Background color="var(--line)" gap={16} />
        <Controls showInteractive={false} />
        <MiniMap
          pannable
          zoomable
          nodeColor="var(--blue)"
          nodeBorderRadius={0}
        />
      </ReactFlow>
    </div>
  );
}
