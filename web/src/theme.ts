import { createContext } from "react";

export type ColorMode = "dark" | "light";
// Palette identity is independent of brightness and of workspace layout.
export const defaultPalette = "slate-gruvbox";
export const ThemeContext = createContext<ColorMode>("dark");

export function initialMode(): ColorMode {
  try {
    return localStorage.getItem("falcon-theme") === "light" ? "light" : "dark";
  } catch {
    return "dark";
  }
}
