import type { ReactNode } from "react";

/** Plain text from someone else, set to be read: paragraphs, "- " lists, and short lines before a list as headings. */
export function Prose({ text }: { text: string }) {
  const blocks = text.split(/\n{2,}/).map((block) => block.trim());
  return (
    <div className="grid max-w-[66ch] gap-3.5 text-[1.0625rem] leading-relaxed [overflow-wrap:anywhere]">
      {blocks.filter(Boolean).map((block, index) => {
        const lines = block.split("\n");
        const key = `${index}`;
        if (lines.every((line) => line.startsWith("- "))) {
          return (
            <ul key={key} className="grid gap-1.5">
              {lines.map((line) => (
                <li
                  key={line}
                  className="relative pl-6 before:absolute before:top-[0.72em] before:left-0 before:h-px before:w-3 before:bg-muted"
                >
                  {line.slice(2)}
                </li>
              ))}
            </ul>
          );
        }
        const heading = lines.length === 1 && block.length < 60 && blocks[index + 1]?.startsWith("- ");
        if (heading) {
          return (
            <h3 key={key} className="display mt-3 text-d5">
              {block.replace(/:$/, "")}
            </h3>
          );
        }
        return (
          <p key={key} className="whitespace-pre-line">
            {block}
          </p>
        );
      })}
    </div>
  );
}

/** Turns the https addresses in a text into links that say nothing about where the person came from. */
export function withLinks(text: string): ReactNode[] {
  const parts = text.split(/(https:\/\/[^\s<>"')\]]*[^\s<>"')\].,;:])/).map((words, at) => ({ words, key: `${at}` }));
  return parts.map(({ words, key }, index) =>
    index % 2 === 1 ? (
      <a
        key={key}
        href={words}
        target="_blank"
        rel="noopener noreferrer nofollow"
        className="link [overflow-wrap:anywhere]"
      >
        {words}
      </a>
    ) : (
      words
    ),
  );
}
