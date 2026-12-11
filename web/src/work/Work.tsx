import { useEffect, useRef, useState, type ReactNode } from "react";
import {
  ArrowUpRight,
  CheckCheck,
  ChevronLeft,
  ChevronRight,
  GitPullRequest,
  Settings2,
  Sparkles,
  Star,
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
import { Empty, LoadError, Spinner } from "../ui";
import { useResource, type Resource } from "../useResource";
import type { BrowserNode } from "../browser/model";
import { hierarchyEntries, workEntries } from "./presentation";
import WorkViews from "./WorkViews";
import WorkToolbar from "./WorkToolbar";
import { useTableDensity } from "../TablePreferences";
import { ObjectLink, repoHref } from "../objectLinks";

interface Hierarchy {
  title: string;
  description: string;
  parent?: BrowserNode;
  children: BrowserNode[];
  delivery: Resource<{ repositories: DeliveryReport[] }>;
  open: (id: string) => void;
  actions: (node: BrowserNode) => ReactNode;
  kind: string;
  kinds: string[];
  changeKind: (value: string) => void;
  summary?: ReactNode;
  detailAction?: ReactNode;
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
  hierarchy?: Hierarchy;
  embeddedTitle?: string;
}) {
  const hasWork = itemIds === undefined || itemIds.length > 0;
  const root = useRef<HTMLElement>(null);
  const { compact } = useTableDensity();
  useEffect(() => {
    const key = (event: KeyboardEvent) => {
      if (
        event.key !== "/" ||
        event.ctrlKey ||
        event.metaKey ||
        event.altKey ||
        event.shiftKey ||
        event.defaultPrevented
      )
        return;
      if (
        (event.target as HTMLElement).closest(
          "input, textarea, select, [contenteditable], [role='dialog'], [role='menu']",
        ) ||
        document.querySelector("[role='dialog'], [role='menu']")
      )
        return;
      const input =
        root.current?.querySelector<HTMLInputElement>(".work-search input");
      if (input) {
        event.preventDefault();
        input.focus();
      }
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, []);
  // View is presentation-only; hierarchy scope is owned by item_ids.
  const { view: _view, ...workFilter } = filter;
  const query = {
    ...workFilter,
    scope: hierarchy ? "" : filter.scope,
    item_ids: itemIds ?? null,
  };
  // The server owns search semantics; favorites can affect any work query.
  const baseKey = JSON.stringify([query, data.settings.preferences.favorites]);
  const [pagination, setPagination] = useState({ key: "", page: 0 });
  const page = pagination.key === baseKey ? pagination.page : 0;
  const key = JSON.stringify([baseKey, page]);
  const resource = useResource(
    hasWork ? key : null,
    `${data.data.epoch}:${data.data.revision}`,
    (signal) =>
      request<WorkResult>(
        "query",
        { ...query, offset: page * 100, limit: 100 },
        "POST",
        signal,
      ),
    100,
  );
  const rows = resource.data?.rows ?? [];
  const nodes = (hierarchy?.children ?? [])
    .filter(
      (node) =>
        node.target.type !== "work" &&
        `${node.title} ${node.subtitle} ${node.facts.map((fact) => fact.value).join(" ")}`
          .toLowerCase()
          .includes(filter.text.toLowerCase()),
    )
    .sort((a, b) => a.title.localeCompare(b.title));
  const entries = [
    ...(hierarchy
      ? hierarchyEntries(nodes, hierarchy.open, hierarchy.actions)
      : []),
    ...workEntries(rows, select),
  ];
  const groups = [
    ...new Set([
      ...(filter.group === "Stage" && !hierarchy ? stages.map(stageName) : []),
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
  const metrics = [
    {
      label: "Active work",
      value: resource.data?.counts.active ?? 0,
    },
    {
      label: "In progress",
      value: resource.data?.counts.progress ?? 0,
    },
    {
      label: "In review",
      value: resource.data?.counts.review ?? 0,
    },
    {
      label: "Dependencies",
      value: resource.data?.counts.blocked ?? 0,
    },
  ];
  return (
    <section
      ref={root}
      className={`work-page work-queue${compact ? " compact-queue" : ""}${hierarchy ? " hierarchy-work" : ""}`}
    >
      {embeddedTitle ? (
        <h2>{embeddedTitle}</h2>
      ) : (
        <div className="page-heading">
          <div>
            <h1>
              {hierarchy?.parent?.url || hierarchy?.parent?.repository ? (
                <ObjectLink
                  kind={
                    hierarchy.parent.kind === "Release" ? "release" : "repo"
                  }
                  href={
                    hierarchy.parent.url ||
                    repoHref(hierarchy.parent.repository!)
                  }
                >
                  {hierarchy.title}
                </ObjectLink>
              ) : (
                hierarchy?.title ||
                (filter.developer
                  ? `${filter.developer}’s workspace`
                  : "Work overview")
              )}
            </h1>
            {hierarchy?.description && <p>{hierarchy.description}</p>}
          </div>
          {hierarchy ? (
            hierarchy.detailAction
          ) : (
            <button className="button" onClick={saveView}>
              <Star size={14} /> Save view
            </button>
          )}
        </div>
      )}
      {breadcrumbs}
      {hierarchy?.summary && (
        <div className="browser-level-summary">{hierarchy.summary}</div>
      )}
      {!hierarchy && !embeddedTitle && (
        <div className="work-summary" aria-label="Work summary">
          {metrics.map((metric) => (
            <span key={metric.label}>
              <strong>{resource.data ? metric.value : "—"}</strong>{" "}
              {metric.label}
            </span>
          ))}
          <span className="summary-scope">
            Across selected scopes · all matches
          </span>
        </div>
      )}
      <WorkToolbar
        fixedCollection={!!embeddedTitle}
        developers={data.settings.config.users.map((user) => user.name)}
        filter={filter}
        changeFilter={changeFilter}
        scopes={[
          ...new Set(data.data.snapshot.items.map((item) => item.scope)),
        ]}
        hasWork={hasWork}
        hierarchy={hierarchy}
        loading={loading}
      />
      {resource.data && (
        <p className="filter-summary queue-result-count" aria-live="polite">
          {resource.data.total} items
          {hierarchy ? " in this level" : " matching current filters"}
        </p>
      )}
      {resource.data && (resource.data.total > 100 || page > 0) && (
        <div className="collection-controls work-pagination">
          <button
            className="button"
            disabled={!page}
            aria-label="Previous work page"
            title="Previous work page"
            onClick={() => setPagination({ key: baseKey, page: page - 1 })}
          >
            <ChevronLeft size={14} />
          </button>
          <span className="muted">
            Work {resource.data.total ? resource.data.offset + 1 : 0}–
            {resource.data.offset + rows.length} of {resource.data.total}
            <span className="pagination-note">
              {" "}
              · Totals include all matches
            </span>
          </span>
          <button
            className="button"
            disabled={resource.data.offset + rows.length >= resource.data.total}
            aria-label="Next work page"
            title="Next work page"
            onClick={() => setPagination({ key: baseKey, page: page + 1 })}
          >
            <ChevronRight size={14} />
          </button>
        </div>
      )}
      {hierarchy?.delivery.error && (
        <LoadError
          error={hierarchy.delivery.error}
          retry={hierarchy.delivery.retry}
        />
      )}
      {resource.error && (
        <LoadError error={resource.error} retry={resource.retry} />
      )}
      {loadingHierarchy || (resource.loading && !resource.data) ? (
        <div className="loading-state">
          <Spinner />{" "}
          {loadingHierarchy ? "Loading hierarchy…" : "Loading work…"}
        </div>
      ) : !configured && !hierarchy ? (
        <div className="welcome-panel">
          <Empty
            icon={<Workflow size={30} />}
            title="A workspace that works like you do."
            action={
              <button className="button primary" onClick={openSettings}>
                Connect your sources <ArrowUpRight size={15} />
              </button>
            }
          >
            Bring your tickets, pull requests, and releases together.
            <br />
            Choose what belongs here. We’ll connect the dots.
          </Empty>
          <div className="welcome-sources">
            <span>
              <GitPullRequest size={15} /> GitHub
            </span>
            <span className="diamond">◆</span>
            <span>Linear</span>
            <span className="diamond blue">◆</span>
            <span>Jira</span>
            <span className="welcome-private">
              <Sparkles size={13} /> Your data stays local
            </span>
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
                  : data.data.snapshot.items.length
                    ? "A little breathing room."
                    : "Your workspace is connected."
            }
            action={
              hierarchy && !hierarchy.kinds.length ? (
                <button className="button" onClick={openSettings}>
                  Configure sources
                </button>
              ) : (
                <button
                  className="button"
                  onClick={() => {
                    hierarchy?.changeKind("");
                    changeFilter({
                      text: "",
                      scope: "",
                      favorites_only: false,
                      include_done: true,
                    });
                  }}
                >
                  Reset filters
                </button>
              )
            }
          >
            {data.data.snapshot.items.length
              ? "No items match these filters. Try widening your view."
              : "Use Refresh to bring in your work from the selected sources."}
          </Empty>
        )
      ) : (
        <WorkViews
          entries={entries}
          groups={groups}
          view={filter.view}
          hierarchy={!!hierarchy}
          parent={hierarchy?.parent}
          relations={data.data.snapshot.edges}
          select={select}
          favorite={favorite}
          favorites={data.settings.preferences.favorites}
          browseScope={browseScope}
        />
      )}
      <div className="work-footnote">
        <Settings2 size={12} /> Source-backed statuses. Dependencies are shown
        separately.
      </div>
    </section>
  );
}
