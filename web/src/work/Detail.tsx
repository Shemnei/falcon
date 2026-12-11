import {
  ArrowUpRight,
  Star,
  Maximize2,
  ArrowLeft,
  X,
  RefreshCw,
} from "lucide-react";
import type { AppState, Item } from "../types";
import { safeUrl, request } from "../api";
import { Avatar, Modal, LoadError, Spinner } from "../ui";
import { useResource } from "../useResource";
import { StatusChip } from "../StatusChip";
import { lazy, Suspense, useId, useMemo, useState } from "react";
import { comments, checks } from "./content";
import PrSidebar from "./PrSidebar";
import CheckRuns from "./CheckRuns";
import { ObjectLink, scopeHref, developerHref } from "../objectLinks";
import { itemRoute } from "../navigation";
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
  dependencyParams?: URLSearchParams;
}) {
  const cached = data.data.snapshot.items.find((item) => item.id === id);
  const [refreshError, setRefreshError] = useState("");
  const [sending, setSending] = useState(false);
  const job = data.refresh.jobs.find((job) => job.item_id === id);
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
    cached && cached.raw === undefined && !context ? id : null,
    `${data.data.epoch}:${data.data.revision}`,
    (signal) =>
      request<Item>(
        `item?id=${encodeURIComponent(id)}`,
        undefined,
        "GET",
        signal,
      ),
  );
  const item = detail.data || cached;
  const keys = useMemo(() => {
    const index = new Map<string, string | null>();
    for (const work of data.data.snapshot.items)
      index.set(work.key, index.has(work.key) ? null : work.id);
    return index;
  }, [data.data.snapshot.items]);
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
  const edges = data.data.snapshot.edges.filter(
    (edge) => edge.from === id || edge.to === id,
  );
  const discussion = comments(item?.raw);
  const runs = checks(item?.raw);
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
  const [selected, setSelected] = useState(
    dependencyParams ? "Relationships" : "Overview",
  );
  const active = tabs.includes(selected) ? selected : "Overview";
  const focusTab = (name: string) => {
    setSelected(name);
    document.getElementById(`${tabId}-${name}`)?.focus();
  };
  const content = (
    <>
      <div className="detail-header work-detail-header">
        <span className="detail-key" title={item?.key}>
          {item?.key || "Unavailable item"}
        </span>
        <div
          className="detail-actions"
          role="group"
          aria-label="Detail actions"
        >
          {item && (
            <>
              {!context && (
                <button
                  className="icon-button"
                  aria-label="Refresh this item"
                  title="Refresh this item"
                  disabled={sending || data.refresh.syncing}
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
          <button
            className="icon-button"
            aria-label={fullPage ? backLabel : "Close"}
            title={fullPage ? backLabel : "Close"}
            onClick={close}
          >
            {fullPage ? <ArrowLeft size={16} /> : <X size={18} />}
          </button>
        </div>
      </div>
      {!item ? (
        <div className="detail-body">
          {context && <p className="coverage">{context}</p>}
          <p>This item is outside the current cache or included scopes.</p>
        </div>
      ) : (
        <div className="detail-body">
          {context && <p className="coverage">{context}</p>}
          <div className="eyebrow">
            {item.source} /{" "}
            {item.source === "GitHub" ? (
              <button
                className="scope-link"
                onClick={() => openRepo(item.scope)}
              >
                {item.scope}
              </button>
            ) : (
              <ObjectLink kind="repo" href={scopeHref(item.source, item.scope)}>
                {item.scope}
              </ObjectLink>
            )}
          </div>
          <h2 className="item-title">{item.title}</h2>
          <div className="item-statuses">
            <StatusChip
              domain="workflow"
              stage={item.stage}
              value={item.source_status}
            />
            {runs.length && item.ci ? (
              <button
                className="inspect-checks"
                onClick={() => focusTab("Checks")}
                aria-label={`View checks: ${item.ci}`}
              >
                <StatusChip domain="ci" value={item.ci} />
              </button>
            ) : (
              <StatusChip domain="ci" value={item.ci} />
            )}
            <StatusChip domain="merge" value={item.merge_status} />
          </div>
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
          {detail.loading && (
            <p>
              <Spinner /> Loading source details…
            </p>
          )}
          {detail.error && (
            <LoadError error={detail.error} retry={detail.retry} />
          )}
          <div className="item-tab-content">
            <div
              className="item-tabs view-tabs"
              role="tablist"
              aria-label="Item details"
            >
              {tabs.map((name, index) => (
                <button
                  key={name}
                  id={`${tabId}-${name}`}
                  role="tab"
                  aria-selected={active === name}
                  aria-controls={`${tabId}-panel-${name}`}
                  tabIndex={active === name ? 0 : -1}
                  onClick={() => setSelected(name)}
                  onKeyDown={(event) => {
                    const next = {
                      ArrowRight: (index + 1) % tabs.length,
                      ArrowLeft: (index + tabs.length - 1) % tabs.length,
                      Home: 0,
                      End: tabs.length - 1,
                    }[event.key];
                    if (next !== undefined) {
                      event.preventDefault();
                      focusTab(tabs[next]);
                    }
                  }}
                >
                  {name}
                  {counts[name] !== undefined && (
                    <span className="tab-count">{counts[name]}</span>
                  )}
                </button>
              ))}
            </div>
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
                  <div className={isPr ? "pr-detail-layout" : "item-overview"}>
                    {!isPr && (
                      <dl className="properties item-metadata">
                        <dt>People</dt>
                        <dd>
                          {item.people.length
                            ? item.people.map((person) => (
                                <span className="person" key={person}>
                                  <Avatar name={person} />
                                  <ObjectLink
                                    kind="person"
                                    href={developerHref(person)}
                                  >
                                    {person}
                                  </ObjectLink>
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
                    )}
                    <section className="item-description">
                      <h3>Description</h3>
                      <Suspense
                        fallback={<p className="muted">Loading description…</p>}
                      >
                        <RichText reference={reference}>
                          {item.description || "No description provided."}
                        </RichText>
                      </Suspense>
                    </section>
                    {isPr && <PrSidebar item={item} />}
                  </div>
                  {item.raw != null && (
                    <details className="raw-record">
                      <summary>Inspect source record</summary>
                      <pre>{JSON.stringify(item.raw, null, 2)}</pre>
                    </details>
                  )}
                </>
              )}
              {active === "Checks" && <CheckRuns runs={runs} />}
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
    <Modal
      title={item?.title || "Item unavailable"}
      onClose={close}
      className="detail-drawer"
      showClose={false}
    >
      {content}
    </Modal>
  );
}
