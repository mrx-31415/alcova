<script lang="ts">
  import { api } from './lib/api'
  import { app } from './lib/state.svelte'
  import Logo from './Logo.svelte'
  /** Signing in, and setting up a new server. */
  const code = $derived(app.page === 'setup' ? app.path[1] : '')
  let name = $state(''), password = $state(''), open = $state(false), problem = $state(''), busy = $state(false)
  async function go(e: Event) {
    e.preventDefault(); busy = true; problem = ''
    try {
      if (code) { await api.post('/setup', { code, name, password: open ? null : password }); history.replaceState(null, '', '#/scenes'); app.read() }
      else await api.post('/sessions', { name, password })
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
      <h1>{code ? 'Welcome to Alcova' : 'Sign in'}</h1>
      {#if code}<p>Choose how you get in. You can change this later.</p>{/if}
      <label>Name<input type="text" bind:value={name} autocomplete="username" autocapitalize="off" required maxlength="60" /></label>
      {#if !open}<label>Password<input type="password" bind:value={password} autocomplete={code ? 'new-password' : 'current-password'} required minlength={code ? 8 : 1} /></label>{/if}
      {#if code}<label class="tick"><input type="checkbox" bind:checked={open} />Don't ask me to sign in</label>{#if open}<p>Everyone who can reach this server can then use it as you.</p>{/if}{/if}
      {#if problem}<p class="wrong" role="alert">{problem}</p>{/if}
      <button class="go" disabled={busy}>{code ? 'Start' : 'Sign in'}</button>
    </form>
  {/if}
</div>
