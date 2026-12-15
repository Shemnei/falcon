import { useMemo } from "react";
import { request } from "../../api";
import { investigationVersion } from "../../state";
import { useResource } from "../../useResource";
import type { DeliveryReport, Item } from "../../types";
import { entities, workLinks, type Context, type Entry } from "./catalog";
import { actionsFor, useCommands } from "./commands";
import { index, parse, useMatches } from "./search";
import { stepResults, type Frame } from "./steps";
export const limit = 60;
const visible = (groups: Map<string, Entry[]>) =>
  [...groups.values()].flatMap((values) => values.slice(0, limit));

function useCatalog(ctx: Context, search: ReturnType<typeof parse>) {
  const { data } = ctx;
  const path = `delivery/repositories?${new URLSearchParams({ kind: "palette", q: search.text })}`;
  const delivery = useResource(
    (search.active === "Delivery" ||
      (search.active === "All" && search.text.length >= 2)) &&
      !search.structured
      ? path
      : null,
    investigationVersion(data),
    (signal) =>
      request<{ repositories: DeliveryReport[] }>(
        path,
        undefined,
        "GET",
        signal,
      ),
    100,
  );
  const all = delivery.data?.repositories;
  const nodes = useMemo(
    () => entities(data, all ?? []),
    [data.data.snapshot, data.settings.config, all],
  );
  const commands = useCommands(ctx);
  const nodeIndex = useMemo(() => index(nodes), [nodes]);
  const rows = useMemo(
    () => [...nodeIndex, ...index(commands)],
    [nodeIndex, commands],
  );
  const entries = useMemo(() => [...nodes, ...commands], [nodes, commands]);
  return { entries, rows, delivery };
}
export function usePaletteResults(ctx: Context, root: Frame, frame: Frame) {
  const { data } = ctx;
  const { step, subject } = frame;
  const search = useMemo(
    () => parse(root.query, root.category),
    [root.query, root.category],
  );
  const { entries, rows, delivery } = useCatalog(ctx, search);
  const matches = useMatches(ctx, search, rows);
  const nested = step === "actions" || step === "preview";
  const options = useMemo(
    () => (step && !nested ? stepResults(ctx, frame, entries, []) : null),
    [ctx, step, nested, frame, entries],
  );
  const base = options?.groups ?? matches.groups;
  const candidates = useMemo(() => visible(base), [base]);
  const target = nested
    ? (candidates.find((e) => e.id === subject?.id) ?? subject)
    : (candidates.find((e) => e.id === frame.selected) ?? candidates[0]);
  const item = target?.item;
  const detail = useResource(
    item?.id ?? null,
    investigationVersion(data),
    (signal) =>
      request<Item>(
        `item?id=${encodeURIComponent(item!.id)}`,
        undefined,
        "GET",
        signal,
      ),
    110,
  );
  const links = useMemo(
    () =>
      detail.data?.neighborhood
        ? workLinks(detail.data.neighborhood)
        : new Map(),
    [detail.data],
  );
  const actions = useMemo(
    () =>
      target
        ? actionsFor(
            ctx,
            target,
            item ? links.get(item.id) : undefined,
            detail.data ?? item,
          )
        : [],
    [ctx, target, links, detail.data, item],
  );
  const groups =
    step === "actions"
      ? stepResults(ctx, frame, entries, actions).groups
      : base;
  const results = step === "actions" ? visible(groups) : candidates;
  const selected =
    step === "actions"
      ? (results.find((e) => e.id === frame.selected) ?? results[0])
      : target;
  const position = selected ? results.indexOf(selected) : -1;
  const activeId = position >= 0 ? `palette-option-${position}` : undefined;
  const canAct = step !== "actions" && actions.length > 1;
  const preview = step === "preview";
  const needsDelivery = ["All", "Delivery", "Repositories"].includes(
    search.active,
  );
  const loading =
    !step && (matches.loading || (needsDelivery && delivery.loading));
  const failed =
    !step &&
    (matches.failed || (needsDelivery && delivery.error ? "Delivery" : ""));
  const source = actions.find((a) => a.id === "source");
  return {
    search,
    target,
    options,
    detail,
    actions,
    groups,
    results,
    selected,
    position,
    activeId,
    canAct,
    preview,
    loading,
    failed,
    source,
    awaitingWork: matches.awaitingWork,
    retry: matches.failed ? matches.retry : delivery.retry,
  };
}
