export type MarkdownHeading = { level: number; text: string; id: string; start: number; headingEnd: number; end: number };

const plain = (heading: string) => heading.replaceAll('`', '').replace(/\s+/g, ' ').trim().toLowerCase();

export function sectionsOf(markdown: string, headings: MarkdownHeading[], section: string): string {
  const identified = headings.filter(heading => heading.id && heading.id === section);
  const matches = identified.length ? identified : headings.filter(heading => plain(heading.text) === plain(section));
  return matches.map(heading => {
    const parents: string[] = [];
    let level = heading.level;
    for (const earlier of headings.slice(0, headings.indexOf(heading)).reverse()) {
      if (earlier.level >= level) continue;
      parents.unshift(markdown.slice(earlier.start, earlier.headingEnd).trimEnd());
      level = earlier.level;
    }
    return [...parents, markdown.slice(heading.start, heading.end)].join('\n').trimEnd();
  }).join('\n\n');
}
