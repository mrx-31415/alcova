import { mount } from 'svelte'
import App from './App.svelte'
import { followArrows, television } from './lib/arrows'
import { grain } from './lib/grain'
import { keepHolds } from './lib/holding'
import './app.css'
import './more.css'
import './layouts.css'
import './themes.css'
import './touches.css'
if (television()) { document.documentElement.classList.add('tv'); followArrows() }
grain()
keepHolds()
export default mount(App, { target: document.getElementById('app')! })
