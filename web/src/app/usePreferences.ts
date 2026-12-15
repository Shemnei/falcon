import { useEffect, useRef } from "react";
import type { Session } from "./useSession";
import type { Router } from "./useRouter";
import type { AppState, ColumnLayout, Filter, SavedView } from "../types";
import {
  captureView,
  inspectionPatch,
  viewRoute,
  workspaceFilter,
} from "../navigation";
import { request } from "../api";

export function usePreferences(session: Session, route: Router) {
  const { data, storedFilter, setFilter, receive, reportError } = session;
  const { page, path, params, navigate, replace } = route;
  const saves = useRef<Promise<unknown>>(Promise.resolve());
  const saveTimer = useRef<ReturnType<typeof setTimeout> | undefined>(
    undefined,
  );
  useEffect(() => () => clearTimeout(saveTimer.current), []);
  const filter =
    page === "work"
      ? workspaceFilter(storedFilter, params)
      : params.has("developer")
        ? { ...storedFilter, developer: params.get("developer") || null }
        : storedFilter;
  // A scoped deep link also sets the developer for the next workspace.
  useEffect(() => {
    if (data && filter.developer !== storedFilter.developer)
      setFilter({ ...storedFilter, developer: filter.developer });
  }, [data, filter.developer, storedFilter]);
  const savePreferences = (patch: {
    filter?: Filter;
    favorite?: string;
    save_view?: { name: string; view: SavedView };
    default_view?: string;
    columns?: { table: string; layout: ColumnLayout };
  }) => {
    const save = saves.current.then(async () => {
      const next = await request<Pick<AppState, "settings">>(
        "preferences",
        patch,
        "PUT",
      );
      receive(next);
    });
    saves.current = save.catch(() => {});
    return save;
  };
  const favorite = (id: string) =>
    void savePreferences({ favorite: id }).catch(reportError);
  const changeFilter = (patch: Partial<Filter>) => {
    const next = { ...filter, ...patch };
    setFilter(next);
    if (
      page === "work" ||
      ("developer" in patch &&
        ["metrics", "inbox", "repository"].includes(page))
    ) {
      const current = new URLSearchParams(window.location.hash.split("?")[1]);
      if (!patch.view) current.delete("page");
      if (page === "metrics") {
        for (const key of [
          "label",
          "full",
          "contributor",
          ...Object.keys(inspectionPatch()),
        ])
          current.delete(key);
        for (const key of [...current.keys()])
          if (key.endsWith(".page")) current.delete(key);
      }
      const route = viewRoute(captureView(path, current, next));
      if ("text" in patch) {
        replace(route);
      } else navigate(route);
    }
    clearTimeout(saveTimer.current);
    saveTimer.current = setTimeout(() => {
      void savePreferences({ filter: next }).catch(reportError);
    }, 250);
  };
  const flushFilter = () => {
    clearTimeout(saveTimer.current);
    return savePreferences({ filter });
  };
  const saveView = (name: string) =>
    savePreferences({
      save_view: { name, view: captureView(path, params, filter) },
    });
  const saveColumns = (table: string, layout: ColumnLayout) =>
    void savePreferences({ columns: { table, layout } }).catch(reportError);
  return {
    filter,
    changeFilter,
    favorite,
    saveView,
    saveColumns,
    savePreferences,
    flushFilter,
    pending: () => saves.current,
  };
}
export type Preferences = ReturnType<typeof usePreferences>;
