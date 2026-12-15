import { ArrowLeft, ArrowUpRight, type LucideIcon } from "lucide-react";
import type { ReactNode } from "react";
import { safeUrl } from "../api";

export function EntityHeader({
  icon: Icon,
  kind,
  title,
  trail,
  actions,
  status,
  source,
  back,
}: {
  icon: LucideIcon;
  kind: string;
  title: string;
  trail?: ReactNode;
  actions?: ReactNode;
  status?: ReactNode;
  source?: string;
  back?: { label: string; run: () => void };
}) {
  const url = source && safeUrl(source);
  return (
    <header className="entity-heading">
      <div className="entity-path">
        {back && (
          <button className="entity-back" onClick={back.run}>
            <ArrowLeft size={14} />
            {back.label}
          </button>
        )}
        <Icon size={15} />
        {kind}
        {trail && (
          <>
            <span>/</span>
            {trail}
          </>
        )}
      </div>
      <div className="entity-name">
        <h1>{title}</h1>
        {status}
      </div>
      {(actions || url) && (
        <div className="entity-actions">
          {actions}
          {url && (
            <a className="button" href={url} target="_blank" rel="noreferrer">
              Open source <ArrowUpRight size={14} />
            </a>
          )}
        </div>
      )}
    </header>
  );
}

export function Section({
  title,
  icon: Icon,
  action,
  children,
}: {
  title: string;
  icon: LucideIcon;
  action?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section className="entity-section" aria-label={title}>
      <div className="entity-section-heading">
        <h3>
          <Icon size={16} />
          {title}
        </h3>
        {action}
      </div>
      {children}
    </section>
  );
}

export function Split({
  children,
  aside,
}: {
  children: ReactNode;
  aside: ReactNode;
}) {
  return (
    <div className="entity-split">
      <div className="entity-stack">{children}</div>
      <div className="entity-stack entity-rail">{aside}</div>
    </div>
  );
}

export function Line({
  children,
  end,
  note,
}: {
  children: ReactNode;
  end?: ReactNode;
  note?: ReactNode;
}) {
  return (
    <div className="entity-line">
      <div>
        {children}
        {note && <small>{note}</small>}
      </div>
      {end}
    </div>
  );
}
