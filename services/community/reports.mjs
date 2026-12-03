function reportNotifier(env, deliver) {
  if (env.REPORT_EMAIL && env.SERIOUS_REPORT_EMAIL_FROM && env.SERIOUS_REPORT_EMAIL_TO) {
    return report => env.REPORT_EMAIL.send({
      from: env.SERIOUS_REPORT_EMAIL_FROM,
      to: env.SERIOUS_REPORT_EMAIL_TO,
      subject: `EDC crash or save damage report #${report.id}`,
      text: `A player reported a crash or save damage. Review report #${report.id} for cheat revision ${report.revisionId} in the community database.`,
    });
  }
  if (!env.SERIOUS_REPORT_WEBHOOK_URL) return null;
  return async report => {
    const response = await deliver(env.SERIOUS_REPORT_WEBHOOK_URL, {
      method:'POST', redirect:'error', signal:AbortSignal.timeout(5000),
      headers:{'Content-Type':'application/json','Idempotency-Key':String(report.id)},
      body:JSON.stringify({event:'community.serious-report', ...report}),
    });
    if (!response.ok) throw Error('Could not deliver the serious report alert.');
  };
}

export async function alertSeriousReports(env, deliver = fetch) {
  const notify = reportNotifier(env, deliver);
  if (!notify) return;
  const {results} = await env.DB.prepare(`SELECT id, revision_id AS revisionId FROM reports
    WHERE category='damage' AND alerted_at IS NULL
    AND (alert_lease_until IS NULL OR alert_lease_until <= unixepoch()) ORDER BY id LIMIT 20`).all();
  for (const report of results) {
    const lease = await env.DB.prepare(`UPDATE reports SET alert_lease_until=unixepoch()+300
      WHERE id=? AND alerted_at IS NULL AND (alert_lease_until IS NULL OR alert_lease_until <= unixepoch())
      RETURNING alert_lease_until`).bind(report.id).first('alert_lease_until');
    if (lease === null) continue;
    try {
      await notify(report);
    } catch (error) {
      await env.DB.prepare('UPDATE reports SET alert_lease_until=NULL WHERE id=? AND alert_lease_until=?')
        .bind(report.id, lease).run();
      throw error;
    }
    await env.DB.prepare('UPDATE reports SET alerted_at=CURRENT_TIMESTAMP, alert_lease_until=NULL WHERE id=? AND alert_lease_until=?')
      .bind(report.id, lease).run();
  }
}
