<script>
  import { onMount, tick, untrack } from 'svelte';
  import { initializeTheme } from '$lib/domain/theme.js';
  import { installFolderChanged, readSettledInstallFolder } from '$lib/domain/install-folder.js';
  import * as backend from '$lib/api/backend.js';
  import { cheatLibraryGroups, createLibraryState, normalizeTitleId, reduceLibraryState } from '$lib/domain/library.js';
  import SetupScreen from '$lib/components/SetupScreen.svelte';
  import SettingsDialog from '$lib/components/SettingsDialog.svelte';
  import WhatsNewDialog from '$lib/components/WhatsNewDialog.svelte';
  import AppUpdate from '$lib/components/AppUpdate.svelte';
  import LibraryPane from '$lib/components/LibraryPane.svelte';
  import GameWorkspace from '$lib/components/GameWorkspace.svelte';
  import Icon from '$lib/components/ui/Icon.svelte';

  import * as community from '$lib/api/community';

  let communityEnabled = $state(false);
  let communityVersion = $state(0);
  let communityError = $state('');
  let lastCommunitySync = $state(/** @type {number|null} */ (null));
  let communityNotices = $state(/** @type {string[]} */ ([]));
  /** @type {Promise<void>|null} */
  let syncing = null;
  function refreshCommunity() {
    if (!communityEnabled || document.visibilityState === 'hidden') return Promise.resolve();
    if (syncing) return syncing;
    syncing = (async () => {
      try { await community.sync(); communityError = ''; }
      catch (cause) { communityError = errorMessage(cause); }
      try {
        const status = await community.status();
        communityNotices = status.notices;
        lastCommunitySync = status.lastSync;
      }
      catch (cause) { communityError = errorMessage(cause); }
      communityVersion++;
    })().finally(() => { syncing = null; });
    return syncing;
  }
  onMount(() => {
    let mounted = true;
    void community.enabled().then(enabled => {
      if (mounted) { communityEnabled = enabled; void refreshCommunity(); }
    }).catch(() => {});
    const interval = setInterval(refreshCommunity, 60000);
    window.addEventListener('online', refreshCommunity);
    document.addEventListener('visibilitychange', refreshCommunity);
    return () => {
      mounted = false; clearInterval(interval);
      window.removeEventListener('online', refreshCommunity);
      document.removeEventListener('visibilitychange', refreshCommunity);
    };
  });

  /** @typedef {import('$lib/api/types.js').AppSettings} AppSettings */
  let platform = $state(/** @type {import('$lib/api/types.js').Platform} */ ('desktop'));
  let settings = $state(/** @type {AppSettings|null} */ (null));
  let loading = $state(true);
  let bootstrapError = $state('');
  let detectedPcLoadDir = $state('');
  let edenAccess = $state(/** @type {import('$lib/api/types.js').EdenLoadAccessStatus|null} */ (null));
  let packageStatus = $state(/** @type {import('$lib/api/types.js').PackageDiscoveryStatus|null} */ (null));
  let gameLibraryStatus = $state(/** @type {import('$lib/api/types.js').GameLibraryStatus|null} */ (null));
  let statusError = $state('');
  let checkingStatus = $state(false);
  let pendingPicker = $state(/** @type {import('$lib/api/types.js').PendingPicker|null} */ (null));
  let library = $state(createLibraryState());
  let refreshPhase = $state(/** @type {'idle'|'loading'|'error'} */ ('idle'));
  let selectedTitleId = $state('');
  let pane = $state('library');
  let settingsOpen = $state(false);
  let announcementDismissed = $state(false);
  let startupUpdate = $state(/** @type {import('$lib/api/types.js').AvailableUpdate|null} */ (null));
  let installation = $state(/** @type {import('$lib/api/types.js').UpdateInstallation|null} */ (null));
  let visibleUpdate = $derived(installation?.update ?? startupUpdate);
  let saving = $state(false);
  let contextRevision = $state(0);
  let notice = $state(/** @type {{tone:'info'|'success'|'error',message:string}|null} */ (null));
  let ready = $derived(!!settings && (platform === 'android' ? edenAccess?.ready === true : settings.onboardingDone));
  let installMode = $derived(edenAccess?.installMode || 'direct');
  let presenceLocation = $derived(platform === 'desktop' ? 'Eden' : installMode === 'direct' ? 'the load folder' : '');
  let startupUpdateChannel = $derived(ready && !loading && settings?.autoCheckUpdates
    ? (settings.includeBetaUpdates ? 'beta' : 'stable') : null);
  let libraryGames = $derived(cheatLibraryGroups(library.games));
  let game = $derived(libraryGames.find(group =>
    normalizeTitleId(group.baseTitleId) === normalizeTitleId(selectedTitleId)) ?? null);
  let alive = false;
  let scanRevision = 0;
  let statusRevision = 0;
  let pickerId = 0;
  let started = false;
  let updateCheckRevision = 0;
  let installRevision = 0;
  /** @type {ReturnType<typeof setTimeout>|undefined} */
  let resumeTimer;
  /** @type {ReturnType<typeof setTimeout>|undefined} */
  let noticeTimer;

  /** @param {unknown} cause */
  function errorMessage(cause) { return cause instanceof Error ? cause.message : String(cause); }
  /** @param {{tone:'info'|'success'|'error',message:string}} value */
  function notify(value) {
    notice = value; clearTimeout(noticeTimer);
    noticeTimer = setTimeout(()=>notice=null, 6500);
  }
  function navigationState() { return {ecm:1,pane,selectedTitleId}; }
  /** @param {string} titleId */
  async function selectTitle(titleId) {
    const push = pane !== 'workspace';
    selectedTitleId = titleId;
    if (push) history.replaceState({...history.state,...navigationState()},'');
    pane = 'workspace';
    if (push) history.pushState({...history.state,...navigationState()},'');
    else history.replaceState({...history.state,...navigationState()},'');
    await tick();
    if (!matchMedia('(min-width:900px) and (min-height:600px)').matches) {
      /** @type {HTMLElement|null} */ (document.querySelector('[data-workspace-heading]'))?.focus();
    }
  }
  function backToLibrary() { if (pane === 'workspace') history.back(); }
  function openSettings() { if (!saving) settingsOpen = true; }
  function openUpdateSettings() {
    openSettings();
    requestAnimationFrame(() => document.getElementById('settings-updates-title')?.focus());
  }
  /** @param {PopStateEvent} event */
  async function navigateBack(event) {
    if (event.state?.ecm !== 1) return;
    pane = event.state.pane ?? 'library';
    selectedTitleId = event.state.selectedTitleId ?? '';
    reconcileTitle();
    await tick();
    if (pane === 'library') {
      /** @type {HTMLElement|null} */ (document.querySelector('[data-title-id="' + CSS.escape(selectedTitleId) + '"]'))?.focus();
    }
  }
  function reconcileTitle() {
    const found = libraryGames.some(group =>
      normalizeTitleId(group.baseTitleId) === normalizeTitleId(selectedTitleId));
    if (selectedTitleId && !found) {
      selectedTitleId = ''; pane = 'library';
      history.replaceState({...history.state,...navigationState()},'');
    }
  }
  async function refreshLibrary() {
    if (!ready || !alive) return;
    const revision = ++scanRevision;
    refreshPhase = 'loading';
    try {
      const snapshot = await backend.scanManagedLibrary(platform);
      if (!alive || revision !== scanRevision) return;
      library = reduceLibraryState(library,{type:'refreshSucceeded',snapshot});
      refreshPhase = 'idle'; reconcileTitle();
    } catch (cause) {
      if (!alive || revision !== scanRevision) return;
      library = reduceLibraryState(library,{type:'refreshFailed',error:errorMessage(cause)});
      refreshPhase = 'error'; reconcileTitle();
    }
  }
  async function startLibrary() {
    if (started) return;
    started = true;
    await refreshLibrary();
  }
  async function checkStartupUpdate() {
    const revision = ++updateCheckRevision;
    try {
      const result = await backend.checkAppUpdate();
      if (alive && revision === updateCheckRevision && settings?.autoCheckUpdates) startupUpdate = result.available;
    } catch { /* Background checks must not interrupt the library when offline. */ }
  }
  /** @param {boolean} [returnToStable] */
  function checkUpdates(returnToStable = false) {
    updateCheckRevision++;
    if (!installation?.busy) {
      installation = null;
      startupUpdate = null;
    }
    return backend.checkAppUpdate(returnToStable);
  }
  /** @param {import('$lib/api/types.js').AvailableUpdate} update */
  async function installUpdate(update) {
    if (installation?.busy) return;
    const revision = ++installRevision;
    installation = { update, progress: {event:'checking'}, busy: true, error: '', handoff: null };
    /** @param {import('$lib/api/types.js').UpdateProgress} progress */
    const reportProgress = progress => {
      if (alive && revision === installRevision && installation?.busy) installation.progress = progress;
    };
    try {
      const handoff = await backend.installAppUpdate(platform, update, reportProgress);
      if (!alive || revision !== installRevision || !installation) return;
      if (handoff) {
        installation.handoff = handoff;
        installation.busy = false;
      } else {
        installation.progress = {event:'restarting'};
      }
    } catch (cause) {
      if (alive && revision === installRevision && installation) {
        installation.busy = false;
        installation.error = errorMessage(cause);
      }
    }
  }
  function dismissUpdate() {
    if (installation?.busy) return;
    startupUpdate = null;
    installation = null;
  }
  $effect(()=>{
    if (startupUpdateChannel) untrack(()=>{void checkStartupUpdate();});
    return () => { updateCheckRevision++; };
  });
  $effect(()=>{
    if (ready && !loading) untrack(()=>{void startLibrary();});
    else if (!loading) untrack(()=>{
      scanRevision++; started = false; contextRevision++;
      library = createLibraryState(); selectedTitleId = ''; pane = 'library';
      settingsOpen = false;
    });
  });

  /** @param {import('$lib/api/types.js').EdenLoadAccessStatus} status */
  function applyInstallFolder(status) {
    const changed = installFolderChanged(edenAccess, status);
    edenAccess = status;
    if (changed && started && ready) {
      // Title presence and installed files belong to the previous destination.
      contextRevision++;
      library = createLibraryState();
      void refreshLibrary();
    }
  }

  async function refreshAndroidStatus() {
    if (platform !== 'android' || pendingPicker?.kind === 'cheatInstallFolder') return;
    const revision = ++statusRevision;
    const isCurrent = () => alive && revision === statusRevision;
    checkingStatus = true;
    const results = await Promise.allSettled([
      readSettledInstallFolder(backend.getEdenLoadAccessStatus, isCurrent),
      backend.getPackageDiscoveryStatus(),backend.getGameLibraryStatus(),
    ]);
    if (!isCurrent()) return;
    const [eden,keys,packages] = results;
    if (eden.status === 'fulfilled' && eden.value) applyInstallFolder(eden.value);
    if (keys.status === 'fulfilled') packageStatus = keys.value;
    if (packages.status === 'fulfilled') gameLibraryStatus = packages.value;
    statusError = results.flatMap(result=>result.status === 'rejected' ? [errorMessage(result.reason)] : []).join('\n');
    checkingStatus = false;
  }
  function resumed() {
    if (document.visibilityState !== 'visible' || platform !== 'android' || pendingPicker?.kind === 'cheatInstallFolder') return;
    clearTimeout(resumeTimer);
    const picker = pendingPicker;
    resumeTimer = setTimeout(async()=>{
      await refreshAndroidStatus();
      if (!alive) return;
      if (picker && pendingPicker?.id === picker.id) {
        pendingPicker = null;
        if (picker.kind !== 'singlePackage') {
          contextRevision++;
          if (started) void refreshLibrary();
        }
      }
    },250);
  }
  /** @param {import('$lib/api/types.js').AndroidPickerKind} kind */
  async function pickAndroid(kind) {
    if (pendingPicker) return;
    clearTimeout(resumeTimer);
    const picker = {id:++pickerId,kind}; pendingPicker = picker;
    if (kind === 'cheatInstallFolder') {
      // The last settled destination remains active until this picker finishes.
      statusRevision++;
      checkingStatus = false;
      const isCurrent = () => alive && pendingPicker?.id === picker.id;
      try {
        await backend.selectCheatInstallFolder();
        const status = await readSettledInstallFolder(backend.getEdenLoadAccessStatus, isCurrent);
        if (status) applyInstallFolder(status);
      } finally {
        if (isCurrent()) pendingPicker = null;
      }
      return;
    }
    try {
      const actions = {prodKeys:backend.selectProdKeysDocument,
        packageLibrary:backend.selectGameLibraryDirectory,singlePackage:backend.selectGamePackageDocument};
      await actions[kind]();
    } catch (cause) { if (pendingPicker?.id === picker.id) pendingPicker=null; throw cause; }
  }
  /** @param {'edenLoad'|'prodKeys'|'packageLibrary'} kind @param {string} path */
  function pickDesktop(kind,path) {
    const actions = {edenLoad:backend.pickEdenLoadDirectory,prodKeys:backend.pickProdKeysFile,
      packageLibrary:backend.pickPackageLibraryDirectory};
    return actions[kind](path);
  }
  /** @param {AppSettings} next */
  async function save(next) {
    if (saving) return;
    saving = true;
    try {
      await backend.saveSettings(next);
      if (!alive) return;
      const betaChanged = next.includeBetaUpdates !== settings?.includeBetaUpdates;
      if (betaChanged && !installation?.busy) installation = null;
      if (betaChanged || !next.autoCheckUpdates) startupUpdate = null;
      settings = next; contextRevision++; settingsOpen = false;
      notify({tone:'success',message:'Settings saved.'});
      if (started) void refreshLibrary();
    } finally { saving = false; }
  }
  async function bootstrap() {
    loading = true; bootstrapError = '';
    try {
      const result = await backend.loadBootstrap();
      if (!alive) return;
      platform=result.platform; settings=result.settings; edenAccess=result.edenAccess; statusError=result.edenAccessError;
      if (platform === 'android') await refreshAndroidStatus();
      else if (!settings.pcLoadDir) {
        try { detectedPcLoadDir = await backend.detectPcLoadDir(); } catch { /* Manual setup remains available. */ }
      }
    } catch (cause) { if (alive) bootstrapError = errorMessage(cause); }
    finally { if (alive) loading=false; }
  }
  onMount(()=>{
    const stopTheme = initializeTheme();
    alive=true;
    history.replaceState({...history.state,...navigationState()},'');
    window.addEventListener('popstate',navigateBack);
    window.addEventListener('focus',resumed);
    document.addEventListener('visibilitychange',resumed);
    void bootstrap();
    return ()=>{
      stopTheme();
      alive=false; scanRevision++; statusRevision++;
      clearTimeout(resumeTimer); clearTimeout(noticeTimer);
      window.removeEventListener('popstate',navigateBack);
      window.removeEventListener('focus',resumed);
      document.removeEventListener('visibilitychange',resumed);
    };
  });
