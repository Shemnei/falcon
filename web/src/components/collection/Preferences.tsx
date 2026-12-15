import {
  createContext,
  useContext,
  useLayoutEffect,
  type ReactNode,
} from "react";
import { useLocal } from "../workspace/useLocal";
import type { ColumnLayout } from "../../types";

export const densities = ["Compact", "Standard", "Comfortable"] as const;
type Density = (typeof densities)[number];
const DensityContext = createContext<{
  density: Density;
  setDensity: (value: Density) => void;
}>({ density: "Standard", setDensity: () => {} });
export function DensityProvider({ children }: { children: ReactNode }) {
  const [density, setDensity] = useLocal<Density>(
    "falcon:density",
    "Standard",
    (v): v is Density => densities.some((d) => d === v),
  );
  useLayoutEffect(() => {
    document.documentElement.dataset.density = density;
  }, [density]);
  return (
    <DensityContext.Provider value={{ density, setDensity }}>
      {children}
    </DensityContext.Provider>
  );
}
export const useDensity = () => useContext(DensityContext);
export const ColumnsContext = createContext<{
  layouts: Record<string, ColumnLayout>;
  save: (table: string, layout: ColumnLayout) => void;
}>({ layouts: {}, save: () => {} });
