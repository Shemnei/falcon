import { useCallback, useEffect, useReducer, useState } from "react";
import { request } from "../api";
import { stateReducer, loadedState } from "../state";
import {
  defaultFilter,
  type Filter,
  type StateUpdate,
  type AppState,
} from "../types";

/** Every transport, including writes, publishes through the same reducer. */
export function useSession() {
  const [state, dispatch] = useReducer(stateReducer, {
    domains: {},
    filter: null,
  });
  const data = loadedState(state.domains);
  const storedFilter = state.filter ?? defaultFilter;
  const setFilter = (filter: Filter) => dispatch({ type: "filter", filter });
  const [error, setError] = useState("");
  const reportError = useCallback((e: unknown) => {
    if (!(e instanceof DOMException && e.name === "AbortError"))
      setError(e instanceof Error ? e.message : String(e));
  }, []);
  const reload = useCallback(async () => {
    try {
      const next = await request<AppState>("state");
      dispatch({ type: "receive", update: next });
    } catch (e) {
      reportError(e);
    }
  }, [reportError]);
  useEffect(() => {
    void reload();
    const events = new EventSource("/api/events");
    events.addEventListener("change", reload);
    events.addEventListener("progress", (event) => {
      const update: StateUpdate = JSON.parse(
        (event as MessageEvent<string>).data,
      );
      dispatch({ type: "receive", update });
    });
    events.addEventListener("open", reload);
    return () => events.close();
  }, [reload]);
  const refresh = async () => {
    await request("sync", {});
    await reload();
  };
  const sync = () => refresh().catch(reportError);
  const receive = (update: StateUpdate, applyFilter = false) =>
    dispatch({ type: "receive", update, applyFilter });
  return {
    data,
    storedFilter,
    setFilter,
    receive,
    error,
    reportError,
    clearError: () => setError(""),
    reload,
    refresh,
    sync,
  };
}
export type Session = ReturnType<typeof useSession>;
export type ReadySession = Session & { data: AppState };
