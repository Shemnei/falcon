import type { ComponentProps } from "react";
import { useTableDensity } from "./TablePreferences";
import CollectionToolbar from "./CollectionToolbar";
import "./table.css";

/** Shared table presentation; callers retain semantic headers, rows and domain interactions. */
export default function Table({
  children,
  className = "",
  controls = true,
  ...props
}: ComponentProps<"table"> & { controls?: boolean }) {
  const { compact } = useTableDensity();
  return (
    <div className={`data-table${compact ? " data-table-compact" : ""}`}>
      {controls && (
        <CollectionToolbar
          label={props["aria-label"] || "Table"}
          displayLabel={`${props["aria-label"] || "Table"} display`}
        />
      )}
      <div className="table-wrap">
        <table {...props} className={`data-table-content ${className}`}>
          {children}
        </table>
      </div>
    </div>
  );
}
