import { useState } from "react";
import Table from "../Table";
import CollectionToolbar, {
  facetToken,
  normalizedToken,
} from "../CollectionToolbar";
import { queryTokens } from "./SearchFilter";
import { request } from "../api";
import { useResource } from "../useResource";
import { LoadError, Spinner } from "../ui";
import { StatusChip } from "../StatusChip";
import { stageName, type AppState } from "../types";

type Entry = {
  id: string;
  review: string | null;
  attention: string[];
  requested: boolean;
  wait_since?: string | null;
  blocked_days: number | null;
};
const options = (values: string[]) =>
  values.map((value) => ({ value, label: value }));
const reasonName = (s: string) =>
  s.startsWith("Block")
    ? "Blocked"
    : s.startsWith("In progress")
      ? "No recent update"
      : s;
export default function Inbox({
  data,
  developer,
  select,
  attention,
  setQueue,
}: {
  data: AppState;
  developer: string | null;
  select: (id: string) => void;
  attention: boolean;
  setQueue: (a: boolean) => void;
}) {
  const [query, setQuery] = useState("");
  const [group, setGroup] = useState("None");
  const [sort, setSort] = useState("Priority");
  const path =
    "inbox" + (developer ? "?" + new URLSearchParams({ developer }) : "");
  const resource = useResource(
    path,
    `${data.data.epoch}:${data.data.revision}`,
    (signal) => request<Entry[]>(path, undefined, "GET", signal),
  );
  const entries = resource.data || [];
  const items = new Map(data.data.snapshot.items.map((i) => [i.id, i]));
  const rows = entries.flatMap((e) => {
    const item = items.get(e.id);
    const reasons = attention ? e.attention : e.review ? [e.review] : [];
    return item && reasons.length
      ? [
          {
            e,
            item,
            reasons,
            fields: {
              source: [item.source],
              scope: [item.scope],
              stage: [stageName(item.stage)],
              kind: [item.kind === "Ticket" ? "Ticket" : "PR"],
              reason: reasons.map(reasonName),
            },
          },
        ]
      : [];
  });
  const facets: Record<string, string[]> = {};
  for (const row of rows)
    for (const [k, vs] of Object.entries(row.fields)) {
      const values = (facets[k] ??= []);
      for (const v of vs) if (!values.includes(v)) values.push(v);
    }
  const tokens = queryTokens(query).map(normalizedToken);
  const terms = tokens.filter(
    (t) => !Object.keys(facets).some((k) => t.startsWith(k + ":")),
  );
  const visible = rows
    .filter(
      ({ item, reasons, fields }) =>
        terms.every((t) =>
          [item.title, item.key, ...reasons]
            .join(" ")
            .toLowerCase()
            .includes(t),
        ) &&
        Object.entries(fields).every(([k, vs]) => {
          const values = tokens
            .filter((t) => t.startsWith(k + ":"))
            .map((t) => t.slice(k.length + 1));
          return (
            !values.length || vs.some((v) => values.includes(v.toLowerCase()))
          );
        }),
    )
    .sort((a, b) => {
      if (sort === "Priority") {
        const priority = attention
          ? (b.e.blocked_days ?? -1) - (a.e.blocked_days ?? -1)
          : Number(b.e.requested) - Number(a.e.requested);
        if (priority) return priority;
        if (!attention && a.e.wait_since !== b.e.wait_since)
          return (a.e.wait_since || "9999").localeCompare(
            b.e.wait_since || "9999",
          );
      }
      return sort === "Title"
        ? a.item.title.localeCompare(b.item.title)
        : a.item.updated_at.localeCompare(b.item.updated_at) ||
            a.item.key.localeCompare(b.item.key);
    });
  const groups = new Map<string, typeof visible>();
  for (const r of visible) {
    const label =
      group === "Scope"
        ? r.item.scope
        : group === "Stage"
          ? stageName(r.item.stage)
          : group === "Reason"
            ? reasonName(r.reasons[0])
            : "All";
    if (!groups.has(label)) groups.set(label, []);
    groups.get(label)!.push(r);
  }
  return (
    <section className="inbox-page">
      <header className="page-heading">
        <div>
          <h1>Inbox</h1>
          <p>
            {developer || "All developers"} · Review requests and work that
            needs a follow-up.
          </p>
        </div>
      </header>
      <CollectionToolbar
        leading={
          <div className="view-tabs" role="group" aria-label="Inbox queue">
            {["Ready for review", "Needs attention"].map((name, i) => (
              <button
                key={name}
                className={attention === !!i ? "selected" : ""}
                aria-pressed={attention === !!i}
                onClick={() => {
                  setQueue(!!i);
                  setQuery("");
                }}
              >
                {name}
                {resource.data && (
                  <span className="tab-count">
                    {
                      entries.filter((e) => (i ? e.attention.length : e.review))
                        .length
                    }
                  </span>
                )}
              </button>
            ))}
          </div>
        }
        search={{
          label: "Search inbox",
          value: query,
          change: setQuery,
          placeholder: "Search items or reasons…",
          guide: "inbox",
          hint: "Search by key, title, reason, or field:value",
          suggestions: Object.entries(facets).flatMap(([k, vs]) =>
            vs.map((v) => facetToken(k, v)),
          ),
        }}
        facets={facets}
        group={{
          label: "Inbox grouping",
          value: group,
          change: setGroup,
          options: options(["None", "Scope", "Stage", "Reason"]),
        }}
        sort={{
          label: "Inbox ordering",
          value: sort,
          change: setSort,
          options: options(["Priority", "Oldest update", "Title"]),
        }}
      />
      {resource.error ? (
        <LoadError error={resource.error} retry={resource.retry} />
      ) : resource.loading && !resource.data ? (
        <p>
          <Spinner /> Loading inbox…
        </p>
      ) : !visible.length ? (
        <div className="inbox-empty" role="status">
          {rows.length
            ? "No items match these filters."
            : attention
              ? "No items need attention."
              : "No items are waiting for review."}
          {rows.length > 0 && (
            <button className="button" onClick={() => setQuery("")}>
              Clear filters
            </button>
          )}
        </div>
      ) : (
        <div>
          <Table
            className="work-table inbox-table"
            aria-label="Inbox items"
            controls={false}
          >
            <thead>
              <tr>
                <th>Work item</th>
                <th>Reason</th>
                <th>Status</th>
                <th>Last updated</th>
              </tr>
            </thead>
            {Array.from(groups, ([name, members]) => (
              <tbody key={name}>
                {group !== "None" && (
                  <tr>
                    <th colSpan={4} scope="rowgroup">
                      {name}
                    </th>
                  </tr>
                )}
                {members.map(({ item, reasons, e }) => (
                  <tr key={item.id}>
                    <td>
                      <button
                        className="table-title"
                        onClick={() => select(item.id)}
                      >
                        <small>{item.key}</small>
                        <span>{item.title}</span>
                      </button>
                    </td>
                    <td>
                      {reasons.map((reason) => (
                        <div key={reason}>{reason}</div>
                      ))}
                      {!attention && e.wait_since && (
                        <small title={e.wait_since}>
                          Waiting{" "}
                          {Math.max(
                            0,
                            Math.floor(
                              (Date.now() - Date.parse(e.wait_since)) / 3600000,
                            ),
                          )}
                          h
                        </small>
                      )}
                    </td>
                    <td>
                      <StatusChip
                        domain="workflow"
                        stage={item.stage}
                        value={item.source_status}
                        compact
                      />
                    </td>
                    <td>
                      <span className="inbox-date-label" aria-hidden="true">
                        Updated{" "}
                      </span>
                      {Number.isFinite(Date.parse(item.updated_at))
                        ? new Date(item.updated_at).toLocaleDateString()
                        : "Unknown"}
                    </td>
                  </tr>
                ))}
              </tbody>
            ))}
          </Table>
        </div>
      )}
    </section>
  );
}
