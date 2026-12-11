import { lazy, Suspense, useState } from "react";
import type { Edge, Item, View } from "../types";
import type { BrowserNode } from "../browser/model";
import { NodeCard, NodeFacts } from "../browser/NodeContent";
import { Avatar, Spinner } from "../ui";
import { StatusChip } from "../StatusChip";
import { WorkCard } from "./WorkCard";
import Table from "../Table";
import type { Entry } from "./presentation";

const Graph = lazy(() => import("./Graph"));

interface Props {
  entries: Entry[];
  groups: string[];
  view: View;
  hierarchy: boolean;
  parent?: BrowserNode;
  relations: Edge[];
  select: (id: string) => void;
  favorite: (id: string) => void;
  favorites: string[];
  browseScope: (item: Item) => void;
}

export default function WorkViews(props: Props) {
  const [limit, setLimit] = useState(100);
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
        {entries.length > limit && (
          <button className="button" onClick={() => setLimit(limit + 100)}>
            Showing {limit} of {entries.length} entries · Show 100 more
          </button>
        )}
        <Suspense
          fallback={
            <div className="loading-state">
              <Spinner /> Loading graph…
            </div>
          }
        >
          <Graph
            entries={entries.slice(0, limit)}
            parent={parent}
            edges={relations}
            select={select}
          />
        </Suspense>
      </>
    );
  if (view === "List")
    return (
      <div>
        <Table className="work-table" aria-label="Work items" controls={false}>
          <thead>
            <tr>
              <th scope="col">{hierarchy ? "Item" : "Work item"}</th>
              <th scope="col">Status / kind</th>
              <th scope="col">People / information</th>
              <th scope="col">CI / readiness</th>
              <th scope="col">{hierarchy ? "Updated / actions" : "Updated"}</th>
            </tr>
          </thead>
          <tbody>
            {entries.slice(0, limit).map((entry) => (
              <EntryRow
                key={entry.id}
                entry={entry}
                select={select}
                browseScope={browseScope}
              />
            ))}
          </tbody>
        </Table>
        {entries.length > limit && (
          <button className="button" onClick={() => setLimit(limit + 100)}>
            Showing {limit} of {entries.length} entries · Show 100 more
          </button>
        )}
      </div>
    );
  return (
    <div className="board">
      {groups.map((group, index) => {
        const members = entries.filter((entry) => entry.groups.includes(group));
        return (
          <section className="board-column" key={group}>
            <div className="column-title">
              <span className={`column-dot color-${index % 5}`} />
              <h2>{group}</h2>
              <span className="column-count">{members.length}</span>
              <span className="column-rule" />
            </div>
            <div className="column-cards">
              {members
                .slice(0, limit)
                .map((entry) =>
                  entry.type === "node" ? (
                    <NodeCard
                      key={entry.id}
                      node={entry.node}
                      open={entry.open}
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
              {members.length > limit && (
                <button
                  className="button"
                  onClick={() => setLimit(limit + 100)}
                >
                  Showing {limit} of {members.length} entries · Show 100 more
                </button>
              )}
              {!members.length && (
                <div className="column-empty">No items here</div>
              )}
            </div>
          </section>
        );
      })}
    </div>
  );
}

function EntryRow({
  entry,
  select,
  browseScope,
}: Pick<Props, "select" | "browseScope"> & { entry: Entry }) {
  if (entry.type === "node")
    return (
      <tr>
        <td>
          <button className="table-title" onClick={entry.open}>
            <span>
              {entry.node.title}
              <small>{entry.node.subtitle}</small>
            </span>
          </button>
        </td>
        <td>
          {entry.node.kind}
          <small>{entry.node.group}</small>
        </td>
        <td colSpan={2}>
          <NodeFacts node={entry.node} />
        </td>
        <td>{entry.actions}</td>
      </tr>
    );
  const { row } = entry;
  return (
    <tr>
      <td>
        <button className="table-title" onClick={entry.open}>
          <span>
            <small>{row.item.key}</small>
            {row.item.title}
          </span>
        </button>
        <button
          className="scope-link"
          onClick={() => browseScope(row.item)}
          aria-label={`Browse ${row.item.source} ${row.item.scope}`}
        >
          {row.item.scope}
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
      </td>
      <td>
        <StatusChip
          domain="workflow"
          stage={row.item.stage}
          value={row.item.source_status}
          compact
        />
      </td>
      <td>
        <div className="avatar-stack">
          {row.item.people.map((person) => (
            <Avatar name={person} key={person} />
          ))}
        </div>
      </td>
      <td>
        <StatusChip domain="ci" value={row.item.ci} compact />
        {row.blockers.length > 0 && (
          <span className="badge amber">{row.blockers.length} constraints</span>
        )}
      </td>
      <td className="muted">{row.age === null ? "—" : `${row.age}d ago`}</td>
    </tr>
  );
}
