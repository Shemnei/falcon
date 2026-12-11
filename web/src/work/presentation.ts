import type { ReactNode } from "react";
import type { WorkRow } from "../types";
import type { BrowserNode } from "../browser/model";

type EntryContent =
  | { type: "work"; row: WorkRow }
  | { type: "node"; node: BrowserNode; actions: ReactNode };

export type Entry = EntryContent & {
  id: string;
  groups: string[];
  open: () => void;
};

export function workEntries(
  rows: WorkRow[],
  select: (id: string) => void,
): Entry[] {
  return rows.map((row) => ({
    type: "work",
    id: row.item.id,
    groups: row.groups,
    row,
    open: () => select(row.item.id),
  }));
}

export function hierarchyEntries(
  nodes: BrowserNode[],
  open: (id: string) => void,
  actions: (node: BrowserNode) => ReactNode,
): Entry[] {
  return nodes.map((node) => ({
    type: "node",
    id: node.id,
    groups: [node.group],
    node,
    actions: actions(node),
    open: () => open(node.id),
  }));
}
