<script lang="ts">
  import Dialog from './ui/Dialog.svelte';
  import { report, requestToken, type Revision } from '../api/community';
  let { row, onclose, onsent }: {row:Revision, onclose:()=>void, onsent:()=>void} = $props();
  let category = $state('');
  let note = $state('');
  let error = $state('');
  let busy = $state(false);
  let previous = '';
  let token = '';
  async function send() {
    if (!category || busy) return;
    const payload = JSON.stringify([row.revisionId, category, note]);
    if (previous !== payload) { previous = payload; token = requestToken(); }
    busy=true; error='';
    try { await report(row.revisionId,category,note,token); onsent(); }
    catch (cause) { error=String(cause); }
    finally { busy=false; }
  }
</script>

<Dialog open title="Report code" subtitle={row.name} onclose={()=>{if (!busy) onclose();}}>
  <form id="community-report" onsubmit={e=>{e.preventDefault();void send();}}>
    <p>Build {row.buildId}</p>
    <label class="md-field">Reason<select bind:value={category} required disabled={busy}>
      <option value="" disabled>Choose a reason</option>
      <option value="damage">Crash or save damage</option><option value="misleading">Misleading behavior</option>
      <option value="rights">Rights issue</option><option value="other">Other</option>
    </select></label>
    <label class="md-field">Note (optional)<textarea bind:value={note} maxlength="1000" disabled={busy}></textarea></label>
    {#if error}<p role="alert">{error}</p>{/if}
  </form>
  {#snippet actions()}
    <button class="md-button md-button--text" disabled={busy} onclick={onclose}>Cancel</button>
    <button class="md-button md-button--filled" type="submit" form="community-report" disabled={busy || !category}>Send report</button>
  {/snippet}
</Dialog>
<style>form { display:grid; gap:1rem; }</style>
