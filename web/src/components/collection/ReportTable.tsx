import { currentParams, patchRoute } from "../../navigation";
import CollectionToolbar from "./CollectionToolbar";
import { DataTable, useColumns, type Column } from "./DataTable";
import { Pagination, pageNumber } from "./Pagination";
import type { RecordTarget } from "./Record";

/** A server total marks an already sorted page. Small dimension tables stay local. */
export default function ReportTable<T>({
  name,
  label,
  rows,
  total,
  columns,
  record,
  unit = "records",
  scope = name,
}: {
  name: string;
  label: string;
  rows: T[];
  total?: number;
  columns: Column<T>[];
  record?: (row: T) => RecordTarget;
  unit?: string;
  scope?: string;
}) {
  const params = currentParams();
  const sortKey = `${scope}.sort`,
    direction = `${scope}.desc`,
    pageKey = `${scope}.page`;
  const active = columns.find((c) => c.id === params.get(sortKey));
  const desc = params.has(direction);
  const value = active?.value;
  const count = total ?? rows.length;
  const sorted =
    value && total === undefined
      ? [...rows].sort((a, b) => {
          const left = value(a),
            right = value(b);
          if (left === null || right === null)
            return Number(left === null) - Number(right === null);
          return (
            (desc ? -1 : 1) *
            (typeof left === "number" && typeof right === "number"
              ? left - right
              : String(left).localeCompare(String(right)))
          );
        })
      : rows;
  const layout = useColumns(
    name,
    columns.map((c) => ({ ...c, sortable: !!c.value })),
  );
  const page = Math.min(
    pageNumber(params.get(pageKey)),
    Math.max(0, Math.ceil(count / 50) - 1),
  );
  const change = (id: string, reverse: boolean) =>
    patchRoute({
      [sortKey]: id,
      [direction]: reverse ? "1" : "",
      [pageKey]: "",
    });
  const choices = columns
    .filter((c) => c.value)
    .map((c) => ({ value: c.id, label: c.label }));
  return (
    <div className="report-table">
      <CollectionToolbar
        label={label}
        displayLabel={`${label} display`}
        display={layout.menu}
        sort={
          choices.length
            ? {
                label: "Order by",
                value: active?.id ?? "",
                options: [{ value: "", label: "Report order" }, ...choices],
                change: (id) => change(id, false),
              }
            : undefined
        }
      />
      <DataTable
        label={label}
        columns={layout}
        rows={
          total === undefined ? sorted.slice(page * 50, page * 50 + 50) : rows
        }
        record={record}
        sort={{ key: active?.id ?? "", desc, change }}
      />
      {count > 50 && (
        <Pagination
          label={label}
          unit={unit}
          total={count}
          page={page}
          change={(p) => patchRoute({ [pageKey]: String(p) })}
        />
      )}
    </div>
  );
}
