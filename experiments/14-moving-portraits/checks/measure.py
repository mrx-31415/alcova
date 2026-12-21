"""Measures the loops of the test portraits: what findings section 16 reports, and what tests/ compares with golden.json.

usage: plugin/venv/bin/python -I checks/measure.py [--frames DIR] [--json OUT] PORTRAIT...

Per portrait:
- hair: frames aligned on the face, then the mean grey-level difference left over the hair. The check itself leaves
  some (resampling, landmark jitter), more the more the face moves, so each loop is compared with a rigid motion of the
  same size: without the sway a rigid zoom of the picture, with it the whole picture swayed as one piece. Close to its
  baseline means the hair moves with the face. One warp over the whole picture (how the trial started, where outer hair
  moved partly with the background) shows that the check can fail.
- stretch: the worst local stretch of the person's warp beyond the frame's own zoom, and the smallest area ratio
  (Jacobian determinant): torn strands would show as a large stretch, a fold as a ratio at or below 0.
- time and memory per portrait with the models loaded once, and the clip's size.
"""
import argparse
import json
import os
import resource
import sys
import tempfile
import time

import cv2
import numpy as np

sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), 'plugin'))
from moving import engine  # noqa: E402

FACE_POINTS = [10, 152, 234, 454, 1, 61, 291, 199, 168, 6]   # away from the eyes, which blink


def hair_mismatch(models, frames):
    """Mean difference over the hair after aligning each frame to the first on the face."""
    conf = models.segment(frames[0])
    hair = conf[1] > 0.3          # lower than 0.5: headwear and painted hair are often scored in between
    if hair.sum() < 50:
        return None
    first = models.faces(frames[0])
    if not first:
        return None
    ref = first[0].pts[FACE_POINTS]
    g0 = cv2.cvtColor(frames[0], cv2.COLOR_RGB2GRAY).astype(np.float32)
    h, w = g0.shape
    out = []
    for f in frames[1::2]:
        faces = models.faces(f)
        if not faces:
            continue
        M, _ = cv2.estimateAffinePartial2D(faces[0].pts[FACE_POINTS], ref)
        g = cv2.cvtColor(cv2.warpAffine(f, M, (w, h), borderMode=cv2.BORDER_REFLECT), cv2.COLOR_RGB2GRAY).astype(np.float32)
        out.append(float(np.abs(g - g0)[hair].mean()))
    return round(float(np.mean(out)), 2)


def rigid_zoom(look, settings, var):
    """The same picture zoomed as a whole with the same breathing: hair can only move with the face."""
    h, w = look.depth.shape
    n = round(var.secs * settings.fps)
    amp, zoom = settings.amp * settings.strength, settings.zoom * settings.strength
    out = []
    for i in range(n):
        a = 2 * np.pi * i / n
        z = 1 + zoom + amp * 2 + zoom * 0.5 * (1 - np.cos(a + var.nod_phase))
        M = np.float32([[z, 0, (1 - z) * w / 2], [0, z, (1 - z) * h / 2]])
        out.append(cv2.warpAffine(look.rgb, M, (w, h), borderMode=cv2.BORDER_REFLECT))
    return out


def rigid_sway(look):
    """The whole picture as one layer under the head's motion: everything moves exactly with the face."""
    return engine.Look(look.rgb, look.depth, pts=look.pts, head=np.ones_like(look.head), alpha=np.ones_like(look.alpha),
                       background=look.background, bg_depth=look.bg_depth, moves=['camera', 'layers', 'head'])


