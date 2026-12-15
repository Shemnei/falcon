import { useEffect, type ReactNode } from "react";
import { Pagination, pageNumber } from "../components/collection/Pagination";
import { currentParams, inspectionPatch, patchRoute } from "../navigation";
import { SaveViewButton } from "../components/primitives/Buttons";
import {
  ArrowUpRight,
  CircleDot,
  Layers3,
  OctagonAlert,
  CheckCheck,
  GitPullRequest,
  Workflow,
} from "lucide-react";
import { request } from "../api";
import type {
  AppState,
  DeliveryReport,
  Filter,
  Item,
  WorkResult,
} from "../types";
import { stages, stageName } from "../types";
import { Empty, LoadError } from "../components/primitives/controls";
import { Loading } from "../components/primitives/ResourceStatus";
import { useResource, type Resource } from "../useResource";
import type { BrowserNode } from "../browser/model";
import type { RecordTarget } from "../components/collection/Record";
import { hierarchyEntries, workEntries } from "./presentation";
import WorkViews, { useWorkColumns } from "./WorkViews";
import WorkToolbar from "./WorkToolbar";

const metrics = [
  { key: "active", label: "Active work", icon: Layers3 },
  { key: "progress", label: "In progress", icon: CircleDot },
  { key: "review", label: "In review", icon: GitPullRequest },
  { key: "blocked", label: "Blocked", icon: OctagonAlert },
] as const;

interface Hierarchy {
  title: string;
  description: string;
  parent?: BrowserNode;
  children: BrowserNode[];
  delivery: Resource<{ repositories: DeliveryReport[] }>;
  record: (node: BrowserNode) => RecordTarget;
  actions: (node: BrowserNode) => ReactNode;
  kind: string;
  kinds: string[];
  changeKind: (value: string) => void;
  overview?: ReactNode;
}

