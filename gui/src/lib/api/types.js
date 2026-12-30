/** @typedef {'desktop' | 'android'} Platform */
/** @typedef {'permissionRequired' | 'installerOpened'} AndroidInstallResult */

/**
 * @typedef {{event: 'checking' | 'verifying' | 'installing' | 'restarting'}
 *   | {event: 'downloading', downloaded: number, total: number}} UpdateProgress
 */

/**
 * @typedef {Object} UpdateInstallation
 * @property {AvailableUpdate} update
 * @property {UpdateProgress} progress
 * @property {boolean} busy
 * @property {string} error
 * @property {AndroidInstallResult | null} handoff
 */

/**
 * @typedef {Object} UpdateDownload
 * @property {string} name
 * @property {string} url
 * @property {number} size
 */

/**
 * @typedef {Object} AvailableUpdate
 * @property {boolean} [returnToStable]
 * @property {string} version
 * @property {string} notes
 * @property {string} releaseUrl
 * @property {UpdateDownload} download
 */

/**
 * @typedef {Object} AppUpdateCheck
 * @property {string} currentVersion
 * @property {AvailableUpdate | null} available
 */

/**
 * @typedef {Object} AppSettings
 * @property {string} apiToken
 * @property {string} pcLoadDir
 * @property {string} prodKeysPath
 * @property {string} packageLibraryPath
 * @property {boolean} onboardingDone
 * @property {boolean} autoCheckUpdates
 * @property {boolean} includeBetaUpdates
 */

/**
 * @typedef {Object} EdenLoadAccessStatus
 * @property {boolean} selected
 * @property {boolean} validLocation
 * @property {boolean} readPermission
 * @property {boolean} writePermission
 * @property {boolean} readable
 * @property {boolean} writable
 * @property {boolean} ready
 * @property {string} message
 * @property {InstallMode | ''} [installMode] Absent in older status responses.
 * @property {string} [folderLabel] Display name or path of the active load directory.
 * @property {string} [destinationId] Stable identity of that directory across tree grants.
 * @property {string} [selectionError] Why the last pick failed; the other fields describe the active folder.
 * @property {boolean} [selectionPending] Android is choosing or saving a folder.
 */

/**
 * `direct`: an emulator's own load, where the emulator creates each title-ID folder.
 * `custom`: a load folder on shared storage that another app imports from.
 * @typedef {'direct' | 'custom'} InstallMode
 */

/** @typedef {'cheatInstallFolder' | 'prodKeys' | 'packageLibrary' | 'singlePackage'} AndroidPickerKind */
/** @typedef {{id: number, kind: AndroidPickerKind}} PendingPicker */

/**
 * @typedef {Object} PackageDiscoveryStatus
 * @property {boolean} prodKeysSelected
 * @property {string} prodKeysName
 * @property {boolean} prodKeysReadable
 * @property {boolean} prodKeysSeekable
 * @property {boolean} packageSelected
 * @property {string} packageName
 * @property {boolean} packageReadable
 * @property {boolean} packageSeekable
 * @property {boolean} ready
 * @property {string} message
 */

/**
 * @typedef {Object} GameLibraryStatus
 * @property {boolean} selected
 * @property {string} name
 * @property {boolean} readPermission
 * @property {boolean} readable
 * @property {boolean} ready
 * @property {string} message
 */

/**
 * @typedef {Object} BootstrapResult
 * @property {Platform} platform
 * @property {AppSettings} settings
 * @property {EdenLoadAccessStatus | null} edenAccess
 * @property {string} edenAccessError
 */

/**
 * @typedef {Object} TitleEntry
 * @property {string} titleId
 * @property {string} baseTitleId
 * @property {string} name
 * @property {string} image
 * @property {'base' | 'update' | 'dlc'} category
 * @property {boolean} installed
 */

/**
 * @typedef {Object} GameGroup
 * @property {string} baseTitleId
 * @property {string} baseName
 * @property {string} baseImage
 * @property {boolean} baseInstalled
 * @property {TitleEntry | null} baseGame
 * @property {TitleEntry[]} updates
 * @property {TitleEntry[]} dlcs
 */

/**
 * @typedef {Object} GameVersionPackage
 * @property {string} contentKind
 * @property {string} titleId
 * @property {string} baseTitleId
 * @property {number} version
 * @property {string} buildId
 * @property {string} moduleId
 * @property {string} packageFormat
 * @property {string} filename
 * @property {string} relativePath
 * @property {number} size
 */

/**
 * @typedef {Object} GameVersionGroup
 * @property {string} baseTitleId
 * @property {GameVersionPackage[]} versions
 */

/**
 * @typedef {Object} GameLibraryScanError
 * @property {string} filename
 * @property {string} relativePath
 * @property {string} message
 */

/**
 * @typedef {Object} EdenPackageCorrelationEntry
 * @property {string} observedTitleId
 * @property {string | null} resolvedBaseTitleId
 * @property {GameVersionPackage[]} packageCandidates
 */

/**
 * @typedef {Object} EdenPackageCorrelationIssue
 * @property {string} observedTitleId
 * @property {string} message
 */

/**
 * @typedef {Object} EdenPackageCorrelationResult
 * @property {number} scannedPackages
 * @property {number} matchedPackages
 * @property {number} skippedPackages
 * @property {EdenPackageCorrelationEntry[]} edenEntries
 * @property {GameVersionGroup[]} unmatchedPackageGroups
 * @property {GameLibraryScanError[]} packageScanErrors
 * @property {EdenPackageCorrelationIssue[]} correlationIssues
 */

/**
 * @typedef {{ state: 'notConfigured', message: string }
 *   | { state: 'ready', correlation: EdenPackageCorrelationResult }
 *   | { state: 'error', message: string }} ManagedPackageLibrary
 */

/**
 * @typedef {Object} ManagedLibrarySnapshot
 * @property {GameGroup[]} games
 * @property {ManagedPackageLibrary} packageLibrary
 */

/**
 * @typedef {Object} PackageMetadata
 * @property {string} packageFormat
 * @property {string} contentKind
 * @property {string} titleId
 * @property {string} baseTitleId
 * @property {string} programTitleId
 * @property {number} version
 * @property {string} buildId
 * @property {string} moduleId
 * @property {boolean} hasBktr
 * @property {boolean} matchedProgramContentId
 */

/**
 * @typedef {Object} InstalledCheat
 * @property {string} cheatName
 * @property {string} buildId
 * @property {{name:string, fingerprint:string}[]} [sections]
 */

/**
 * @typedef {Object} CheatEntry
 * @property {number} id
 * @property {string} buildId
 * @property {string} content
 * @property {string} credits
 * @property {string} description
 * @property {boolean} custom
 * @property {string} [packName]
 * @property {{name:string, content:string, fingerprint:string|null}[]} [sections]
 */

/**
 * @typedef {Object} GameInfo
 * @property {string} slug
 * @property {string} name
 * @property {string} image
 * @property {string} titleId
 * @property {CheatEntry[]} cheats
 */

/** @typedef {{masterCode:string|null, sections:{name:string, content:string}[]}} CheatPreview */
/** @typedef {{content:string, buildId:string, selected:number[], packName:string|null}} CheatImport */

export {};
