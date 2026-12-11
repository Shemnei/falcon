import type { Item } from "../types";
import {
  ObjectLink,
  commitHref,
  releaseHref,
  scopeHref,
  nodeId,
} from "../objectLinks";
import { record } from "./content";

const str = (v: unknown) => (typeof v === "string" ? v : "");
const list = (v: unknown) => (Array.isArray(v) ? v.map(record) : []);
function people(values: string[], empty: string) {
  return [...new Set(values.filter(Boolean))].join(", ") || empty;
}
export default function PrSidebar({ item }: { item: Item }) {
  const raw = record(item.raw),
    merged = item.source_status === "MERGED";
  const merge = str(record(raw.mergeCommit).oid),
    sha = merge || str(raw.headRefOid);
  const labels = list(raw.labels)
    .map((l) => str(l.name))
    .filter(Boolean);
  const delivery = item.pr_delivery;
  return (
    <aside className="pr-sidebar" aria-label="Pull request facts">
      <h3>Pull request</h3>
      <dl>
        {merged && (
          <>
            <dt>Merged</dt>
            <dd>
              {raw.mergedAt
                ? new Date(String(raw.mergedAt)).toLocaleString()
                : "Not recorded"}
            </dd>
          </>
        )}
        {merged && (
          <>
            <dt>Published releases</dt>
            <dd>
              {delivery?.releases.length
                ? delivery.releases.map((tag) => (
                    <ObjectLink
                      key={tag}
                      kind="release"
                      href={releaseHref(item.scope, tag)}
                    >
                      {tag}
                    </ObjectLink>
                  ))
                : "No confirmed tag"}
            </dd>
            <dt>Environments</dt>
            <dd>
              {delivery?.environments.length
                ? delivery.environments.map(([env, at, current]) => (
                    <div key={env}>
                      <ObjectLink
                        kind="deployment"
                        href={scopeHref("GitHub", item.scope, [
                          nodeId("environment", item.scope, env),
                        ])}
                      >
                        {env}
                      </ObjectLink>
                      <small>
                        {current
                          ? "Latest successful deployment"
                          : "Last confirmed"}{" "}
                        · {new Date(at).toLocaleString()}
                      </small>
                    </div>
                  ))
                : "No confirmed deployment"}
            </dd>
          </>
        )}
        <dt>Changes</dt>
        <dd className="pr-diff">
          <strong>
            +{typeof raw.additions === "number" ? raw.additions : "—"}
          </strong>{" "}
          <b>−{typeof raw.deletions === "number" ? raw.deletions : "—"}</b> ·{" "}
          {typeof raw.changedFiles === "number" ? raw.changedFiles : "—"} files
        </dd>
        {labels.length > 0 && (
          <>
            <dt>Labels</dt>
            <dd>
              {labels.map((l) => (
                <span className="badge" key={l}>
                  {l}
                </span>
              ))}
            </dd>
          </>
        )}
      </dl>
      <details>
        <summary>People & reviews</summary>
        <dl>
          <dt>Author</dt>
          <dd>{str(record(raw.author).login) || "Not recorded"}</dd>
          <dt>Assignees</dt>
          <dd>
            {people(
              list(raw.assignees).map((a) => str(a.login)),
              Array.isArray(raw.assignees) ? "Unassigned" : "Not recorded",
            )}
          </dd>
          <dt>Requested reviewers</dt>
          <dd>
            {people(
              list(raw.reviewRequests).map((a) =>
                str(a.login || a.slug || a.name),
              ),
              Array.isArray(raw.reviewRequests)
                ? "None requested"
                : "Not recorded",
            )}
          </dd>
          <dt>Submitted reviews</dt>
          <dd>
            {people(
              list(raw.reviews).map((a) =>
                [
                  str(record(a.author).login),
                  str(a.state).toLowerCase().replaceAll("_", " "),
                ]
                  .filter(Boolean)
                  .join(" · "),
              ),
              Array.isArray(raw.reviews) ? "None recorded" : "Not recorded",
            )}
          </dd>
        </dl>
      </details>
      <details>
        <summary>Commit & activity</summary>
        <dl>
          <dt>{merge ? "Merge commit" : sha ? "Head commit" : "Commit"}</dt>
          <dd>
            <ObjectLink kind="commit" href={commitHref(item.scope, sha)}>
              {sha.slice(0, 12) || "Not recorded"}
            </ObjectLink>
          </dd>
          {!!raw.baseRefName && (
            <>
              <dt>Target branch</dt>
              <dd>{str(raw.baseRefName)}</dd>
            </>
          )}
          <dt>Updated</dt>
          <dd>
            {item.updated_at
              ? new Date(item.updated_at).toLocaleString()
              : "Not recorded"}
          </dd>
        </dl>
      </details>
    </aside>
  );
}
