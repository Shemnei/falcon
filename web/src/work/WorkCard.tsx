import { Link2, Star } from "lucide-react";
import type { Item, WorkRow } from "../types";
import { Avatar } from "../ui";
import { StatusChip } from "../StatusChip";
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
    <article
      className={`work-card source-${item.source.toLowerCase()} ${row.roles.includes("Review requested") ? "review-requested" : ""}`}
      onClick={(event) => {
        if (!(event.target as HTMLElement).closest("button, a"))
          select(item.id);
      }}
    >
      <div className="card-top">
        <span>
          <ObjectLink
            href={`#/items/${encodeURIComponent(item.id)}`}
            kind={item.kind === "Ticket" ? "ticket" : "pr"}
          >
            {item.key}
          </ObjectLink>
        </span>
        <button
          className={`icon-button card-favorite ${isFavorite ? "is-favorite" : ""}`}
          aria-label={`${isFavorite ? "Unfavorite" : "Favorite"} ${item.key}`}
          onClick={() => favorite(item.id)}
        >
          <Star size={13} fill={isFavorite ? "currentColor" : "none"} />
        </button>
      </div>
      <button className="card-title" onClick={() => select(item.id)}>
        {item.title}
      </button>
      <div className="card-tags">
        <StatusChip
          domain="workflow"
          stage={item.stage}
          value={item.source_status}
          compact
        />
        {row.roles.map((role) => (
          <span className="tag role-tag" key={role}>
            {role}
          </span>
        ))}
        {row.blockers.length > 0 && (
          <span className="tag amber">
            <Link2 size={10} />
            {row.blockers.length} constraints
          </span>
        )}
      </div>
      <div className="card-context">
        <a
          className="object-link"
          href={`#/work?${new URLSearchParams({ trail: JSON.stringify([nodeId("service", item.source)]) })}`}
        >
          {item.source}
        </a>
        <span aria-hidden="true">·</span>
        <button
          className="scope-link"
          onClick={() => browseScope(item)}
          aria-label={`Browse ${item.source} ${item.scope}`}
        >
          {item.scope}
        </button>
      </div>
      <StatusChip domain="ci" value={item.ci} compact />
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
              <button key={child.id} onClick={() => select(child.id)}>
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
        <span>
          {row.age === null
            ? ""
            : row.age === 0
              ? "Updated today"
              : `${row.age}d since update`}
        </span>
        <div className="avatar-stack">
          {item.people.slice(0, 3).map((person) => (
            <Avatar key={person} name={person} />
          ))}
        </div>
      </div>
    </article>
  );
}
