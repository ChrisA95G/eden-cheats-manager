<script lang="ts">
  import { untrack } from 'svelte';
  import { previewCheatImport } from '../api/backend.js';
  import type { CheatImport, CheatPreview, GameGroup } from '../api/types.js';
  import { cheatFileIds, importConflicts, matchesGame, readCheatFile } from '../domain/cheat-import.js';
  import { parseCheatSections } from '../domain/cheats.js';
  import { installText } from '../domain/community-format.js';
  import Dialog from './ui/Dialog.svelte';
  import Icon from './ui/Icon.svelte';

  let { game, games, chosenBuild, working, error, onclose, onsave, onimport }: {
    game:GameGroup, games:GameGroup[], chosenBuild:string, working:boolean, error:string,
    onclose:()=>void, onsave:(build:string, content:string)=>void, onimport:(draft:CheatImport)=>void
  } = $props();

  let importing = $state(false);
  let customBuild = $state(untrack(() => chosenBuild));
  let customName = $state('');
  let customCode = $state('');
  const customFile = $derived(installText({ name: customName.trim(), code: customCode.trim(), masterCode: null }));
  const customSections = $derived(customName.trim() ? parseCheatSections(customFile) : []);

  function setCustomName(value:string) {
    customName = value.replace(/[\[\]]/g, '');
  }
  function pasteCustomCode(event:ClipboardEvent & {currentTarget: HTMLTextAreaElement}) {
    const field = event.currentTarget;
    if (field.selectionEnd - field.selectionStart !== field.value.length) return;
    const text = event.clipboardData?.getData('text/plain').trimStart() ?? '';
    const header = /^\[([^\r\n]+)\][ \t]*(?:\r\n?|\n|$)/.exec(text);
    if (!header) return;
    event.preventDefault();
    if (!customName.trim()) setCustomName(header[1]);
    customCode = text.slice(header[0].length).replace(/\r\n?/g, '\n');
  }

  let picker = $state<HTMLInputElement>();
  let reading = $state(false);
  let fileError = $state('');
  let file = $state.raw<(CheatPreview & {name:string, content:string, ids:ReturnType<typeof cheatFileIds>}) | null>(null);
  let buildId = $state('');
  let pack = $state(false);
  let packName = $state('');
  let checked = $state<boolean[]>([]);
  const selected = $derived(checked.flatMap((included, i) => included ? [i] : []));
  const validBuild = $derived(/^[a-f0-9]{16}$/i.test(buildId.trim()));
  const conflicts = $derived(file && importConflicts(file.ids, game, chosenBuild, validBuild ? buildId : ''));
  const mismatch = $derived(conflicts?.game || conflicts?.version || conflicts?.file);
  const detectedTitle = $derived(file?.ids.titleId ?? '');
  const detectedGame = $derived(conflicts?.game
    ? games.find(candidate => matchesGame(detectedTitle, candidate))?.baseName : '');
  const canSave = $derived(!working && !reading && (importing
    ? file && validBuild && selected.length && (!pack || packName.trim())
    : customBuild.trim() && customName.trim() && customCode.trim()));

  async function pickFile() {
    if (!picker) return;
    const source = picker.files?.[0];
    if (!source) return;
    picker.value = '';
    file = null;
    reading = true;
    fileError = '';
    try {
      const content = await readCheatFile(source);
      const preview = await previewCheatImport(content);
      const ids = cheatFileIds(source.name, content, games);
      buildId = ids.buildId || chosenBuild;
      packName = source.name.replace(/\.txt$/i, '').slice(0, 80);
      checked = preview.sections.map(() => true);
      file = { ...preview, ids, name:source.name, content };
    } catch (cause) {
      fileError = cause instanceof Error ? cause.message : String(cause);
    } finally {
      reading = false;
    }
  }

  function submit() {
    if (!canSave) return;
    if (!importing) onsave(customBuild.trim(), customFile);
    else if (file) onimport({content:file.content, buildId:buildId.trim().toUpperCase(), selected,
      packName:pack ? packName.trim() : null});
  }
</script>

