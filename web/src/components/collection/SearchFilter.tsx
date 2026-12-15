import { useId } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { CircleHelp, Search, X } from "lucide-react";

const guides = {
  delivery: {
    intro: "Combine terms with spaces. Prefix a term with - to exclude it.",
    examples: [
      ["repo:api env:staging", "Find a service and environment."],
      [
        "has:dependency-change -is:deployed",
        "Find changes without a matching successful attempt.",
      ],
    ],
    fields: "repo, env, is, has, depends-on, deployment",
  },
  graph: {
    intro: "Find node names, descriptions and relationship evidence.",
    examples: [["bun.lock", "Find a matching evidence path."]],
    fields: "Plain text only",
  },
  collection: {
    intro:
      "Search by name, identifier, or description. Text is matched as a phrase.",
    examples: [["platform", "Find entries containing this text."]],
    fields: "Plain text only",
  },
  inbox: {
    intro:
      "Search the active queue by item key, title, or reason. Quote a phrase to keep its words together.",
    examples: [
      ['source:GitHub reason:"Failed CI"', "Match both fields."],
      ["stage:Review stage:Ready", "Repeat a field to match either value."],
    ],
    fields: "source, scope, stage, kind, reason",
  },
  work: {
    intro:
      "Search work by key, title, or description. Separate terms with spaces to require all of them.",
    examples: [
      ['"release plan"', "Keep words together as a phrase."],
      [
        'source:GitHub status:"In progress"',
        "Match both fields. Quote values that contain spaces.",
      ],
      ["kind:pr -is:draft", "Use a minus sign to exclude a term."],
      [
        "is:favorite OR ci:failed",
        "Use uppercase OR to match either alternative.",
      ],
    ],
    fields:
      "source, scope (or repo), status, kind, author, reviewer, requested, dev, ci, is",
  },
  relationships: {
    intro:
      "Search connected items by key, title, or evidence. Use double quotes to match a phrase.",
    examples: [
      [
        'relation:"required by" kind:ticket',
        "Match both fields: tickets that depend on this item.",
      ],
      [
        "type:Dependency type:Implementation",
        "Repeat a field to match either value.",
      ],
      [
        'result:"Not satisfied"',
        "Find dependencies with a known unmet condition.",
      ],
    ],
    fields:
      "type, relation, kind, stage, status, source, scope, condition, result",
  },
};

export const queryTokens = (value: string) =>
  value.match(/(?:[^\s"]|"[^"]*"?)+/g) || [];

export function workSuggestions(scopes: string[], developers: string[]) {
  return [
    ...["GitHub", "Jira", "Linear"].map((v) => `source:${v}`),
    ...["draft", "ready", "open", "closed", "favorite"].map((v) => `is:${v}`),
    ...["Backlog", "Ready", "Review", "Done"].map((v) => `status:${v}`),
    'status:"In progress"',
    "kind:pr",
    "kind:ticket",
    "author:",
    "reviewer:",
    "requested:",
    "ci:failed",
    ...scopes.map((v) => `scope:${JSON.stringify(v)}`),
    ...developers.map((v) => `dev:${JSON.stringify(v)}`),
  ];
}
export default function SearchFilter({
  value,
  change,
  suggestions,
  hint = "field:value · “phrase” · -exclude · OR",
  placeholder = "Search work…",
  label,
  guide = "work",
}: {
  value: string;
  change: (value: string) => void;
  suggestions: string[];
  hint?: string;
  placeholder?: string;
  label: string;
  guide?: keyof typeof guides;
}) {
  const id = useId();
  const last = /(?:^|\s)(-?[\w-]*:[^\s]*|[\w-]*)$/.exec(value);
  const prefix = last
    ? value.slice(0, value.length - last[1].length)
    : `${value} `;
  const fragment = last?.[1] || "";
  const options = suggestions.filter((v) =>
    v.toLowerCase().startsWith(fragment.replace(/^-/, "").toLowerCase()),
  );
  return (
    <>
      <div className="inline-search work-search" title={hint}>
        <Search size={14} />
        <input
          aria-label={label}
          aria-description={hint}
          list={id}
          placeholder={placeholder}
          value={value}
          onChange={(e) => change(e.target.value)}
        />
        <datalist id={id}>
          {options.map((option) => (
            <option
              key={option}
              value={`${prefix}${fragment.startsWith("-") ? "-" : ""}${option}`}
            />
          ))}
        </datalist>
        {value ? (
          <button
            type="button"
            aria-label="Clear search"
            onClick={() => change("")}
          >
            <X size={14} />
          </button>
        ) : (
          <kbd>/</kbd>
        )}
      </div>
      <Dialog.Root>
        <Dialog.Trigger asChild>
          <button
            type="button"
            className="icon-button"
            aria-label="Search syntax help"
            title="Search syntax help"
          >
            <CircleHelp size={16} />
          </button>
        </Dialog.Trigger>
        <Dialog.Portal>
          <Dialog.Overlay className="overlay" />
          <Dialog.Content className="modal search-syntax-help">
            <Dialog.Title>Search syntax</Dialog.Title>
            <Dialog.Description>{guides[guide].intro}</Dialog.Description>
            <dl>
              {guides[guide].examples.map(([example, explanation]) => (
                <div key={example}>
                  <dt>
                    <code>{example}</code>
                  </dt>
                  <dd>{explanation}</dd>
                </div>
              ))}
            </dl>
            <p>
              <strong>Fields:</strong> {guides[guide].fields}.
            </p>
            <Dialog.Close
              className="icon-button modal-close"
              aria-label="Close search help"
            >
              <X size={18} />
            </Dialog.Close>
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>
    </>
  );
}
