import { useState } from "react";

export function useLocal<T>(
  key: string,
  initial: T,
  valid: (value: unknown) => value is T,
): [T, (next: T) => void] {
  const [value, setValue] = useState<T>(() => {
    try {
      const saved: unknown = JSON.parse(localStorage.getItem(key) ?? "null");
      if (valid(saved)) return saved;
    } catch {
      /* Storage is optional. */
    }
    return initial;
  });
  return [
    value,
    (next) => {
      setValue(next);
      try {
        localStorage.setItem(key, JSON.stringify(next));
      } catch {
        /* Keep the in-session preference. */
      }
    },
  ];
}