</script>

{#if loading}
  <main class="startup" aria-busy="true"><img src="/edc-logo.png" alt="" width="80" height="80"/><h1>EDC</h1><p>Opening your library…</p><div class="md-progress" role="progressbar" aria-label="Loading app"></div></main>
{:else if bootstrapError || !settings}
  <main class="startup"><h1>Unable to open the app</h1><p role="alert">{bootstrapError}</p><button class="md-button md-button--filled" onclick={bootstrap}>Try again</button></main>
{:else if !ready}
  <SetupScreen {platform} {settings} {detectedPcLoadDir} {edenAccess} busy={saving || checkingStatus || !!pendingPicker}
    error={statusError} onsubmit={save} onpickdesktop={pickDesktop} onpickandroid={()=>pickAndroid('cheatInstallFolder')}
    onretryandroid={refreshAndroidStatus} />
{:else}
  <div class="app-frame">
    {#if communityNotices.length}
      <aside class="update-notice" aria-label="Community withdrawals"><details>
        <summary>Review unavailable community cheats ({communityNotices.length})</summary>
        {#each communityNotices as reason}<p>{reason}</p>{/each}
        <p>Disable the affected cheat in your emulator. Check any imported copy separately.</p>
      </details></aside>
    {/if}
    {#if visibleUpdate}
      <aside class="update-notice" aria-label="App update">
        <div class="update-content">
          <AppUpdate update={visibleUpdate} {installation} {platform} oninstall={installUpdate} ondismiss={dismissUpdate} />
        </div>
      </aside>
    {/if}
    <main class="app-shell" class:show-workspace={pane === 'workspace'}>
      <div class="library-slot"><LibraryPane games={libraryGames} {refreshPhase} {presenceLocation}
        packageLibrary={library.packageLibrary}
        refreshError={library.refreshError} {selectedTitleId} onselect={selectTitle} onrefresh={refreshLibrary} onsettings={openSettings}/></div>
      <div class="workspace-slot"><GameWorkspace games={libraryGames} {lastCommunitySync} {communityEnabled} {communityVersion} {communityError} {refreshCommunity} {game} {platform} {settings} packageLibrary={library.packageLibrary}
        androidPackageStatus={packageStatus} {installMode} {presenceLocation} destinationId={edenAccess?.destinationId ?? ''}
        installFolderLabel={platform === 'android' ? edenAccess?.folderLabel ?? '' : ''} {pendingPicker} {contextRevision} onback={backToLibrary}
        onsettings={openSettings} onpickandroid={pickAndroid} onnotify={notify}/></div>
    </main>
  </div>
  {#if !announcementDismissed}
    <WhatsNewDialog {platform} onupdatesettings={openUpdateSettings} ondismiss={() => announcementDismissed = true} />
  {/if}
  <SettingsDialog open={settingsOpen} {platform} {settings} {edenAccess} {packageStatus} {gameLibraryStatus}
    oncheckupdates={checkUpdates} {installation} oninstallupdate={installUpdate}
    {pendingPicker} {saving} error={statusError} onsave={save} onclose={()=>settingsOpen=false}
    onpickdesktop={pickDesktop} onpickandroid={pickAndroid} onretryandroid={refreshAndroidStatus}
    ontesteden={backend.testEdenLoadDirectory} onrevealapplog={()=>backend.revealAppLog(platform)}/>
{/if}
{#if notice}<div class="md-snackbar" role="status" aria-live="polite"><span>{notice.message}</span><button class="md-icon-button" aria-label="Dismiss message" onclick={()=>notice=null}><Icon name="close"/></button></div>{/if}

<style>
  .app-frame { height:100vh; height:100dvh; display:flex; flex-direction:column; }
  .update-notice { flex:none; display:flex; align-items:center; flex-wrap:wrap; gap:1rem; padding:max(0.5rem,env(safe-area-inset-top)) max(1rem,env(safe-area-inset-right)) 0.5rem max(1rem,env(safe-area-inset-left)); background:var(--md-sys-color-secondary-container); color:var(--md-sys-color-on-secondary-container); }
  .update-content { flex:1; min-width:min(100%,18rem); }
  .app-shell { flex:1; min-height:0; width:100%; display:grid; grid-template-columns:minmax(0,1fr); overflow:hidden; }
  .library-slot,.workspace-slot { min-width:0; min-height:0; overflow:hidden; }
  .workspace-slot { display:none; } .show-workspace .workspace-slot { display:block; } .show-workspace .library-slot { display:none; }
  .startup { display:flex; flex-direction:column; align-items:center; justify-content:center; gap:20px; height:100vh; height:100dvh; padding:32px; text-align:center; }
  .startup h1 { font-size:24px; font-weight:400; } .startup .md-progress { max-width:260px; }
  .md-snackbar span { flex:1; overflow-wrap:anywhere; } .md-snackbar button { color:inherit; }
  @media (min-width:900px) and (min-height:600px) {
    .app-shell { grid-template-columns:360px minmax(0,1fr); }
    .app-shell .library-slot,.app-shell .workspace-slot { display:block; }
    .library-slot { border-right:1px solid var(--md-sys-color-outline-variant); }
  }
</style>
