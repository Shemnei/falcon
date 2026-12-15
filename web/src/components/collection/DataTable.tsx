import { useContext, useState, type ReactNode } from "react";
import { ArrowDown, ArrowUp, ChevronRight } from "lucide-react";
import Table from "./Table";
import { ColumnsContext } from "./Preferences";
import { MenuItem, MenuToggle } from "../primitives/controls";
import { ObjectRecord, type RecordTarget } from "./Record";
import type { ColumnLayout } from "../../types";

export interface Column<T> {
  id: string;
  label: string;
  cell: (row: T) => ReactNode;
  sortable?: boolean;
  value?: (row: T) => string | number | null;
  className?: string;
}
const blank: ColumnLayout = { order: [], hidden: [], widths: {} };
const clamp = (width: number) => Math.round(Math.min(960, Math.max(64, width)));
export function useColumns<T>(table: string, definitions: Column<T>[]) {
  const { layouts, save } = useContext(ColumnsContext);
  const layout = layouts[table] ?? blank;
  const [drag, setDrag] = useState<{
    id: string;
    width: number;
    x: number;
    initial: number;
  } | null>(null);
  const columns = [...definitions].sort((a, b) => {
    const rank = (id: string) => {
      const index = layout.order.indexOf(id);
      return index < 0 ? Infinity : index;
    };
    return rank(a.id) - rank(b.id);
  });
  const visible = columns.filter(
    (c) => c.id === definitions[0].id || !layout.hidden.includes(c.id),
  );
  const move = (id: string, to: string) => {
    const order = columns.map((c) => c.id);
    if (!order.includes(id) || id === to) return;
    const index = order.indexOf(to);
    order.splice(order.indexOf(id), 1);
    order.splice(index, 0, id);
    save(table, { ...layout, order });
  };
  const resize = (id: string, width: number) =>
    save(table, {
      ...layout,
      widths: { ...layout.widths, [id]: clamp(width) },
    });
  const width = (id: string) =>
    drag?.id === id ? drag.width : layout.widths[id];
  const menu = (
    <>
      <div className="menu-label">Columns</div>
      {columns
        .filter((c) => c.id !== definitions[0].id)
        .map((c) => (
          <MenuToggle
            key={c.id}
            checked={!layout.hidden.includes(c.id)}
            onChange={(checked) =>
              save(table, {
                ...layout,
                hidden: checked
                  ? layout.hidden.filter((id) => id !== c.id)
                  : [...layout.hidden, c.id],
              })
            }
          >
            {c.label}
          </MenuToggle>
        ))}
      <MenuItem onClick={() => save(table, blank)}>Reset columns</MenuItem>
    </>
  );
  const header = (c: Column<T>, children: ReactNode, index: number) => (
    <div
      className="column-header"
      draggable
      onDragStart={(e) =>
        e.dataTransfer.setData("application/x-falcon-column", c.id)
      }
      onDragOver={(e) => e.preventDefault()}
      onDrop={(e) => {
        e.preventDefault();
        move(e.dataTransfer.getData("application/x-falcon-column"), c.id);
      }}
    >
      {children}
      <span
        role="separator"
        className="column-resize"
        aria-orientation="vertical"
        aria-label={`Resize ${c.label}`}
        aria-valuenow={width(c.id)}
        title="Drag to resize · Shift + arrows to reorder"
        tabIndex={0}
        onPointerDown={(e) => {
          e.preventDefault();
          e.currentTarget.setPointerCapture(e.pointerId);
          const initial = e.currentTarget.closest("th")!.offsetWidth;
          setDrag({ id: c.id, x: e.clientX, initial, width: initial });
        }}
        onPointerMove={(e) => {
          if (drag?.id === c.id)
            setDrag({
              ...drag,
              width: clamp(drag.initial + e.clientX - drag.x),
            });
        }}
        onPointerUp={() => {
          if (drag) {
            resize(c.id, drag.width);
            setDrag(null);
          }
        }}
        onPointerCancel={() => setDrag(null)}
        onKeyDown={(e) => {
          if (!["ArrowLeft", "ArrowRight"].includes(e.key)) return;
          e.preventDefault();
          const step = e.key === "ArrowLeft" ? -1 : 1;
          if (e.shiftKey) {
            const next = visible[index + step];
            if (next) move(c.id, next.id);
          } else
            resize(
              c.id,
              (width(c.id) ?? e.currentTarget.closest("th")!.offsetWidth) +
                step * 16,
            );
        }}
      />
    </div>
  );
  return { visible, menu, width, header };
}

export function DataTable<T>({
  label,
  rows,
  columns,
  record,
  group,
  sort,
  className = "",
}: {
  label: string;
  rows: T[];
  columns: ReturnType<typeof useColumns<T>>;
  record?: (row: T) => RecordTarget;
  group?: (row: T) => string;
  sort?: {
    key: string;
    desc: boolean;
    change: (key: string, desc: boolean) => void;
  };
  className?: string;
}) {
  const [collapsed, toggle] = useState<string[]>([]);
  const groups = new Map<string, T[]>();
  for (const row of rows) {
    const key = group?.(row) ?? "";
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key)!.push(row);
  }
  const { visible, width, header } = columns;
  return (
    <Table aria-label={label} className={`interactive-table ${className}`}>
      <thead>
        <tr>
          {visible.map((c, i) => {
            const active = sort?.key === c.id;
            return (
              <th
                scope="col"
                key={c.id}
                aria-label={c.label}
                style={{ width: width(c.id), minWidth: width(c.id) }}
                aria-sort={
                  active ? (sort.desc ? "descending" : "ascending") : undefined
                }
              >
                {header(
                  c,
                  sort && c.sortable ? (
                    <button
                      onClick={() => sort.change(c.id, active && !sort.desc)}
                    >
                      {c.label}
                      {active &&
                        (sort.desc ? (
                          <ArrowDown size={12} />
                        ) : (
                          <ArrowUp size={12} />
                        ))}
                    </button>
                  ) : (
                    c.label
                  ),
                  i,
                )}
              </th>
            );
          })}
        </tr>
      </thead>
      {Array.from(groups, ([key, members]) => (
        <tbody key={key}>
          {key && (
            <tr className="table-group">
              <th scope="rowgroup" colSpan={visible.length}>
                <button
                  aria-expanded={!collapsed.includes(key)}
                  onClick={() =>
                    toggle(
                      collapsed.includes(key)
                        ? collapsed.filter((k) => k !== key)
                        : [...collapsed, key],
                    )
                  }
                >
                  <ChevronRight size={14} />
                  {key} · {members.length}
                </button>
              </th>
            </tr>
          )}
          {!collapsed.includes(key) &&
            members.map((row, index) => {
              const target = record?.(row);
              const content = (
                <tr key={target?.id ?? index}>
                  {visible.map((c) => (
                    <td
                      key={c.id}
                      className={c.className}
                      style={{ maxWidth: width(c.id) }}
                    >
                      {c.cell(row)}
                    </td>
                  ))}
                </tr>
              );
              return target ? (
                <ObjectRecord key={target.id} target={target}>
                  {content}
                </ObjectRecord>
              ) : (
                content
              );
            })}
        </tbody>
      ))}
    </Table>
  );
}
