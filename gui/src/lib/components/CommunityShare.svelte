<script lang="ts">
  import Dialog from './ui/Dialog.svelte';
  import { installText, normalizeCode, shareFields, RIGHTS_CONFIRMATION } from '../domain/community-format.js';
  import { acknowledgeShare, share, type Revision, type ShareResult } from '../api/community';
  let { gameName, titleId, buildId, section, onclose, onview, ondispute }: {
    gameName:string, titleId:string, buildId:string, section:{name:string,content:string},
    onclose:()=>void, onview:(entryId:string)=>void, ondispute:(row:Revision)=>void
  } = $props();

  // Capture the selected local section when the form opens. A trailing master block
  // in an older custom entry must never silently become part of this submission.
  let name = $state('');
  let code = $state('');
  $effect.pre(() => {
    name = section.name;
    const fields = shareFields(section.content);
    code = fields.code;
    master = fields.masterCode;
    needsMaster = !!fields.masterCode;
  });
  let needsMaster = $state(false);
  let master = $state('');
  let rights = $state(false);
  let sending = $state(false);
  let error = $state('');
  let result = $state<ShareResult|null>(null);
  const draft = $derived.by(() => {
    try { return {value:normalizeCode({titleId,buildId,name,code,masterCode:needsMaster ? master : null}),message:''}; }
    catch (e) { return {value:null,message:String(e instanceof Error ? e.message : e)}; }
  });
  async function submit() {
    if (!draft.value || !rights || sending) return;
    sending=true; error='';
    try {
      result = await share(draft.value, rights);
      // A missed acknowledgement leaves a retryable submission with the same receipt.
      void acknowledgeShare(result.localRequest).catch(() => {});
    }
    catch (cause) { error=String(cause); }
    finally { sending=false; }
  }
</script>

<Dialog open fullScreen title="Share with the community" subtitle={gameName} onclose={()=>{if (!sending) onclose();}}>
  {#if result}
    {#if result.status === 'hidden' || result.status === 'withdrawn'}
      <p>This code is unavailable. {result.reason}</p>
    {:else if result.outcome === 'withdrawn' || result.outcome === 'hidden'}
      <p>This submission previously matched a blocked code. Review the current catalog entry.</p>
    {:else if result.outcome === 'duplicate'}
      <p>This code has already been shared for this build.</p>
    {:else if result.outcome === 'superseded' || result.status === 'superseded'}
      <p>This code has since been updated.</p>
    {:else}
      <p>Cheat shared.</p>
    {/if}
    {#if result.receipt}
      <label class="md-field">Your private key<input readonly value={result.receipt} /></label>
      <p>Keep this key somewhere safe. If you need a correction, the EDC team can use it to verify that you shared this cheat.</p>
    {/if}
  {:else}
    <form id="community-share" onsubmit={e=>{e.preventDefault();void submit();}}>
      <p>Other players can install this cheat as soon as you share it.</p>
      <p>Title ID {titleId} · Build ID {buildId}</p>
      <label class="md-field">Cheat name<input bind:value={name} maxlength="80" disabled={sending} required /></label>
      <label class="md-field">Cheat code<textarea bind:value={code} disabled={sending} required></textarea></label>
      <label><input type="checkbox" bind:checked={needsMaster} disabled={sending} /> This cheat needs a master code</label>
      {#if needsMaster}<label class="md-field">Master code<textarea bind:value={master} disabled={sending} required></textarea></label>{/if}
      {#if draft.value}<details open><summary>Preview cheat file</summary><pre>{installText(draft.value)}</pre></details>
      {:else}<p>{draft.message}</p>{/if}
      <details><summary>Sharing terms</summary><p>You grant EDC a non-exclusive right to store, format and distribute the submitted code anonymously, and players may download and use it. A withdrawal stops future distribution through the catalog. Players may already have copies.</p></details>
      <label><input type="checkbox" bind:checked={rights} disabled={sending} required /> {RIGHTS_CONFIRMATION}</label>
      {#if error}<p role="alert">{error}</p>{/if}
    </form>
  {/if}
  {#snippet actions()}
    <button class="md-button md-button--text" disabled={sending} onclick={onclose}>{result ? 'Close' : 'Cancel'}</button>
    {#if !result}
      <button class="md-button md-button--filled" type="submit" form="community-share" disabled={!draft.value || !rights || sending}>{sending ? 'Sharing…' : 'Share'}</button>
    {:else if result.status === 'hidden' || result.status === 'withdrawn'}
      <button class="md-button md-button--filled" onclick={()=>{
        if (result && draft.value) ondispute({...draft.value, revisionId:result.revisionId,entryId:result.entryId});
      }}>Dispute match</button>
    {:else if result.status === 'published' || result.status === 'superseded'}
      <button class="md-button md-button--filled" onclick={()=>result && onview(result.entryId)}>{result.outcome === 'duplicate' ? 'View existing cheat' : 'View cheat'}</button>
    {/if}
  {/snippet}
</Dialog>

<style>
  form { display:grid; gap:1rem; }
  label, p, pre { overflow-wrap:anywhere; }
  pre { white-space:pre-wrap; }
</style>
