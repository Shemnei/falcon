import {
  Background,
  Controls,
  MiniMap,
  ReactFlow,
  useReactFlow,
  useStore,
  type Node,
  type Edge,
} from "@xyflow/react";
import "@xyflow/react/dist/style.css";
import { useContext, useEffect, useState, type ReactNode } from "react";
import {
  ObjectRecord,
  type RecordTarget,
} from "./components/collection/Record";
import { ThemeContext } from "./theme";

export type GraphNode = Node<{ label: ReactNode; target?: RecordTarget }>;

function centerNode(flow: ReturnType<typeof useReactFlow>, id: string) {
  const bounds = flow.getNodesBounds([id]);
  void flow.setCenter(
    bounds.x + bounds.width / 2,
    bounds.y + bounds.height / 2,
    { zoom: flow.getZoom() },
  );
}

// Pan the diagram itself, rather than scrolling the canvas away from its controls.
function GraphRecord({
  target,
  label,
}: {
  target: RecordTarget;
  label: ReactNode;
}) {
  const flow = useReactFlow();
  return (
    <ObjectRecord target={target}>
      <div
        className="graph-record"
        role="button"
        onFocus={(event) => {
          const node = event.currentTarget;
          const canvas = node.closest(".react-flow")!.getBoundingClientRect();
          const rect = node.getBoundingClientRect();
          if (
            rect.left >= canvas.left &&
            rect.right <= canvas.right &&
            rect.top >= canvas.top &&
            rect.bottom <= canvas.bottom
          )
            return;
          centerNode(flow, target.id);
        }}
      >
        {label}
      </div>
    </ObjectRecord>
  );
}

// The inspector changes the available canvas without changing the graph.
function GraphViewport({ active }: { active?: string }) {
  const width = useStore((s) => s.width);
  const height = useStore((s) => s.height);
  const flow = useReactFlow();
  useEffect(() => {
    if (!width || !height || !flow.viewportInitialized) return;
    const nodes = flow.getNodes();
    if (nodes.length <= 12) {
      void flow.fitView({ padding: 0.25, maxZoom: 1.15 });
    } else if (active) {
      centerNode(flow, active);
    }
  }, [width, height, flow, active]);
  return null;
}

export default function GraphCanvas({
  nodes,
  edges,
  inspectEdge,
  legend,
}: {
  nodes: GraphNode[];
  edges: Edge[];
  inspectEdge?: (id: string) => void;
  legend: string;
}) {
  const theme = useContext(ThemeContext);
  const [dimensions, setDimensions] = useState(
    new Map<string, GraphNode["measured"]>(),
  );
  const active = nodes.find((node) => node.data.target?.selected)?.id;
  // Each column arrives in row order. Wrapped labels can exceed its nominal row spacing.
  const nextY = new Map<number, number>();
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
          {nodes.length} nodes · {edges.length}{" "}
          {edges.length === 1 ? "link" : "links"}
        </span>
      </div>
      <ReactFlow
        key={nodes.map((n) => n.id).join(",")}
        nodes={nodes.map((node) => {
          const { target, label } = node.data;
          const measured = dimensions.get(node.id);
          const { x, y } = node.position;
          const top = Math.max(y, nextY.get(x) ?? y);
          nextY.set(x, top + (measured?.height ?? 0) + 24);
          return {
            ...node,
            position: { x, y: top },
            measured,
            className:
              node.id === active
                ? "graph-focus"
                : active && !neighbors.has(node.id)
                  ? "graph-dim"
                  : "",
            data: {
              label: target ? (
                <GraphRecord target={target} label={label} />
              ) : (
                label
              ),
            },
          };
        })}
        onNodesChange={(changes) => {
          const sizes = changes.filter((c) => c.type === "dimensions");
          if (!sizes.length) return;
          setDimensions((previous) => {
            const next = new Map(previous);
            for (const change of sizes) next.set(change.id, change.dimensions);
            return next;
          });
        }}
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
        nodesFocusable={false}
        nodesDraggable={false}
        zoomOnDoubleClick={false}
        panActivationKeyCode={null}
        onEdgeClick={
          inspectEdge ? (_, edge) => inspectEdge(edge.id) : undefined
        }
        fitView={nodes.length <= 12}
        fitViewOptions={{ padding: 0.25, maxZoom: 1.15 }}
        defaultViewport={{ x: 24, y: 24, zoom: 0.85 }}
        minZoom={0.05}
        maxZoom={1.5}
        colorMode={theme === "light" ? "light" : "dark"}
        nodesConnectable={false}
        defaultEdgeOptions={{ type: "step" }}
        proOptions={{ hideAttribution: true }}
      >
        <GraphViewport active={active} />
        <Background color="var(--line)" gap={16} />
        <Controls showInteractive={false} />
        <MiniMap
          style={{ width: 136, height: 96 }}
          pannable
          zoomable
          nodeColor="var(--blue)"
          nodeBorderRadius={0}
        />
      </ReactFlow>
    </div>
  );
}
