/** @typedef {import('../api/types.js').CheatEntry} CheatEntry */
/** @typedef {import('../api/types.js').InstalledCheat} InstalledCheat */

/**
 * Split one cheat file into its named sections using released parsing behavior.
 * Text before the first bracketed header and trailing whitespace are ignored.
 *
 * @param {string} content
 * @returns {{ name: string, content: string }[]}
 */
export function parseCheatSections(content) {
  /** @type {{ name: string, lines: string[] }[]} */
  const sections = [];
  /** @type {{ name: string, lines: string[] } | null} */
  let current = null;

  for (const line of content.split('\n')) {
    const trimmed = line.trim();
    if (trimmed.startsWith('[') && trimmed.endsWith(']') && trimmed.length > 2) {
      if (current) sections.push(current);
      current = {
        name: trimmed.slice(1, -1),
        lines: [line],
      };
    } else if (current) {
      current.lines.push(line);
    }
  }

  if (current) sections.push(current);
  return sections.map((section) => ({
    name: section.name,
    content: section.lines.join('\n').trimEnd(),
  }));
}

/**
 * Keep this transformation in sync with the backend filesystem contract.
 * Cropping happens before filtering to preserve released behavior.
 *
 * @param {string} sectionName
 */
export function toCheatName(sectionName) {
  return sectionName.slice(0, 60).replace(/[^\w\s\-()]/g, '').trim();
}

/** @param {string} sectionName @param {string} buildId */
export function cheatFileName(sectionName, buildId) {
  return toCheatName(sectionName) || `cheat_${buildId}`;
}

/**
 * @typedef {Object} CheatSection
 * @property {string} name
 * @property {string} content
 * @property {number} entryId
 * @property {number} sectionIndex
 * @property {boolean} custom
 * @property {string[]} [packMembers]
 * @property {boolean} [singleEntry]
 * @property {string|null} [fingerprint]
 * @property {string} credits
 */

/**
 * @typedef {Object} CheatBuildGroup
 * @property {string} buildId
 * @property {string} credits
 * @property {CheatSection[]} sections
 * @property {{ entryId: number, content: string }[]} customEntries
 */

/**
 * Group catalog entries without losing source-row identity or section order.
 *
 * @param {CheatEntry[]} entries
 * @returns {CheatBuildGroup[]}
 */
export function groupCheatEntries(entries) {
  /** @type {Map<string, CheatBuildGroup>} */
  const groups = new Map();

  for (const entry of entries) {
    const buildId = entry.buildId.toUpperCase();
    let group = groups.get(buildId);
    if (!group) {
      group = { buildId, credits: '', sections: [], customEntries: [] };
      groups.set(buildId, group);
    }

    if (!entry.custom && !group.credits && entry.credits.trim()) {
      group.credits = entry.credits;
    }
    const sections = entry.sections ?? parseCheatSections(entry.content);
    if (entry.custom && entry.packName) {
      group.sections.push({
        name: entry.packName, content: entry.content, entryId: entry.id, sectionIndex: 0,
        custom: true, singleEntry: true, credits: entry.credits,
        packMembers: sections.map(section => section.name),
      });
      continue;
    }
    // Older entries may have several separately installable sections per database row.
    if (entry.custom && sections.length !== 1) {
      group.customEntries.push({ entryId: entry.id, content: entry.content });
    }
    sections.forEach((section, sectionIndex) => {
      group.sections.push({
        ...section,
        entryId: entry.id,
        sectionIndex,
        custom: entry.custom,
        singleEntry: entry.custom && sections.length === 1,
        credits: entry.credits,
      });
    });
  }

  return [...groups.values()];
}

/** @param {CheatSection | import('../api/community').Revision} row @param {string} buildId */
export function catalogFileName(row, buildId) {
  return 'packMembers' in row && row.packMembers ? row.name : cheatFileName(row.name, buildId);
}

export const cheatSortOptions = /** @type {const} */ ([
  { value: 'custom', label: 'Added cheats first' },
  { value: 'community', label: 'Community cheats first' },
  { value: 'name', label: 'Name (A–Z)' },
]);

/** @param {string|null} value */
export function cheatSortOrder(value) {
  return cheatSortOptions.find(option => option.value === value)?.value ?? 'custom';
}

const byName = new Intl.Collator(undefined, { sensitivity: 'base', numeric: true });

/**
 * @param {CheatSection[]} sections
 * @param {import('../api/community').Revision[]} community
 * @param {ReturnType<typeof cheatSortOrder>} order
 */
export function sortBuildCheats(sections, community, order) {
  if (order === 'community') return [...community, ...sections];
  if (order === 'name') {
    return [...sections, ...community].sort((a, b) => byName.compare(a.name, b.name));
  }
  return [...sections.filter(section => section.custom),
    ...sections.filter(section => !section.custom), ...community];
}

/** @param {string} buildId @param {string} cheatName */
export function installedTupleKey(buildId, cheatName) {
  return JSON.stringify([buildId.toUpperCase(), cheatName]);
}

/** @param {InstalledCheat[]} installed */
export function createInstalledIndex(installed) {
  return new Set(installed.map((item) => installedTupleKey(item.buildId, item.cheatName)));
}

/** @param {number} entryId @param {number} sectionIndex */
export function sectionActionKey(entryId, sectionIndex) {
  return JSON.stringify([entryId, sectionIndex]);
}
