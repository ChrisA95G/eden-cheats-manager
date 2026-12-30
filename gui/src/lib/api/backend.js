import { Channel, invoke } from '@tauri-apps/api/core';
import { version } from '../../../package.json';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { revealItemInDir } from '@tauri-apps/plugin-opener';

/** @typedef {import('./types.js').AppSettings} AppSettings */
/** @typedef {import('./types.js').BootstrapResult} BootstrapResult */
/** @typedef {import('./types.js').EdenLoadAccessStatus} EdenLoadAccessStatus */
/** @typedef {import('./types.js').GameInfo} GameInfo */
/** @typedef {import('./types.js').GameLibraryStatus} GameLibraryStatus */
/** @typedef {import('./types.js').InstalledCheat} InstalledCheat */
/** @typedef {import('./types.js').ManagedLibrarySnapshot} ManagedLibrarySnapshot */
/** @typedef {import('./types.js').PackageDiscoveryStatus} PackageDiscoveryStatus */
/** @typedef {import('./types.js').PackageMetadata} PackageMetadata */
/** @typedef {import('./types.js').Platform} Platform */

const pendingStableVersion = 'ecm-return-to-stable';

/** @param {unknown} value @returns {Platform} */
export function parsePlatform(value) {
  if (value === 'desktop' || value === 'android') return value;
  throw new Error(`Unsupported platform: ${String(value)}`);
}

/**
 * @param {Platform} platform
 * @param {string} androidCommand
 * @param {string} desktopCommand
 */
function platformCommand(platform, androidCommand, desktopCommand) {
  if (platform === 'android') return androidCommand;
  if (platform === 'desktop') return desktopCommand;
  throw new Error(`Unsupported platform: ${String(platform)}`);
}

/** @returns {Promise<BootstrapResult>} */
export async function loadBootstrap() {
  const [rawPlatform, settings] = await Promise.all([
    invoke('get_platform'),
    /** @type {Promise<AppSettings>} */ (invoke('get_settings')),
  ]);
  const platform = parsePlatform(rawPlatform);
  let edenAccess = /** @type {EdenLoadAccessStatus | null} */ (null);
  let edenAccessError = '';

  if (platform === 'android') {
    try {
      edenAccess = /** @type {EdenLoadAccessStatus} */ (
        await invoke('get_eden_load_access_status')
      );
    } catch (error) {
      edenAccessError = String(error);
    }
  }

  // Cancelling Android's installer leaves the beta installed and the preference alone.
  try {
    const pending = localStorage.getItem(pendingStableVersion);
    if (pending && !version.includes('-')) {
      if (pending === version && settings.includeBetaUpdates) {
        settings.includeBetaUpdates = false;
        await saveSettings(settings);
      }
      localStorage.removeItem(pendingStableVersion);
    }
  } catch { /* Use the settings in memory and retry on the next launch. */ }
  return { platform, settings, edenAccess, edenAccessError };
}

/** @param {AppSettings} settings */
export async function saveSettings(settings) {
  await invoke('save_settings', { settings });
}

/** @returns {Promise<boolean>} */
export function feedbackEnabled() {
  return invoke('feedback_enabled');
}

/** @param {string} message @returns {Promise<void>} */
export function sendFeedback(message) {
  return invoke('send_feedback', { message });
}

/** @param {boolean} [returnToStable] @returns {Promise<import('./types.js').AppUpdateCheck>} */
export function checkAppUpdate(returnToStable = false) {
  return invoke('check_app_update', { returnToStable });
}

/**
 * @param {Platform} platform
 * @param {import('./types.js').AvailableUpdate} update
 * @param {(progress: import('./types.js').UpdateProgress) => void} onProgress
 * @returns {Promise<import('./types.js').AndroidInstallResult | null>}
 */
export function installAppUpdate(platform, update, onProgress) {
  const { version, returnToStable = false } = update;
  if (returnToStable) localStorage.setItem(pendingStableVersion, version);
  else {
    try { localStorage.removeItem(pendingStableVersion); } catch { /* Ordinary updates work without storage. */ }
  }
  const command = platformCommand(platform, 'install_android_update', 'install_desktop_update');
  return invoke(command, { version, returnToStable, onProgress: new Channel(onProgress) });
}

