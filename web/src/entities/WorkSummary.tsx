import {
  GitBranch,
  GitPullRequest,
  Link2,
  ListChecks,
  Waypoints,
} from "lucide-react";
import { StatusChip } from "../components/domain/StatusChip";
import EvidenceStatus from "../delivery/EvidenceStatus";
import { ObjectLink, nodeId, releaseHref, scopeHref } from "../objectLinks";
import type { Item, PrDelivery, Edge } from "../types";
import { Line, Section } from "./Layout";
import { record } from "../work/content";

function Membership({
  repo,
  delivery,
}: {
  repo: string;
  delivery: PrDelivery;
}) {
  return (
    <div className="work-membership">
      {delivery.candidate && (
        <Line
          end={
            <ObjectLink
              kind="release"
              href={releaseHref(repo, delivery.candidate, true)}
            >
              {delivery.candidate}
            </ObjectLink>
          }
        >
          Branch candidate
        </Line>
      )}
      <EvidenceStatus
        label="Candidate membership"
        status={delivery.candidate_status}
      />
      <Line
        end={
          <span>
            {delivery.releases.length
              ? delivery.releases.map((tag) => (
                  <ObjectLink
                    key={tag}
                    kind="release"
                    href={releaseHref(repo, tag)}
                  >
                    {tag}
                  </ObjectLink>
                ))
              : "No confirmed tag"}
          </span>
        }
      >
        Published releases
      </Line>
      <EvidenceStatus
        label="Release history"
        status={delivery.release_status}
      />
      {!!delivery.incomplete_releases.length && (
        <p className="muted">
          Unverified membership: {delivery.incomplete_releases.join(", ")}
        </p>
      )}
      {delivery.environments.map(([env, at, current]) => (
        <Line
          key={env}
          end={<time dateTime={at}>{new Date(at).toLocaleString()}</time>}
          note={current ? "Latest successful deployment" : "Last confirmed"}
        >
          <ObjectLink
            kind="deployment"
            href={scopeHref("GitHub", repo, [nodeId("environment", repo, env)])}
          >
            {env}
          </ObjectLink>
        </Line>
      ))}
      {!delivery.environments.length && (
        <Line end="No confirmed deployment">Environments</Line>
      )}
      <EvidenceStatus label="Deployments" status={delivery.deployment_status} />
    </div>
  );
}

export function WorkSummary({
  item,
  edges,
  items,
  follow,
  relationships,
}: {
  item: Item;
  edges: Edge[];
  items: Map<string, Item>;
  follow: (id: string) => void;
  relationships: () => void;
}) {
  const isPr = item.kind === "PullRequest";
  const evidence = item.work_evidence;
  const requirements = evidence?.requirements ?? [];
  const linked = Object.keys(evidence?.implementations ?? {});
  const raw = record(item.raw);
  const related = (id: string) => {
    const target = items.get(id);
    return target ? (
      <button className="work-ref" onClick={() => follow(id)}>
        <code>{target.key}</code> {target.title}
      </button>
    ) : (
      <code>{id} · unresolved reference</code>
    );
  };
  return (
    <>
      {!!requirements.length && (
        <Section
          icon={ListChecks}
          title="Requirements"
          action={<button onClick={relationships}>View evidence</button>}
        >
          {requirements.map((e, i) => {
            return (
              <Line
                key={i}
                end={<StatusChip domain="delivery" compact value={e.status} />}
                note={e.condition}
              >
                {related(e.target)}
                {e.evidence && (
                  <details>
                    <summary>Evidence</summary>
                    {e.evidence}
                  </details>
                )}
              </Line>
            );
          })}
        </Section>
      )}
      {evidence?.show_delivery && (
        <Section title="Delivery history" icon={Waypoints}>
          {item.pr_delivery ? (
            <Membership repo={item.scope} delivery={item.pr_delivery} />
          ) : (
            <p className="muted">No delivery evidence available.</p>
          )}
        </Section>
      )}
      {isPr &&
        (typeof raw.baseRefName === "string" ||
          typeof raw.reviewDecision === "string") && (
          <Section title="Merge & review" icon={GitBranch}>
            {typeof raw.baseRefName === "string" && (
              <Line end={<code>{raw.baseRefName}</code>}>
                {typeof raw.headRefName === "string" ? (
                  <code>{raw.headRefName} →</code>
                ) : (
                  "Target branch"
                )}
              </Line>
            )}
            {typeof raw.reviewDecision === "string" && raw.reviewDecision && (
              <Line end={raw.reviewDecision.replaceAll("_", " ").toLowerCase()}>
                Review decision
              </Line>
            )}
          </Section>
        )}
      {(!isPr || !!linked.length) && (
        <Section
          icon={isPr ? Link2 : GitPullRequest}
          title={isPr ? "Linked tickets" : "Implementation"}
          action={
            edges.length > 0 ? (
              <button onClick={relationships}>Relationships</button>
            ) : null
          }
        >
          {linked.map((id) => {
            const target = items.get(id);
            const delivery = evidence?.implementations[id];
            return (
              <div key={id}>
                <Line
                  end={
                    target && (
                      <StatusChip
                        compact
                        domain="workflow"
                        stage={target.stage}
                        value={target.source_status}
                      />
                    )
                  }
                >
                  {related(id)}
                </Line>
                {target && delivery && (
                  <Membership repo={target.scope} delivery={delivery} />
                )}
              </div>
            );
          })}
          {!linked.length && (
            <p className="muted">No implementation links observed.</p>
          )}
        </Section>
      )}
    </>
  );
}
