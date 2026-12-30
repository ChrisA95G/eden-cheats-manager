<script>
  import { onMount, untrack } from 'svelte';
  import * as backend from '../api/backend.js';
  import { catalogFileName, cheatSortOptions, cheatSortOrder, createInstalledIndex, groupCheatEntries,
    installedTupleKey, parseCheatSections, sectionActionKey, sortBuildCheats } from '../domain/cheats.js';
  import { ALL_BUILDS, fallbackCandidate, gameCheatTarget, gameVersionSelection, libraryCandidatesForGame, normalizeTitleId } from '../domain/library.js';
  import { installedVersions } from '../domain/library-preferences.js';
  import { createRequestRevisions } from '../domain/request-revisions.js';
  import * as community from '../api/community';
  import { installText, voteSummary } from '../domain/community-format.js';
  import CommunityReport from './CommunityReport.svelte';
  import CommunityShare from './CommunityShare.svelte';
  import CommunityVotes from './CommunityVotes.svelte';
  import { tick } from 'svelte';
  import Icon from './ui/Icon.svelte';
  import Dialog from './ui/Dialog.svelte';

  /** @typedef {import('../api/types.js').AppSettings} AppSettings */
  /** @typedef {import('../domain/library.js').PackageCandidate} PackageCandidate */
  /** @typedef {{tone: 'info'|'success'|'error', message: string}} Notice */
  /** @type {{game: import('../api/types.js').GameGroup|null, platform: import('../api/types.js').Platform,
   * settings: AppSettings, packageLibrary: import('../api/types.js').ManagedPackageLibrary|null,
   * androidPackageStatus: import('../api/types.js').PackageDiscoveryStatus|null,
   * installMode: import('../api/types.js').InstallMode, installFolderLabel: string,
   * lastCommunitySync:number|null, communityEnabled:boolean, communityVersion:number, communityError:string, refreshCommunity:()=>Promise<void>,
   * destinationId: string, presenceLocation: string,
   * pendingPicker: {id:number,kind:string}|null, contextRevision: number,
   * onback: ()=>void, onsettings: ()=>void, onpickandroid: (kind:'singlePackage')=>Promise<void>,
   * onnotify: (notice:Notice)=>void}} */
  let { lastCommunitySync, communityEnabled, communityVersion, communityError, refreshCommunity, game, platform, settings, packageLibrary, androidPackageStatus, installMode, installFolderLabel,
    destinationId, presenceLocation, pendingPicker, contextRevision, onback, onsettings, onpickandroid, onnotify } = $props();

  const id = $props.id();
  let target = $derived(gameCheatTarget(game));
  // A custom folder has no emulator creating title-ID folders, so any known game can install into it.
  let canInstall = $derived(Boolean(target) && (installMode === 'custom' || target?.installed === true));
  let activeTab = $state('catalog');
  const sortKey = 'ecm-cheat-sort';
  let sortOrder = $state(cheatSortOrder(null));
  /** @param {string} value */
  function setSortOrder(value) {
    sortOrder = cheatSortOrder(value);
    try { localStorage.setItem(sortKey, sortOrder); } catch { /* Keep the choice for this session. */ }
  }
  let optionsOpen = $state(false);
  let versionOpen = $state(false);
  let optionsMenu = $state(/** @type {HTMLDetailsElement|null} */ (null));
  let imageFailed = $state(false);
  onMount(() => {
    try { sortOrder = cheatSortOrder(localStorage.getItem(sortKey)); } catch { /* Use the default. */ }
    /** @param {PointerEvent} event */
    const dismiss = event => { if (event.target instanceof Node && !optionsMenu?.contains(event.target)) optionsOpen = false; };
    /** @param {KeyboardEvent} event */
    const escape = event => {
      if (event.key === 'Escape' && optionsOpen) {
        event.preventDefault(); optionsOpen = false; optionsMenu?.querySelector('summary')?.focus();
      }
    };
    document.addEventListener('pointerdown', dismiss);
    document.addEventListener('keydown', escape);
    return () => { document.removeEventListener('pointerdown', dismiss); document.removeEventListener('keydown', escape); };
  });
  const requests = createRequestRevisions(['catalog', 'installed', 'fallback', 'mutation']);
  let catalog = $state(/** @type {import('../api/types.js').GameInfo|null} */ (null));
  let installed = $state(/** @type {import('../api/types.js').InstalledCheat[]} */ ([]));
  let catalogLoading = $state(false);
  let installedLoading = $state(false);
  let catalogError = $state('');
  let installedError = $state('');
  let actionError = $state('');
  let working = $state(false);
  let fileActionsBusy = $derived(working || installedLoading || Boolean(installedError)
    || (platform === 'android' && (!destinationId || pendingPicker?.kind === 'cheatInstallFolder')));
  let inspecting = $state(false);
  let fallback = $state(/** @type {PackageCandidate|null} */ (null));
  let customOpen = $state(false);
  let customBuild = $state('');
  let customName = $state('');
  let customCode = $state('');
  let customFile = $derived(installText({ name: customName.trim(), code: customCode.trim(), masterCode: null }));
  let customSections = $derived(customName.trim() ? parseCheatSections(customFile) : []);
  let canSaveCustom = $derived(Boolean(customBuild.trim() && customName.trim() && customCode.trim()));
  let confirmation = $state(/** @type {{title:string, message:string, action:()=>Promise<void>}|null} */ (null));
  let catalogHeading = $state(/** @type {HTMLElement|null} */ (null));
  let installedHeading = $state(/** @type {HTMLElement|null} */ (null));
  let candidates = $derived([
    ...(game && packageLibrary ? libraryCandidatesForGame(packageLibrary, game.baseTitleId) : []),
    ...(fallback ? [fallback] : []),
  ]);
  let groups = $derived(groupCheatEntries(catalog?.cheats ?? []));
  let shared = $state(/** @type {import('../api/community').Revision[]} */ ([]));
  let reporting = $state(/** @type {import('../api/community').Revision|null} */ (null));
  let shareForm = $state(/** @type {{section:import('../domain/cheats.js').CheatSection,buildId:string}|null} */ (null));
  let sharedReadError = $state('');
  let ratings = $state(/** @type {Record<string, import('../api/community').Rating>} */ ({}));
  let ratingsTitle = $state('');
  let ratingsError = $state('');
  let ratingsVersion = $state(0);
  let catalogTitle = $derived(game?.baseTitleId ?? '');
  let sharedGroups = $derived.by(() => {
    const merged = new Map(groups.map(group => [group.buildId, {...group, community: /** @type {import('../api/community').Revision[]} */ ([]) }]));
    for (const row of shared) {
      if (row.titleId !== catalogTitle) continue;
      const group = merged.get(row.buildId) ?? {buildId:row.buildId,credits:'',sections:[],customEntries:[],community:[]};
      group.community.push(row);
      merged.set(row.buildId,group);
    }
    return [...merged.values()];
  });
  $effect(() => {
    const title = catalogTitle;
    const generation = communityVersion;
    let current = true;
    if (communityEnabled && title) {
      community.catalog(title).then(rows => { if (current) { shared = rows; sharedReadError=''; } })
        .catch(cause => { if (current) sharedReadError=message(cause); });
    }
    return () => { current=false; };
  });
  $effect(() => {
    const title = catalogTitle;
    const generation = ratingsVersion;
    const sync = communityVersion;
    if (!communityEnabled || !title || !(hasVotes || hasInstalledVotes)) return;
    let current = true;
    community.ratings(title).then(rows => {
      if (!current) return;
      ratings = Object.fromEntries(rows.map(row => [row.fingerprint, row]));
      ratingsTitle = title;
      ratingsError = '';
    }).catch(cause => {
      if (!current) return;
      ratings = {};
      ratingsTitle = title;
      ratingsError = message(cause);
    });
    return () => { current = false; };
  });

  /** @param {string} title @param {import('../api/community').Rating} [result] */
  function refreshRatings(title, result) {
    if (catalogTitle !== title) return;
    if (result) ratings[result.fingerprint] = result;
    ratingsVersion++;
  }
  /** @param {string} entryId */
  async function viewShared(entryId) {
    shareForm=null; await refreshCommunity();
    const title=catalogTitle;
    try {
      const rows=await community.catalog(title);
      if (catalogTitle!==title) return;
      shared=rows; await tick();
      const row=document.getElementById('community-'+entryId);
      if (row instanceof HTMLDetailsElement) {
        const group=row.closest('.build-group');
        if (group instanceof HTMLDetailsElement) group.open=true;
        row.open=true; row.scrollIntoView({block:'center'}); row.querySelector('summary')?.focus();
      } else actionError='The shared cheat is currently unavailable.';
    } catch (cause) { actionError=message(cause); }
  }
  let installedIndex = $derived(createInstalledIndex(installed));
  let versionTitle = $derived(normalizeTitleId(catalogTitle));
  let versionPreference = $derived($installedVersions.get(versionTitle) ?? null);
  let { choices, latestBuild, chosenBuild } = $derived(gameVersionSelection(candidates, versionPreference));
  let latestDescription = $derived(latestBuild
    ? `${choices.get(latestBuild)?.label} · Build ${latestBuild}`
    : 'No game version found. Showing all versions.');
  let visibleGroups = $derived(chosenBuild ? sharedGroups.filter(group => group.buildId === chosenBuild) : sharedGroups);

  let hasVotes = $derived(visibleGroups.some(group => group.community.length || group.sections.some(row => row.fingerprint)));
  let hasInstalledVotes = $derived(installed.some(file => file.sections?.length));
  let ratingsReady = $derived(communityEnabled && ratingsTitle === catalogTitle && !ratingsError);
  let showInstalledVotes = $derived(ratingsReady && !installedError);

  /** @param {KeyboardEvent} event */
  function navigateTabs(event) {
    if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
    event.preventDefault();
    activeTab = event.key === 'Home' ? 'catalog' : event.key === 'End' ? 'installed'
      : activeTab === 'catalog' ? 'installed' : 'catalog';
    document.getElementById(`${id}-${activeTab}-tab`)?.focus();
  }

  /** @param {string|null} preference */
  function chooseVersion(preference) {
    installedVersions.save(versionTitle, preference);
    versionOpen = false;
  }

  /** @param {unknown} error */
  function message(error) { return error instanceof Error ? error.message : String(error); }
  function context() {
    return {
      titleId: target?.titleId ?? '',
      expectedBaseTitleId: target?.baseTitleId ?? '',
      folderPresent: installMode === 'custom' || target?.installed === true,
      destinationId, folderLabel: installFolderLabel || 'the cheat install folder', platform, settings: {...settings},
    };
  }
  /** @param {'catalog'|'installed'} resource @param {ReturnType<typeof context>} ctx */
  async function read(resource, ctx) {
    const token = requests.begin(resource);
    if (resource === 'catalog') { catalogLoading = true; catalogError = ''; }
    else { installedLoading = true; installedError = ''; }
    try {
      if (resource === 'catalog') {
        const result = await backend.searchCheats(ctx.titleId, ctx.expectedBaseTitleId);
        if (requests.isCurrent(token)) catalog = result;
      } else {
        const result = ctx.folderPresent
          ? await backend.listInstalledCheats(ctx.platform, ctx.settings, ctx.titleId, ctx.destinationId, ctx.expectedBaseTitleId) : [];
        if (requests.isCurrent(token)) installed = result;
      }
    } catch (error) {
      if (requests.isCurrent(token)) {
        if (resource === 'catalog') catalogError = message(error);
        else installedError = message(error);
      }
    } finally {
      if (requests.isCurrent(token)) {
        if (resource === 'catalog') catalogLoading = false;
        else installedLoading = false;
      }
    }
  }

  $effect(() => {
    const titleId = target?.titleId;
    const edenPresent = target?.installed;
    const revision = contextRevision;
    const hasDestination = platform !== 'android' || Boolean(destinationId);
    untrack(() => {
      requests.beginSelection();
      activeTab = 'catalog'; optionsOpen = false; versionOpen = false; imageFailed = false;
      catalog = null; installed = []; fallback = null;
      catalogError = ''; installedError = ''; actionError = '';
      reporting = null; shareForm = null; working = false; inspecting = false; customOpen = false; confirmation = null;
      catalogLoading = false; installedLoading = false;
      if (titleId && hasDestination) {
        const ctx = context();
        void read('catalog', ctx); void read('installed', ctx);
      }
    });
    return () => { requests.beginSelection(); };
  });

  /** @param {'catalog'|'installed'} resource @param {()=>Promise<string>} action */
  async function mutate(resource, action) {
    if (working || !target || (resource === 'installed' && fileActionsBusy)) return;
    const ctx = context();
    const token = requests.begin('mutation');
    requests.invalidate(resource);
    if (resource === 'catalog') catalogLoading = false;
    else installedLoading = false;
    working = true; actionError = '';
    try {
      const result = await action();
      if (!requests.isCurrent(token)) return;
      onnotify({tone: 'success', message: result});
      customOpen = false; confirmation = null;
      await read(resource, ctx);
      if (requests.isCurrent(token)) (activeTab === 'catalog' ? catalogHeading : installedHeading)?.focus();
    } catch (error) {
      if (requests.isCurrent(token)) {
        actionError = message(error);
        await read(resource, ctx);
      }
    } finally {
      if (requests.isCurrent(token)) working = false;
    }
  }

  /** @param {string} buildId @param {import('../domain/cheats.js').CheatSection} section */
  function install(buildId, section) {
    if (!canInstall || fileActionsBusy) return;
    const ctx = context();
    const cheatName = catalogFileName(section, buildId);
    const replace = installedIndex.has(installedTupleKey(buildId, cheatName));
    const action = () => mutate('installed', async () => {
      const file = {titleId:ctx.titleId, buildId, cheatName, content:section.content};
      if (communityEnabled && !section.custom && section.fingerprint) {
        await community.installProvided(ctx.expectedBaseTitleId, section.entryId, section.sectionIndex, section.fingerprint,
          {titleId:ctx.titleId, cheatName, destination:ctx.platform==='android' ? ctx.destinationId : ctx.settings.pcLoadDir, replace});
        refreshRatings(ctx.expectedBaseTitleId);
      } else {
        await backend.installCheat(ctx.platform, ctx.settings, file, ctx.destinationId, replace);
      }
      if (ctx.platform === 'android') return `Installed ${cheatName} in ${ctx.folderLabel}.`;
      return `Installed ${cheatName}. Enable it in Eden when ready.`;
    });
    if (replace) {
      confirmation = {title:'Replace installed cheat?', message:`This overwrites ${cheatName} for Build ID ${buildId}.`, action};
    } else void action();
  }
  /** @param {import('../api/community').Revision} row */
  function installShared(row) {
    if (!canInstall || fileActionsBusy) return;
    const ctx = context();
    const name = catalogFileName(row,row.buildId);
    const replace = installedIndex.has(installedTupleKey(row.buildId,name));
    confirmation = {title:replace ? 'Replace with community cheat?' : 'Install community cheat?',
      message:`${replace ? 'Replace' : 'Install'} ${name} for Build ID ${row.buildId}. Community cheats can crash your game or damage save data. Back up your save before using this code.`,
      action:()=>mutate('installed',async()=>{
        await community.install(row,{titleId:ctx.titleId,cheatName:name,
          destination:ctx.platform==='android' ? ctx.destinationId : ctx.settings.pcLoadDir,replace});
        refreshRatings(row.titleId);
        return `Installed ${name}.`;
      })};
  }
  /** @param {import('../api/types.js').InstalledCheat} item */
  function removeInstalled(item) {
    if (fileActionsBusy) return;
    const ctx = context();
    confirmation = {title:'Remove installed cheat?', message:`Remove ${item.cheatName} (${item.buildId}) from ${ctx.platform === 'android' ? ctx.folderLabel : 'Eden'}? Its catalog entry will remain.`,
      action: () => mutate('installed', async () => {
        await backend.deleteInstalledCheat(ctx.platform, ctx.settings, {titleId:ctx.titleId, cheatName:item.cheatName, buildId:item.buildId}, ctx.destinationId);
        return 'Installed cheat removed.';
      })};
  }
  function fetchOnline() {
    const ctx = context();
    void mutate('catalog', async () => {
      const added = await backend.fetchCheatsOnline(ctx.titleId, ctx.settings.apiToken);
      return added ? `Added ${added} catalog entries.` : 'No new entries added.';
    });
  }
  function clearFetched() {
    const ctx = context();
    confirmation = {title:'Clear downloaded entries?', message:'Remove downloaded catalog entries for this title. Custom entries and installed cheat files will remain.',
      action:()=>mutate('catalog', async()=>`${await backend.clearFetchedCheats(ctx.titleId)} downloaded entries removed.`)};
  }
  /** @param {number} entryId @param {string} [name] */
  function removeCustom(entryId, name) {
    const prompt = name ? `Delete ${name} from your catalog?` : 'Delete this custom entry and all its cheats?';
    confirmation = {title:'Delete custom entry?', message:prompt + ' Installed files will remain.',
      action:()=>mutate('catalog', async()=>{await backend.deleteCustomCheat(entryId); return 'Custom entry deleted.';})};
  }
  function openCustom() {
    customBuild = chosenBuild; customName = ''; customCode = '';
    actionError = ''; customOpen = true;
  }
  /** @param {string} value */
  function setCustomName(value) {
    customName = value.replace(/[\[\]]/g, '');
  }
  /** @param {ClipboardEvent & {currentTarget: HTMLTextAreaElement}} event */
  function pasteCustomCode(event) {
    const field = event.currentTarget;
    if (field.selectionEnd - field.selectionStart !== field.value.length) return;
    const text = event.clipboardData?.getData('text/plain').trimStart() ?? '';
    const header = /^\[([^\r\n]+)\][ \t]*(?:\r\n?|\n|$)/.exec(text);
    if (!header) return;
    event.preventDefault();
    if (!customName.trim()) setCustomName(header[1]);
    customCode = text.slice(header[0].length).replace(/\r\n?/g, '\n');
  }
  function saveCustom() {
    if (!canSaveCustom || working) return;
    const ctx = context();
    const buildId = customBuild.trim();
    const content = customFile;
    void mutate('catalog', async()=>{
      await backend.saveCustomCheat(ctx.titleId, buildId, content);
      return 'Cheat saved.';
    });
  }
  async function inspect() {
    if (!target || inspecting) return;
    const ctx = context(); const token = requests.begin('fallback');
    inspecting = true; actionError = '';
    try {
      const path = ctx.platform === 'desktop' ? await backend.pickGamePackageFile() : '';
      if (path === null || !requests.isCurrent(token)) return;
      const result = await backend.inspectPackageForTitle(ctx.platform, ctx.settings, ctx.expectedBaseTitleId, path);
      if (requests.isCurrent(token)) {
        fallback = fallbackCandidate(result, ctx.platform === 'desktop' ? path.split(/[\\/]/).pop() : androidPackageStatus?.packageName);
        optionsOpen = false;
        onnotify({tone:'info',message:`Detected build ${result.buildId}.`});
      }
    } catch (error) { if (requests.isCurrent(token)) actionError = message(error); }
    finally { if (requests.isCurrent(token)) inspecting = false; }
  }
  async function pickAndroid() {
    const token = requests.begin('fallback');
    try { await onpickandroid('singlePackage'); }
    catch (error) { if (requests.isCurrent(token)) actionError = message(error); }
  }
