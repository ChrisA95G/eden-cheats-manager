// Both the sharing form and the Worker use the same file and fingerprint inputs.
export const TERMS_VERSION = '1';
export const RIGHTS_CONFIRMATION = 'I have the right to share this cheat and any included master code, and I agree to the sharing terms.';

/** @param {{up:number, down:number} | undefined} rating */
export function voteSummary(rating) {
  if (!rating) return '';
  const total = rating.up + rating.down;
  if (!total) return 'No votes yet';
  if (total === 1) return rating.up ? '1 player says it works' : '1 player says it doesn’t work';
  return `${rating.up} of ${total} ${rating.up === 1 ? 'says' : 'say'} it works`;
}

// Encodings follow the Atmosphère cheat VM specification:
// https://github.com/Atmosphere-NX/Atmosphere/blob/master/docs/features/cheats.md#cheat-code-format
/** @param {string} first @returns {number} Expected 32-bit words in one instruction. */
function wordCount(first) {
  const wide = first[1] === '8' ? 2 : 1;
  if (/^0[1248][0-4].00/.test(first) || /^1[1248][0-4][1-6][01]/.test(first)) return 2 + wide;
  if (/^2[01]000000$/.test(first)) return 1;
  if (/^3[01]0.0000$/.test(first)) return first[1] === '0' ? 2 : 1;
  if (/^400.0000$/.test(first) || /^6[1248]0.[01][01].0$/.test(first)) return 3;
  if (/^5[1248][0-4].[0-3]/.test(first) || /^7[1248]0.[0-4]000$/.test(first)) return 2;
  if (first[0] === '8') return 1;
  if (/^9[1248][0-9A-D]..[01]/.test(first)) return first[5] === '1' ? 1 + wide : 1;
  if (/^A[1248]..[01][0-5]/.test(first)) return '245'.includes(first[5]) ? 2 : 1;
  if (/^C0[1248][1-6].[0-5]/.test(first)) {
    if (first[5] === '4') return first[2] === '8' ? 3 : 2;
    return '02'.includes(first[5]) ? 2 : 1;
  }
  if (/^C10.0.[0-3]0$|^C2[0-3]0|^C3000|^FF[01]/.test(first)) return 1;
  if (/^C4[01]00000$/.test(first)) return 3;
  if (/^FFF[1248].[0-4]/.test(first)) return '02'.includes(first[5]) ? 2 : 1;
  return 0;
}

/** @param {string} value @param {boolean} master */
function block(value, master) {
  const label = master ? 'Master code' : 'Cheat code';
  if (typeof value !== 'string' || value.length > 12000) throw Error(`${label} is missing or too large.`);
  const lines = value.trim().split(/\r\n?|\n/).map(line => line.trim()).filter(Boolean);
  if ((master ? /^\{[^{}]+\}$/ : /^\[[^\[\]]+\]$/).test(lines[0] ?? '')) lines.shift();
  if (!lines.length) throw Error(`Enter instructions in ${label}.`);
  const blocks = [];
  let total = 0;
  const normalized = [];
  for (const [i, line] of lines.entries()) {
    const words = line.toUpperCase().split(/[ \t]+/);
    const first = words[0];
    const fail = () => Error(`${label}, line ${i + 1}: enter one complete, supported instruction per line.`);
    if (words.some(word => !/^[\dA-F]{8}$/.test(word)) || words.length !== wordCount(first)) throw fail();
    total += words.length;
    if (total > 256) throw Error(`${label} exceeds 256 instruction words.`);
    if (/^1|^8|^C[04]/.test(first)) blocks.push('if');
    else if (first === '21000000') {
      if (blocks.pop() !== 'if') throw fail();
      blocks.push('else');
    } else if (first === '20000000') {
      if (!['if','else'].includes(blocks.pop() ?? '')) throw fail();
    } else if (first.startsWith('30')) blocks.push('loop' + first[3]);
    else if (first.startsWith('31') && blocks.pop() !== 'loop' + first[3]) throw fail();
    normalized.push(words.join(' '));
  }
  if (blocks.length) throw Error(`${label} contains an unclosed conditional or loop.`);
  return normalized.join('\n');
}

/** @typedef {{titleId:string,buildId:string,name:string,code:string,masterCode:string|null}} SharedCode */
/** @param {SharedCode} input @returns {SharedCode} */
export function normalizeCode(input) {
  for (const id of [input.titleId, input.buildId]) {
    if (typeof id !== 'string' || !/^[\da-f]{16}$/i.test(id)) throw Error('Title ID and Build ID must have 16 hexadecimal characters.');
  }
  if (typeof input.name !== 'string' || !input.name.trim() || input.name.length > 80 ||
      /[\p{Cc}\p{Cf}\[\]{}]/u.test(input.name)) throw Error('Enter a single-line cheat name of up to 80 characters without brackets.');
  return {titleId:input.titleId.toUpperCase(), buildId:input.buildId.toUpperCase(), name:input.name.trim(),
    code:block(input.code, false), masterCode:input.masterCode === null ? null : block(input.masterCode, true)};
}

/** @param {Pick<SharedCode, 'name' | 'code' | 'masterCode'>} value */
export function installText(value) {
  return (value.masterCode === null ? '' : `{Master Code}\n${value.masterCode}\n\n`) + `[${value.name}]\n${value.code}`;
}

/** Only a leading master belongs to an imported standalone cheat. Leave legacy
 * trailing blocks out of the sharing form.
 * @param {string} content */
export function shareFields(content) {
  const lines = content.split('\n');
  const header = lines.findIndex(line => line.trim().startsWith('['));
  const masterCode = header > 0 && lines[0].trim() === '{Master Code}'
    ? lines.slice(1, header).join('\n').trim() : '';
  const code = lines.slice(header + 1).join('\n').split(/^\s*\{[^\n}]+\}\s*$/m)[0].trim();
  return { code, masterCode };
}