export default function Work({
  data,
  filter,
  changeFilter,
  select,
  favorite,
  openSettings,
  saveView,
  breadcrumbs,
  browseScope,
  itemIds,
  collection,
  hierarchy,
  embeddedTitle,
}: {
  data: AppState;
  filter: Filter;
  changeFilter: (patch: Partial<Filter>) => void;
  select: (id: string) => void;
  favorite: (id: string) => void;
  openSettings: () => void;
  saveView?: () => void;
  breadcrumbs?: ReactNode;
  browseScope: (item: Item) => void;
  itemIds?: string[];
  collection?: { source: Item["source"]; scope: string };
  hierarchy?: Hierarchy;
  embeddedTitle?: string;
}) {
  const hasWork = !hierarchy || !!collection || !!itemIds?.length;
  const params = currentParams();
  const showSummary =
    !embeddedTitle &&
    (!hierarchy || ["Project", "Team"].includes(hierarchy.parent?.kind ?? ""));
  const focus = showSummary
    ? metrics.find((m) => m.key === params.get("focus"))
    : undefined;
  const setFocus = (key = "") =>
    patchRoute({ ...inspectionPatch(), focus: key, page: "" });
  const reset = () => {
    if (focus) setFocus();
    if (hierarchy?.kind) hierarchy.changeKind("");
    changeFilter({
      text: "",
      ...(showSummary ? { scope: "" } : {}),
      ...(hasWork
        ? { developer: null, favorites_only: false, include_done: false }
        : {}),
    });
  };
  const columns = useWorkColumns(!!hierarchy, select, browseScope);
  // Hierarchy membership is independent of the toolbar scope filter.
  const { view: _view, ...workFilter } = filter;
  const query = {
    ...workFilter,
    focus: focus?.key,
    scope: hierarchy ? "" : filter.scope,
    item_ids: itemIds ?? null,
    collection,
  };
  // The server owns search semantics; favorites can affect any work query.
  const baseKey = JSON.stringify([query, data.settings.preferences.favorites]);
  const nodes = (hierarchy?.children ?? [])
    .filter(
      (node) =>
        node.target.type !== "work" &&
        `${node.title} ${node.subtitle} ${node.facts.map((fact) => fact.value).join(" ")}`
          .toLowerCase()
          .includes(filter.text.toLowerCase()),
    )
    .sort((a, b) => a.title.localeCompare(b.title));
  const page = pageNumber(params.get("page"));
  const offset = Math.max(0, page * 100 - nodes.length);
  const nodePage = nodes.slice(page * 100, page * 100 + 100);
  const key = JSON.stringify([baseKey, offset, nodePage.length]);
  const resource = useResource(
    hasWork ? key : null,
    `${data.data.epoch}:${data.data.revision}`,
    (signal) =>
      request<WorkResult>(
        "query",
        { ...query, offset, limit: Math.max(1, 100 - nodePage.length) },
        "POST",
        signal,
      ),
    100,
  );
  const rows = resource.data?.rows ?? [];
  const entries = [
    ...(hierarchy
      ? hierarchyEntries(nodePage, hierarchy.record, hierarchy.actions)
      : []),
    ...workEntries(rows.slice(0, 100 - nodePage.length)),
  ];
  const groups = [
    ...new Set([
      ...(filter.group === "Stage" && !hierarchy
        ? stages
            .filter((stage) => {
              if (focus?.key === "progress") return stage === "InProgress";
              if (focus?.key === "review") return stage === "Review";
              return (
                stage !== "Done" ||
                (filter.include_done && focus?.key !== "active")
              );
            })
            .map(stageName)
        : []),
      ...entries.flatMap((entry) => entry.groups),
    ]),
  ];
  const configured =
    data.settings.config.repositories.length +
      (data.settings.config.jira?.projects.length ?? 0) +
      (data.settings.config.linear?.teams.length ?? 0) >
    0;
  const loadingHierarchy =
    !!hierarchy && hierarchy.delivery.loading && !hierarchy.delivery.data;
  const failed = !!resource.error || !!hierarchy?.delivery.error;
  const loading = resource.loading || !!hierarchy?.delivery.loading;
  const total = nodes.length + (resource.data?.total ?? 0);
  const stalePage = !loading && !failed && total > 0 && page * 100 >= total;
  useEffect(() => {
    if (stalePage) patchRoute({ page: "" }, true);
  }, [stalePage]);
  return (
    <section
      className={`work-page work-queue${hierarchy ? " hierarchy-work" : ""}`}
    >
      {hierarchy?.overview ? (
        hierarchy.overview
      ) : embeddedTitle ? (
        <h2>{embeddedTitle}</h2>
      ) : (
        <div className="page-heading">
          <div>
            <h1>{hierarchy?.title || "Issues & PRs"}</h1>
            {hierarchy?.description && <p>{hierarchy.description}</p>}
          </div>
          <div className="button-row">
            {saveView && <SaveViewButton save={saveView} />}
          </div>
        </div>
      )}
      {breadcrumbs}
      {showSummary && configured && (
        <div className="work-summary" role="group" aria-label="Work summary">
          {metrics.map(({ key, label, icon: Icon }) => (
            <button
              key={key}
              data-focus={key}
              aria-pressed={focus?.key === key}
              onClick={() => setFocus(focus?.key === key ? "" : key)}
            >
              <Icon size={16} /> {label}{" "}
              <strong>{resource.data?.counts[key] ?? "—"}</strong>
            </button>
          ))}
        </div>
      )}
      {(configured || hierarchy || embeddedTitle) && (
        <WorkToolbar
          focus={focus && { label: focus.label, clear: () => setFocus() }}
          reset={reset}
          columns={filter.view === "List" && columns.menu}
          fixedCollection={!!embeddedTitle}
          developers={data.settings.config.users.map((user) => user.name)}
          filter={filter}
          changeFilter={changeFilter}
          scopes={[
            ...new Set([
              ...data.settings.config.repositories,
              ...(data.settings.config.jira?.projects ?? []),
              ...(data.settings.config.linear?.teams ?? []),
            ]),
          ]}
          hasWork={hasWork}
          hierarchy={hierarchy}
          loading={loading}
        />
      )}
      {hierarchy?.delivery.error && (
        <LoadError
          error={hierarchy.delivery.error}
          retry={hierarchy.delivery.retry}
        />
      )}
      {resource.error && (
        <LoadError
          error={resource.error}
          retry={resource.retry}
          cached={!!resource.data}
        />
      )}
      {stalePage || loadingHierarchy || (resource.loading && !resource.data) ? (
        <Loading label={loadingHierarchy ? "hierarchy" : "work"} />
      ) : !configured && !hierarchy ? (
        <div className="welcome-panel">
          <Empty
            icon={<Workflow size={30} />}
            title="Connect a source to see your work"
            action={
              <button className="button primary" onClick={openSettings}>
                Connect your sources <ArrowUpRight size={15} />
              </button>
            }
          >
            Choose the repositories, projects, or teams to include in Issues &
            PRs.
          </Empty>
          <div className="welcome-sources">
            <span>
              <GitPullRequest size={15} /> GitHub
            </span>
            <span className="diamond">◆</span>
            <span>Linear</span>
            <span className="diamond blue">◆</span>
            <span>Jira</span>
          </div>
        </div>
      ) : !entries.length ? (
        !failed && (
          <Empty
            icon={<CheckCheck size={28} />}
            title={
              embeddedTitle
                ? `No matching ${embeddedTitle.toLowerCase()}`
                : hierarchy
                  ? "No matching items at this level"
                  : data.data.snapshot.item_count
                    ? "No matching work"
                    : "Your workspace is connected."
            }
            action={
              hierarchy && !hierarchy.kinds.length ? (
                <button className="button" onClick={openSettings}>
                  Configure sources
                </button>
              ) : (
                <button className="button" onClick={reset}>
                  Reset filters
                </button>
              )
            }
          >
            {data.data.snapshot.item_count
              ? "No items match these filters. Try widening your view."
              : "Use Refresh to bring in your work from the selected sources."}
          </Empty>
        )
      ) : (
        <WorkViews
          columns={columns}
          sort={{
            key: filter.sort.startsWith("Title") ? "title" : "updated",
            desc:
              filter.sort === "Updated" || filter.sort === "TitleDescending",
            change: (key, desc) =>
              changeFilter({
                sort:
                  key === "title"
                    ? desc
                      ? "TitleDescending"
                      : "Title"
                    : desc
                      ? "Updated"
                      : "OldestUpdate",
              }),
          }}
          entries={entries}
          groups={groups}
          view={filter.view}
          hierarchy={!!hierarchy}
          parent={hierarchy?.parent}
          relations={resource.data?.edges ?? []}
          select={select}
          favorite={favorite}
          favorites={data.settings.preferences.favorites}
          browseScope={browseScope}
        />
      )}
      {(resource.data || hierarchy) && (
        <Pagination
          page={page}
          total={total}
          size={100}
          change={(p) => patchRoute({ ...inspectionPatch(), page: String(p) })}
          unit="items"
          label="work"
        />
      )}
    </section>
  );
}
