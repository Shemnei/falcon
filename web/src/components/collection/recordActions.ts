import { safeUrl } from "../../api";

/** Use the same hash routes and provider URL policy for menus and the palette. */
export function recordActions({
  href,
  source,
  identifier,
}: {
  href?: string;
  source?: string;
  identifier?: string;
}) {
  const url = safeUrl(source ?? "");
  return {
    openSource: url
      ? () => {
          window.open(url, "_blank", "noopener,noreferrer");
        }
      : undefined,
    copyLink: href
      ? () =>
          navigator.clipboard.writeText(
            new URL("#" + href.replace(/^#/, ""), location.href).href,
          )
      : undefined,
    copyIdentifier: identifier
      ? () => navigator.clipboard.writeText(identifier)
      : undefined,
  };
}
