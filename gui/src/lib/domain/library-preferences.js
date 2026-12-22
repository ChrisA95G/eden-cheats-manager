import { writable } from 'svelte/store';

/** Store one value per title so different windows can update different games.
 * @param {string} prefix */
function titlePreferences(prefix) {
  const values = writable(/** @type {Map<string, string>} */ (new Map()), (set) => {
    if (typeof window === 'undefined') return;
    function read() {
      try {
        const saved = new Map();
        for (const key of Object.keys(localStorage)) {
          if (!key.startsWith(prefix)) continue;
          const value = localStorage.getItem(key);
          if (value) saved.set(key.slice(prefix.length), value);
        }
        set(saved);
      } catch { /* Keep in-memory preferences when storage is unavailable. */ }
    }
    read();
    /** @param {StorageEvent} event */
    function changed(event) {
      if (event.key === null || event.key.startsWith(prefix)) read();
    }
    window.addEventListener('storage', changed);
    return () => window.removeEventListener('storage', changed);
  });

  /** @param {string} id @param {string|null} value */
  function save(id, value) {
    try {
      if (value) localStorage.setItem(prefix + id, value);
      else localStorage.removeItem(prefix + id);
    } catch { /* The change still applies to this session. */ }
    values.update(current => {
      const next = new Map(current);
      if (value) next.set(id, value);
      else next.delete(id);
      return next;
    });
  }
  return { subscribe: values.subscribe, save };
}

export const favoriteGames = titlePreferences('ecm-favorite-game:');
export const installedVersions = titlePreferences('ecm-installed-version:');
