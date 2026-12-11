import { useEffect, useState } from "react";
import { request } from "../api";
import { Field } from "./Settings";

export default function Credentials({
  provider,
  site,
  demo,
}: {
  provider: "Jira" | "Linear";
  site: string;
  demo: boolean;
}) {
  const [stored, setStored] = useState(false),
    [email, setEmail] = useState(""),
    [token, setToken] = useState(""),
    [busy, setBusy] = useState(false),
    [error, setError] = useState("");
  useEffect(() => {
    const abort = new AbortController();
    if (!demo)
      request<boolean>(
        "settings/credential",
        { provider, site },
        "POST",
        abort.signal,
      )
        .then(setStored)
        .catch((e) => {
          if (!abort.signal.aborted) setError(e.message);
        });
    return () => abort.abort();
  }, [provider, site, demo]);
  const change = async (action: "save" | "forget") => {
    setBusy(true);
    setError("");
    try {
      setStored(
        await request<boolean>(
          "settings/credential",
          {
            provider,
            site,
            action,
            ...(action === "save" ? { email, token } : {}),
          },
          "PUT",
        ),
      );
      setToken("");
      setEmail("");
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };
  if (demo) return <p>Demo workspace · live connections are disabled.</p>;
  return (
    <fieldset className="credential-fields" disabled={busy}>
      <legend>
        {stored ? "Saved credentials" : "Connect with an API token"}
      </legend>
      <p>
        {stored
          ? "A token is saved locally. Enter a new one to replace it."
          : "Save credentials on this device, then check the connection. Project and team selections still require Apply."}
      </p>
      {provider === "Jira" && (
        <Field label="Atlassian account email">
          <input
            data-setting="email"
            type="email"
            value={email}
            onChange={(e) => setEmail(e.target.value)}
          />
        </Field>
      )}
      <Field label={provider === "Jira" ? "Jira API token" : "Linear API key"}>
        <input
          data-setting="token"
          type="password"
          autoComplete="new-password"
          value={token}
          onChange={(e) => setToken(e.target.value)}
        />
      </Field>
      <div className="button-row">
        <button
          className="button primary"
          disabled={
            !token.trim() ||
            (provider === "Jira" && (!email.trim() || !site.trim()))
          }
          onClick={() => change("save")}
        >
          {stored ? "Replace credentials" : "Save credentials"}
        </button>
        {stored && (
          <button className="button" onClick={() => change("forget")}>
            Forget credentials
          </button>
        )}
      </div>
      {error && (
        <p role="alert" className="error">
          {error}
        </p>
      )}
    </fieldset>
  );
}
