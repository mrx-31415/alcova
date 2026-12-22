import { mount } from 'svelte'
import App from './App.svelte'
import { followArrows, television } from './lib/arrows'
import './app.css'
import './more.css'
import './themes.css'
import './touches.css'
if (television()) { document.documentElement.classList.add('tv'); followArrows() }
export default mount(App, { target: document.getElementById('app')! })