/** @returns {Promise<string>} */
export async function detectPcLoadDir() {
  return /** @type {string} */ (await invoke('detect_pc_load_dir'));
}

/** @param {Platform} platform @returns {Promise<ManagedLibrarySnapshot>} */
export async function scanManagedLibrary(platform) {
  const command = platformCommand(
    platform,
    'scan_managed_library_android_native',
    'scan_managed_library_pc',
  );
  return /** @type {ManagedLibrarySnapshot} */ (await invoke(command));
}

/** @returns {Promise<EdenLoadAccessStatus>} */
export async function getEdenLoadAccessStatus() {
  return /** @type {EdenLoadAccessStatus} */ (
    await invoke('get_eden_load_access_status')
  );
}

/** Open the Android folder picker for the cheat install folder. */
export async function selectCheatInstallFolder() {
  await invoke('select_cheat_install_folder');
}

/** @param {string} destinationId @returns {Promise<string>} */
export async function testEdenLoadDirectory(destinationId) {
  return /** @type {string} */ (await invoke('test_eden_load_directory', { destinationId }));
}

/** @returns {Promise<PackageDiscoveryStatus>} */
export async function getPackageDiscoveryStatus() {
  return /** @type {PackageDiscoveryStatus} */ (
    await invoke('get_package_discovery_status')
  );
}

/** @returns {Promise<GameLibraryStatus>} */
export async function getGameLibraryStatus() {
  return /** @type {GameLibraryStatus} */ (await invoke('get_game_library_status'));
}

export async function selectProdKeysDocument() {
  await invoke('select_prod_keys_document');
}

export async function selectGamePackageDocument() {
  await invoke('select_game_package_document');
}

export async function selectGameLibraryDirectory() {
  await invoke('select_game_library_directory');
}

/** @param {string} currentPath @returns {Promise<string | null>} */
export async function pickEdenLoadDirectory(currentPath = '') {
  return /** @type {string | null} */ (await openDialog({
    directory: true,
    multiple: false,
    title: 'Select Eden load directory',
    defaultPath: currentPath || undefined,
  }));
}

/** @param {string} currentPath @returns {Promise<string | null>} */
export async function pickPackageLibraryDirectory(currentPath = '') {
  return /** @type {string | null} */ (await openDialog({
    directory: true,
    multiple: false,
    title: 'Select game-package library',
    defaultPath: currentPath || undefined,
  }));
}

/** @param {string} currentPath @returns {Promise<string | null>} */
export async function pickProdKeysFile(currentPath = '') {
  return /** @type {string | null} */ (await openDialog({
    directory: false,
    multiple: false,
    title: 'Select prod.keys',
    filters: [{ name: 'prod.keys', extensions: ['keys'] }],
    defaultPath: currentPath || undefined,
  }));
}

/** @returns {Promise<string | null>} */
export async function pickGamePackageFile() {
  return /** @type {string | null} */ (await openDialog({
    directory: false,
    multiple: false,
    title: 'Select a game package',
    filters: [{ name: 'Game package (NSP, XCI, NSZ, XCZ)', extensions: ['nsp', 'xci', 'nsz', 'xcz'] }],
  }));
}

/**
 * @param {Platform} platform
 * @param {AppSettings} settings
 * @param {string} expectedBaseTitleId
 * @param {string} [packagePath]
 * @returns {Promise<PackageMetadata>}
 */
export async function inspectPackageForTitle(
  platform,
  settings,
  expectedBaseTitleId,
  packagePath = '',
) {
  switch (platform) {
    case 'android':
      return /** @type {PackageMetadata} */ (
        await invoke('discover_package_metadata_for_title', { expectedBaseTitleId })
      );
    case 'desktop':
      return /** @type {PackageMetadata} */ (
        await invoke('discover_package_metadata_for_title_pc', {
          prodKeysPath: settings.prodKeysPath,
          packagePath,
          expectedBaseTitleId,
        })
      );
    default:
      throw new Error(`Unsupported platform: ${String(platform)}`);
  }
}