def worst_stretch(look, settings, var):
    """Largest deviation of the person's map from a uniform zoom inside the person over the loop, and the smallest
    local area ratio."""
    n = round(var.secs * settings.fps)
    person = look.alpha > 0.5 if look.alpha is not None else np.ones(look.depth.shape, bool)
    edge = np.zeros_like(person)
    edge[6:-6, 6:-6] = True
    worst, least = 0.0, 9.0
    inside = person & edge
    for x, y, _, _ in engine.frame_maps(look, settings, var, n):
        j = [cv2.Sobel(m, cv2.CV_32F, dx, dy, ksize=3) / 8 for m in (x, y) for dx, dy in ((1, 0), (0, 1))]
        # minus the frame's own zoom, which is the same everywhere
        d = np.sqrt(sum((jj - np.median(jj[inside])) ** 2 for jj in j))
        worst = max(worst, float(d[inside].max()))
        det = (j[0] * j[3] - j[1] * j[2]) / np.median((j[0] * j[3] - j[1] * j[2])[inside])
        least = min(least, float(det[inside].min()))
    return round(worst, 3), round(least, 3)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('portraits', nargs='+')
    ap.add_argument('--frames', help='write a strip of frames per portrait here')
    ap.add_argument('--json')
    a = ap.parse_args()
    t = time.time()
    models = engine.Models()
    load = time.time() - t
    rss_models = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss / 1024
    results = {'cpu': cpu(), 'model_load_s': round(load, 2), 'rss_after_load_mb': round(rss_models), 'portraits': {}}
    plain = engine.Settings(blink=False)
    for p in a.portraits:
        name = os.path.splitext(os.path.basename(p))[0]
        t = time.time()
        look = engine.analyse(models, cv2.imread(p))
        t_analyse = time.time() - t
        var = engine.Variation(engine.seed_of(name))
        t = time.time()
        frames = engine.render(look, engine.Settings(), var)
        t_render = time.time() - t
        with tempfile.TemporaryDirectory() as d:
            t = time.time()
            engine.encode(frames, os.path.join(d, 'clip.mp4'), 24)
            t_encode = time.time() - t
            size = os.path.getsize(os.path.join(d, 'clip.mp4'))
        r = {'size': [int(look.rgb.shape[1]), int(look.rgb.shape[0])], 'moves': look.moves, 'why': look.why, 'frames': len(frames),
             'secs': round(var.secs, 2), 'analyse_s': round(t_analyse, 2), 'render_s': round(t_render, 2), 'encode_s': round(t_encode, 2),
             'total_s': round(t_analyse + t_render + t_encode, 2), 'clip_kb': round(size / 1024)}
        if 'layers' in look.moves:
            still = engine.Settings(blink=False, head=False)
            r['hair'] = {
                'no_sway': hair_mismatch(models, engine.render(look, still, var)),
                'rigid_zoom': hair_mismatch(models, rigid_zoom(look, still, var)),
                'loop': hair_mismatch(models, engine.render(look, plain, var)),
                'rigid_sway': hair_mismatch(models, engine.render(rigid_sway(look), plain, var)),
                'one_warp': hair_mismatch(models, engine.render(flat(look), plain, var))}
            r['stretch'], r['area_ratio'] = worst_stretch(look, plain, var)
        results['portraits'][name] = r
        print(name, json.dumps(r), flush=True)
        if a.frames:
            os.makedirs(a.frames, exist_ok=True)
            pick = [frames[int(i * len(frames) / 6)] for i in range(6)]
            strip = np.concatenate([cv2.resize(f, (round(f.shape[1] * 200 / f.shape[0]), 200), interpolation=cv2.INTER_AREA) for f in pick], 1)
            cv2.imwrite(os.path.join(a.frames, name + '.jpg'), cv2.cvtColor(strip, cv2.COLOR_RGB2BGR), [cv2.IMWRITE_JPEG_QUALITY, 82])
    results['peak_rss_mb'] = round(resource.getrusage(resource.RUSAGE_SELF).ru_maxrss / 1024)
    models.close()
    if a.json:
        with open(a.json, 'w') as f:
            json.dump(results, f, indent=1)
    print('peak memory', results['peak_rss_mb'], 'MB; models', results['rss_after_load_mb'], 'MB, loaded in', results['model_load_s'], 's')


def flat(look):
    """The same picture as one layer following its own depth: how the trial started, and what made hair a second plane."""
    import copy
    f = copy.copy(look)
    f.moves = [m for m in look.moves if m != 'layers']
    f.alpha = f.background = f.bg_depth = None
    return f


def cpu():
    try:
        with open('/proc/cpuinfo') as f:
            name = next(l.split(':', 1)[1].strip() for l in f if l.startswith('model name'))
    except (OSError, StopIteration):
        name = 'unknown'
    return f'{name}, {os.cpu_count()} threads, models on 4'


if __name__ == '__main__':
    main()
