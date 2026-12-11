import { useState } from "react";
import { MarkerType, Position } from "@xyflow/react";
import GraphCanvas from "../GraphCanvas";
import type { Dependency, Release, Snapshot } from "../types";

// Repository-wide lock entries establish inventory, not package-to-package edges.
// Only an exact package version's own manifest can establish its outgoing edges.
function manifestDeps(
  snapshot: Snapshot,
  dep: Dependency,
): Dependency[] | undefined {
  const matches = new Map<string, Dependency[]>();
  for (const repo of snapshot.repositories) {
    const releases =
      repo.releases.status.state === "Fresh" ? repo.releases.value : [];
    for (const release of [
      ...releases,
      ...(repo.upcoming.status.state === "Fresh" && repo.upcoming.value
        ? [repo.upcoming.value]
        : []),
    ]) {
      if (release.inventory.status.state !== "Fresh") continue;
      const inv = release.inventory.value;
      for (const pkg of inv.packages) {
        if (
          pkg.ecosystem !== dep.ecosystem ||
          pkg.name !== dep.name ||
          pkg.version !== dep.version ||
          !pkg.version ||
          !inv.commit
        )
          continue;
        matches.set(
          JSON.stringify([repo.name, inv.commit, pkg.evidence]),
          inv.dependencies.filter((d) => d.evidence === pkg.evidence),
        );
      }
    }
  }
  return matches.size === 1 ? [...matches.values()][0] : undefined;
}

export default function PackageGraph({
  release,
  repo,
  snapshot,
}: {
  release: Release;
  repo: string;
  snapshot: Snapshot;
}) {
  const [expanded, setExpanded] = useState<string[]>([]),
    [selected, setSelected] = useState("");
  const root = "release",
    labels = new Map([[root, `${repo} · ${release.tag}`]]),
    levels = new Map([[root, 0]]);
  const deps = new Map<string, Dependency>(),
    links = new Map<string, { source: string; target: string }>();
  const add = (parent: string, d: Dependency) => {
    const id = JSON.stringify([d.ecosystem, d.name, d.version]);
    labels.set(id, `${d.name} ${d.version} (${d.ecosystem})`);
    deps.set(id, d);
    if (!levels.has(id)) levels.set(id, levels.get(parent)! + 1);
    links.set(JSON.stringify([parent, id]), { source: parent, target: id });
  };
  release.inventory.value.dependencies.forEach((d) => add(root, d));
  for (const id of expanded) {
    const d = deps.get(id);
    if (d) manifestDeps(snapshot, d)?.forEach((child) => add(id, child));
  }
  const rows = new Map<number, number>();
  const nodes = [...labels].map(([id, label]) => {
    const col = levels.get(id)!,
      row = rows.get(col) ?? 0;
    rows.set(col, row + 1);
    return {
      id,
      data: { label },
      position: { x: col * 300, y: row * 92 },
      sourcePosition: Position.Right,
      targetPosition: Position.Left,
    };
  });
  const selectedDep = deps.get(selected),
    children = selectedDep ? manifestDeps(snapshot, selectedDep) : undefined;
  return (
    <section>
      <p>
        Release inventory · {release.inventory.status.state}. Select a package
        to inspect its manifest dependencies.
      </p>
      <div className="object-graph">
        <GraphCanvas
          nodes={nodes}
          edges={[...links].map(([id, e]) => ({
            id,
            ...e,
            markerEnd: { type: MarkerType.ArrowClosed },
            label: e.source === root ? "in inventory" : "declares",
          }))}
          select={(id) => {
            setSelected(id);
            setExpanded((prev) => (prev.includes(id) ? prev : [...prev, id]));
          }}
          legend="Release inventory and exact-version manifests"
        />
      </div>
      {selectedDep && (
        <p>
          <strong>{labels.get(selected)}</strong> ·{" "}
          {children === undefined
            ? "Dependency data unavailable"
            : `${children.length} manifest dependencies`}
        </p>
      )}
    </section>
  );
}
