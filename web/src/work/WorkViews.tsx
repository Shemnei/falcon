import { lazy, Suspense } from "react";
import {
  CircleDashed,
  Circle,
  CircleDot,
  GitPullRequest,
  CircleCheck,
  Layers3,
  OctagonAlert,
  Ticket,
} from "lucide-react";
import type { Edge, Item, View } from "../types";
import type { BrowserNode } from "../browser/model";
import { NodeCard, NodeFacts } from "../browser/NodeContent";
import { Avatar } from "../components/primitives/controls";
import { Loading } from "../components/primitives/ResourceStatus";
import { StatusChip } from "../components/domain/StatusChip";
import { WorkCard } from "./WorkCard";
import { DataTable, useColumns } from "../components/collection/DataTable";
import { workTarget } from "../components/collection/Record";
import type { Entry } from "./presentation";

const Graph = lazy(() => import("./Graph"));

const groupIcons: Record<string, typeof Circle> = {
  Backlog: CircleDashed,
  Ready: Circle,
  "In progress": CircleDot,
  Review: GitPullRequest,
  Done: CircleCheck,
  "Dependency constrained": OctagonAlert,
  "CI failing": OctagonAlert,
  "Merge conflicts": OctagonAlert,
};

interface Props {
  entries: Entry[];
  groups: string[];
  view: View;
  hierarchy: boolean;
  columns: ReturnType<typeof useWorkColumns>;
  sort: {
    key: string;
    desc: boolean;
    change: (key: string, desc: boolean) => void;
  };
  parent?: BrowserNode;
  relations: Edge[];
  select: (id: string) => void;
  favorite: (id: string) => void;
  favorites: string[];
  browseScope: (item: Item) => void;
}

export default function WorkViews(props: Props) {
  const {
    entries,
    groups,
    view,
    hierarchy,
    parent,
    relations,
    select,
    favorite,
    favorites,
    browseScope,
  } = props;
  if (view === "Graph")
    return (
      <>
        <Suspense fallback={<Loading label="graph" />}>
          <Graph
            entries={entries}
            parent={parent}
            edges={relations}
            select={select}
            favorite={favorite}
            favorites={favorites}
          />
        </Suspense>
      </>
    );
  if (view === "List")
    return (
      <DataTable
        label="Work items"
        className="work-table"
        columns={props.columns}
        rows={entries}
        group={(entry) => entry.groups.join(" · ")}
        sort={hierarchy ? undefined : props.sort}
        record={(entry) =>
          entry.type === "work"
            ? workTarget(
                entry.row.item,
                select,
                favorite,
                favorites.includes(entry.id),
              )
            : entry.target
        }
      />
    );
  return (
    <div className="board">
      {groups.map((group) => {
        const Icon = Object.hasOwn(groupIcons, group)
          ? groupIcons[group]
          : Layers3;
        const members = entries.filter((entry) => entry.groups.includes(group));
        return (
          <section className="board-column" key={group}>
            <div className="column-title">
              <Icon size={16} data-group={group} />
              <h2>{group}</h2>
              <span className="column-count">{members.length}</span>
            </div>
            <div className="column-cards">
              {members.map((entry) =>
                entry.type === "node" ? (
                  <NodeCard
                    key={entry.id}
                    node={entry.node}
                    target={entry.target}
                    actions={entry.actions}
                  />
                ) : (
                  <WorkCard
                    key={entry.id}
                    row={entry.row}
                    select={select}
                    favorite={favorite}
                    browseScope={browseScope}
                    isFavorite={favorites.includes(entry.id)}
                  />
                ),
              )}
              {!members.length && (
                <div className="column-empty">No items on this page</div>
              )}
            </div>
          </section>
        );
      })}
    </div>
  );
}

export function useWorkColumns(
  hierarchy: boolean,
  select: Props["select"],
  browseScope: Props["browseScope"],
) {
  return useColumns<Entry>(hierarchy ? "services" : "work", [
    {
      id: "title",
      label: hierarchy ? "Item" : "Work item",
      sortable: !hierarchy,
      cell: (entry) => {
        if (entry.type === "node")
          return (
            <button
              className="table-title"
              title={`${entry.node.title} · ${entry.node.subtitle}`}
            >
              <span>{entry.node.title}</span>{" "}
              <small>{entry.node.subtitle}</small>
            </button>
          );
        const { row } = entry;
        return (
          <>
            <button className="table-title" title={row.item.title}>
              <small className="work-identifier">
                {row.item.kind === "Ticket" ? (
                  <Ticket size={14} />
                ) : (
                  <GitPullRequest size={14} />
                )}
                {row.item.key}
              </small>
              <span>{row.item.title}</span>
            </button>
            {row.children.length > 0 && (
              <details className="table-related">
                <summary>
                  {row.children.length} related{" "}
                  {row.children.length === 1 ? "item" : "items"}
                </summary>
                {row.children.map((child) => (
                  <button
                    className="table-child"
                    key={child.id}
                    onClick={() => select(child.id)}
                  >
                    ↳ {child.key} · {child.title}
                  </button>
                ))}
              </details>
            )}
          </>
        );
      },
    },
    ...(!hierarchy
      ? [
          {
            id: "scope",
            label: "Scope",
            cell: (entry: Entry) =>
              entry.type === "work" && (
                <button
                  className="scope-link"
                  onClick={() => browseScope(entry.row.item)}
                  aria-label={`Browse ${entry.row.item.source} ${entry.row.item.scope}`}
                >
                  {entry.row.item.scope}
                </button>
              ),
          },
        ]
      : []),
    {
      id: "status",
      label: hierarchy ? "Status / kind" : "Status",
      sortable: false,
      cell: (entry) => {
        if (entry.type === "node")
          return (
            <>
              {entry.node.kind}
              <small>{entry.node.group}</small>
            </>
          );
        const { row } = entry;
        return (
          <>
            <StatusChip
              domain="workflow"
              stage={row.item.stage}
              value={row.item.source_status}
              compact
            />
            {row.roles.map((role) => (
              <small key={role} className="work-role">
                {role}
              </small>
            ))}
          </>
        );
      },
    },
    {
      id: "people",
      label: hierarchy ? "People / information" : "People",
      sortable: false,
      cell: (entry) => {
        if (entry.type === "node") return <NodeFacts node={entry.node} />;
        const { row } = entry;
        return (
          <>
            <div className="avatar-stack">
              {row.item.people.slice(0, 3).map((person) => (
                <Avatar name={person} key={person} />
              ))}
              {row.item.people.length > 3 && (
                <small title={row.item.people.slice(3).join(", ")}>
                  +{row.item.people.length - 3}
                </small>
              )}
            </div>
          </>
        );
      },
    },
    {
      id: "ci",
      label: "CI / readiness",
      sortable: false,
      cell: (entry) => {
        if (entry.type === "node") return null;
        const { row } = entry;
        return (
          <>
            <StatusChip domain="ci" value={row.item.ci} compact />
            {row.blockers.length > 0 && (
              <span className="badge amber">
                {row.blockers.length}{" "}
                {row.blockers.length === 1 ? "blocker" : "blockers"}
              </span>
            )}
          </>
        );
      },
    },
    {
      id: "updated",
      label: hierarchy ? "Updated / actions" : "Updated",
      sortable: !hierarchy,
      cell: (entry) => {
        if (entry.type === "node") return entry.actions;
        const { row } = entry;
        return (
          <span title={row.item.updated_at}>
            {row.age === null
              ? "—"
              : row.age === 0
                ? "Today"
                : `${row.age}d ago`}
          </span>
        );
      },
    },
  ]);
}
