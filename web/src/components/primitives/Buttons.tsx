import * as Tooltip from "@radix-ui/react-tooltip";
import type { ComponentProps } from "react";
import { BookmarkPlus } from "lucide-react";
import { Spinner } from "./controls";

export function Button({
  variant = "secondary",
  busy,
  className = "",
  children,
  ...props
}: ComponentProps<"button"> & {
  variant?: "primary" | "secondary" | "subtle" | "danger";
  busy?: boolean;
}) {
  return (
    <button
      type="button"
      {...props}
      className={`button ${variant} ${className}`}
      disabled={busy || props.disabled}
      aria-busy={busy}
    >
      {busy && <Spinner />}
      {children}
    </button>
  );
}
export function IconButton({
  label,
  className = "",
  ...props
}: ComponentProps<"button"> & { label: string }) {
  return (
    <Tooltip.Root>
      <Tooltip.Trigger asChild>
        <button
          type="button"
          {...props}
          aria-label={label}
          className={`icon-button ${className}`}
        />
      </Tooltip.Trigger>
      <Tooltip.Portal>
        <Tooltip.Content className="tooltip" sideOffset={6}>
          {label}
        </Tooltip.Content>
      </Tooltip.Portal>
    </Tooltip.Root>
  );
}
export function SaveViewButton({ save }: { save: () => void }) {
  return (
    <Button onClick={save}>
      <BookmarkPlus size={14} />
      Save view
    </Button>
  );
}
