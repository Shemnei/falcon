import { ChevronRight } from "lucide-react";
import type { BrowserNode } from "./model";
import { ObjectLink } from "../objectLinks";
import {
  ObjectRecord,
  type RecordTarget,
} from "../components/collection/Record";

export function NodeFacts({
  node,
  limit = 4,
}: {
  node: BrowserNode;
  limit?: number;
}) {
  return (
    <dl className="browser-facts">
      {node.facts.slice(0, limit).map((f) => (
        <div key={f.label}>
          <dt>{f.label}</dt>
          <dd>
            {f.linkKind ? (
              <ObjectLink href={f.href} kind={f.linkKind}>
                {f.value}
              </ObjectLink>
            ) : (
              f.value
            )}
          </dd>
        </div>
      ))}
    </dl>
  );
}
export function NodeActions({
  node,
  preview,
}: {
  node: BrowserNode;
  preview: (name: string) => void;
}) {
  return node.repository && node.kind === "Repository" ? (
    <div className="button-row">
      <button className="button" onClick={() => preview(node.repository!)}>
        Preview {node.title}
      </button>
    </div>
  ) : null;
}
export function NodeCard({
  node,
  target,
  actions,
}: {
  node: BrowserNode;
  target: RecordTarget;
  actions: React.ReactNode;
}) {
  return (
    <ObjectRecord target={target}>
      <article className="work-card browser-card">
        <div className="card-top">
          <span>{node.kind}</span>
          {node.children.length > 0 && (
            <span>
              {node.children.length} items <ChevronRight size={12} />
            </span>
          )}
        </div>
        <button className="card-title">{node.title}</button>
        <p className="muted small">{node.subtitle}</p>
        <NodeFacts node={node} />
        {actions}
      </article>
    </ObjectRecord>
  );
}
