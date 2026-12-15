import ViewTabs from "../components/collection/ViewTabs";
import {
  ArrowUpRight,
  Star,
  Maximize2,
  ArrowLeft,
  RefreshCw,
  GitPullRequest,
  Ticket,
  FileText,
  Users,
} from "lucide-react";
import type { AppState, Item, Snapshot } from "../types";
import { empty } from "./evidence";
import { safeUrl, request } from "../api";
import { investigationVersion } from "../state";
import { Avatar, Spinner } from "../components/primitives/controls";
import { ResourceStatus } from "../components/primitives/ResourceStatus";
import { useResource } from "../useResource";
import { useJobs } from "../useJobs";
import { ciLabel, StatusChip } from "../components/domain/StatusChip";
import { lazy, Suspense, useId, useMemo, useState } from "react";
import { comments } from "./content";
import PrSidebar from "./PrSidebar";
import { WorkSummary } from "../entities/WorkSummary";
import { EntityHeader, Section, Split } from "../entities/Layout";
import CheckRuns from "./CheckRuns";
import { ObjectLink, scopeHref, Account } from "../objectLinks";
import { Inspector } from "../components/workspace/Inspector";
import { currentParams, patchRoute, itemRoute } from "../navigation";
const RichText = lazy(() => import("../RichText"));
const Relationships = lazy(() => import("./Relationships"));

export default function Detail(props: Parameters<typeof ItemDetail>[0]) {
  return <ItemDetail key={props.id} {...props} />;
}

