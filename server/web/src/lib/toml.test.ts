import { describe, expect, it } from 'vitest'
import { highlight } from './toml'

describe('highlight', () => {
  it('colours each part of a line', () => {
    expect(highlight('# all of it\n[settings]\ncheck = "often" # how often\npaused = false\nn = 12.5\n')).toBe(
      '<span class="t-com"># all of it</span>\n<span class="t-sec">[settings]</span>\n<span class="t-key">check</span> = <span class="t-str">"often"</span> <span class="t-com"># how often</span>\n' +
      '<span class="t-key">paused</span> = <span class="t-bool">false</span>\n<span class="t-key">n</span> = <span class="t-num">12.5</span>\n')
  })
  it('keeps text as text, and what it doesn\'t know plain', () => {
    expect(highlight('  a.b = [\'x # y\', "<b>"]')).toBe('  <span class="t-key">a.b</span> = [<span class="t-str">\'x # y\'</span>, <span class="t-str">"&lt;b&gt;"</span>]')
    expect(highlight('what is this & more')).toBe('what is this &amp; more')
    expect(highlight('42')).toBe('<span class="t-num">42</span>')
    expect(highlight('[[many]] # one')).toBe('<span class="t-sec">[[many]]</span> <span class="t-com"># one</span>')
    expect(highlight('k = "open')).toBe('<span class="t-key">k</span> = <span class="t-str">"open</span>')
  })
})
