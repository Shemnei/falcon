export const scopeKey = ({
  source,
  scope,
}: {
  source: string;
  scope: string;
}) => JSON.stringify([source, scope]);
