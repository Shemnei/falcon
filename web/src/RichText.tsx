import Markdown from "react-markdown";
import remarkGfm from "remark-gfm";
import rehypeRaw from "rehype-raw";
import rehypeSanitize from "rehype-sanitize";
import type { Root, Element, ElementContent } from "hast";

export default function RichText({
  children,
  reference,
}: {
  children: string;
  reference?: (key: string) => string | undefined;
}) {
  // Only link unambiguous cached issue keys and qualified PR references in prose.
  // Leave authored links, code samples and unknown identifiers untouched.
  const references = () => (tree: Root) => {
    if (!reference) return;
    const visit = (parent: Root | Element) => {
      for (let i = 0; i < parent.children.length; i++) {
        const node = parent.children[i];
        if (
          node.type === "element" &&
          !["a", "pre", "code"].includes(node.tagName)
        )
          visit(node);
        if (node.type !== "text") continue;
        const parts: ElementContent[] = [];
        let start = 0;
        for (const m of node.value.matchAll(
          /(?<![\w./-])(?:[\w.-]+\/[\w.-]+#\d+|[A-Z][A-Z0-9_]*-\d+)\b/g,
        )) {
          const href = reference(m[0]);
          if (!href) continue;
          parts.push(
            { type: "text", value: node.value.slice(start, m.index) },
            {
              type: "element",
              tagName: "a",
              properties: { href },
              children: [{ type: "text", value: m[0] }],
            },
          );
          start = m.index + m[0].length;
        }
        if (parts.length) {
          parts.push({ type: "text", value: node.value.slice(start) });
          parent.children.splice(i, 1, ...parts);
          i += parts.length - 1;
        }
      }
    };
    visit(tree);
  };
  return (
    <div className="rich-text">
      <Markdown
        remarkPlugins={[remarkGfm]}
        rehypePlugins={[rehypeRaw, rehypeSanitize, references]}
      >
        {children}
      </Markdown>
    </div>
  );
}
