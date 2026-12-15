import type { ComponentProps } from "react";

/** Shared table presentation; callers retain semantic headers, rows and domain interactions. */
export default function Table({
  children,
  className = "",
  ...props
}: ComponentProps<"table">) {
  return (
    <div className="data-table">
      <div className="table-wrap">
        <table {...props} className={`data-table-content ${className}`}>
          {children}
        </table>
      </div>
    </div>
  );
}
