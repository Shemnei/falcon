import { DataTable, useColumns } from "../components/collection/DataTable";
import { Clock3, Inbox as InboxIcon, OctagonAlert } from "lucide-react";
import { Pagination, pageNumber } from "../components/collection/Pagination";
import ViewTabs from "../components/collection/ViewTabs";
import { workTarget } from "../components/collection/Record";
import { SaveViewButton } from "../components/primitives/Buttons";
import { updateRoute, patchRoute } from "../navigation";
import CollectionToolbar, {
  facetToken,
} from "../components/collection/CollectionToolbar";
import { request } from "../api";
import { useResource } from "../useResource";
import { ResourceStatus } from "../components/primitives/ResourceStatus";
import { StatusChip } from "../components/domain/StatusChip";
import { stageName, type AppState } from "../types";

type Entry = {
  item: import("../types").Item;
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
  changeDeveloper,
  select,
  params,
  navigate,
  saveView,
  favorite,
}: {
  data: AppState;
  developer: string | null;
  changeDeveloper: (name: string | null) => void;
  select: (id: string) => void;
  params: URLSearchParams;
  navigate: (s: string) => void;
  saveView: () => void;
  favorite: (id: string) => void;
}) {
  const attention = params.get("queue") === "attention";
  const query = params.get("q") || "",
    group = params.get("group") || "None",
    sort = params.get("sort") || "Priority";
  const change = (patch: Record<string, string>) =>
    navigate(updateRoute("/inbox", params, { page: "", ...patch }));
  const setQuery = (q: string) => patchRoute({ q, page: "" }, true);
  const search = new URLSearchParams({
    q: query,
    sort,
    queue: attention ? "attention" : "review",
    desc: params.get("desc") === "1" ? "1" : "0",
    page: String(pageNumber(params.get("page"))),
  });
  if (developer) search.set("developer", developer);
  const path = `inbox?${search}`;
  const resource = useResource(
    path,
    `${data.data.epoch}:${data.data.revision}`,
    (signal) =>
      request<{
        rows: Entry[];
        total: number;
        counts: number[];
        facets: Record<string, string[]>;
      }>(path, undefined, "GET", signal),
    query ? 120 : 0,
  );
  const {
    rows = [],
    facets = {},
    counts = [0, 0],
    total = 0,
  } = resource.data ?? {};
  const visible = rows.map((e) => ({
    e,
    item: e.item,
    reasons: attention ? e.attention : [e.review!],
  }));
  const queueCount = counts[Number(attention)];
  type Row = (typeof visible)[number];
  const bucket = (r: Row) => {
    const label =
      group === "Scope"
        ? r.item.scope
        : group === "Stage"
          ? stageName(r.item.stage)
          : group === "Reason"
            ? reasonName(r.reasons[0])
            : "All";
    return label;
  };
  const columns = useColumns<Row>("inbox", [
    {
      id: "Title",
      label: "Work item",
      sortable: true,
      cell: ({ item }) => (
        <>
          <button className="table-title" title={item.title}>
            <small>{item.key}</small>
            <span>{item.title}</span>
          </button>
        </>
      ),
    },
    {
      id: "Priority",
      label: "Reason",
      sortable: true,
      cell: ({ reasons, e }) => (
        <>
          {reasons.map((reason) => (
            <div
              key={reason}
              className={`inbox-reason${reasonName(reason) === "Blocked" ? " amber" : ""}`}
            >
              {reason}
            </div>
          ))}
          {!attention && e.wait_since && (
            <small className="inbox-wait" title={e.wait_since}>
              <Clock3 size={13} />
              Waiting{" "}
              {Math.max(
                0,
                Math.floor((Date.now() - Date.parse(e.wait_since)) / 3600000),
              )}
              h
            </small>
          )}
        </>
      ),
    },
    {
      id: "status",
      label: "Status",
      sortable: false,
      cell: ({ item }) => (
        <>
          <StatusChip
            domain="workflow"
            stage={item.stage}
            value={item.source_status}
            compact
          />
        </>
      ),
    },
    {
      id: "Oldest update",
      label: "Last updated",
      sortable: true,
      cell: ({ item }) =>
        Number.isFinite(Date.parse(item.updated_at))
          ? new Date(item.updated_at).toLocaleDateString()
          : "Unknown",
    },
  ]);
  const page = Math.min(
    pageNumber(params.get("page")),
    Math.max(0, Math.ceil(total / 50) - 1),
  );
  const queues = ["Ready for review", "Needs attention"];
  return (
    <section className="inbox-page">
      <header className="page-heading">
        <div>
          <h1>Inbox</h1>
          <p>Review requests and work that needs a follow-up.</p>
        </div>
        <SaveViewButton save={saveView} />
      </header>
      <CollectionToolbar
        developer={{
          value: developer,
          names: data.settings.config.users.map((u) => u.name),
          change: changeDeveloper,
        }}
        display={columns.menu}
        leading={
          <ViewTabs
            label="Inbox queue"
            options={queues}
            view={queues[Number(attention)]}
            change={(name) =>
              change({ queue: name === queues[1] ? "attention" : "" })
            }
            render={(name) => (
              <>
                {name === queues[0] ? (
                  <InboxIcon size={15} />
                ) : (
                  <OctagonAlert size={15} />
                )}
                {name}
                <span className="tab-count">
                  {counts[Number(name === queues[1])]}
                </span>
              </>
            )}
          />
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
          change: (group) => change({ group }),
          options: options(["None", "Scope", "Stage", "Reason"]),
        }}
        sort={{
          label: "Inbox ordering",
          value: sort,
          change: (sort) => change({ sort, desc: "" }),
          options: options(["Priority", "Oldest update", "Title"]),
        }}
      />
      <ResourceStatus resource={resource} label="inbox" />
      {!resource.data ? null : !visible.length ? (
        <div className="inbox-empty" role="status">
          {queueCount
            ? "No items match these filters."
            : attention
              ? "No items need attention."
              : "No items are waiting for review."}
          {queueCount > 0 && (
            <button className="button" onClick={() => setQuery("")}>
              Clear filters
            </button>
          )}
        </div>
      ) : (
        <DataTable
          label="Inbox items"
          className="work-table inbox-table"
          rows={visible}
          columns={columns}
          group={group === "None" ? undefined : bucket}
          sort={{
            key: sort,
            desc: params.get("desc") === "1",
            change: (sort, desc) => change({ sort, desc: desc ? "1" : "" }),
          }}
          record={({ item }) =>
            workTarget(
              item,
              select,
              favorite,
              data.settings.preferences.favorites.includes(item.id),
            )
          }
        />
      )}
      <Pagination
        page={page}
        total={total}
        label="inbox"
        unit="items"
        change={(p) => change({ page: String(p) })}
      />
    </section>
  );
}
