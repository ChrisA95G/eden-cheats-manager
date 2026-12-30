import { normalizeTitleId } from './library.js';

/** @param {File} file */
export async function readCheatFile(file) {
  if (!/\.txt$/i.test(file.name)) throw Error('Choose a .txt file.');
  if (file.size > 4 * 1024 * 1024) throw Error('Choose a text file up to 4 MB.');
  const bytes = await file.arrayBuffer();
  try {
    return new TextDecoder('utf-8', { fatal: true }).decode(bytes).replace(/\r\n?/g, '\n');
  } catch {
    throw Error('Save the file as UTF-8 text and try again.');
  }
}

/** A bare 16-digit filename identifies a build. A name is only useful when
 * the entire filename stem matches a single game in the library.
 * @param {string} filename @param {string} content
 * @param {import('../api/types.js').GameGroup[]} [games] */
export function cheatFileIds(filename, content, games = []) {
  const stem = filename.replace(/\.txt$/i, '').trim();
  const header = stem + '\n' + content.slice(0, 4096).split(/^\s*[\[{]/m, 1)[0];
  const title = /(?:^|[^a-z0-9])(?:tid|title[ _-]*id)[ :=_#-]*(?:0x)?([a-f0-9]{16})(?![a-z0-9])/i.exec(header);
  const build = /(?:^|[^a-z0-9])(?:bid|build[ _-]*id)[ :=_#-]*(?:0x)?([a-f0-9]{16})(?![a-z0-9])/i.exec(header);
  const pair = /(?:^|[^a-z0-9])(01[a-f0-9]{14})[\s_\-\]\[]+([a-f0-9]{16})(?![a-z0-9])/i.exec(stem);
  const bare = /^[a-f0-9]{16}$/i.test(stem) ? stem : '';
  const names = bare || !stem ? [] : games.filter(game => game.baseName.trim().toLowerCase() === stem.toLowerCase());
  const namedTitle = names.length === 1 ? names[0].baseTitleId : '';
  return {
    titleId: normalizeTitleId(title?.[1] ?? pair?.[1] ?? namedTitle),
    buildId: normalizeTitleId(build?.[1] ?? pair?.[2] ?? bare),
  };
}

/** @param {string} titleId @param {import('../api/types.js').GameGroup} game */
export function matchesGame(titleId, game) {
  const base = (/** @type {string} */ id) => normalizeTitleId(id).replace(/800$/, '000');
  return !titleId || [game.baseTitleId, game.baseGame?.titleId ?? '', ...game.updates.map(item => item.titleId)]
    .some(id => base(id) === base(titleId));
}

/** @param {ReturnType<typeof cheatFileIds>} ids @param {import('../api/types.js').GameGroup} game
 * @param {string} chosenBuild @param {string} buildId */
export function importConflicts(ids, game, chosenBuild, buildId) {
  const build = normalizeTitleId(buildId);
  return {
    game: !matchesGame(ids.titleId, game),
    version: !!chosenBuild && !!build && build !== normalizeTitleId(chosenBuild),
    file: !!ids.buildId && !!build && build !== ids.buildId,
  };
}
