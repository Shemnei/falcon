import type { ReadySession } from "./useSession";
import type { Router } from "./useRouter";
import type { Preferences } from "./usePreferences";
import type { SettingsPage } from "../types";
import { Inspector, SplitPane } from "../components/workspace/Inspector";
import { Operations } from "../operations/Operations";
import Settings from "../settings/Settings";
import Workspace from "../work/Workspace";
import Inbox from "../work/Inbox";
import Detail from "../work/Detail";
import Metrics from "../metrics/Metrics";
import Delivery from "../delivery/Delivery";
import { repositoryQuery, useRepository } from "../delivery/history";
import { expandItem } from "../navigation";

export function WorkspacePage({
  session,
  route,
  preferences,
  openSettings,
  saveView,
}: {
  session: ReadySession;
  route: Router;
  preferences: Preferences;
  openSettings: (section?: SettingsPage) => Promise<void>;
  saveView: () => void;
}) {
  const { data, sync, receive } = session;
  const {
    operations,
    page,
    params,
    path,
    navigate,
    select,
    settings,
    settingsRef,
    jump,
    preview,
    previewRepo,
    fullItem,
    returnTo,
    selectedId,
    repoName,
    openItem,
    openRepo,
    requestedRepo,
    hierarchy,
  } = route;
  const { filter, changeFilter, favorite } = preferences;
  const developer = data.settings.config.users.find(
    (user) => user.name === filter.developer,
  );
  const changeDeveloper = (developer: string | null) =>
    changeFilter({ developer });
  const delivery = useRepository(
    data,
    requestedRepo
      ? repositoryQuery(requestedRepo, filter.developer, params, hierarchy)
      : null,
  );
  const repositoryProps = {
    resource: delivery,
    data,
    favorite,
    developer,
    select,
    navigate,
    openSettings: () => void openSettings(),
  };
  return (
    <SplitPane>
      {operations ? (
        <Operations
          developer={filter.developer}
          key={path}
          {...{ path, params, data, navigate, select, saveView }}
        />
      ) : settings ? (
        <Settings
          ref={settingsRef}
          jump={jump}
          initial={data}
          page={settings}
          onLeave={route.onLeave}
          onSaved={(next) => receive(next, true)}
          onSync={sync}
        />
      ) : page === "work" ? (
        <Workspace
          data={data}
          filter={filter}
          changeFilter={changeFilter}
          select={select}
          favorite={favorite}
          openSettings={() => void openSettings()}
          saveView={saveView}
          delivery={delivery}
          params={params}
          navigate={navigate}
          preview={preview}
        />
      ) : page === "inbox" ? (
        <Inbox
          data={data}
          developer={filter.developer}
          changeDeveloper={changeDeveloper}
          select={select}
          {...{ params, navigate, saveView, favorite }}
        />
      ) : page === "metrics" ? (
        <Metrics
          saveView={saveView}
          data={data}
          developer={filter.developer}
          changeDeveloper={changeDeveloper}
          params={params}
          navigate={navigate}
          favorite={favorite}
        />
      ) : fullItem ? (
        <Detail
          key={`${fullItem}:${params.get("view") || ""}`}
          dependencyParams={
            params.get("view") === "dependencies" ? params : undefined
          }
          id={fullItem}
          data={data}
          backLabel={returnTo ? "Back to investigation" : "Back to work"}
          close={() => navigate(returnTo?.startsWith("/") ? returnTo : "/work")}
          select={openItem}
          favorite={favorite}
          fullPage
          openFull={openItem}
          openRepo={openRepo}
        />
      ) : (
        <Delivery
          {...repositoryProps}
          repoName={repoName!}
          saveView={saveView}
          changeDeveloper={changeDeveloper}
        />
      )}
      {selectedId && page !== "metrics" && !settings && (
        <Detail
          key={selectedId}
          id={selectedId}
          data={data}
          close={() => select(null)}
          select={select}
          favorite={favorite}
          openFull={(id) => navigate(expandItem(id, path, params))}
          openRepo={openRepo}
        />
      )}
      {previewRepo && !selectedId && !settings && (
        <Inspector
          details
          title={previewRepo}
          close={() => preview("")}
          actions={
            <button className="button" onClick={() => openRepo(previewRepo)}>
              Open full page
            </button>
          }
        >
          <Delivery {...repositoryProps} repoName={previewRepo} />
        </Inspector>
      )}
    </SplitPane>
  );
}
