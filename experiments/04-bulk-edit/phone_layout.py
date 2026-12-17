"""How much of a phone screen the filters take."""
import os
import sys
from playwright.sync_api import sync_playwright
E=__import__('glob').glob(os.path.expanduser('~/.cache/ms-playwright/chromium-*/chrome-linux*/chrome'))[-1]
with sync_playwright() as p:
    b=p.chromium.launch(executable_path=E)
    for w,h in ((412,915),(1600,900)):
        c=b.new_context(viewport={'width':w,'height':h}); c.add_cookies([{'name':'alcova','value':open('data/token').read().strip(),'url':'http://127.0.0.1:8593'}]); g=c.new_page(); g.goto('http://127.0.0.1:8593'); g.wait_for_selector('.card')
        print(w,'filters',g.evaluate("document.querySelector('nav').offsetHeight"),'px high of',h,'| fits',g.evaluate('document.documentElement.scrollWidth<=innerWidth'))
