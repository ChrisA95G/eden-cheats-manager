import { alertSeriousReports } from './reports.mjs';
import { normalizeCode, TERMS_VERSION } from '../../gui/src/lib/domain/community-format.js';

const json = (body, status = 200) => Response.json(body, {status, headers: {'Cache-Control':'no-store'}});
const error = (message, status) => json({error:message}, status);
const publicFields = 'r.revision_id AS revisionId, r.entry_id AS entryId, r.title_id AS titleId, r.build_id AS buildId, r.name, r.code, r.master_code AS masterCode';

async function digest(text) {
  const bytes = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text));
  return Array.from(new Uint8Array(bytes), b => b.toString(16).padStart(2, '0')).join('');
}

async function bodyOf(request) {
  if (request.headers.get('Content-Type')?.split(';')[0] !== 'application/json') throw error('Send JSON.', 415);
  const bytes = new Uint8Array(32 * 1024);
  const reader = request.body?.getReader();
  if (!reader) throw error('A request body is required.', 400);
  let length = 0;
  while (true) {
    const {value, done} = await reader.read();
    if (done) break;
    if (length + value.length > bytes.length) {
      await reader.cancel();
      throw error('The submission is too large.', 413);
    }
    bytes.set(value, length);
    length += value.length;
  }
  try {
    const obj = JSON.parse(new TextDecoder('utf-8', {fatal:true}).decode(bytes.subarray(0,length)));
    if (!obj || typeof obj !== 'object' || Array.isArray(obj)) throw Error();
    return obj;
  } catch { throw error('Invalid JSON body.', 400); }
}

async function publish(request, db) {
  const input = await bodyOf(request);
  if (input.termsVersion !== TERMS_VERSION || input.rights !== true) return error('Confirm redistribution rights under the current terms.', 400);
  if (typeof input.retryToken !== 'string' || !/^[0-9a-f]{64}$/.test(input.retryToken)) return error('Invalid submission token.', 400);
  let value;
  try { value = normalizeCode(input); } catch (e) { return error(e.message, 400); }

  const fingerprint = await digest(JSON.stringify([value.titleId, value.buildId, value.masterCode, value.code]));
  const payload = await digest(JSON.stringify([input.titleId, input.buildId, input.name, input.code, input.masterCode, TERMS_VERSION]));
  const key = await digest('share:' + input.retryToken);
  const receipt = await digest('receipt:' + input.retryToken);
  const receiptHash = await digest(receipt);
  const revision = crypto.randomUUID();
  const entry = crypto.randomUUID();

  // D1 serializes batches. Only the first independent request may claim a fingerprint.
  // A replay reads its recorded outcome, even if the revision has since been withdrawn.
  const statements = [
    db.prepare(`INSERT INTO revisions (revision_id,entry_id,version,title_id,build_id,name,code,master_code,fingerprint,terms_version)
      SELECT ?,?,1,?,?,?,?,?,?,? WHERE NOT EXISTS (SELECT 1 FROM share_requests WHERE token_hash=?)
      AND NOT EXISTS (SELECT 1 FROM revisions WHERE fingerprint=?)`).bind(revision,entry,value.titleId,value.buildId,value.name,value.code,value.masterCode,fingerprint,TERMS_VERSION,key,fingerprint),
    db.prepare('INSERT INTO contributors SELECT entry_id, ? FROM revisions WHERE revision_id=?').bind(receiptHash,revision),
    db.prepare(`INSERT INTO share_requests(token_hash,payload_hash,outcome,revision_id)
      SELECT ?,?,CASE WHEN revision_id=? THEN 'published' WHEN status='published' THEN 'duplicate' ELSE status END,revision_id
      FROM revisions WHERE fingerprint=?
      ORDER BY CASE status WHEN 'withdrawn' THEN 0 WHEN 'hidden' THEN 1 WHEN 'published' THEN 2 ELSE 3 END,version DESC LIMIT 1
      ON CONFLICT(token_hash) DO NOTHING`).bind(key,payload,revision,fingerprint),
    db.prepare(`SELECT q.payload_hash,q.outcome,q.revision_id AS revisionId,r.entry_id AS entryId,r.status,r.reason
      FROM share_requests q JOIN revisions r ON r.revision_id=q.revision_id WHERE q.token_hash=?`).bind(key),
  ];
  const batch = await db.batch(statements);
  const result = batch.at(-1).results[0];
  if (result.payload_hash !== payload) return error('This submission token was used for different content.', 409);
  return json({outcome:result.outcome, entryId:result.entryId, revisionId:result.revisionId,
    status:result.status, reason:result.reason,
    ...(result.outcome === 'published' ? {receipt} : {})}, result.outcome === 'published' ? 201 : 200);
}

