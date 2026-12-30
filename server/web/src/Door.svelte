<script lang="ts">
  import { api } from './lib/api'
  import { app } from './lib/state.svelte'
  import Logo from './Logo.svelte'
  /** Signing in. A new server is set up in Setup.svelte. */
  const code = $derived(app.page === 'setup' ? app.path[1] : '')
  let name = $state(''), password = $state(''), problem = $state(''), busy = $state(false)
  async function go(e: Event) {
    e.preventDefault(); busy = true; problem = ''
    try {
      await api.post('/sessions', { name, password })
      password = ''; await app.enter()
    } catch (e) { problem = (e as Error).message }
    busy = false
  }
</script>
<div class="door">
  <span class="logo"><Logo /></span>
  {#if app.trouble}<form onsubmit={e => { e.preventDefault(); app.enter() }}><h1>No connection</h1><p>{app.trouble}.</p><button class="go">Try again</button></form>
  {:else if app.status?.needs_setup && !code}<form onsubmit={e => { e.preventDefault(); app.enter() }}><h1>Almost there</h1><p>Open the link the server printed when it started. It lets you choose a name and password.</p><button class="go">Try again</button></form>
  {:else if code && !app.status?.needs_setup}<form onsubmit={e => { e.preventDefault(); location.hash = '#/scenes' }}><h1>Already set up</h1><p>This link has been used.</p><button class="go">Go to Alcova</button></form>
  {:else if app.status}
    <form onsubmit={go}>
      <h1>Sign in</h1>
      <label>Name<input type="text" bind:value={name} autocomplete="username" autocapitalize="off" required maxlength="60" /></label>
      <label>Password<input type="password" bind:value={password} autocomplete="current-password" required /></label>
      {#if problem}<p class="wrong" role="alert">{problem}</p>{/if}
      <button class="go" disabled={busy}>Sign in</button>
    </form>
  {/if}
</div>
