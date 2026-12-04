<script lang="ts">
  import Icon from './ui/Icon.svelte';
  import { vote, type InstalledFile, type Rating, type Vote } from '../api/community';

  let { titleId, labelId, rating, installedFile, onrefresh }: {
    titleId:string, labelId:string, rating:Rating, installedFile:InstalledFile, onrefresh: (title: string, result?: Rating) => void
  } = $props();
  let sending = $state(false);
  let error = $state('');
  const directions = ['up', 'down'] as const;
  async function cast(direction: Vote) {
    if (sending) return;
    const title = titleId;
    sending = true;
    error = '';
    try {
      const choice = rating.choice === direction ? null : direction;
      onrefresh(title, await vote(title, rating.fingerprint, choice, rating.canVote ? undefined : installedFile));
    } catch (cause) {
      error = String(cause);
      onrefresh(title);
    } finally {
      sending = false;
    }
  }
</script>

<div class="votes" role="group" aria-labelledby={labelId} aria-busy={sending}>
  {#each directions as direction}
    {@const label = direction === 'up' ? 'Thumbs up' : 'Thumbs down'}
    <button type="button" class="md-button md-button--text" data-vote={direction} disabled={sending}
      aria-label={`${label}, ${rating[direction]} ${rating[direction] === 1 ? 'vote' : 'votes'}`}
      aria-pressed={rating.choice === direction} title={rating.choice === direction ? 'Remove your vote' : label}
      onclick={() => cast(direction)}>
      <Icon name={direction === 'up' ? 'thumb_up' : 'thumb_down'} size={18} />
      {rating[direction]}
    </button>
  {/each}
</div>
{#if error}<small role="alert">{error}</small>{/if}

<style>
  .votes { display:flex; align-items:center; justify-content:flex-end; gap:4px; }
  button[data-vote="up"] { --vote-rgb:var(--edc-vote-up-rgb); }
  button[data-vote="down"] { --vote-rgb:var(--edc-vote-down-rgb); }
  .votes button { min-width:48px; min-height:44px; padding-inline:10px; color:rgb(var(--vote-rgb)); }
  button[aria-pressed="true"] { background:rgb(var(--vote-rgb) / 0.14); box-shadow:inset 0 0 0 1px currentColor; }
  button:disabled { opacity:0.8; }
  small { font:var(--md-sys-typescale-body-small); color:var(--md-sys-color-on-surface-variant); }
  [role="alert"] { color:var(--md-sys-color-error); }
</style>
