import type { ReactNode } from "react";
import type { WorkRow } from "../types";
import type { BrowserNode } from "../browser/model";
import type { RecordTarget } from "../components/collection/Record";

type EntryContent =
  | { type: "work"; row: WorkRow }
  | {
      type: "node";
      node: BrowserNode;
      actions: ReactNode;
      target: RecordTarget;
    };

export type Entry = EntryContent & {
  id: string;
  groups: string[];
};

export function workEntries(rows: WorkRow[]): Entry[] {
  return rows.map((row) => ({
    type: "work",
    id: row.item.id,
    groups: row.groups,
    row,
  }));
}

export function hierarchyEntries(
  nodes: BrowserNode[],
  record: (node: BrowserNode) => RecordTarget,
  actions: (node: BrowserNode) => ReactNode,
): Entry[] {
  return nodes.map((node) => {
    const target = record(node);
    return {
      type: "node",
      id: node.id,
      groups: [node.group],
      node,
      actions: actions(node),
      target,
    };
  });
}