function ItemDetail({
  id,
  data,
  close,
  select,
  favorite,
  fullPage = false,
  openFull,
  openRepo,
  backLabel = "Back to work",
  context,
  history,
  dependencyParams,
}: {
  id: string;
  data: AppState;
  close: () => void;
  select: (id: string) => void;
  favorite: (id: string) => void;
  fullPage?: boolean;
  openFull: (id: string) => void;
  openRepo: (name: string) => void;
  backLabel?: string;
  context?: string;
  history?: Snapshot;
  dependencyParams?: URLSearchParams;
}) {
  const cached = history?.items.find((item) => item.id === id);
  const [refreshError, setRefreshError] = useState("");
  const [sending, setSending] = useState(false);
  const jobs = useJobs(
    data.refresh,
    context ? null : `?item_id=${encodeURIComponent(id)}`,
  );
  const job = jobs.data?.jobs[0];
  const refresh = async () => {
    setSending(true);
    setRefreshError("");
    try {
      await request("sync", { item_id: id });
    } catch (e) {
      setRefreshError(e instanceof Error ? e.message : String(e));
    } finally {
      setSending(false);
    }
  };
  const detail = useResource(
    context ? null : id,
    investigationVersion(data),
    (signal) =>
      request<Item>(
        `item?id=${encodeURIComponent(id)}`,
        undefined,
        "GET",
        signal,
      ),
  );
  const item = detail.data || cached;
  const snapshot = history ?? detail.data?.neighborhood ?? empty;
  const items = useMemo(
    () => new Map(snapshot.items.map((i) => [i.id, i])),
    [snapshot.items],
  );
  const keys = useMemo(() => {
    const index = new Map<string, string | null>();
    for (const work of snapshot.items)
      index.set(work.key, index.has(work.key) ? null : work.id);
    return index;
  }, [snapshot.items]);
  const reference = (key: string) => {
    const target = keys.get(key);
    if (!target) return;
    const params = new URLSearchParams(window.location.hash.split("?")[1]);
    return (
      "#" +
      itemRoute(
        context
          ? { context: "history", id: target, params, full: false }
          : { context: "current", id: target },
      )
    );
  };
  const isFavorite = data.settings.preferences.favorites.includes(id);
  const edges = snapshot.edges.filter(
    (edge) => edge.from === id || edge.to === id,
  );
  const discussion = comments(item?.raw);
  const runs = item?.checks ?? [];
  const isPr = item?.kind === "PullRequest";
  const tabs = [
    "Overview",
    ...(discussion.length ? ["Comments"] : []),
    ...(isPr || runs.length ? ["Checks"] : []),
    ...(edges.length || !context ? ["Relationships"] : []),
  ];
  const counts: Record<string, number> = {
    Comments: discussion.length,
    Checks: runs.length,
    Relationships: edges.length,
  };
  const tabId = useId();
  const selected =
    currentParams().get("detailTab") ||
    (dependencyParams ? "Relationships" : "Overview");
  const setSelected = (detailTab: string) => patchRoute({ detailTab });
  const active = tabs.includes(selected) ? selected : "Overview";
  const focusTab = (name: string) => {
    setSelected(name);
    document.getElementById(`${tabId}-${name}`)?.focus();
  };
  const keyLabel = (
    <span className="detail-key" title={item?.key}>
      {item?.key || "Unavailable item"}
    </span>
  );
  const actions = (
    <div className="detail-actions" role="group" aria-label="Detail actions">
      {item && (
        <>
          {!context && (
            <button
              className="icon-button"
              aria-label="Refresh this item"
              title={
                data.settings.demo_mode
                  ? "Live refresh is disabled in demo mode"
                  : "Refresh this item"
              }
              disabled={
                sending || data.refresh.syncing || data.settings.demo_mode
              }
              onClick={refresh}
            >
              <RefreshCw size={16} />
            </button>
          )}
          <a
            className="icon-button"
            aria-label={`Open in ${item.source}`}
            title={`Open in ${item.source}`}
            href={safeUrl(item.url)}
            target="_blank"
            rel="noreferrer"
          >
            <ArrowUpRight size={16} />
          </a>
          <button
            className={`icon-button ${isFavorite ? "is-favorite" : ""}`}
            aria-label={isFavorite ? "Unfavorite" : "Favorite"}
            title={isFavorite ? "Unfavorite" : "Favorite"}
            aria-pressed={isFavorite}
            onClick={() => favorite(id)}
          >
            <Star size={16} fill={isFavorite ? "currentColor" : "none"} />
          </button>
        </>
      )}
      {!fullPage && item && (
        <button
          className="icon-button"
          aria-label="Open full page"
          title="Open full page"
          onClick={() => openFull(id)}
        >
          <Maximize2 size={16} />
        </button>
      )}
    </div>
  );
  const content = (
    <>
      {!item ? (
        <div className="detail-body">
          {fullPage && (
            <button className="entity-back" onClick={close}>
              <ArrowLeft size={14} />
              {backLabel}
            </button>
          )}
          {context && <p className="coverage">{context}</p>}
          <ResourceStatus resource={detail} label="source details" />
          {!detail.loading && !detail.error && (
            <p role="status">
              This item is outside the current cache or included scopes.
            </p>
          )}
        </div>
      ) : (
        <div className="detail-body">
          {context && <p className="coverage">{context}</p>}
          <EntityHeader
            icon={isPr ? GitPullRequest : Ticket}
            kind={isPr ? "Pull request" : "Ticket"}
            title={item.title}
            back={fullPage ? { label: backLabel, run: close } : undefined}
            actions={fullPage ? actions : undefined}
            trail={
              <>
                {item.source} /
                {item.source === "GitHub" ? (
                  <button
                    className="scope-link"
                    onClick={() => openRepo(item.scope)}
                  >
                    {item.scope}
                  </button>
                ) : (
                  <ObjectLink
                    kind="repo"
                    href={scopeHref(item.source, item.scope)}
                  >
                    {item.scope}
                  </ObjectLink>
                )}
                {fullPage && keyLabel}
              </>
            }
          />
          <div className="item-statuses">
            <StatusChip
              domain="workflow"
              stage={item.stage}
              value={item.source_status}
            />
            {item.ci ? (
              <button
                className="inspect-checks"
                onClick={() => focusTab("Checks")}
                aria-label={`View checks: ${ciLabel(item.ci)}`}
              >
                <StatusChip domain="ci" value={item.ci} />
              </button>
            ) : (
              <StatusChip domain="ci" value={item.ci} />
            )}
            <StatusChip domain="merge" value={item.merge_status} />
          </div>
          <ResourceStatus resource={jobs} label="item refresh status" />
          {!context && (refreshError || job?.error) && (
            <p role="alert" className="error">
              {refreshError || job?.error}
            </p>
          )}
          {!context && job && (
            <p className="field-help">
              Item refresh: {job.state}
              {job.last_success
                ? ` · ${new Date(job.last_success).toLocaleString()}`
                : ""}
            </p>
          )}
          <ResourceStatus resource={detail} label="source details" />
          <div className="item-tab-content">
            <ViewTabs
              className="item-tabs"
              label="Item details"
              id={tabId}
              panel={(name) => `${tabId}-panel-${name}`}
              options={tabs}
              view={active}
              change={setSelected}
              render={(name) => (
                <>
                  {name}
                  {counts[name] !== undefined && (
                    <span className="tab-count">{counts[name]}</span>
                  )}
                </>
              )}
            />
            {tabs
              .filter((name) => name !== active)
              .map((name) => (
                <div
                  key={name}
                  role="tabpanel"
                  id={`${tabId}-panel-${name}`}
                  aria-labelledby={`${tabId}-${name}`}
                  hidden
                />
              ))}
            <div
              role="tabpanel"
              tabIndex={0}
              id={`${tabId}-panel-${active}`}
              aria-labelledby={`${tabId}-${active}`}
              className="item-panel"
            >
              {active === "Overview" && (
                <>
                  <Split
                    aside={
                      isPr ? (
                        <PrSidebar
                          item={item}
                          context={context ? currentParams() : undefined}
                        />
                      ) : (
                        <Section title="Ticket details" icon={Users}>
                          <dl className="properties item-metadata">
                            <dt>People</dt>
                            <dd>
                              {item.people.length
                                ? item.people.map((person) => (
                                    <span className="person" key={person}>
                                      <Avatar name={person} />
                                      <Account
                                        id={person}
                                        profiles={
                                          item.account_profiles?.[person]
                                        }
                                        context={
                                          context ? currentParams() : undefined
                                        }
                                      />
                                    </span>
                                  ))
                                : "Unassigned"}
                            </dd>
                            <dt>Updated</dt>
                            <dd>
                              {item.updated_at
                                ? new Date(item.updated_at).toLocaleString()
                                : "Unknown"}
                            </dd>
                          </dl>
                        </Section>
                      )
                    }
                  >
                    <WorkSummary
                      item={item}
                      items={items}
                      edges={edges}
                      follow={select}
                      relationships={() => focusTab("Relationships")}
                    />
                    <Section title="Description" icon={FileText}>
                      <Suspense
                        fallback={<p className="muted">Loading description…</p>}
                      >
                        <RichText reference={reference}>
                          {item.description || "No description provided."}
                        </RichText>
                      </Suspense>
                    </Section>
                    {item.raw != null && (
                      <details className="raw-record">
                        <summary>Inspect source record</summary>
                        <pre>{JSON.stringify(item.raw, null, 2)}</pre>
                      </details>
                    )}
                  </Split>
                </>
              )}
              {active === "Checks" && <CheckRuns item={item} />}
              {active === "Comments" &&
                discussion.map((comment, index) => (
                  <article className="comment" key={index}>
                    <div className="muted small">
                      {comment.author || "Source comment"}
                      {comment.date &&
                        ` · ${new Date(comment.date).toLocaleString()}`}
                    </div>
                    <Suspense
                      fallback={<p className="muted">Loading comment…</p>}
                    >
                      <RichText reference={reference}>{comment.body}</RichText>
                    </Suspense>
                  </article>
                ))}
              {active === "Relationships" && (
                <Suspense fallback={<Spinner />}>
                  <Relationships
                    id={id}
                    data={data}
                    historical={!!context}
                    initial={snapshot}
                    fullPage={fullPage}
                    params={dependencyParams}
                    open={select}
                  />
                </Suspense>
              )}
            </div>
          </div>
        </div>
      )}
    </>
  );
  return fullPage ? (
    <section className="detail-page">{content}</section>
  ) : (
    <Inspector title={keyLabel} actions={actions} close={close} details>
      {content}
    </Inspector>
  );
}
