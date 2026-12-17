"""Shows what the job queue is doing."""
import sys;sys.path.insert(0,'experiments');from t import call
o,_=call('/jobs'); print(' running:',[(j['owner'],j['kind'],j['id'],j['progress'],j['attempts']) for j in o['running']]); print(' queued:',[(q['owner'],q['kind'],q['count']) for q in o['queued']],'bulk',o['bulk_done'])
print(' recent:',[(j['owner'],j['kind'],j['id'],j['state'],(j['message'] or '')[:70]) for j in o['recent'] if j['kind']!='probe'][:6])
