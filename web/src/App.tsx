import { Shell } from "./app/Shell";
import { useRouter } from "./app/useRouter";
import { useSession } from "./app/useSession";
import { useWorkspace } from "./app/useWorkspace";
import { usePreferences } from "./app/usePreferences";
import { Spinner } from "./components/primitives/controls";

export default function App() {
  // Capture shortcuts even if the first state request is still in flight.
  const shortcuts = useWorkspace();
  const session = useSession();
  const { data, error, reload } = session;
  const route = useRouter(data);
  const preferences = usePreferences(session, route);
  if (!data)
    return (
      <div className="boot">
        <img src="/favicon.svg" width="42" />
        <h2>Opening your workspace</h2>
        {error ? (
          <>
            <p className="error">{error}</p>
            <button onClick={reload}>Retry connection</button>
          </>
        ) : (
          <Spinner />
        )}
      </div>
    );
  return (
    <Shell
      shortcuts={shortcuts}
      session={{ ...session, data }}
      route={route}
      preferences={preferences}
    />
  );
}
