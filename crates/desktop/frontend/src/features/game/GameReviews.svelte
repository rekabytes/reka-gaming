<script>
  // The review list keeps its own open/closed state, so returning from another
  // screen resets it the way a fresh load would.
  let { reviews } = $props();

  let showAll = $state(false);
  let shown = $derived(showAll ? reviews : reviews.slice(0, 3));
  let withComments = $derived(reviews.filter((r) => r.comments?.trim()).length);
</script>

{#if reviews.length}
  <section class="panel">
    <h2>Reviews <span class="count">{reviews.length}</span></h2>
    {#if withComments === 0}
      <p class="note">Ratings only. Nobody left a written review yet.</p>
    {/if}
    <ul class="reviews">
      {#each shown as r (r.username + r.createdAt)}
        <li>
          <div class="rhead">
            <span class="rname">{r.username}</span>
            <span class="rscore">{r.rating}/5</span>
          </div>
          {#if r.comments?.trim()}<p class="rbody">{r.comments}</p>{/if}
        </li>
      {/each}
    </ul>
    {#if reviews.length > 3}
      <button class="more" type="button" onclick={() => (showAll = !showAll)}>
        {showAll ? "Show fewer" : `Show all ${reviews.length}`}
      </button>
    {/if}
  </section>
{/if}

<style>
  .panel {
    padding: 1.2rem 1.3rem;
    border: 1px solid var(--line);
    border-radius: var(--radius-card);
    background: var(--bg-raised);
  }

  .panel h2 {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    margin: 0 0 0.8rem;
    font-size: 0.9rem;
    font-weight: 600;
  }

  .count {
    padding: 0.05rem 0.4rem;
    border-radius: 999px;
    background: var(--bg-hover);
    color: var(--text-faint);
    font-size: 0.7rem;
    font-weight: 500;
  }

  .note {
    margin: 0 0 0.9rem;
    color: var(--text-dim);
    font-size: 0.82rem;
  }

  .reviews {
    margin: 0;
    padding: 0;
    list-style: none;
    border-top: 1px solid var(--line-soft);
  }

  .reviews li {
    padding: 0.6rem 0;
    border-bottom: 1px solid var(--line-soft);
  }

  .rhead {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    font-size: 0.82rem;
  }

  .rname {
    font-weight: 550;
  }

  .rscore {
    margin-left: auto;
    color: var(--warn);
    font-size: 0.76rem;
  }

  .rbody {
    margin: 0.3rem 0 0;
    color: var(--text-dim);
    font-size: 0.82rem;
    overflow-wrap: anywhere;
  }

  .more {
    margin-top: 0.7rem;
    padding: 0.3rem 0.6rem;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: transparent;
    color: var(--text-dim);
    font-size: 0.78rem;
  }

  .more:hover {
    border-color: var(--accent);
    color: var(--text);
  }
</style>
