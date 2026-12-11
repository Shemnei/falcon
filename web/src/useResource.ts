import { useEffect, useRef, useState } from "react";

export interface Resource<T> {
  data: T | null;
  loading: boolean;
  error: string;
  retry: () => void;
}

/** A result belongs to its query key. Revalidation retains only that key's data. */
export function useResource<T>(
  key: string | null,
  version: string,
  load: (signal: AbortSignal) => Promise<T>,
  delay = 0,
): Resource<T> {
  const loader = useRef(load);
  loader.current = load;
  const [attempt, setAttempt] = useState(0);
  const [state, setState] = useState<{
    key: string | null;
    data: T | null;
    loading: boolean;
    error: string;
  }>({ key: null, data: null, loading: false, error: "" });

  useEffect(() => {
    if (key === null) return;
    const abort = new AbortController();
    setState((previous) => ({
      key,
      data: previous.key === key ? previous.data : null,
      loading: true,
      error: "",
    }));
    const timer = setTimeout(() => {
      loader.current(abort.signal).then(
        (data) => {
          if (!abort.signal.aborted)
            setState({ key, data, loading: false, error: "" });
        },
        (error: unknown) => {
          if (!abort.signal.aborted)
            setState((previous) => ({
              ...previous,
              loading: false,
              error: error instanceof Error ? error.message : String(error),
            }));
        },
      );
    }, delay);
    return () => {
      clearTimeout(timer);
      abort.abort();
    };
  }, [key, version, attempt, delay]);

  return {
    data: key !== null && state.key === key ? state.data : null,
    loading: key !== null && (state.key !== key || state.loading),
    error: key !== null && state.key === key ? state.error : "",
    retry: () => setAttempt((value) => value + 1),
  };
}
