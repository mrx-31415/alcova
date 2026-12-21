"""Tests of the moving-portraits plugin. Needs plugin/setup.sh to have run (models and venv) and ffmpeg.

run: plugin/venv/bin/python -I -m unittest discover -s tests -v      (from experiments/14-moving-portraits)

Only the public-domain paintings in portraits/ and pictures made from them here are used.
"""
import hashlib
import json
import os
import subprocess
import sys
import tempfile
import time
import unittest

import cv2
import numpy as np

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PLUGIN = os.path.join(ROOT, 'plugin')
sys.path[:0] = [PLUGIN, os.path.join(ROOT, 'checks')]
from moving import engine  # noqa: E402
import measure  # noqa: E402

GOLDEN = json.load(open(os.path.join(ROOT, 'tests', 'golden.json')))


def portrait(name):
    return cv2.imread(os.path.join(ROOT, 'portraits', name + '.jpg'))


def setUpModule():
    global MODELS
    MODELS = engine.Models()


def tearDownModule():
    MODELS.close()


class WhatMoves(unittest.TestCase):
    """The skip rules, on the paintings and on cases made from them."""

    def test_a_frontal_portrait_moves_fully(self):
        for name in ('mona-lisa', 'durer', 'pearl-earring'):
            look = engine.analyse(MODELS, portrait(name))
            self.assertEqual(look.moves, ['camera', 'layers', 'head', 'blink'], name)

    def test_a_profile_only_drifts(self):
        # MediaPipe finds no face in a true profile; a detected face turned too far ends the same way
        look = engine.analyse(MODELS, portrait('pollaiuolo'))
        self.assertEqual((look.moves, look.why), (['camera'], ['no face']))

        class Turned:
            """The models, with the face reported as turned too far."""
            def __getattr__(self, k):
                return getattr(MODELS, k)

            def faces(self, rgb):
                f = MODELS.faces(rgb)
                f[0].yaw = engine.MOST_TURN + 5
                return f
        look = engine.analyse(Turned(), portrait('mona-lisa'))
        self.assertEqual((look.moves, look.why), (['camera'], ['profile']))

    def test_two_faces_only_drift(self):
        a, b = portrait('mona-lisa'), portrait('durer')
        b = cv2.resize(b, (round(b.shape[1] * a.shape[0] / b.shape[0]), a.shape[0]))
        look = engine.analyse(MODELS, np.concatenate([a, b], 1))
        self.assertEqual((look.moves, look.why), (['camera'], ['several faces']))

    def test_a_small_face_only_drifts(self):
        a = portrait('mona-lisa')
        canvas = cv2.resize(cv2.GaussianBlur(a, (0, 0), 25), (a.shape[1] * 2, a.shape[0] * 2))
        small = cv2.resize(a, (a.shape[1] // 3, a.shape[0] // 3))
        canvas[40:40 + small.shape[0], 60:60 + small.shape[1]] = small
        look = engine.analyse(MODELS, canvas)
        self.assertEqual(look.moves, ['camera'])
        self.assertIn(look.why[0], ('small face', 'no face'))

    def test_no_face_only_drifts(self):
        r = np.random.default_rng(1)
        noise = cv2.GaussianBlur(r.integers(0, 255, (512, 384, 3), dtype=np.uint8), (0, 0), 6)
        look = engine.analyse(MODELS, noise)
        self.assertEqual((look.moves, look.why), (['camera'], ['no face']))

    def test_closed_eyes_do_not_blink(self):
        rgb = engine.sized(portrait('mona-lisa'))
        pts = MODELS.faces(rgb)[0].pts
        mx, my, shade = engine.blink_maps(rgb.shape[:2], pts, 1.0)
        shut = (cv2.remap(rgb, mx, my, cv2.INTER_LINEAR).astype(np.float32) * shade[..., None]).astype(np.uint8)
        look = engine.analyse(MODELS, cv2.cvtColor(shut, cv2.COLOR_RGB2BGR))
        self.assertIn('eyes closed', look.why)
        self.assertNotIn('blink', look.moves)
        self.assertIn('head', look.moves)

    def test_a_tiny_photo_gets_nothing(self):
        look = engine.analyse(MODELS, cv2.resize(portrait('mona-lisa'), (160, 240)))
        self.assertTrue(look.nothing)
        self.assertEqual(look.why, ['too small'])


class TheLoop(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.look = engine.analyse(MODELS, portrait('mona-lisa'))

    def test_it_loops_without_a_seam(self):
        var = engine.Variation(engine.seed_of('mona-lisa'))
        f = [x.astype(np.float32) for x in engine.render(self.look, engine.Settings(blink=False), var)]
        steps = [np.abs(f[i + 1] - f[i]).mean() for i in range(len(f) - 1)]
        wrap = np.abs(f[0] - f[-1]).mean()
        self.assertLess(wrap, 1.5 * np.median(steps))

    def test_each_portrait_moves_its_own_way_and_always_the_same(self):
        a, b = engine.Variation(engine.seed_of('one')), engine.Variation(engine.seed_of('two'))
        self.assertNotEqual((a.secs, a.cam_phase, a.blink_at), (b.secs, b.cam_phase, b.blink_at))
        for v in (a, b):
            self.assertTrue(3.5 <= v.secs <= 5.0)
        digest = lambda: hashlib.sha256(b''.join(x.tobytes() for x in engine.render(self.look, engine.Settings(), a))).hexdigest()
        self.assertEqual(digest(), digest())

    def test_strength_scales_the_motion_and_zero_is_still(self):
        var = engine.Variation(7)
        still = engine.render(self.look, engine.Settings(strength=0, blink=False), var)
        self.assertTrue(all(np.array_equal(still[0], f) for f in still))
        move = lambda s: np.mean([np.abs(x.astype(np.float32) - y).mean() for x, y in zip(*[engine.render(self.look, engine.Settings(strength=s, blink=False), var)[k::4] for k in (0, 1)])])
        self.assertLess(move(0.5), move(1.0))

    def test_settings_are_read_safely(self):
        s = engine.Settings.of({'strength': 9, 'head': False, 'colour': 'red'})
        self.assertEqual((s.strength, s.head, s.blink, s.smile), (2.0, False, True, False))

    def test_the_store_keeps_what_it_needs(self):
        with tempfile.TemporaryDirectory() as d:
            engine.save(self.look, os.path.join(d, 'x.npz'))
            again = engine.load(os.path.join(d, 'x.npz'))
        self.assertEqual((again.moves, again.why), (self.look.moves, self.look.why))
        var = engine.Variation(3)
        a, b = engine.render(self.look, engine.Settings(), var), engine.render(again, engine.Settings(), var)
        d = np.concatenate([np.abs(x.astype(int) - y).ravel() for x, y in zip(a, b)])
        self.assertLess(d.mean(), 0.2)           # 8-bit mattes: a step or two along soft edges, nothing more
        self.assertLess(np.percentile(d, 99.9), 12)

    def test_the_clip_meets_alcovas_rules(self):
        """docs/v1/plugin-media.md: H.264 in MP4, 4:2:0, no sound, even sides 256 to 512 in the photo's shape, 2 to 6 s,
        10 to 30 fps, at most 400 KB; the experiment's target is under 200 KB."""
        var = engine.Variation(engine.seed_of('mona-lisa'))
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, 'clip.mp4')
            engine.encode(engine.render(self.look, engine.Settings(), var), path, 24)
            size = os.path.getsize(path)
            probe = json.loads(subprocess.run(['ffprobe', '-v', 'error', '-show_streams', '-show_format', '-of', 'json', path],
                                              capture_output=True, check=True).stdout)
        (v,) = probe['streams']
        w, h = v['width'], v['height']
        self.assertEqual((v['codec_name'], v['pix_fmt']), ('h264', 'yuv420p'))
        self.assertTrue(256 <= max(w, h) <= 512 and w % 2 == 0 and h % 2 == 0)
        photo = portrait('mona-lisa').shape
        self.assertLess(abs(w / h - photo[1] / photo[0]) / (photo[1] / photo[0]), 0.02)
        self.assertTrue(2 <= float(probe['format']['duration']) <= 6)
        self.assertEqual(v['r_frame_rate'], '24/1')
        self.assertLess(size, 200_000)


class Checks(unittest.TestCase):
    """The two checks of the issue, against golden values on the paintings."""

    def test_hair_moves_with_the_face(self):
        for name, want in GOLDEN['hair'].items():
            look = engine.analyse(MODELS, portrait(name))
            var = engine.Variation(engine.seed_of(name))
            plain = engine.Settings(blink=False)
            loop = measure.hair_mismatch(MODELS, engine.render(look, plain, var))
            rigid = measure.hair_mismatch(MODELS, engine.render(measure.rigid_sway(look), plain, var))
            self.assertLessEqual(loop - rigid, want['excess'] + 0.3, name)
            if 'one_warp' in want:
                # the check sees the old problem: one warp over everything leaves far more
                one = measure.hair_mismatch(MODELS, engine.render(measure.flat(look), plain, var))
                self.assertGreater(one - loop, want['one_warp'] - 0.3, name)

    def test_the_warp_neither_tears_nor_folds(self):
        for name, want in GOLDEN['stretch'].items():
            look = engine.analyse(MODELS, portrait(name))
            worst, least = measure.worst_stretch(look, engine.Settings(blink=False), engine.Variation(engine.seed_of(name)))
            self.assertLessEqual(worst, want + 0.02, name)
            self.assertGreater(least, 0.5, name)


class Protocol(unittest.TestCase):
    """The launcher, spoken to as Alcova does: empty environment, JSON lines."""

    def talk(self, jobs, cancel_first=False):
        with tempfile.TemporaryDirectory() as d:
            store, work = os.path.join(d, 'store'), os.path.join(d, 'work')
            os.makedirs(work)
            p = subprocess.Popen([os.path.join(PLUGIN, 'portraits')], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                 stderr=subprocess.DEVNULL, env={}, cwd=work, text=True)
            answers = [json.loads(p.stdout.readline())]
            for i, (photo, settings) in enumerate(jobs):
                out = os.path.join(d, f'out{i}')
                os.makedirs(out)
                start = {'type': 'start', 'job': f'j{i}', 'settings': settings,
                         'input': {'kind': 'portrait-clip', 'photo': photo, 'photo_hash': f'h{i % 2}', 'out': out, 'store': store}}
                p.stdin.write(json.dumps(start) + '\n')
                if cancel_first and i == 0:
                    p.stdin.write(json.dumps({'type': 'cancel', 'job': 'j0'}) + '\n')
                p.stdin.flush()
                t, shown = time.time(), []
                while True:
                    m = json.loads(p.stdout.readline())
                    if m['type'] != 'progress':
                        break
                    if 'note' in m:
                        # the picture it names is whole and readable when the line arrives
                        pic = m.get('picture') and cv2.imread(os.path.join(out, m['picture']))
                        shown.append((m['note'], None if pic is None or pic is False else pic.shape[1]))
                m['shown'] = shown
                m['seconds'] = time.time() - t
                m['clip'] = os.path.getsize(os.path.join(out, 'clip.mp4')) if os.path.exists(os.path.join(out, 'clip.mp4')) else 0
                answers.append(m)
            p.stdin.close()
            p.wait(timeout=30)
            p.stdout.close()
            answers.append(sorted(os.listdir(store)))
        return answers

    def test_a_job_gives_a_clip_and_the_second_comes_from_the_store(self):
        photo = os.path.join(ROOT, 'portraits', 'durer.jpg')
        ready, first, other, again, store = self.talk([(photo, {}), (os.path.join(ROOT, 'portraits', 'pollaiuolo.jpg'), {}), (photo, {'strength': 0.5})])
        self.assertEqual(ready, {'type': 'ready', 'protocol': 1})
        self.assertEqual((first['type'], first['media']), ('result', {'file': 'clip.mp4'}))
        self.assertGreater(first['clip'], 10_000)
        self.assertEqual([n for n, _ in first['shown']], ['Loading the models', 'Found the depth', 'Found the face', 'Cut out the person', 'Painted out the background', 'Encoding the loop'])
        self.assertTrue(all(w == 320 for n, w in first['shown'] if n not in ('Loading the models', 'Found the face')), first['shown'])
        self.assertIn('Only the camera moves: no face', [n for n, _ in other['shown']])
        self.assertEqual([n for n, _ in again['shown']], ['Encoding the loop'])
        self.assertEqual(other['media'], {'file': 'clip.mp4'})
        self.assertLess(again['seconds'], first['seconds'])
        self.assertEqual(store, ['h0.npz', 'h1.npz'])

    def test_a_cancel_and_a_bad_photo(self):
        ready, cancelled, bad, store = self.talk([(os.path.join(ROOT, 'portraits', 'durer.jpg'), {}), (os.path.join(ROOT, 'tests', 'golden.json'), {})], cancel_first=True)
        self.assertEqual(cancelled['type'], 'cancelled')
        self.assertEqual(bad['type'], 'error')
        self.assertIn("couldn't be read", bad['message'])
        self.assertEqual(store, [])


if __name__ == '__main__':
    unittest.main()
