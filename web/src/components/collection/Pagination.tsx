import { ChevronLeft, ChevronRight } from "lucide-react";
import { IconButton } from "../primitives/Buttons";

export function pageNumber(value: string | null) {
  const n = Number(value);
  return Number.isSafeInteger(n) && n > 0 ? n : 0;
}
export function Pagination({
  page,
  total,
  size = 50,
  change,
  label,
  unit,
}: {
  page: number;
  total: number;
  size?: number;
  change: (page: number) => void;
  label: string;
  unit: string;
}) {
  const start = page * size,
    end = Math.min(start + size, total);
  return (
    <nav className="pagination" aria-label={`${label} pagination`}>
      <span aria-live="polite">
        {total > size && start < total ? `${start + 1}–${end} of ` : ""}
        {total}{" "}
        {total === 1 ? unit.replace(/ies$/, "y").replace(/s$/, "") : unit}
      </span>
      {(total > size || page > 0) && (
        <>
          <IconButton
            label={`Previous ${label} page`}
            disabled={!page}
            onClick={() =>
              change(
                Math.min(page - 1, Math.max(0, Math.ceil(total / size) - 1)),
              )
            }
          >
            <ChevronLeft size={16} />
          </IconButton>
          <IconButton
            label={`Next ${label} page`}
            disabled={end >= total}
            onClick={() => change(page + 1)}
          >
            <ChevronRight size={16} />
          </IconButton>
        </>
      )}
    </nav>
  );
}