<Dialog open fullScreen title="Add cheat" subtitle={game.baseName} onclose={()=>{if (!working) onclose();}}>
  <form id="custom-cheat-form" onsubmit={event=>{event.preventDefault();submit();}}>
    <input hidden type="file" accept=".txt,text/plain" bind:this={picker} onchange={pickFile} />
    <div class="modes" role="group" aria-label="Add cheats">
      <button type="button" class="md-chip" aria-pressed={!importing} disabled={working} onclick={()=>importing=false}>Enter manually</button>
      <button type="button" class="md-chip" aria-pressed={importing} disabled={working} onclick={()=>{importing=true; if (!file && !reading) picker?.click();}}>Import .txt</button>
    </div>
    {#if !importing}
      <label class="md-field">Build ID<input bind:value={customBuild} required disabled={working} /></label>
      <label class="md-field">Cheat name<input bind:value={() => customName, setCustomName} required disabled={working} /></label>
      <label class="md-field">Cheat code<textarea bind:value={customCode} onpaste={pasteCustomCode} required disabled={working}></textarea></label>
      {#if customSections.length}
        <details open><summary>{customSections.length === 1 ? 'Preview cheat file' : 'Preview cheat files'}</summary>
          {#each customSections as section}<pre>{section.content}</pre>{/each}
        </details>
      {/if}
    {:else}
      <div class="file">
        {#if file}<span>{file.name}</span>{/if}
        <button type="button" class="md-button" class:md-button--outlined={!file} class:md-button--text={!!file}
          disabled={working || reading} onclick={()=>picker?.click()}>
          {#if !file}<Icon name="folder" size={20} />{/if}{reading ? 'Reading…' : file ? 'Change file' : 'Choose .txt file'}
        </button>
      </div>
      {#if fileError}<p class="md-error-text" role="alert">{fileError}</p>{/if}
      {#if file}
        <label class="md-field inline">Build ID<input bind:value={buildId} required disabled={working} spellcheck="false" autocapitalize="characters" /></label>
        {#if !validBuild}<p class="md-supporting-text">Enter the 16 hexadecimal characters of the Build ID for this game version.</p>{/if}
        {#if mismatch}
          <div class="warning" role="alert">
            {#if conflicts?.game}
              <p>This file appears to be for {detectedGame || 'Title ID ' + file.ids.titleId}. You’re importing it into {game.baseName || game.baseTitleId}.</p>
            {/if}
            {#if conflicts?.version}<p>Your selected game version uses Build ID {chosenBuild}. Choose <strong>All versions</strong> to see the imported build.</p>{/if}
            {#if conflicts?.file}<p>The file specifies a different Build ID ({file.ids.buildId}).</p>{/if}
          </div>
        {/if}
        <fieldset disabled={working}>
          <legend class="md-section-title">Import as</legend>
          <div class="formats">
            <label><input type="radio" name="format" value={false} bind:group={pack} />Individual cheats</label>
            <label><input type="radio" name="format" value={true} bind:group={pack} />Cheat pack</label>
          </div>
          <p class="md-supporting-text">{pack ? 'Install and remove the selected cheats together in one file.' : 'Install and remove each cheat separately.'}</p>
        </fieldset>
        {#if pack}
          <label class="md-field inline">Pack name<input bind:value={packName} maxlength="80" required disabled={working} /></label>
        {/if}
        {#if file.masterCode}
          <details><summary>Included master code</summary><pre>{file.masterCode}</pre></details>
        {/if}
        <div class="selection">
          <div class="count">
            <span role="status">{selected.length} of {checked.length} {checked.length === 1 ? 'cheat' : 'cheats'} selected</span>
            <button type="button" class="md-button md-button--text" disabled={working}
              onclick={()=>checked=checked.map(()=>selected.length !== checked.length)}>
              {selected.length === checked.length ? 'Clear all' : 'Select all'}
            </button>
          </div>
          <div class="codes">
            {#each file.sections as section, i}
              <div class="section">
                <label><input type="checkbox" aria-label={section.name} bind:checked={checked[i]} disabled={working} /></label>
                <details><summary>{section.name}</summary><pre>{section.content}</pre></details>
              </div>
            {/each}
          </div>
        </div>
        <p class="md-supporting-text">EDC adds the selected cheats to your local catalog and skips duplicates.</p>
      {:else if !reading && !fileError}
        <p class="md-supporting-text">Choose a file with one or more cheats. Each cheat starts with its name in square brackets.</p>
      {/if}
    {/if}
    {#if error}<p class="md-error-text" role="alert">{error}</p>{/if}
  </form>
  {#snippet actions()}
    <button class="md-button md-button--text" disabled={working} onclick={onclose}>Cancel</button>
    <button class="md-button md-button--filled" type="submit" form="custom-cheat-form" disabled={!canSave}>
      {!importing ? 'Save cheat' : mismatch ? 'Import anyway' : 'Import'}
    </button>
  {/snippet}
</Dialog>

<style>
  form { display:grid; grid-template-columns:minmax(0,1fr); gap:16px; overflow-wrap:anywhere; }
  .modes, .file, .count, .section, fieldset label { display:flex; align-items:center; gap:12px; }
  .modes { gap:8px; }
  .modes button { flex:1; justify-content:center; min-height:44px; padding-inline:8px; }
  form:has(.file) { gap:8px; }
  .file span { flex:1; min-width:0; }
  .file .md-button--text, .count button { padding-inline:8px; }
  .inline { grid-template-columns:5rem minmax(0,1fr); align-items:center; }
  .inline input { padding:8px 12px; min-height:44px; }
  .formats { display:flex; flex-wrap:wrap; gap:0 24px; }
  .formats label { gap:8px; }
  .codes { max-height:15rem; overflow-y:auto; }
  .section label { cursor:pointer; display:grid; place-items:center; width:44px; height:48px; }
  .count { justify-content:space-between; font:var(--md-sys-typescale-title-small); }
  .section { border-top:1px solid var(--md-sys-color-outline-variant); align-items:flex-start; gap:0; }
  .section details { min-width:0; flex:1; }
  fieldset { margin:0; padding:0; border:0; min-width:0; }
  fieldset label, summary { cursor:pointer; min-height:48px; align-content:center; }
  input[type="checkbox"], input[type="radio"] { flex:none; margin-inline:0; width:20px; height:20px; accent-color:var(--md-sys-color-primary); }
  .warning { display:grid; gap:6px; font:var(--md-sys-typescale-body-medium); padding:12px; border-radius:8px; color:var(--md-sys-color-on-error-container); background:var(--md-sys-color-error-container); }
  pre { margin:8px 0; padding:12px; max-height:240px; overflow:auto; font:12px/1.5 ui-monospace,monospace; background:var(--md-sys-color-surface-container-lowest); border-radius:8px; }
</style>
