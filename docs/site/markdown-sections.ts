export type MarkdownHeading = { level: number; text: string; id: string; start: number; headingEnd: number; end: number };
export type MovedHeading = { path: string; fragment: string };

export type PageInfo = {
  path: string;
  title: string;
  description: string;
  modificationDate: string;
  headings: MarkdownHeading[];
  moved?: Record<string, MovedHeading>;
  digest: string;
};

export function pageDetails({ path, title, description, modificationDate, headings }: PageInfo) {
  return JSON.stringify({
    path, title, description, modificationDate,
    headings: headings.map(({ level, text, id }) => ({ level, text, section: id || undefined })),
  });
}

const rawSlug = (text: string) => text.toLowerCase().replace(/[^\p{L}\p{N}\s_-]/gu, '').trim().replace(/\s/g, '-');

export function headingSlug(text: string): string {
  const stripped = rawSlug(text);
  return /[\p{L}\p{N}]/u.test(stripped) ? stripped : 'section';
}

const plain = (heading: string) => heading.replaceAll('`', '').replace(/\s+/g, ' ').trim().toLowerCase();

export function sectionSlug(section: string): string {
  const raw = section.trim().replace(/^#/, '');
  try {
    return decodeURIComponent(raw);
  } catch {
    return raw;
  }
}

export function movedTarget(moved: Record<string, MovedHeading> | undefined, section: string): MovedHeading | undefined {
  if (!moved) return undefined;
  const slug = sectionSlug(section);
  if (!slug) return undefined;
  if (Object.hasOwn(moved, slug)) return moved[slug];
  const key = rawSlug(slug.replaceAll('`', ''));
  return /[\p{L}\p{N}]/u.test(key) && Object.hasOwn(moved, key) ? moved[key] : undefined;
}

export function sectionsOf(markdown: string, headings: MarkdownHeading[], section: string): string {
  const slug = sectionSlug(section);
  if (!slug) return '';
  const byId = headings.find(heading => heading.id && heading.id === slug);
  const name = plain(slug);
  return headings.flatMap((heading, index) => {
    if (byId ? heading !== byId : plain(heading.text) !== name) return [];
    const parents: string[] = [];
    let level = heading.level;
    for (let i = index - 1; i >= 0 && level > 1; i--) {
      const earlier = headings[i];
      if (earlier.level >= level) continue;
      parents.unshift(markdown.slice(earlier.start, earlier.headingEnd).trimEnd());
      level = earlier.level;
    }
    return [[...parents, markdown.slice(heading.start, heading.end)].join('\n').trimEnd()];
  }).join('\n\n');
}
