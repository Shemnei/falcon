import { Link2, Star, Clock3 } from "lucide-react";
import { ObjectRecord, workTarget } from "../components/collection/Record";
import type { Item, WorkRow } from "../types";
import { Avatar } from "../components/primitives/controls";
import { StatusChip } from "../components/domain/StatusChip";
import { ObjectLink, nodeId } from "../objectLinks";

export function WorkCard({
  row,
  select,
  favorite,
  isFavorite,
  browseScope,
}: {
  row: WorkRow;
  select: (id: string) => void;
  favorite: (id: string) => void;
  isFavorite: boolean;
  browseScope: (item: Item) => void;
}) {
  const item = row.item;
  return (
    <ObjectRecord target={workTarget(item, select, favorite, isFavorite)}>
      <article className="work-card queue-card">
        <div className="card-top">
          <span>
            <ObjectLink
              href={`#/items/${encodeURIComponent(item.id)}`}
              kind={item.kind === "Ticket" ? "ticket" : "pr"}
            >
              {item.key.startsWith(`${item.scope}#`)
                ? item.key.slice(item.scope.length)
                : item.key}
            </ObjectLink>
            <a
              className="card-source"
              href={`#/work?${new URLSearchParams({ trail: JSON.stringify([nodeId("service", item.source)]) })}`}
            >
              {item.source}
            </a>
          </span>
          <button
            className={`icon-button card-favorite ${isFavorite ? "is-favorite" : ""}`}
            aria-label={`${isFavorite ? "Unfavorite" : "Favorite"} ${item.key}`}
            aria-pressed={isFavorite}
            onClick={() => favorite(item.id)}
          >
            <Star size={13} fill={isFavorite ? "currentColor" : "none"} />
          </button>
        </div>
        <button className="card-title">{item.title}</button>
        <button
          className="scope-link"
          onClick={() => browseScope(item)}
          aria-label={`Browse ${item.source} ${item.scope}`}
        >
          {item.scope}
        </button>
        <div className="card-tags">
          <StatusChip
            domain="workflow"
            stage={item.stage}
            value={item.source_status}
            compact
          />
          <StatusChip domain="ci" value={item.ci} compact />
          {row.roles.map((role) => (
            <span className="tag role-tag" key={role}>
              {role}
            </span>
          ))}
          {row.blockers.length > 0 && (
            <span className="tag amber">
              <Link2 size={10} />
              {row.blockers.length}{" "}
              {row.blockers.length === 1 ? "blocker" : "blockers"}
            </span>
          )}
        </div>
        {row.children.length > 0 && (
          <details
            className="card-related"
            onClick={(event) => event.stopPropagation()}
          >
            <summary>
              {row.children.length} related{" "}
              {row.children.length === 1 ? "item" : "items"}
            </summary>
            <div className="card-children">
              {row.children.map((child) => (
                <button
                  key={child.id}
                  title={child.title}
                  onClick={() => select(child.id)}
                >
                  <span>{child.key}</span>
                  <StatusChip
                    domain="workflow"
                    stage={child.stage}
                    value={child.source_status}
                    compact
                  />
                  <StatusChip domain="ci" value={child.ci} compact />
                </button>
              ))}
            </div>
          </details>
        )}
        <div className="card-footer">
          <span title={item.updated_at}>
            {row.age !== null && (
              <>
                <Clock3 size={12} />
                {row.age === 0 ? "Updated today" : `Updated ${row.age}d ago`}
              </>
            )}
          </span>
          <div className="avatar-stack">
            {item.people.slice(0, 3).map((person) => (
              <Avatar key={person} name={person} />
            ))}
            {item.people.length > 3 && (
              <small title={item.people.slice(3).join(", ")}>
                +{item.people.length - 3}
              </small>
            )}
          </div>
        </div>
      </article>
    </ObjectRecord>
  );
}
