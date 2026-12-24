import rawChangelog from "../../CHANGELOG.md?raw";

export interface ChangelogGroup {
  heading: string;
  items: string[];
}

export interface ChangelogRelease {
  version: string;
  groups: ChangelogGroup[];
}

export const CHANGELOG_SEEN_KEY = "sonido_last_seen_changelog_version";
export const PENDING_NOTES_KEY_PREFIX = "sonido_release_notes_";

export function parseChangelogMarkdown(markdown: string): ChangelogRelease[] {
  const releases: ChangelogRelease[] = [];
  let currentRelease: ChangelogRelease | null = null;
  let currentGroup: ChangelogGroup | null = null;

  for (const rawLine of markdown.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith("# ")) continue;

    if (line.startsWith("## ")) {
      currentRelease = {
        version: line.slice(3).trim(),
        groups: [],
      };
      releases.push(currentRelease);
      currentGroup = null;
      continue;
    }

    if (!currentRelease) continue;

    if (line.startsWith("### ")) {
      currentGroup = {
        heading: line.slice(4).trim(),
        items: [],
      };
      currentRelease.groups.push(currentGroup);
      continue;
    }

    if (line.startsWith("- ") || line.startsWith("* ")) {
      const text = line.slice(2).trim();
      if (!text) continue;
      if (!currentGroup) {
        currentGroup = { heading: "Changes", items: [] };
        currentRelease.groups.push(currentGroup);
      }
      currentGroup.items.push(text);
    }
  }

  return releases.filter((r) => r.groups.some((g) => g.items.length > 0));
}

export function getChangelogReleases(): ChangelogRelease[] {
  return parseChangelogMarkdown(rawChangelog);
}

export function parseReleaseNotesBody(body: string | null | undefined, fallbackTitle = "Release Notes"): ChangelogGroup[] {
  if (!body || !body.trim()) return [];
  const groups: ChangelogGroup[] = [];
  let currentGroup: ChangelogGroup | null = null;

  for (const rawLine of body.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith("> ") || line.startsWith("## ")) continue;
    if (line.startsWith("### ")) {
      const heading = line.slice(4).trim();
      if (/^downloads$/i.test(heading)) break;
      currentGroup = { heading, items: [] };
      groups.push(currentGroup);
      continue;
    }
    if (line.startsWith("- ") || line.startsWith("* ")) {
      const text = line.slice(2).trim();
      if (!text) continue;
      if (!currentGroup) {
        currentGroup = { heading: fallbackTitle, items: [] };
        groups.push(currentGroup);
      }
      currentGroup.items.push(text);
    }
  }

  return groups.filter((g) => g.items.length > 0);
}
