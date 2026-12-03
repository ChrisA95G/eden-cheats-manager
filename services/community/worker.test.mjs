import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { randomBytes } from 'node:crypto';
import { alertSeriousReports } from './reports.mjs';
import { fileURLToPath } from 'node:url';
import { test } from 'node:test';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { Miniflare, convertV4MiniflareOptions } from 'miniflare';
import { installText, normalizeCode } from '../../gui/src/lib/domain/community-format.js';

const root = new URL('../../', import.meta.url);
const token = () => randomBytes(32).toString('hex');
const original = {titleId:'0100000000000000',buildId:'1234567890abcdef',name:'Test section',
  code:' 04000000    00000000  0000000a ',masterCode:null,rights:true,termsVersion:'1'};

test('sharing, caching, install checks, moderation and private retries', async t => {
  const config = JSON.parse(await readFile(new URL('wrangler.jsonc',import.meta.url),'utf8'));
  const worker = new Miniflare(convertV4MiniflareOptions({
    modulesRoot:fileURLToPath(root),
    modules:[config.main,'reports.mjs','../../gui/src/lib/domain/community-format.js'].map(path=>({
      type:'ESModule',path:fileURLToPath(new URL(path,import.meta.url)),
    })),
    compatibilityDate:config.compatibility_date, d1Databases:['DB'],
    ratelimits:{WRITE_LIMITER:{namespace_id:config.ratelimits[0].namespace_id,simple:config.ratelimits[0].simple}},
  }));
  t.after(()=>worker.dispose());
  const db = await worker.getD1Database('DB');
  for (const migration of ['0001_community.sql','0002_reports.sql','0003_report_alert_lease.sql']) {
    const sql = await readFile(new URL('migrations/'+migration,import.meta.url),'utf8');
    for (const statement of sql.trim().split(/;\s*(?=CREATE |$)/).filter(Boolean)) await db.prepare(statement).run();
  }
  async function send(path, data) {
    const response = await worker.dispatchFetch('http://localhost/v1/'+path,data === undefined ? {} : {
      method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(data),
    });
    return {status:response.status,body:await response.json()};
  }
  const share = (overrides = {}) => send('shares',{...original,retryToken:token(),...overrides});
  const firstToken = token();
  const secondToken = token();
  const racers = await Promise.all([share({retryToken:firstToken}),share({name:'Other name',retryToken:secondToken})]);
  assert.deepEqual(racers.map(r=>r.status).sort(),[200,201],JSON.stringify(racers));
  const created = racers.find(r=>r.status===201).body;
  const duplicate = racers.find(r=>r.status===200).body;
  assert.equal(duplicate.outcome,'duplicate');
  assert.equal(duplicate.entryId,created.entryId);
  assert(!('receipt' in duplicate));
  const winner = racers[0].status===201 ? {retryToken:firstToken} : {retryToken:secondToken,name:'Other name'};
  assert.deepEqual((await share(winner)).body,created);
  assert.equal((await share({...winner,name:'Different payload'})).status,409);
  assert.equal((await share({code:'04000000 00000000 0000000A'})).body.outcome,'duplicate');
  for (const invalid of [{rights:false},{termsVersion:'old'},{masterCode:''},{code:'invalid'},{code:'04000000 00000000'},
    {code:original.code+'\n[Second section]\n'+original.code},{titleId:'bad'},{code:'21000000'}]) {
    assert.equal((await share(invalid)).status,400);
  }
  const withMaster = {...original,masterCode:'{Setup}\n04000000 00000004 00000001'};
  const publishedMaster = (await share(withMaster)).body;
  assert.notEqual(publishedMaster.revisionId,created.revisionId);
  const anotherBuild = await share({buildId:'ABCDEF0000000000'});
  assert.equal(anotherBuild.status,201);
  const feed = (await send('changes')).body;
  assert.equal(feed.length,3);
  assert(!JSON.stringify(feed).includes(created.receipt));
  const cached = feed.find(r=>r.revisionId===publishedMaster.revisionId);
  const intent = {token:token()};
  for (let i=0;i<2;i++) {
    const response=await send('install/'+cached.revisionId,intent);
    assert.equal(response.status,200);
    assert.equal(installText(response.body),installText(normalizeCode(withMaster)));
  }
  assert.equal((await db.prepare('SELECT count(*) AS n FROM install_requests').first()).n,1);
  const report={token:token(),category:'damage',note:'Game closed unexpectedly.'};
  for(let i=0;i<2;i++) assert.equal((await send('reports/'+created.revisionId,report)).status,201);
  assert.equal((await db.prepare('SELECT count(*) AS n FROM reports WHERE alerted_at IS NULL').first()).n,1);
  const alertEnv = { DB:db, SERIOUS_REPORT_WEBHOOK_URL:'https://example.invalid/alerts' };
  await db.prepare('UPDATE reports SET alert_lease_until=unixepoch()-1 WHERE id=1').run();
  await assert.rejects(alertSeriousReports(alertEnv, async()=>new Response(null,{status:503})));
  await alertSeriousReports(alertEnv, async(_url, init)=>{
    const notice=JSON.parse(init.body);
    assert.deepEqual(notice,{event:'community.serious-report',id:1,revisionId:created.revisionId});
    assert.equal(init.headers['Idempotency-Key'],'1');
    await alertSeriousReports(alertEnv, () => assert.fail('Overlapping alert delivery'));
    return new Response(null,{status:204});
  });
  assert.equal((await db.prepare('SELECT count(*) AS n FROM reports WHERE alerted_at IS NULL').first()).n,0);
  const emailEnv = {
    DB:db, SERIOUS_REPORT_EMAIL_FROM:'alerts@example.org', SERIOUS_REPORT_EMAIL_TO:'moderator@example.org',
    REPORT_EMAIL: { send() { throw Error('Sender unavailable'); } },
  };
  await send('reports/'+created.revisionId,{...report,token:token()});
  await assert.rejects(alertSeriousReports(emailEnv), /Sender unavailable/);
  const pending = () => db.prepare('SELECT count(*) FROM reports WHERE alerted_at IS NULL').first('count(*)');
  assert.equal(await pending(),1);
  emailEnv.REPORT_EMAIL.send = async message => {
    assert.equal(message.from,emailEnv.SERIOUS_REPORT_EMAIL_FROM);
    assert.equal(message.to,emailEnv.SERIOUS_REPORT_EMAIL_TO);
    assert.match(message.subject, /report #2$/);
    assert(message.text.includes(created.revisionId));
    assert(!JSON.stringify(message).includes(report.note));
  };
  await alertSeriousReports(emailEnv);
  assert.equal(await pending(),0);
  assert.equal((await send('install/'+created.revisionId,{token:token()})).status,200);

  for (const status of ['hidden','withdrawn']) {
    await db.prepare('UPDATE revisions SET status=?,reason=? WHERE revision_id=?').bind(status,'Under review',created.revisionId).run();
    const resubmission=await share({name:'Renamed again'});
    assert.equal(resubmission.body.outcome,status);
    assert(!('receipt' in resubmission.body));
    assert.equal((await send('install/'+created.revisionId,{token:token()})).status,410);
    const replay=await share(winner);
    assert.equal(replay.body.receipt,created.receipt);
    assert.equal(replay.body.status,status);
  }
  const tombstones=(await send('changes?after='+feed.at(-1).seq)).body;
  assert(tombstones.every(row=>row.status==='withdrawn' && !('code' in row)));
  assert.equal((await db.prepare('SELECT count(*) AS n FROM revisions').first()).n,3);
  if (process.argv.includes('--desktop')) {
    const url = await worker.ready;
    const run = await promisify(execFile)('cargo',['test','--offline','--lib','community::tests::worker_to_desktop_install','--','--ignored','--exact'], {
      cwd:fileURLToPath(new URL('gui/src-tauri/',root)),
      env:{...process.env,EDC_COMMUNITY_TEST_URL:url.href},
    });
    assert.match(run.stdout,/1 passed/);
  }
});
