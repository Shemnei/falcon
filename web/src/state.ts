import type { AppState, Filter, StateUpdate } from "./types";

export interface WorkspaceState {
  domains: StateUpdate;
  filter: Filter | null;
}

/** Delivery conclusions depend on both work (checks and links) and repository evidence. */
export function investigationVersion({ data, delivery }: AppState) {
  return `${data.epoch}:${data.revision}:${delivery.revision}`;
}

export type StateAction =
  | { type: "receive"; update: StateUpdate; applyFilter?: boolean }
  | { type: "filter"; filter: Filter };

function reconcile<T extends { epoch: number; revision: number }>(
  current: T | undefined,
  next: T | undefined,
): T | undefined {
  return next &&
    (!current ||
      next.epoch > current.epoch ||
      (next.epoch === current.epoch && next.revision > current.revision))
    ? next
    : current;
}

/** The only publication boundary for GETs, saves and SSE, including before boot. */
export function stateReducer(
  state: WorkspaceState,
  action: StateAction,
): WorkspaceState {
  if (action.type === "filter") return { ...state, filter: action.filter };
  const epoch = Math.max(
    ...Object.values(state.domains)
      .filter(Boolean)
      .map((d) => d.epoch),
    ...Object.values(action.update)
      .filter(Boolean)
      .map((d) => d.epoch),
  );
  const current = Object.fromEntries(
    Object.entries(state.domains).filter(([, d]) => d?.epoch === epoch),
  ) as StateUpdate;
  const update = Object.fromEntries(
    Object.entries(action.update).filter(([, d]) => d?.epoch === epoch),
  ) as StateUpdate;
  const domains: StateUpdate = {
    settings: reconcile(current.settings, update.settings),
    data: reconcile(current.data, update.data),
    delivery: reconcile(current.delivery, update.delivery),
    refresh: reconcile(current.refresh, update.refresh),
  };
  const settingsAccepted =
    action.update.settings?.epoch === domains.settings?.epoch &&
    action.update.settings?.revision === domains.settings?.revision;
  const loaded = loadedState(domains);
  return {
    domains,
    filter:
      loaded &&
      (state.filter === null || (action.applyFilter && settingsAccepted))
        ? loaded.settings.preferences.filter
        : state.filter,
  };
}

export function loadedState(domains: StateUpdate): AppState | null {
  const { settings, data, delivery, refresh } = domains;
  return settings && data && delivery && refresh
    ? { settings, data, delivery, refresh }
    : null;
}
