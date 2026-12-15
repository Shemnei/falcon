import { Fragment } from "react";
import { Star } from "lucide-react";
import { Avatar } from "../../components/primitives/controls";
import { StatusChip } from "../../components/domain/StatusChip";
import type { Item } from "../../types";
import type { Resource } from "../../useResource";
import { record } from "../../work/content";
import type { Entry } from "./catalog";

function WorkFacts({ item }: { item: Item }) {
  const raw = record(item.raw);
  const author = record(raw.author).login;
  const delivery = item.pr_delivery;
  return (
    <>
      <div className="palette-chips">
        <StatusChip domain="workflow" stage={item.stage} />
        <StatusChip domain="ci" value={item.ci} />
        <StatusChip domain="merge" value={item.merge_status} />
      </div>
      {item.work_evidence?.requirements.map((r, i) => (
        <p key={i}>
          <StatusChip compact domain="delivery" value={r.status} /> Requires{" "}
          {r.target} {r.condition}
        </p>
      ))}
      {delivery?.candidate && (
        <p>Included in candidate · {delivery.candidate}</p>
      )}
      {item.description && (
        <p className="palette-description">
          {item.description
            .replace(/^#{1,6}\s+/gm, "")
            .replace(/^---+\s*$/gm, "")
            .trim()}
        </p>
      )}
      <dl>
        <dt>Source</dt>
        <dd>
          {item.source} · {item.source_status}
        </dd>
        {typeof author === "string" && (
          <>
            <dt>Author</dt>
            <dd>@{author}</dd>
          </>
        )}
        {!!item.people.length && (
          <>
            <dt>People</dt>
            <dd>{item.people.join(", ")}</dd>
          </>
        )}
        {item.updated_at && (
          <>
            <dt>Updated</dt>
            <dd>{new Date(item.updated_at).toLocaleDateString()}</dd>
          </>
        )}
        {!!delivery?.releases.length && (
          <>
            <dt>Releases</dt>
            <dd>{delivery.releases.join(", ")}</dd>
          </>
        )}
        {!!delivery?.environments.length && (
          <>
            <dt>Environments</dt>
            <dd>
              {delivery.environments
                .map(
                  ([name, at, current]) =>
                    `${name} · ${current ? "Latest successful" : "Last confirmed"} ${new Date(at).toLocaleDateString()}`,
                )
                .join(", ")}
            </dd>
          </>
        )}
      </dl>
    </>
  );
}

export default function Preview({
  entry,
  detail,
  actions,
  run,
  busy,
}: {
  entry: Entry;
  detail: Resource<Item>;
  actions: Entry[];
  run: (entry: Entry) => void;
  busy: boolean;
}) {
  const { icon: Icon, person, item, node } = entry;
  const linked = actions.filter((a) => a.linked);
  return (
    <aside className="palette-preview" aria-label="Result preview">
      <div className="palette-label">
        {person ? <Avatar name={person.name} /> : <Icon size={16} />}
        {entry.kind}
        {entry.favorite && (
          <Star aria-label="Favorite" size={14} fill="currentColor" />
        )}
      </div>
      <h2>{entry.title}</h2>
      {entry.caption && !person && (
        <p className="palette-caption">{item?.key ?? entry.caption}</p>
      )}
      {entry.description && <p>{entry.description}</p>}
      {entry.disabled && <p className="palette-warning">{entry.disabled}</p>}
      {item && <WorkFacts item={detail.data ?? item} />}
      {(node?.entry || node?.report?.upcoming) &&
        (node?.kind === "Repository" || node?.kind === "Release") && (
          <StatusChip
            domain="delivery"
            value={(node.entry ?? node.report?.upcoming)?.investigation.status}
          />
        )}
      {detail.error && (
        <button onClick={detail.retry}>Details unavailable · Retry</button>
      )}
      {node && (
        <dl>
          {node.facts.map(({ label, value, linkKind }) => {
            const text = String(value);
            const display = text.startsWith("Fresh · ")
              ? "Fresh"
              : linkKind === "commit"
                ? text.slice(0, 12)
                : text;
            return (
              <Fragment key={label}>
                <dt>{label[0].toUpperCase() + label.slice(1)}</dt>
                <dd title={display === text ? undefined : text}>{display}</dd>
              </Fragment>
            );
          })}
        </dl>
      )}
      {person && (
        <dl>
          {(["github", "jira", "linear"] as const).map((provider, i) => (
            <Fragment key={provider}>
              <dt>{["GitHub", "Jira", "Linear"][i]}</dt>
              <dd>{person[provider].join(", ") || "Not linked"}</dd>
            </Fragment>
          ))}
        </dl>
      )}
      {!!linked.length && (
        <div className="palette-links">
          <h3>Linked work</h3>
          {linked.map((a) => (
            <button
              key={a.id}
              onClick={() => run(a)}
              disabled={busy}
              title={a.caption}
            >
              {a.linked?.key}
            </button>
          ))}
        </div>
      )}
      {!!actions.length && (
        <div className="palette-shortcuts">
          <h3>Quick actions</h3>
          {actions
            .filter((a) => !a.linked)
            .slice(0, 4)
            .map((a) => (
              <button
                key={a.id}
                disabled={busy || !!a.disabled}
                title={a.disabled}
                onClick={() => run(a)}
              >
                <a.icon size={15} />
                {a.title}
                {a.hint && <kbd>{a.hint}</kbd>}
              </button>
            ))}
        </div>
      )}
    </aside>
  );
}