async function changes(url, db) {
  const after = Number(url.searchParams.get('after') ?? 0);
  if (!Number.isSafeInteger(after) || after < 0) return error('Invalid catalog position.', 400);
  const {results} = await db.prepare(`SELECT c.seq,r.status,r.reason,${publicFields}
    FROM changes c JOIN revisions r USING(revision_id) WHERE c.seq>? ORDER BY c.seq LIMIT 50`).bind(after).all();
  return json(results.map(row => row.status === 'published' ? row : {
    seq:row.seq, status:row.status, reason:row.reason, entryId:row.entryId, revisionId:row.revisionId,
  }));
}

async function install(request, db, revision) {
  const {token} = await bodyOf(request);
  if (typeof token !== 'string' || !/^[0-9a-f]{64}$/.test(token)) return error('Invalid install request token.', 400);
  const results = await db.batch([
    db.prepare(`INSERT OR IGNORE INTO install_requests SELECT revision_id, ? FROM revisions
      WHERE revision_id=? AND status='published'`).bind(await digest(token),revision),
    db.prepare(`SELECT ${publicFields} FROM revisions r WHERE revision_id=? AND status='published'`).bind(revision),
  ]);
  const row = results[1].results[0];
  return row ? json(row) : error('This revision is no longer available. Refresh the community catalog.', 410);
}

const counts = `count(*) FILTER (WHERE v.choice='up') AS up, count(*) FILTER (WHERE v.choice='down') AS down,
  max(CASE WHEN v.token_hash=? THEN v.choice END) AS choice`;

async function voter(token) {
  if (typeof token !== 'string' || !/^[0-9a-f]{64}$/.test(token)) throw error('Invalid voting key.', 400);
  return digest(token);
}

async function ratings(request, db, title, legacy) {
  const key = await voter((await bodyOf(request)).token);
  const sql = legacy
    ? `SELECT r.revision_id AS revisionId, ${counts} FROM revisions r
       LEFT JOIN code_ratings v ON v.title_id=r.title_id AND v.fingerprint=r.fingerprint
       WHERE r.title_id=? AND r.status='published' GROUP BY r.revision_id`
    : `SELECT v.fingerprint, ${counts} FROM code_ratings v WHERE title_id=? GROUP BY v.fingerprint`;
  const {results} = await db.prepare(sql).bind(key,title).all();
  return json(results);
}

async function registerInstall(request, db, title, fingerprint) {
  const key = await voter((await bodyOf(request)).token);
  await db.prepare('INSERT OR IGNORE INTO code_ratings(title_id,fingerprint,token_hash) VALUES (?,?,?)')
    .bind(title,fingerprint,key).run();
  return json({registered:true});
}

async function vote(request, db, title, fingerprint, revision = null) {
  const {token, choice} = await bodyOf(request);
  const key = await voter(token);
  if (!['up', 'down', null].includes(choice)) return error('Invalid vote.', 400);
  // Resolve legacy revision IDs inside the transaction so a withdrawal wins over a stale client.
  const target = revision
    ? db.prepare("SELECT title_id,fingerprint FROM revisions WHERE revision_id=? AND status='published'").bind(revision)
    : db.prepare('SELECT ? AS title_id, ? AS fingerprint').bind(title,fingerprint);
  const scope = revision
    ? "(title_id,fingerprint) IN (SELECT title_id,fingerprint FROM revisions WHERE revision_id=? AND status='published')"
    : 'title_id=? AND fingerprint=?';
  const ids = revision ? [revision] : [title,fingerprint];
  const [available, changed, totals] = await db.batch([target,
    db.prepare(`UPDATE code_ratings SET choice=? WHERE ${scope} AND token_hash=? RETURNING fingerprint`).bind(choice,...ids,key),
    db.prepare(`SELECT ${counts} FROM code_ratings v WHERE ${scope}`).bind(key,...ids)]);
  if (!available.results.length) return error('This cheat is no longer available.', 410);
  if (!changed.results.length) return error('Install this cheat through EDC to vote.', 403);
  return json({...totals.results[0], ...(revision ? {revisionId:revision} : {fingerprint})});
}

