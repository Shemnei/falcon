import { createContext, useContext, useState, type ReactNode } from "react";

const DensityContext = createContext({
  compact: false,
  setCompact: (_compact: boolean) => {},
});

export function TablePreferences({ children }: { children: ReactNode }) {
  const [compact, update] = useState(() => {
    try {
      return localStorage.getItem("falcon-table-compact") === "true";
    } catch {
      return false;
    }
  });
  const setCompact = (next: boolean) => {
    update(next);
    try {
      localStorage.setItem("falcon-table-compact", String(next));
    } catch {
      /* Storage may be unavailable. */
    }
  };
  return (
    <DensityContext.Provider value={{ compact, setCompact }}>
      {children}
    </DensityContext.Provider>
  );
}

export const useTableDensity = () => useContext(DensityContext);
