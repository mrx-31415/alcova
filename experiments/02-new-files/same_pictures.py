"""Runs same_pictures.c on every sample."""
import os
import json,subprocess
S=os.environ.get('WORK','data/work')
for f in json.load(open(S+'/sample.json')): print(f"{f['kind']:10}",subprocess.run([S+'/cmp',os.environ['MEDIA']+f['rel'],str(round(f['duration'],2))],capture_output=True,text=True).stdout.strip(),flush=True)
