import { useEffect, useRef, useState } from "react";
import { CheckCircle2, Search } from "lucide-react";
import type { Discovery, Draft, Provider, SyncJob } from "../types";
import { request } from "../api";
import { Spinner } from "../ui";
import { Field, type UpdateDraft } from "./Settings";
import Scopes from "./Scopes";
import Credentials from "./Credentials";

export default function Sources({
  provider,
  demo,
  scan,
  draft,
  update,
  environment,
  applied,
  jobs,
  syncing,
  refresh,
}: {
  provider: Provider;
  demo: boolean;
  scan: object | null;
  draft: Draft;
  update: UpdateDraft;
  environment: Record<string, boolean>;
  applied: Draft["config"];
  jobs: SyncJob[];
  syncing: boolean;
  refresh: (
    provider: Provider,
    scopes: string[],
    full?: boolean,
    retryFailed?: boolean,
  ) => void;
}) {
  const [busy, setBusy] = useState("");
  const [error, setError] = useState("");
  const [status, setStatus] = useState("");
  const [discovered, setDiscovered] = useState<Discovery | null>(null);
  const [picking, setPicking] = useState(false);
  const [scanError, setScanError] = useState("");
  const noun =
    provider === "GitHub"
      ? "repositories"
      : provider === "Jira"
        ? "projects"
        : "teams";
  const controller = useRef<AbortController | null>(null);
  const { config } = draft;
  const connection =
    provider === "GitHub"
      ? "gh"
      : provider === "Jira"
        ? JSON.stringify([
            config.jira?.base_url,
            config.jira?.email_env,
            config.jira?.token_env,
          ])
        : config.linear?.token_env;
  useEffect(() => {
    controller.current?.abort();
    setDiscovered(null);
    setPicking(false);
    setScanError("");
    setStatus("");
    setError("");
    setBusy("");
    return () => controller.current?.abort();
  }, [connection]);
  const run = async (operation: "Check" | "Scopes", cursor?: string) => {
    controller.current?.abort();
    const abort = new AbortController();
    controller.current = abort;
    setBusy(operation);
    setError("");
    try {
      if (operation === "Scopes") setScanError("");
      const seen = new Set<string>();
      do {
        const append = !!cursor;
        const result = await request<Discovery>(
          "discover",
          { config, provider, operation, cursor },
          "POST",
          abort.signal,
        );
        if (abort.signal.aborted) return;
        if (operation === "Check") setStatus(result.message);
        else
          setDiscovered((previous) => ({
            ...result,
            choices: [
              ...new Map(
                [
                  ...(append ? previous?.choices || [] : []),
                  ...result.choices,
                ].map((c) => [c.id, c]),
              ).values(),
            ],
          }));
        cursor = result.next_cursor || undefined;
        if (cursor && seen.has(cursor))
          throw new Error("Scan paused: the source repeated a page cursor.");
        if (cursor) seen.add(cursor);
      } while (operation === "Scopes" && cursor);
    } catch (e) {
      if (!abort.signal.aborted)
        (operation === "Scopes" ? setScanError : setError)(
          e instanceof Error ? e.message : String(e),
        );
    } finally {
      if (!abort.signal.aborted) setBusy("");
    }
  };
  const enabled =
    provider === "GitHub" ||
    (provider === "Jira" ? !!config.jira : !!config.linear);
  const values =
    provider === "GitHub"
      ? config.repositories
      : provider === "Jira"
        ? config.jira?.projects || []
        : config.linear?.teams || [];
  const setValues = (values: string[]) =>
    update((d) => {
      if (provider === "GitHub") {
        d.config.repositories = values;
        for (const key of Object.keys(d.config.release_branches))
          if (!values.includes(key)) delete d.config.release_branches[key];
      } else if (provider === "Jira" && d.config.jira)
        d.config.jira.projects = values;
      else if (d.config.linear) d.config.linear.teams = values;
    });
  useEffect(() => {
    if (!scan || !enabled) return;
    setPicking(true);
    void run("Scopes");
  }, [scan]);
  const envHelp = (name: string) =>
    name in environment
      ? environment[name]
        ? "Available in the server process."
        : "Not set. Set this variable before starting Falcon."
      : "Availability is checked when you test the connection.";
  return (
    <>
      <p className="section-description">
        {provider === "GitHub"
          ? "Bring pull requests, CI checks, releases, and security alerts into your workspace."
          : provider === "Jira"
            ? "Connect your Jira Cloud instance and choose the projects you work in."
            : "Bring your Linear issues and team workflows into one focused view."}
      </p>
      <div className="setting-card">
        <div className="setting-card-title">
          <h3 data-setting="connection" tabIndex={-1}>
            Connection
          </h3>
          {provider === "GitHub" ? (
            <span className="badge">GitHub CLI</span>
          ) : (
            <label className="switch-label">
              <input
                type="checkbox"
                checked={enabled}
                onChange={(e) =>
                  update((d) => {
                    if (provider === "Jira")
                      d.config.jira = e.target.checked
                        ? {
                            base_url: "",
                            projects: [],
                            email_env: "JIRA_EMAIL",
                            token_env: "JIRA_API_TOKEN",
                          }
                        : null;
                    else
                      d.config.linear = e.target.checked
                        ? { teams: [], token_env: "LINEAR_API_KEY" }
                        : null;
                  })
                }
              />
              Enabled
            </label>
          )}
        </div>
        {provider === "GitHub" ? (
          <>
            <p>
              Falcon uses your existing <code>gh</code> authentication. No token
              to copy, no credentials in the browser.
            </p>
          </>
        ) : enabled && provider === "Jira" && config.jira ? (
          <>
            <Field label="Instance URL">
              <input
                placeholder="https://company.atlassian.net"
                value={config.jira.base_url}
                data-setting="instance"
                onChange={(e) =>
                  update((d) => {
                    d.config.jira!.base_url = e.target.value;
                  })
                }
              />
            </Field>
            <Credentials
              key={config.jira.base_url}
              provider="Jira"
              site={config.jira.base_url}
              demo={demo}
            />
            <details>
              <summary>Use environment variables</summary>
              <Field
                label="Email environment variable"
                help={envHelp(config.jira.email_env)}
              >
                <input
                  value={config.jira.email_env}
                  onChange={(e) =>
                    update((d) => {
                      d.config.jira!.email_env = e.target.value;
                    })
                  }
                />
              </Field>
              <Field
                label="API token environment variable"
                help={envHelp(config.jira.token_env)}
              >
                <input
                  value={config.jira.token_env}
                  onChange={(e) =>
                    update((d) => {
                      d.config.jira!.token_env = e.target.value;
                    })
                  }
                />
              </Field>
            </details>
          </>
        ) : enabled && config.linear ? (
          <>
            <Credentials provider="Linear" site="" demo={demo} />
            <details>
              <summary>Use environment variables</summary>
              <Field
                label="API key environment variable"
                help={envHelp(config.linear.token_env)}
              >
                <input
                  value={config.linear.token_env}
                  onChange={(e) =>
                    update((d) => {
                      d.config.linear!.token_env = e.target.value;
                    })
                  }
                />
              </Field>
            </details>
          </>
        ) : (
          <p>Enable this source to configure a connection.</p>
        )}
        {enabled && (
          <div className="button-row">
            <button
              className="button"
              disabled={!!busy}
              onClick={() => run("Check")}
              data-setting="check"
            >
              {busy === "Check" ? <Spinner /> : <CheckCircle2 size={14} />}{" "}
              Check connection
            </button>
          </div>
        )}
        {status && (
          <p className="success-message">
            <CheckCircle2 size={14} />
            {status}
          </p>
        )}
        {error && (
          <p role="alert" className="error">
            {error}
          </p>
        )}
      </div>
      {enabled && (
        <Scopes
          provider={provider}
          draft={draft}
          update={update}
          discovered={discovered}
          applied={
            provider === "GitHub"
              ? applied.repositories
              : provider === "Jira"
                ? applied.jira?.projects || []
                : applied.linear?.teams || []
          }
          picking={picking}
          togglePicker={() => setPicking(!picking)}
          scanIncomplete={busy === "Scopes" || !!scanError}
          discoveryControls={
            <div className="scope-discovery">
              <button
                className="button"
                disabled={!!busy}
                onClick={() =>
                  run(
                    "Scopes",
                    scanError
                      ? discovered?.next_cursor || undefined
                      : undefined,
                  )
                }
              >
                {busy === "Scopes" ? <Spinner /> : <Search size={14} />}
                {scanError ? "Resume scan" : `Find ${noun}`}
              </button>
              <span role="status">
                {busy === "Scopes"
                  ? `Scanning · ${discovered?.choices.length || 0} ${noun} found so far`
                  : discovered
                    ? `${discovered.choices.length} ${noun} found${scanError ? " so far" : " · Scan complete"}`
                    : "Search all pages available to this connection."}
              </span>
              {scanError && (
                <p className="error" role="alert">
                  {scanError}
                </p>
              )}
            </div>
          }
          values={values}
          change={setValues}
          jobs={jobs}
          syncing={syncing}
          refresh={refresh}
        />
      )}
    </>
  );
}