</script>

<section class="workspace" aria-label="Game workspace">
  {#if game && target}
    <header class="app-bar">
      <button class="md-icon-button back-control" aria-label="Back to library" onclick={onback}><Icon name="back" /></button>
      {#if game.baseImage && !imageFailed}
        <img class="game-art" src={game.baseImage} alt="" onerror={()=>imageFailed=true} />
      {:else}<span class="game-art placeholder" aria-hidden="true"><Icon name="game" size={36} /></span>{/if}
      <div class="game-identity">
        <h1 tabindex="-1" data-workspace-heading>{game.baseName || target.name || game.baseTitleId}</h1>
        <div class="game-meta"><p>{game.baseTitleId}</p>
        {#if presenceLocation && (game.baseInstalled || game.updates.some(entry => entry.installed))}
          <span class="presence"><Icon name="check" size={20} />Present in {presenceLocation}</span>
        {:else if presenceLocation}<small>Not present in {presenceLocation}</small>
        {/if}
        </div>
      </div>
      <details class="options-menu" bind:this={optionsMenu} bind:open={optionsOpen}>
        <summary class="md-icon-button" aria-label="Game options"><Icon name="more" /></summary>
        <div class="game-options">{@render gameOptions()}</div>
      </details>
    </header>
    <div class="workspace-scroll">
        {#if actionError}<p class="error" role="alert">{actionError}</p>{/if}
        <div class="version-control">
          <button class="version-picker" aria-haspopup="dialog" aria-labelledby={`${id}-version-label ${id}-version-value`}
            disabled={working} aria-describedby={`${id}-version-help`} onclick={()=>versionOpen=true}>
            <span class="version-label" id={`${id}-version-label`}>Game version</span>
            <span id={`${id}-version-value`}>{versionPreference === null ? 'Newest game version' : choices.get(chosenBuild)?.label ?? 'All versions'}</span><Icon name="expand" />
          </button>
          <div id={`${id}-version-help`} class="version-help">
            {#if versionPreference === null}
              <span>{latestDescription}</span>
            {:else if chosenBuild}
              <span>Build {chosenBuild}</span>
            {/if}
            {#if !latestBuild}
              <button class="text-link" onclick={onsettings}>Set up version detection</button>
            {/if}
          </div>
        </div>

        <div class="tabs" role="tablist" aria-label="Game cheats">
          <button id={`${id}-catalog-tab`} type="button" role="tab" aria-selected={activeTab === 'catalog'}
            aria-controls={`${id}-catalog-panel`} tabindex={activeTab === 'catalog' ? 0 : -1} onkeydown={navigateTabs} onclick={()=>activeTab='catalog'}><span>Cheats</span></button>
          <button id={`${id}-installed-tab`} type="button" role="tab" aria-selected={activeTab === 'installed'}
            aria-controls={`${id}-installed-panel`} tabindex={activeTab === 'installed' ? 0 : -1} onkeydown={navigateTabs} onclick={()=>activeTab='installed'}><span>Installed{installedLoading ? '' : ` (${installed.length})`}</span></button>
        </div>

        <div class="tab-panel" id={`${id}-installed-panel`} role="tabpanel" tabindex="0" hidden={activeTab !== 'installed'} aria-labelledby={`${id}-installed-tab`} aria-busy={installedLoading}>
          <div class="section-heading"><h2 tabindex="-1" bind:this={installedHeading}>{installMode === 'custom' ? 'Files for import' : 'Installed cheats'}</h2><button class="md-icon-button" aria-label="Refresh installed cheats" disabled={installedLoading || working} onclick={()=>read('installed',context())}><Icon name="refresh" /></button></div>
          <p class="support">{installMode === 'custom' ? `In your emulator, import this game’s folder from ${installFolderLabel}/${target.titleId}.` : 'Enable installed cheats in your emulator.'}</p>
          {#if installedError}<p class="error" role="alert">{installedError}</p>{/if}
          {#if installedLoading}<div class="md-progress" role="progressbar" aria-label="Loading installed cheats"></div>{/if}
          {#if hasInstalledVotes && communityEnabled}
            {@render ratingsStatus()}
            {#if showInstalledVotes}<p class="votes-heading" id={`${id}-votes-heading`}>Does this cheat work?</p>{/if}
          {/if}
          {#each installed as file (installedTupleKey(file.buildId,file.cheatName))}
            {@const codes = file.sections ?? []}
            {@const source = {cheatName:file.cheatName, buildId:file.buildId, titleId:target.titleId, destination:platform === 'android' ? destinationId : settings.pcLoadDir}}
            <div class="installed-file">
              <div class="file-row">
                <div>{file.cheatName}<small>{file.buildId}</small></div>
                <button class="md-icon-button" aria-label={`Remove ${file.cheatName}`} disabled={fileActionsBusy} onclick={()=>removeInstalled(file)}><Icon name="delete" /></button>
                {#if showInstalledVotes && codes.length === 1}{@render voteControls(codes[0].fingerprint, source)}{/if}
              </div>
              {#if codes.length > 1}
                {#each codes as code}
                  <div class="installed-code"><span>{code.name}</span>{#if showInstalledVotes}{@render voteControls(code.fingerprint, source)}{/if}</div>
                {/each}
              {/if}
            </div>
          {:else}{#if !installedLoading && !installedError}<p class="support">No cheat files installed for this title.</p>{/if}{/each}
        </div>

        <div class="tab-panel" id={`${id}-catalog-panel`} role="tabpanel" tabindex="0" hidden={activeTab !== 'catalog'} aria-labelledby={`${id}-catalog-tab`} aria-busy={catalogLoading}>
          <h2 class="md-sr-only" tabindex="-1" bind:this={catalogHeading}>Available cheats</h2>
          <div class="actions catalog-actions">
            {#if settings.apiToken}
              <button class="md-button md-button--tonal" disabled={working} onclick={fetchOnline}><Icon name="download" size={20} />Get Cheatslips cheats</button>
            {:else}
              <button class="md-button md-button--tonal" disabled={working} onclick={onsettings}><Icon name="key" size={20} />Connect Cheatslips</button>
            {/if}
            <button class="md-button md-button--outlined" disabled={working} onclick={openCustom}><Icon name="add" size={20} />Add cheat</button>
            <div class="catalog-tools">
              <label class="md-button md-button--text catalog-sort">Sort <Icon name="expand" size={18} />
                <select aria-label="Sort cheats" value={sortOrder} onchange={event => setSortOrder(event.currentTarget.value)}>
                  {#each cheatSortOptions as option}
                    <option value={option.value}>{option.label}</option>
                  {/each}
                </select>
              </label>
              <button class="md-icon-button" aria-label="Refresh cheat catalog" disabled={catalogLoading || working} onclick={()=>{void read('catalog',context());void refreshCommunity();}}><Icon name="refresh" /></button>
            </div>
          </div>
          {#if installMode === 'direct' && !target.installed}<p class="support">Open this game in your emulator before installing cheats.</p>{/if}
          {#if catalogError}<p class="error" role="alert">{catalogError}</p>{/if}
          {#if catalogLoading || working}<div class="md-progress" role="progressbar" aria-label={working ? 'Saving changes' : 'Loading cheat catalog'}></div>{/if}
          {#if communityEnabled && (communityError || sharedReadError)}<p class="support" role="status">{lastCommunitySync ? 'Community catalog last synced '+new Date(lastCommunitySync*1000).toLocaleString()+'.' : 'Community catalog has not synced yet.'} {communityError || sharedReadError}</p>{/if}
          {#if hasVotes && communityEnabled}{@render ratingsStatus()}{/if}
          {#each visibleGroups as group (group.buildId)}
            {@const cheats = sortBuildCheats(group.sections, group.community, sortOrder)}
            {@const customCount = group.sections.filter(section => section.custom).length}
            {@const extraMembers = group.sections.reduce((sum, row) => sum + (row.packMembers?.length ?? 1) - 1, 0)}
            {@const totalCheats = cheats.length + extraMembers}
            {@const firstCount = sortOrder === 'custom' ? customCount : sortOrder === 'community' ? group.community.length : 0}
            {@const mixedSources = customCount > 0 || group.community.length > 0}
            <details class="build-group" open={chosenBuild === group.buildId}>
              <summary><span>{totalCheats} cheat{totalCheats === 1 ? '' : 's'}{customCount ? ` · ${customCount + extraMembers} added by you` : ''}<small>Build {group.buildId}{chosenBuild ? ' · Matches selected version' : ''}</small></span><Icon name="expand" /></summary>
              {#if group.credits && !mixedSources}<p class="support">Credits: {group.credits}</p>{/if}
              {#each cheats as row, index ('revisionId' in row ? row.revisionId : sectionActionKey(row.entryId, row.sectionIndex))}
                {@const present = installedIndex.has(installedTupleKey(group.buildId,catalogFileName(row,group.buildId)))}
                {@const members = 'packMembers' in row ? row.packMembers : undefined}
                {@const rating = ratingsReady && row.fingerprint ? ratings[row.fingerprint] ?? {up:0, down:0} : undefined}
                {#if firstCount && index === 0}
                  <h3>{sortOrder === 'custom' ? 'Added cheats' : 'Community cheats'}</h3>
                {:else if firstCount && index === firstCount}
                  <h3>Other cheats</h3>
                {/if}
                <div class="cheat-row" class:rated-row={!!rating}>
                  <details id={'revisionId' in row ? 'community-'+row.entryId : undefined}>
                    <summary><Icon name="expand" size={20} /><span>{row.name}{'custom' in row && row.custom ? ' · Added by you' : ''}
                      {#if members}<small>Cheat pack · {members.length} {members.length === 1 ? 'cheat' : 'cheats'}</small>{/if}
                      {#if 'revisionId' in row}<small>Community cheat{row.masterCode ? ' · Includes required master code' : ''}</small>{/if}
                    </span></summary>
                    {#if 'credits' in row && mixedSources && row.credits}<small>Credits: {row.credits}</small>{/if}
                    {#if members && 'content' in row}
                      <ul>{#each members as name}<li>{name}</li>{/each}</ul>
                      <details><summary><Icon name="expand" size={20} />Preview cheat file</summary><pre>{row.content}</pre></details>
                    {:else}
                      <pre>{'revisionId' in row ? installText(row) : row.content}</pre>
                    {/if}
                  </details>
                  {#if 'revisionId' in row}
                    <button class="md-button md-button--text cheat-secondary" onclick={()=>reporting=row}>Report a problem</button>
                  {:else if row.custom}
                    <div class="cheat-secondary">
                      {#if communityEnabled && !members}
                        <button class="md-button md-button--text" onclick={()=>shareForm={section:row,buildId:group.buildId}}>Share</button>
                      {/if}
                      {#if row.singleEntry}
                        <button class="md-icon-button" aria-label={`Delete ${row.name} from catalog`} disabled={working} onclick={()=>removeCustom(row.entryId,row.name)}><Icon name="delete" /></button>
                      {/if}
                    </div>
                  {/if}
                  {#if rating}
                    {@const total = rating.up + rating.down}
                    <span class="catalog-rating" class:unrated={!total}>
                      <span class="rating-bar" aria-hidden="true" style:--up-share={total ? `${100 * rating.up / total}%` : undefined}></span>
                      {voteSummary(rating)}
                    </span>
                  {/if}
                  <button class="md-button md-button--text cheat-install" disabled={!canInstall || fileActionsBusy}
                    onclick={()=>'revisionId' in row ? installShared(row) : install(group.buildId,row)}>{present ? 'Replace file' : 'Install'}</button>
                </div>
              {/each}
              {#each group.customEntries as entry (entry.entryId)}
                <div class="file-row"><details><summary><Icon name="expand" size={20} /><span>Custom entry #{entry.entryId}</span></summary><pre>{entry.content}</pre></details><button class="md-icon-button" aria-label={`Delete custom entry ${entry.entryId}`} disabled={working} onclick={()=>removeCustom(entry.entryId)}><Icon name="delete" /></button></div>
              {/each}
            </details>
          {:else}{#if !catalogLoading && !catalogError}<p class="support">{chosenBuild ? 'No cheats for this version yet. Choose All versions to see cheats for other versions.' : 'No cheats yet. Get cheats from Cheatslips or add your own.'}</p>{/if}{/each}
        </div>
    </div>
  {:else}<div class="empty"><span class="empty-art"><Icon name="game" size={48} /></span><h1>Choose a game</h1><p>Browse its versions and manage cheats in one place.</p></div>{/if}
</section>

{#snippet ratingsStatus()}
  {#if ratingsTitle === catalogTitle && ratingsError}<p class="support" role="status">Vote counts unavailable. {ratingsError}</p>{/if}
{/snippet}

{#snippet voteControls(/** @type {string} */ fingerprint, /** @type {import('../api/community').InstalledFile} */ installedFile)}
  <div class="vote-row"><CommunityVotes labelId={`${id}-votes-heading`} titleId={catalogTitle}
    rating={ratings[fingerprint] ?? {fingerprint, up:0, down:0, choice:null, canVote:false}} {installedFile} onrefresh={(title, result) => {
      if (!result && catalogTitle === title) void read('installed', context());
      refreshRatings(title, result);
    }} /></div>
{/snippet}

<Dialog open={versionOpen} title="Game version" onclose={()=>versionOpen=false}>
  <fieldset class="version-choices">
    <legend>EDC remembers your choice for this game.</legend>
    <label><input type="radio" name={`${id}-version`} checked={versionPreference === null} onchange={()=>chooseVersion(null)} />
      <span>Newest game version<small>{latestDescription}</small></span></label>
    <label><input type="radio" name={`${id}-version`} checked={versionPreference === ALL_BUILDS} onchange={()=>chooseVersion(ALL_BUILDS)} />
      <span>All versions</span></label>
    {#each choices as [build, version] (build)}
      <label><input type="radio" name={`${id}-version`} checked={versionPreference === build} onchange={()=>chooseVersion(build)} />
        <span>{version.label}{#each version.files as filename}<small>{filename}</small>{/each}<small>Build {build}</small></span></label>
    {/each}
  </fieldset>
  {#snippet actions()}<button class="md-button md-button--text" onclick={()=>versionOpen=false}>Close</button>{/snippet}
</Dialog>

{#snippet gameOptions()}
    <button class="md-button md-button--text" onclick={()=>{optionsOpen=false;onsettings();}}>Settings</button>
    {#if platform === 'android'}
      <button class="md-button md-button--text" disabled={!!pendingPicker || inspecting} onclick={pickAndroid}>Choose one package</button>
      <button class="md-button md-button--text" disabled={!androidPackageStatus?.ready || !!pendingPicker || inspecting} onclick={inspect}>{inspecting ? 'Inspecting…' : 'Inspect selected package'}</button>
      <p class="support">{androidPackageStatus?.packageName || 'No single package selected'}</p>
    {:else}<button class="md-button md-button--text" disabled={inspecting || !settings.prodKeysPath} onclick={inspect}>{inspecting ? 'Inspecting…' : 'Inspect one package'}</button>{/if}
    <button class="md-button md-button--text" disabled={working} onclick={()=>{optionsOpen=false;clearFetched();}}>Clear downloaded cheats</button>
    <small>Cheat file location · {target?.titleId ?? ''}</small>
    {#if actionError}<p class="error" role="alert">{actionError}</p>{/if}
{/snippet}

{#if reporting}
  <CommunityReport row={reporting} onclose={()=>reporting=null} onsent={()=>{reporting=null;onnotify({tone:'success',message:'Report sent to the maintainers.'});}} />
{/if}
{#if shareForm && game}
  <CommunityShare gameName={game.baseName} titleId={catalogTitle} buildId={shareForm.buildId} section={shareForm.section}
    ondispute={row=>{shareForm=null;reporting=row;}} onclose={()=>shareForm=null} onview={viewShared} />
{/if}
<Dialog open={customOpen} fullScreen title="Add cheat" onclose={()=>customOpen=false}>
  <form id="custom-cheat-form" onsubmit={(event)=>{event.preventDefault();saveCustom();}}>
    <label class="md-field">Build ID<input bind:value={customBuild} required disabled={working} /></label>
    <label class="md-field">Cheat name<input bind:value={() => customName, setCustomName} required disabled={working} /></label>
    <label class="md-field">Cheat code<textarea bind:value={customCode} onpaste={pasteCustomCode} required disabled={working}></textarea></label>
    {#if customSections.length}
      <details open><summary>{customSections.length === 1 ? 'Preview cheat file' : 'Preview cheat files'}</summary>
        {#each customSections as section}<pre>{section.content}</pre>{/each}
      </details>
    {/if}
    {#if actionError}<p class="error" role="alert">{actionError}</p>{/if}
  </form>
  {#snippet actions()}<button class="md-button md-button--text" onclick={()=>customOpen=false}>Cancel</button><button class="md-button md-button--filled" type="submit" form="custom-cheat-form" disabled={working || !canSaveCustom}>Save cheat</button>{/snippet}
</Dialog>
<Dialog open={confirmation !== null} title={confirmation?.title ?? 'Confirm'} onclose={()=>confirmation=null}>
  <p>{confirmation?.message}</p>
  {#if actionError}<p class="error" role="alert">{actionError}</p>{/if}
  {#snippet actions()}<button class="md-button md-button--text" onclick={()=>confirmation=null}>Cancel</button><button class="md-button md-button--danger" disabled={working} onclick={()=>confirmation?.action()}>Confirm</button>{/snippet}
</Dialog>

<style>
  .workspace { display:flex; flex-direction:column; min-width:0; min-height:0; height:100%; background:var(--md-sys-color-surface); }
  .app-bar { display:flex; flex:none; align-items:center; gap:16px; padding:24px max(24px,env(safe-area-inset-right)) 16px max(24px,env(safe-area-inset-left)); padding-top:max(24px,env(safe-area-inset-top)); }
  .app-bar > div { flex:1; min-width:0; }
  h1 { font:var(--md-sys-typescale-headline-small); overflow-wrap:anywhere; }
  h2 { font:var(--md-sys-typescale-title-medium); }
  .app-bar p, small, .support { color:var(--md-sys-color-on-surface-variant); font:var(--md-sys-typescale-body-medium); overflow-wrap:anywhere; }
  small { display:block; font:var(--md-sys-typescale-body-small); }
  .support { margin-block:8px 16px; }
  .workspace-scroll { flex:1; min-height:0; overflow:auto; padding:8px var(--md-sys-layout-gutter) max(24px,env(safe-area-inset-bottom)); overscroll-behavior:contain; scrollbar-gutter:stable; }
  .workspace-scroll > * { max-width:960px; margin-inline:auto; }
  .app-bar { width:100%; max-width:1008px; margin-inline:auto; }
  .tab-panel { margin-bottom:24px; }
  .section-heading { display:flex; align-items:center; justify-content:space-between; gap:8px; } .actions { display:flex; flex-wrap:wrap; align-items:center; gap:8px; }
  .game-art { width:80px; height:80px; flex:0 0 80px; object-fit:cover; border-radius:var(--md-sys-shape-corner-medium); background:var(--md-sys-color-surface-container-highest); }
  .placeholder { display:grid; place-items:center; color:var(--md-sys-color-on-surface-variant); }
  .game-identity { display:grid; gap:4px; }
  .game-meta { display:flex; align-items:center; flex-wrap:wrap; gap:4px 16px; }
  .presence { display:inline-flex; align-items:center; gap:4px; font:var(--md-sys-typescale-body-small); color:var(--md-sys-color-on-surface-variant); }
  .version-control { margin-bottom:16px; }
  .version-label { color:var(--md-sys-color-on-surface-variant); font:var(--md-sys-typescale-label-medium); }
  .version-picker { display:flex; align-items:center; gap:12px; width:100%; min-height:48px; padding:8px 16px; border:1px solid var(--md-sys-color-outline); border-radius:var(--md-sys-shape-corner-small); color:var(--md-sys-color-on-surface); background:none; text-align:start; font:var(--md-sys-typescale-body-large); }
  .version-picker > span:nth-child(2) { flex:1; min-width:0; overflow-wrap:anywhere; }
  .version-picker:hover:not(:disabled) { background:rgb(var(--md-sys-color-on-surface-rgb) / 0.08); }
  .version-picker:disabled { color:var(--md-sys-color-on-surface-variant); border-color:var(--md-sys-color-outline-variant); }
  .version-choices { margin:0; padding:0; border:0; }
  .version-choices label { display:flex; align-items:center; gap:16px; padding:16px 0; min-height:64px; border-bottom:1px solid var(--md-sys-color-outline-variant); cursor:pointer; }
  .version-choices input { flex:none; width:20px; height:20px; accent-color:var(--md-sys-color-primary); }
  .version-choices label > span { min-width:0; overflow-wrap:anywhere; }
  .version-help { display:flex; align-items:center; flex-wrap:wrap; gap:0 8px; padding-top:8px; color:var(--md-sys-color-on-surface-variant); font:var(--md-sys-typescale-body-small); overflow-wrap:anywhere; }
  .text-link { border:0; padding:0; background:none; color:var(--md-sys-color-primary); font:inherit; text-decoration:underline; text-underline-offset:3px; min-height:32px; }
  .tabs { display:flex; border-bottom:1px solid var(--md-sys-color-outline-variant); margin-bottom:16px; }
  .tabs button { flex:1; display:flex; align-items:stretch; justify-content:center; min-height:48px; border:0; padding:0 24px; background:none; color:var(--md-sys-color-on-surface-variant); font:var(--md-sys-typescale-title-small); }
  .tabs button > span { position:relative; display:flex; align-items:center; }
  .tabs button[aria-selected="true"] { color:var(--md-sys-color-primary); }
  .tabs button[aria-selected="true"] > span::after { position:absolute; content:''; inset-inline:-4px; bottom:0; height:3px; border-radius:3px 3px 0 0; background:var(--md-sys-color-primary); }
  .tabs button:hover { background:rgb(var(--md-sys-color-primary-rgb) / 0.08); }
  .catalog-actions { margin-bottom:8px; }
  .catalog-tools { display:flex; align-items:center; margin-inline-start:auto; }
  .catalog-sort { padding-inline:12px; }
  .catalog-sort select { position:absolute; inset:0; width:100%; height:100%; opacity:0; cursor:pointer; }
  .catalog-sort:focus-within { outline:2px solid var(--md-sys-color-primary); outline-offset:2px; }
  .options-menu { position:relative; flex:none; }
  .options-menu > summary { list-style:none; }
  .options-menu > summary::-webkit-details-marker { display:none; }
  .game-options { position:absolute; z-index:3; right:0; top:100%; display:grid; gap:4px; width:min(320px,calc(100vw - 32px)); max-height:calc(100vh - 160px); max-height:calc(100dvh - 160px); overflow:auto; padding:12px; border-radius:12px; background:var(--md-sys-color-surface-container-high); box-shadow:var(--md-sys-elevation-level-3); }
  .game-options > button { justify-content:flex-start; border-radius:4px; color:var(--md-sys-color-on-surface); white-space:normal; text-align:start; }
  .file-row, .cheat-row { display:flex; align-items:center; justify-content:space-between; gap:8px; padding:8px 0; border-bottom:1px solid var(--md-sys-color-outline-variant); } .file-row > div,.file-row > details,.cheat-row > details { flex:1; min-width:0; overflow-wrap:anywhere; }
  .cheat-row { flex-wrap:wrap; row-gap:0; }
  .cheat-row > details { flex-basis:160px; }
  .cheat-row ul { margin:0; padding-inline-start:44px; }
  .cheat-secondary { display:flex; align-items:center; }
  .cheat-install { inline-size:6rem; padding-inline:8px; }
  .rated-row { display:grid; grid-template-columns:minmax(0,1fr) auto 14.25rem 6rem; grid-template-areas:"name secondary rating install"; }
  .rated-row > details { grid-area:name; }
  .rated-row > .cheat-secondary { grid-area:secondary; justify-self:start; }
  .rated-row > .cheat-install { grid-area:install; }
  .catalog-rating { grid-area:rating; display:flex; align-items:center; gap:8px; font:var(--md-sys-typescale-label-large); font-variant-numeric:tabular-nums; }
  .rating-bar { flex:0 0 3rem; height:7px; border-radius:4px;
    background:linear-gradient(to right, rgb(var(--edc-vote-up-rgb)) var(--up-share), rgb(var(--edc-vote-down-rgb)) var(--up-share)); }
  .unrated { color:var(--md-sys-color-on-surface-variant); }
  .unrated .rating-bar { background:var(--md-sys-color-outline-variant); }
  .vote-row { margin-inline-start:auto; }
  .installed-file { border-bottom:1px solid var(--md-sys-color-outline-variant); }
  .installed-file:last-child, .installed-file .file-row { border-bottom:0; }
  .installed-file .file-row > .vote-row { flex:none; }
  .installed-code { display:flex; align-items:center; gap:8px; padding-inline-start:16px; }
  .installed-code > span { min-width:0; overflow-wrap:anywhere; }
  .votes-heading { margin:12px 0 0; text-align:end; font:var(--md-sys-typescale-label-medium); color:var(--md-sys-color-on-surface-variant); }
  .build-group { container:cheats / inline-size; margin-top:12px; padding:0 16px; border-radius:var(--md-sys-shape-corner-medium); background:var(--md-sys-color-surface-container-low); }
  .build-group[open] { padding-bottom:8px; }
  .build-group h3 { margin:12px 0 0; font:var(--md-sys-typescale-title-small); }
  summary { cursor:pointer; min-height:48px; align-content:center; overflow-wrap:anywhere; list-style:none; }
  summary::-webkit-details-marker { display:none; }
  .build-group > summary { display:flex; align-items:center; justify-content:space-between; gap:8px; min-height:72px; font:var(--md-sys-typescale-title-medium); }
  .build-group > summary span { min-width:0; }
  .cheat-row summary, .file-row summary { display:flex; align-items:center; gap:8px; font:var(--md-sys-typescale-body-large); }
  summary :global(svg) { color:var(--md-sys-color-on-surface-variant); transition:transform var(--md-sys-motion-duration-enter) var(--md-sys-motion-easing-standard); }
  details[open] > summary > :global(svg) { transform:rotate(180deg); }
  .file-row:last-child, .cheat-row:last-child { border-bottom:0; }
  pre { overflow:auto; max-height:240px; margin:8px 0; padding:12px; font:12px/1.5 ui-monospace,monospace; background:var(--md-sys-color-surface-container-lowest); border-radius:8px; }
  .empty { display:flex; flex:1; flex-direction:column; align-items:center; justify-content:center; text-align:center; gap:16px; padding:32px; color:var(--md-sys-color-on-surface-variant); }
  .empty-art { display:grid; place-items:center; width:96px; height:96px; border-radius:28px; color:var(--md-sys-color-on-secondary-container); background:var(--md-sys-color-secondary-container); }
  .empty p { max-width:320px; font:var(--md-sys-typescale-body-medium); }
  .error { padding:12px; margin-block:8px; overflow-wrap:anywhere; border-radius:8px; color:var(--md-sys-color-on-error-container); background:var(--md-sys-color-error-container); }
  form { display:grid; gap:16px; }
  @container cheats (max-width:40rem) {
    .rated-row { grid-template-columns:minmax(0,1fr) auto; grid-template-areas:"name install" "rating rating"; }
    .rated-row:has(.cheat-secondary) { grid-template-areas:"name name" "rating rating" "secondary install"; }
    .rated-row > .cheat-secondary { max-inline-size:100%; white-space:normal; }
    .catalog-rating { margin-inline-start:28px; }
  }
  @media (min-width:900px) and (min-height:600px) { .back-control { display:none; } }
  @media (max-width:599px), (max-height:599px) {
    .app-bar { gap:12px; padding:12px max(16px,env(safe-area-inset-right)) 12px max(8px,env(safe-area-inset-left)); padding-top:max(12px,env(safe-area-inset-top)); }
    .game-art { width:56px; height:56px; flex-basis:56px; border-radius:12px; }
    h1 { font:var(--md-sys-typescale-title-large); }
    .app-bar p { font-size:12px; }
    .version-control { margin-bottom:8px; }
    .tabs { margin-bottom:12px; }
  }
  @media (max-width:599px) {
    .catalog-actions { gap:4px; }
    .catalog-actions .md-button { padding-inline:12px; }
    .game-meta { gap:2px 8px; }
    .game-identity h1 { font:var(--md-sys-typescale-title-medium); }
    .version-label { max-width:72px; }
    .tabs button { padding-inline:16px; }
  }
</style>
