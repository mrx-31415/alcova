"""Runs scaler_flags.c on every sample."""
import os
import json,subprocess
S=os.environ.get('WORK','data/work')
for f in json.load(open(S+'/sample.json')): print(f"{f['kind']:10}",subprocess.run([S+'/sws',os.environ['MEDIA']+f['rel'],str(round(f['duration'],2))],capture_output=True,text=True).stdout.strip(),flush=True)