/** @param {Platform} platform @returns {Promise<boolean>} */
export async function revealAppLog(platform) {
  if (platform === 'android') return false;
  if (platform !== 'desktop') {
    throw new Error(`Unsupported platform: ${String(platform)}`);
  }
  const path = /** @type {string} */ (await invoke('get_app_log_path'));
  if (!path) return false;
  await revealItemInDir(path);
  return true;
}

/** @param {string} titleId @param {string} [baseTitleId] @returns {Promise<GameInfo>} */
export async function searchCheats(titleId, baseTitleId) {
  return /** @type {GameInfo} */ (await invoke('search_cheats', { titleId, baseTitleId }));
}

/**
 * @param {Platform} platform
 * @param {AppSettings} settings
 * @param {string} titleId
 * @param {string} destinationId
 * @param {string} [baseTitleId]
 * @returns {Promise<InstalledCheat[]>}
 */
export async function listInstalledCheats(platform, settings, titleId, destinationId, baseTitleId) {
  const command = platformCommand(
    platform,
    'list_installed_cheats_android_native',
    'list_installed_cheats_pc',
  );
  const args = platform === 'android'
    ? { titleId, destinationId, baseTitleId }
    : { loadDir: settings.pcLoadDir, titleId, baseTitleId };
  return /** @type {InstalledCheat[]} */ (await invoke(command, args));
}

/**
 * @param {Platform} platform
 * @param {AppSettings} settings
 * @param {{ titleId: string, cheatName: string, buildId: string, content: string }} cheat
 * @param {string} destinationId
 * @param {boolean} replace
 */
export async function installCheat(platform, settings, cheat, destinationId, replace) {
  const command = platformCommand(
    platform,
    'install_cheat_android_native',
    'install_cheat_pc',
  );
  const args = platform === 'android'
    ? { ...cheat, destinationId, replace }
    : { loadDir: settings.pcLoadDir, ...cheat };
  await invoke(command, args);
}

/**
 * @param {Platform} platform
 * @param {AppSettings} settings
 * @param {{ titleId: string, cheatName: string, buildId: string }} cheat
 * @param {string} destinationId
 */
export async function deleteInstalledCheat(platform, settings, cheat, destinationId) {
  const command = platformCommand(
    platform,
    'delete_cheat_android_native',
    'delete_cheat_pc',
  );
  const args = platform === 'android'
    ? { ...cheat, destinationId }
    : { loadDir: settings.pcLoadDir, ...cheat };
  await invoke(command, args);
}

/** @param {string} titleId @param {string} apiToken @returns {Promise<number>} */
export async function fetchCheatsOnline(titleId, apiToken) {
  return /** @type {number} */ (
    await invoke('fetch_cheats_online', { titleId, apiToken })
  );
}

/** @param {string} titleId @returns {Promise<number>} */
export async function clearFetchedCheats(titleId) {
  return /** @type {number} */ (await invoke('clear_api_cheats', { titleId }));
}

/**
 * @param {string} titleId
 * @param {string} buildId
 * @param {string} content
 * @returns {Promise<import('./types.js').CheatEntry>}
 */
export async function saveCustomCheat(titleId, buildId, content) {
  return /** @type {import('./types.js').CheatEntry} */ (
    await invoke('save_custom_cheat', { titleId, buildId, content })
  );
}

/** @param {number} cheatId */
export async function deleteCustomCheat(cheatId) {
  await invoke('delete_custom_cheat', { cheatId });
}

/** @param {string} content @returns {Promise<import('./types.js').CheatPreview>} */
export function previewCheatImport(content) {
  return invoke('preview_cheat_import', { content });
}

/** @param {string} titleId @param {import('./types.js').CheatImport} draft
 * @returns {Promise<{added:number, skipped:number}>} */
export function importCheats(titleId, draft) {
  return invoke('import_cheats', { titleId, ...draft });
}
