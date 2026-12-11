// Source records are retained in the cache. Normalize their presentation here,
// including records cached before comments were displayed by the UI.
export function record(value: unknown): Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : {};
}
function text(value: unknown): string {
  return typeof value === "string" ? value : "";
}
export function comments(raw: unknown) {
  const value = record(raw).comments;
  const entries = Array.isArray(value) ? value : record(value).nodes;
  return (Array.isArray(entries) ? entries : []).map((entry) => {
    const comment = record(entry);
    const author = record(comment.author ?? comment.user);
    return {
      body: text(comment.body),
      author: text(author.login ?? author.displayName ?? author.name),
      date: text(comment.createdAt ?? comment.created),
    };
  });
}
export function checks(raw: unknown) {
  const entries = record(raw).statusCheckRollup;
  return (Array.isArray(entries) ? entries : []).map((entry) => {
    const check = record(entry);
    return {
      name: text(check.name ?? check.context),
      workflow: text(check.workflowName),
      status: text(check.conclusion || check.state || check.status),
      url: text(check.detailsUrl ?? check.targetUrl),
    };
  });
}
