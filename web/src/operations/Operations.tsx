import { SaveViewButton } from "../components/primitives/Buttons";
import { pageNumber } from "../components/collection/Pagination";
import { patchRoute, updateRoute } from "../navigation";
import { investigationVersion } from "../state";
import type { Props } from "./contracts";
import { Explorer } from "./Explorer";
import { ServiceMatrix } from "./ServiceMatrix";
const pages: Record<string, [string, string]> = {
  "/delivery": [
    "Delivery overview",
    "Release branches against the latest published versions.",
  ],
  "/deployments": [
    "Deployments",
    "Latest reported attempt in each environment. Live traffic is not verified.",
  ],
  "/releases": [
    "Releases",
    "Compare candidates and published releases with their immediate predecessors.",
  ],
  "/security": ["Security", "Advisory exposure at inspected release commits."],
  "/dependencies": [
    "Dependencies",
    "Trace service, package and work relationships. Select a link to see its evidence.",
  ],
  "/blockers": [
    "Blockers",
    "Explicit work requirements that are unmet or missing evidence.",
  ],
};
export function Operations(props: Props) {
  const { path, params, data, navigate, saveView } = props;
  const [title, subtitle] = pages[path];
  const graph = path === "/dependencies" || path === "/blockers";
  const change = (patch: Record<string, string>) =>
    navigate(
      updateRoute(path, params, { page: "", inspect: "", item: "", ...patch }),
    );
  const ctx: import("./contracts").Context = {
    search: {
      label: `Search ${title}`,
      value: params.get("q") || "",
      change: (q) => patchRoute({ q, page: "", inspect: "", item: "" }, true),
      guide: graph ? "graph" : "delivery",
      hint: graph
        ? "Search entities and evidence"
        : "Use field:value or -exclude",
      suggestions: graph
        ? []
        : [
            "repo:",
            "env:",
            "is:blocked",
            "is:deployed",
            "has:dependency-change",
            "depends-on:",
            "deployment:failed",
          ],
      placeholder: graph
        ? "Find a service, issue, package or reference…"
        : "Search services…",
    },
    ...props,
    change,
    version: investigationVersion(data),
    page: pageNumber(params.get("page")),
  };
  return (
    <section className="operations">
      <header className="page-heading">
        <div>
          <h1>{title}</h1>
          <p>{subtitle}</p>
        </div>
        <SaveViewButton save={saveView} />
      </header>
      {graph ? <Explorer {...ctx} /> : <ServiceMatrix {...ctx} />}
    </section>
  );
}
