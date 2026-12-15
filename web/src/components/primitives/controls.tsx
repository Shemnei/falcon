import * as Dialog from "@radix-ui/react-dialog";
import * as Dropdown from "@radix-ui/react-dropdown-menu";
import { X, Check, ChevronDown, LoaderCircle } from "lucide-react";
import { useState, type ReactNode } from "react";

export function Modal({
  title,
  description,
  children,
  onClose,
  className = "",
  showClose = true,
}: {
  title: string;
  description?: string;
  children: ReactNode;
  onClose: () => void;
  className?: string;
  showClose?: boolean;
}) {
  return (
    <Dialog.Root
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
    >
      <Dialog.Portal>
        <Dialog.Overlay className="overlay" />
        <Dialog.Content className={`modal ${className}`}>
          <Dialog.Title asChild>
            <span className="sr-only">{title}</span>
          </Dialog.Title>
          <Dialog.Description className="sr-only">
            {description || title}
          </Dialog.Description>
          {children}
          {showClose && (
            <Dialog.Close
              className="icon-button modal-close"
              aria-label="Close"
            >
              <X size={18} />
            </Dialog.Close>
          )}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
export function Menu({
  label,
  children,
  icon,
  ariaLabel,
  setting,
  active = false,
}: {
  label: string;
  children: ReactNode;
  icon?: ReactNode;
  ariaLabel?: string;
  setting?: string;
  active?: boolean;
}) {
  return (
    <Dropdown.Root>
      <Dropdown.Trigger
        className={`button subtle${active ? " selected" : ""}`}
        aria-label={ariaLabel}
        data-setting={setting}
      >
        {icon}
        {label}
        <ChevronDown size={13} />
      </Dropdown.Trigger>
      <Dropdown.Portal>
        <Dropdown.Content className="menu" sideOffset={7} align="end">
          {children}
        </Dropdown.Content>
      </Dropdown.Portal>
    </Dropdown.Root>
  );
}
export function MenuItem({
  children,
  onClick,
}: {
  children: ReactNode;
  onClick: () => void;
}) {
  return (
    <Dropdown.Item className="menu-item" onSelect={onClick}>
      {children}
    </Dropdown.Item>
  );
}
export function MenuToggle({
  children,
  checked,
  onChange,
}: {
  children: ReactNode;
  checked: boolean;
  onChange: (checked: boolean) => void;
}) {
  return (
    <Dropdown.CheckboxItem
      className="menu-item"
      checked={checked}
      onCheckedChange={onChange}
    >
      {children}
      <Dropdown.ItemIndicator>
        <Check size={14} />
      </Dropdown.ItemIndicator>
    </Dropdown.CheckboxItem>
  );
}

export function MenuChoices<T extends string>({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: T;
  options: readonly { value: T; label: string }[];
  onChange: (value: T) => void;
}) {
  const [search, setSearch] = useState("");
  const [limit, setLimit] = useState(25);
  const matches = options.filter((option) =>
    option.label.toLowerCase().includes(search.toLowerCase()),
  );
  return (
    <>
      {options.length > 12 && (
        <input
          className="menu-search"
          aria-label={`Search ${label}`}
          placeholder={`Search ${label}…`}
          value={search}
          onChange={(e) => {
            setSearch(e.target.value);
            setLimit(25);
          }}
          onKeyDown={(e) => {
            if (
              e.key.length === 1 ||
              e.key === "Backspace" ||
              e.key === "Delete" ||
              e.key === "Home" ||
              e.key === "End"
            )
              e.stopPropagation();
          }}
        />
      )}
      <Dropdown.RadioGroup
        aria-label={label}
        value={value}
        onValueChange={(next) => {
          const option = options.find((option) => option.value === next);
          if (option) onChange(option.value);
        }}
      >
        {matches.slice(0, limit).map((option) => (
          <Dropdown.RadioItem
            className="menu-item"
            key={option.value}
            value={option.value}
          >
            {option.label}
            <Dropdown.ItemIndicator>
              <Check size={14} />
            </Dropdown.ItemIndicator>
          </Dropdown.RadioItem>
        ))}
      </Dropdown.RadioGroup>
      {matches.length > limit && (
        <Dropdown.Item
          className="menu-item"
          onSelect={(e) => {
            e.preventDefault();
            setLimit(limit + 25);
          }}
        >
          Show 25 more ({matches.length - limit} remaining)
        </Dropdown.Item>
      )}
      {!matches.length && <p className="field-help">No matches</p>}
    </>
  );
}
export function ChoiceGroup({
  label,
  values,
  value,
  change,
}: {
  label: string;
  values: (string | [string, string])[];
  value: string;
  change: (next: string) => void;
}) {
  return (
    <>
      <div className="menu-label">{label}</div>
      <MenuChoices
        label={label}
        value={value}
        onChange={change}
        options={values.map((v) =>
          typeof v === "string"
            ? { value: v, label: v }
            : { value: v[0], label: v[1] },
        )}
      />
    </>
  );
}
export function Spinner() {
  return <LoaderCircle size={16} className="spin" />;
}
export function LoadError({
  error,
  retry,
  cached,
}: {
  error: string;
  retry: () => void;
  cached?: boolean;
}) {
  return (
    <div className="coverage" role="alert">
      Could not load data: {error} {cached && "Showing the last loaded data. "}
      <button className="button" onClick={retry}>
        Retry loading
      </button>
    </div>
  );
}
export function Avatar({
  name,
  size = "small",
}: {
  name: string;
  size?: "small" | "large";
}) {
  return (
    <span title={name} className={`avatar ${size}`}>
      {name
        .split(/[\s._-]/)
        .map((p) => p[0])
        .slice(0, 2)
        .join("")
        .toUpperCase() || "?"}
    </span>
  );
}
export function Empty({
  icon,
  title,
  children,
  action,
}: {
  icon: ReactNode;
  title: string;
  children: ReactNode;
  action?: ReactNode;
}) {
  return (
    <div className="empty" role="status">
      <div className="empty-icon">{icon}</div>
      <h2>{title}</h2>
      <p>{children}</p>
      {action}
    </div>
  );
}