async function report(request, env, ctx, revision) {
  const {category,note,token} = await bodyOf(request);
  if (!['damage','misleading','rights','other'].includes(category) || typeof note !== 'string' || note.length > 1000 ||
      typeof token !== 'string' || !/^[0-9a-f]{64}$/.test(token)) return error('Choose a reason and enter at most 1,000 characters.',400);
  const key = await digest(token);
  const results = await env.DB.batch([
    env.DB.prepare(`INSERT INTO reports(revision_id,category,note,token_hash) SELECT revision_id,?,?,?
      FROM revisions WHERE revision_id=? ON CONFLICT(token_hash) DO NOTHING`).bind(category,note.trim(),key,revision),
    env.DB.prepare('SELECT revision_id,category,note FROM reports WHERE token_hash=?').bind(key),
  ]);
  const saved = results[1].results[0];
  if (!saved) return error('Unknown revision.',404);
  if (saved.revision_id !== revision || saved.category !== category || saved.note !== note.trim()) return error('This report token was already used.',409);
  if (category==='damage') ctx.waitUntil(alertSeriousReports(env));
  return json({received:true},201);
}

export default {
  scheduled(_event, env, ctx) { ctx.waitUntil(alertSeriousReports(env)); },
  async fetch(request, env, ctx) {
    try {
      const url = new URL(request.url);
      if (request.method === 'GET' && url.pathname === '/v1/changes') return await changes(url, env.DB);
      const ratingsRoute = /^\/(v1|v2)\/ratings\/([0-9A-F]{16})$/.exec(url.pathname);
      if (request.method === 'POST' && ratingsRoute) return await ratings(request, env.DB, ratingsRoute[2], ratingsRoute[1] === 'v1');
      const voteRoute = /^\/v1\/votes\/([0-9a-f-]{36})$/.exec(url.pathname);
      const codeRoute = /^\/v2\/(installs|votes)\/([0-9A-F]{16})\/([0-9a-f]{64})$/.exec(url.pathname);
      if (request.method === 'POST' && (voteRoute || codeRoute)) {
        const key = 'vote:' + (request.headers.get('CF-Connecting-IP') ?? 'local');
        if (!(await env.WRITE_LIMITER.limit({key})).success) return error('Too many votes. Try again shortly.', 429);
        if (voteRoute) return await vote(request, env.DB, null, null, voteRoute[1]);
        const [,action,title,fingerprint] = codeRoute;
        return action === 'installs' ? await registerInstall(request, env.DB, title, fingerprint)
          : await vote(request, env.DB, title, fingerprint);
      }
      if (request.method === 'POST' && url.pathname === '/v1/shares') {
        if (!(await env.WRITE_LIMITER.limit({key:'publish'})).success) return error('Too many submissions. Try again shortly.', 429);
        return await publish(request, env.DB);
      }
      const reportRoute = /^\/v1\/reports\/([0-9a-f-]{36})$/.exec(url.pathname);
      if (request.method === 'POST' && reportRoute) {
        if (!(await env.WRITE_LIMITER.limit({key:'report'})).success) return error('Too many reports. Try again shortly.', 429);
        return await report(request, env, ctx, reportRoute[1]);
      }
      const match = /^\/v1\/install\/([0-9a-f-]{36})$/.exec(url.pathname);
      if (request.method === 'POST' && match) return await install(request, env.DB, match[1]);
      return error('Unknown community route.', 404);
    } catch (cause) {
      if (cause instanceof Response) return cause;
      return error('The community catalog is unavailable. Try again later.', 503);
    }
  },
};
