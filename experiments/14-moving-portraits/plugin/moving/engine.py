"""A short seamless loop from one portrait: camera parallax, a gentle head sway and a blink.

Everything slow happens once per photo, in `analyse`: depth, face landmarks, segmentation, and the background with
the person painted out. A frame is then two backward warps, one for the person and one for the background, and a
composite through the warped matte, so frames cost milliseconds and every pixel is sampled once per layer.
Every motion is periodic in the loop length, so the clip loops without a seam.
"""
import io
import json
import os
import zlib
from dataclasses import dataclass, field

import cv2
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
MODELS = os.path.join(os.path.dirname(HERE), 'models')

# MediaPipe face-mesh points used below
TOP, CHIN, LEFT_CHEEK, RIGHT_CHEEK = 10, 152, 234, 454
EYES = [
    dict(corners=(33, 133), upper=(246, 161, 160, 159, 158, 157, 173), lower=(7, 163, 144, 145, 153, 154, 155)),
    dict(corners=(263, 362), upper=(466, 388, 387, 386, 385, 384, 398), lower=(249, 390, 373, 374, 380, 381, 382)),
]

# What it skips. A face smaller than this share of the picture's height moves only with the camera: a sway or a
# blink that small reads as noise. Two faces of about the same size: the head mask would cut through the other one.
SMALLEST_FACE = 0.12
OTHER_FACE = 0.5
# Head turn in degrees, from MediaPipe's pose. Beyond it the far eye and cheek are hidden: the lids and the head
# mask would be guesses. A three-quarter view (about 30 degrees) still moves well. MediaPipe finds no face at all in
# a true profile, which ends the same way.
MOST_TURN = 40
# MediaPipe's blink scores above which the eyes count as closed already.
CLOSED = 0.6
SMALLEST_PHOTO = 256


class Models:
    """The four models, loaded once for the life of the worker."""

    def __init__(self, folder=MODELS, threads=4):
        import onnxruntime as ort
        import mediapipe as mp
        from mediapipe.tasks.python import BaseOptions
        from mediapipe.tasks.python.vision import FaceLandmarker, FaceLandmarkerOptions, ImageSegmenter, ImageSegmenterOptions
        self.mp = mp
        o = ort.SessionOptions()
        o.intra_op_num_threads = threads
        cpu = ['CPUExecutionProvider']
        self.depth_model = ort.InferenceSession(os.path.join(folder, 'depth_anything_v2_small.onnx'), o, providers=cpu)
        self.lama = ort.InferenceSession(os.path.join(folder, 'lama_fp32.onnx'), o, providers=cpu)
        self.landmarker = FaceLandmarker.create_from_options(FaceLandmarkerOptions(
            base_options=BaseOptions(model_asset_path=os.path.join(folder, 'face_landmarker.task')),
            num_faces=3, output_face_blendshapes=True, output_facial_transformation_matrixes=True))
        self.segmenter = ImageSegmenter.create_from_options(ImageSegmenterOptions(
            base_options=BaseOptions(model_asset_path=os.path.join(folder, 'selfie_multiclass_256x256.tflite')),
            output_confidence_masks=True))

    def close(self):
        """MediaPipe's tasks complain at interpreter exit unless closed first."""
        self.landmarker.close()
        self.segmenter.close()

    def depth(self, rgb, side=518):
        """Relative inverse depth in 0..1 (1 nearest), at the picture's size."""
        h, w = rgb.shape[:2]
        s = side / max(h, w)
        nh, nw = max(14, round(h * s / 14) * 14), max(14, round(w * s / 14) * 14)
        x = cv2.resize(rgb, (nw, nh), interpolation=cv2.INTER_AREA).astype(np.float32) / 255
        x = (x - [0.485, 0.456, 0.406]) / [0.229, 0.224, 0.225]
        d = self.depth_model.run(None, {'pixel_values': x.transpose(2, 0, 1)[None].astype(np.float32)})[0][0]
        d = cv2.resize(d, (w, h), interpolation=cv2.INTER_CUBIC)
        lo, hi = np.percentile(d, [2, 98])
        return np.clip((d - lo) / (hi - lo + 1e-6), 0, 1).astype(np.float32)

    def faces(self, rgb):
        """Every face found, largest first: its 478 points in pixels and its blink scores."""
        res = self.landmarker.detect(self.mp.Image(image_format=self.mp.ImageFormat.SRGB, data=np.ascontiguousarray(rgb)))
        h, w = rgb.shape[:2]
        out = []
        for i, lm in enumerate(res.face_landmarks):
            pts = np.array([(p.x * w, p.y * h) for p in lm], np.float32)
            shapes = {c.category_name: c.score for c in res.face_blendshapes[i]} if res.face_blendshapes else {}
            R = np.asarray(res.facial_transformation_matrixes[i])[:3, :3] if res.facial_transformation_matrixes else np.eye(3)
            yaw = float(np.degrees(np.arctan2(-R[2, 0], np.hypot(R[2, 1], R[2, 2]))))
            out.append(Face(pts, shapes.get('eyeBlinkLeft', 0.0), shapes.get('eyeBlinkRight', 0.0), yaw))
        return sorted(out, key=lambda f: -f.height)

    def segment(self, rgb):
        """Confidence per class: 0 background, 1 hair, 2 body skin, 3 face skin, 4 clothes, 5 other."""
        conf = self.segmenter.segment(self.mp.Image(image_format=self.mp.ImageFormat.SRGB, data=np.ascontiguousarray(rgb))).confidence_masks
        return [np.asarray(m.numpy_view()[..., 0] if m.numpy_view().ndim == 3 else m.numpy_view(), np.float32) for m in conf]

    def fill(self, rgb, hole):
        """Paint `hole` (1 = fill) out with LaMa, which takes exactly 512x512."""
        h, w = hole.shape
        s = 512 / max(h, w)
        nw, nh = min(512, round(w * s)), min(512, round(h * s))
        img = cv2.resize(rgb, (nw, nh), interpolation=cv2.INTER_AREA)
        m = cv2.resize(hole, (nw, nh), interpolation=cv2.INTER_NEAREST)
        pad = ((0, 512 - nh), (0, 512 - nw))
        img = np.pad(img, pad + ((0, 0),), mode='reflect')
        m = np.pad(m, pad, mode='constant')
        out = self.lama.run(None, {'image': (img.astype(np.float32) / 255).transpose(2, 0, 1)[None],
                                   'mask': (m > 0).astype(np.float32)[None, None]})[0][0].transpose(1, 2, 0)
        if out.max() <= 1.5:   # some exports answer in 0..1
            out = out * 255
        out = np.clip(out[:nh, :nw], 0, 255).astype(np.uint8)
        return cv2.resize(out, (w, h), interpolation=cv2.INTER_CUBIC)


@dataclass
class Face:
    pts: np.ndarray
    blink_left: float = 0.0
    blink_right: float = 0.0
    yaw: float = 0.0

    @property
    def height(self):
        return float(np.linalg.norm(self.pts[CHIN] - self.pts[TOP]))


@dataclass
class Look:
    """What one photo allows, and everything slow that was worked out from it."""
    rgb: np.ndarray
    depth: np.ndarray                    # smoothed, person flattened towards the face
    pts: np.ndarray | None = None        # the face's points, when it may move
    alpha: np.ndarray | None = None      # person matte, when there are layers
    background: np.ndarray | None = None
    bg_depth: np.ndarray | None = None
    head: np.ndarray | None = None       # soft mask of what sways
    moves: list = field(default_factory=list)   # 'camera', 'layers', 'head', 'blink'
    why: list = field(default_factory=list)     # why something was left out

    @property
    def nothing(self):
        return not self.moves


def sized(bgr):
    """The photo as RGB with its long side at most 512 and even sides; None if it is too small to look good."""
    h, w = bgr.shape[:2]
    if max(h, w) < SMALLEST_PHOTO:
        return None
    s = min(1.0, 512 / max(h, w))
    return cv2.cvtColor(cv2.resize(bgr, (max(2, round(w * s) // 2 * 2), max(2, round(h * s) // 2 * 2)),
                                   interpolation=cv2.INTER_AREA), cv2.COLOR_BGR2RGB)


def analyse(models, bgr, progress=lambda done, note=None, picture=None: None):
    """Decides what may move in this photo, and runs every model it needs once. `progress` also hears what each step
    found, as a note and an RGB picture, for Alcova to show beside the job."""
    rgb = sized(bgr)
    if rgb is None:
        return Look(np.zeros((2, 2, 3), np.uint8), np.zeros((2, 2), np.float32), why=['too small'])
    h, w = rgb.shape[:2]
    raw = models.depth(rgb)
    progress(0.3, 'Found the depth', cv2.cvtColor(cv2.applyColorMap((prepare_depth(raw) * 255).astype(np.uint8), cv2.COLORMAP_INFERNO), cv2.COLOR_BGR2RGB))
    faces = models.faces(rgb)
    look = Look(rgb, prepare_depth(raw), moves=['camera'])
    face = faces[0] if faces else None
    if face is None:
        look.why.append('no face')
    elif len(faces) > 1 and faces[1].height >= OTHER_FACE * face.height:
        look.why.append('several faces')
        face = None
    elif face.height < SMALLEST_FACE * h:
        look.why.append('small face')
        face = None
    elif abs(face.yaw) > MOST_TURN:
        look.why.append('profile')
        face = None
    if face is None:
        progress(0.8, f"Only the camera moves: {look.why[0]}", rgb)
        return look
    conf = models.segment(rgb)
    progress(0.45, 'Found the face')
    look.pts = face.pts
    look.depth = flatten_person(look.depth, conf, face.pts)
    alpha, hole = matte(rgb, conf)
    look.alpha = alpha
    progress(0.55, 'Cut out the person', (rgb * (0.25 + 0.75 * alpha[..., None])).astype(np.uint8))
    look.background = np.where(hole[..., None] > 0, models.fill(rgb, hole), rgb)
    look.bg_depth = fill_depth(prepare_depth(raw), hole)
    look.head = head_mask(face.pts, conf)
    look.moves += ['layers', 'head']
    if min(face.blink_left, face.blink_right) > CLOSED:
        look.why.append('eyes closed')
    else:
        look.moves.append('blink')
    progress(0.8, 'Painted out the background', look.background)
    return look


# The store keeps a photo's analysis, so changing a setting renders again in a second or two without any model.

def _u16(d):
    return np.round(np.clip(d, 0, 1) * 65535).astype(np.uint16)


def save(look, path):
    arrays = {'rgb': look.rgb, 'depth': _u16(look.depth)}
    if look.pts is not None:
        arrays.update(pts=look.pts, alpha=np.round(look.alpha * 255).astype(np.uint8), background=look.background,
                      bg_depth=_u16(look.bg_depth), head=np.round(look.head * 255).astype(np.uint8))
    buf = io.BytesIO()
    np.savez_compressed(buf, meta=np.frombuffer(json.dumps({'moves': look.moves, 'why': look.why}).encode(), np.uint8), **arrays)
    tmp = path + '.part'
    with open(tmp, 'wb') as f:
        f.write(buf.getvalue())
    os.replace(tmp, path)


def load(path):
    z = np.load(path)
    meta = json.loads(z['meta'].tobytes())
    look = Look(z['rgb'], z['depth'].astype(np.float32) / 65535, moves=meta['moves'], why=meta['why'])
    if 'pts' in z:
        look.pts, look.background = z['pts'], z['background']
        look.alpha, look.head = z['alpha'].astype(np.float32) / 255, z['head'].astype(np.float32) / 255
        look.bg_depth = z['bg_depth'].astype(np.float32) / 65535
    return look


# Depth and masks -------------------------------------------------------------------------------------------------

def prepare_depth(d):
    """Smooth the depth, and grow near things a little, so their edges move with them instead of smearing."""
    k = max(3, (min(d.shape) // 100) | 1)
    d = cv2.dilate(d, cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (k, k)))
    return cv2.GaussianBlur(d, (0, 0), k / 2)


def flatten_person(depth, conf, pts, keep=0.2):
    """Squeeze the depth inside the person towards the face's. Monocular depth puts hair behind the shoulders far
    behind the face; with parallax it would slide against the face. The person moves as one layer."""
    face = conf[3] > 0.5
    d_face = float(np.median(depth[face])) if face.any() else float(np.median(
        depth[pts[:, 1].astype(int).clip(0, depth.shape[0] - 1), pts[:, 0].astype(int).clip(0, depth.shape[1] - 1)]))
    person = cv2.GaussianBlur(1 - conf[0], (0, 0), max(2.0, min(depth.shape) * 0.01))
    return (depth + person * (1 - keep) * (d_face - depth)).astype(np.float32)


def matte(rgb, conf):
    """The person's soft matte, refined along the picture's own edges so hair strands keep their outline, and the
    hole to paint out of the background, a little beyond the person."""
    h, w = conf[0].shape
    person = np.clip(1 - conf[0], 0, 1).astype(np.float32)
    # The guide in 0..1: with 8-bit grey, OpenCV's filter returns NaN over all or most of some photos at small radii,
    # which left the person transparent and the clip black.
    gray = (cv2.cvtColor(rgb, cv2.COLOR_RGB2GRAY) / 255).astype(np.float32)
    a = cv2.ximgproc.guidedFilter(gray, person, max(4, min(h, w) // 64), 1e-3)
    if not np.isfinite(a).all():
        a = np.where(np.isfinite(a), a, person)
    # the segmenter leaves a faint floor everywhere; without the cut the person shows through the background
    alpha = np.clip((a - 0.1) / 0.8, 0, 1).astype(np.float32)
    k = max(5, int(min(h, w) * 0.04) | 1)
    hole = cv2.dilate((alpha > 0.05).astype(np.uint8), cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (k, k)))
    return alpha, hole


def fill_depth(depth, hole, small=4):
    """The background's depth behind the person: smooth is enough, so a quarter size and Telea."""
    h, w = depth.shape
    sz = (w // small, h // small)
    d = cv2.inpaint(cv2.resize(depth, sz, interpolation=cv2.INTER_AREA), cv2.resize(hole, sz, interpolation=cv2.INTER_NEAREST), 5, cv2.INPAINT_TELEA)
    # cubic resizing overshoots a little; depth stays in 0..1
    return np.clip(np.where(hole > 0, cv2.resize(d, (w, h), interpolation=cv2.INTER_CUBIC), depth), 0, 1).astype(np.float32)


def head_mask(pts, conf):
    """Soft mask of the head, hair included, fading out down the neck."""
    h, w = conf[0].shape
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)
    top, chin = pts[TOP], pts[CHIN]
    face_h = float(np.linalg.norm(chin - top))
    cx = float(pts[[LEFT_CHEEK, RIGHT_CHEEK], 0].mean())
    # skin stops at the neck; hair belongs to the head, so long hair keeps moving with it below the chin
    skin = np.clip(conf[3] + conf[5], 0, 1) * np.clip(1 - (yy - chin[1]) / (0.35 * face_h), 0, 1)
    hair = conf[1] * np.clip(1 - (yy - chin[1] - 1.5 * face_h) / (1.0 * face_h), 0, 1)
    m = np.maximum(skin, hair).astype(np.float32)
    m *= np.clip(1 - (np.abs(xx - cx) - 1.4 * face_h) / (0.4 * face_h), 0, 1)   # only this head
    # The fade lies outside the hair: inside it, outer hair would follow the head only partly and seem to slide
    # behind the face. Grow, blur wide so the background between stretches gently, and keep the hair at 1.
    k = max(3, int(face_h * 0.5) | 1)
    grown = cv2.dilate(m, cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (k, k)))
    return np.maximum(cv2.GaussianBlur(grown, (0, 0), face_h * 0.1), cv2.GaussianBlur(m, (0, 0), 1.5)).astype(np.float32)


# Motion --------------------------------------------------------------------------------------------------------

class Variation:
    """What differs between portraits, from a seed, so a grid never moves in step and one portrait always looks
    the same."""

    def __init__(self, seed):
        r = np.random.default_rng(seed)
        self.secs = float(r.uniform(3.5, 5.0))
        self.cam_phase = float(r.uniform(0, 2 * np.pi))
        self.cam_dir = float(r.choice([-1.0, 1.0]))
        self.cam_aspect = float(r.uniform(0.35, 0.7))
        self.roll_phase, self.yaw_phase, self.nod_phase = (float(x) for x in r.uniform(0, 2 * np.pi, 3))
        self.roll_amp, self.yaw_amp, self.nod_amp = (float(x) for x in r.uniform(0.7, 1.3, 3) * r.choice([-1, 1], 3))
        self.nod_rate = int(r.choice([1, 2]))
        self.blink_at = float(r.uniform(0.15, 0.75))


def seed_of(text):
    return zlib.crc32(text.encode())


def blink_curve(n, fps, at):
    """Lid closure per frame, 0 open to 1 closed: one blink of about 0.3 s."""
    shape = [0.35, 0.8, 1.0, 1.0, 0.8, 0.55, 0.3, 0.12, 0.04]
    c = np.zeros(n, np.float32)
    s = int(n * at)
    for k, v in enumerate(shape[:max(1, round(len(shape) * fps / 24))]):
        if s + k < n:
            c[s + k] = v
    return c


def blink_maps(shape, pts, closure):
    """Backward map that slides both upper lids down by `closure`: per column, the skin between a band above the lid
    and the lid stretches down to the new lid, carrying the lashes. Also a shade along the lash line."""
    h, w = shape
    my, mx = np.mgrid[0:h, 0:w].astype(np.float32)
    shade = np.ones((h, w), np.float32)
    if closure <= 0:
        return mx, my, shade
    for eye in EYES:
        up = pts[[eye['corners'][0], *eye['upper'], eye['corners'][1]]]
        lo = pts[[eye['corners'][0], *eye['lower'], eye['corners'][1]]]
        up, lo = up[np.argsort(up[:, 0])], lo[np.argsort(lo[:, 0])]
        xs = np.arange(max(0, int(np.floor(up[0, 0]))), min(w, int(np.ceil(up[-1, 0])) + 1))
        yu = np.interp(xs, up[:, 0], up[:, 1])
        yl = np.maximum(np.interp(xs, lo[:, 0], lo[:, 1]), yu)
        eye_h = float((yl - yu).max())
        yt = yu - eye_h * 1.1
        lash = max(1.0, eye_h * 0.12)
        yn = yu + closure * ((yl - yu) + 0.5 * lash * (yl > yu + 0.5))
        for j, x in enumerate(xs):
            a, b = int(max(0, np.floor(yt[j]))), int(min(h - 1, np.ceil(yn[j])))
            ys = np.arange(a, b + 1, dtype=np.float32)
            my[a:b + 1, x] = yt[j] + (ys - yt[j]) * (yu[j] - yt[j]) / max(yn[j] - yt[j], 1e-3)
            span = np.arange(max(0, int(yn[j] - 3 * lash)), min(h, int(yn[j] + 3 * lash) + 1))
            shade[span, x] *= 1 - 0.3 * closure * np.exp(-((span - yn[j]) / lash) ** 2)
    return mx, my, shade


class HeadMotion:
    """A gentle sway of the whole head inside its mask, hair included: a tilt around the neck, a small shift and a
    nod. No turn faked from depth: the face would slide over its own hair."""

    def __init__(self, mask, pts, amount, var):
        self.m, self.amount, self.v = mask, amount, var
        h, w = mask.shape
        self.yy, self.xx = np.mgrid[0:h, 0:w].astype(np.float32)
        self.face_h = float(np.linalg.norm(pts[CHIN] - pts[TOP]))
        self.face_w = float(np.linalg.norm(pts[RIGHT_CHEEK] - pts[LEFT_CHEEK]))
        self.pivot = pts[CHIN] + np.array([0, 0.25 * self.face_h], np.float32)

    def maps(self, a):
        v = self.v
        roll = np.deg2rad(1.4 * self.amount * v.roll_amp) * np.sin(a + v.roll_phase)
        shift = 0.05 * self.amount * v.yaw_amp * np.sin(a + v.yaw_phase)
        nod = 0.025 * self.amount * v.nod_amp * np.sin(v.nod_rate * a + v.nod_phase)
        px, py = self.pivot
        dx, dy = self.xx - px, self.yy - py
        c, s = np.cos(roll), np.sin(roll)
        fx = px + c * dx - s * dy + shift * self.face_w
        fy = py + s * dx + c * dy + nod * self.face_h
        # small motion: stepping back by the displacement at the output point is close enough
        return self.xx - self.m * (fx - self.xx), self.yy - self.m * (fy - self.yy)


def _through(mapx, mapy, x, y):
    """Compose maps: look the inner map up at the points (x, y)."""
    return (cv2.remap(mapx, x, y, cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE),
            cv2.remap(mapy, x, y, cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE))


@dataclass
class Settings:
    strength: float = 1.0   # one scale for all motion
    head: bool = True
    blink: bool = True
    smile: bool = False
    fps: int = 24
    amp: float = 0.025      # camera travel at strength 1, share of the width
    zoom: float = 0.03      # breathing zoom at strength 1

    @classmethod
    def of(cls, d):
        s = cls()
        if d:
            s.strength = float(np.clip(float(d.get('strength', s.strength)), 0, 2))
            s.head, s.blink, s.smile = bool(d.get('head', s.head)), bool(d.get('blink', s.blink)), bool(d.get('smile', s.smile))
        return s


def frame_maps(look, settings, var, n):
    """For each frame: the person's backward map (camera, head, blink) and lid shade, and the background's map."""
    h, w = look.depth.shape
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)
    cx, cy = (w - 1) / 2, (h - 1) / 2
    amp, zoom = settings.amp * settings.strength, settings.zoom * settings.strength
    layered = 'layers' in look.moves
    if look.pts is not None:
        inside = (look.pts[:, 0] >= 0) & (look.pts[:, 0] < w) & (look.pts[:, 1] >= 0) & (look.pts[:, 1] < h)
        p = look.pts[inside].astype(int)
        focus = float(np.median(look.depth[p[:, 1], p[:, 0]]))   # the face stays put; the rest moves around it
    else:
        focus = float(np.percentile(look.depth, 85))
        amp *= 0.6           # without layers, depth blends at outlines: less travel hides it
    rel = look.depth - focus
    bg_rel = (look.bg_depth - focus) if layered else None
    head = HeadMotion(look.head, look.pts, settings.strength, var) if (settings.head and 'head' in look.moves) else None
    closure = blink_curve(n, settings.fps, var.blink_at) if (settings.blink and 'blink' in look.moves) else None
    base = 1 + zoom + amp * 2          # crop in, so the borders never show
    for i in range(n):
        a = 2 * np.pi * i / n
        ca = var.cam_phase + var.cam_dir * a
        ox, oy = np.cos(ca) * amp * w, np.sin(ca) * amp * w * var.cam_aspect
        z = base + zoom * 0.5 * (1 - np.cos(a + var.nod_phase))
        zx, zy = cx + (xx - cx) / z, cy + (yy - cy) / z
        # the person moves as one layer at the face's depth; without layers everything follows its own depth
        x, y = (zx, zy) if layered else (zx - ox * rel, zy - oy * rel)
        if head is not None:
            x, y = _through(*head.maps(a), x, y)
        shade = None
        if closure is not None and closure[i] > 0:
            bx, by, sh = blink_maps((h, w), look.pts, float(closure[i]))
            shade = cv2.remap(sh, x, y, cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE)
            x, y = _through(bx, by, x, y)
        bg = (zx - ox * bg_rel, zy - oy * bg_rel) if layered else None
        yield x, y, shade, bg


class Keys:
    """Expression keyframes, neutral first, and the frames between them slid along optical flow instead of
    cross-faded. The expression is 0 at the blink and peaks half a loop later, with long calm stretches."""

    def __init__(self, keys, peak=1.0):
        self.keys = [k.astype(np.float32) for k in keys]
        self.peak = peak
        h, w = keys[0].shape[:2]
        self.yy, self.xx = np.mgrid[0:h, 0:w].astype(np.float32)
        dis = cv2.DISOpticalFlow_create(cv2.DISOPTICAL_FLOW_PRESET_MEDIUM)
        g = [cv2.cvtColor(k, cv2.COLOR_RGB2GRAY) for k in keys]
        self.ab = [dis.calc(g[i], g[i + 1], None) for i in range(len(keys) - 1)]   # A(x) ~ B(x + ab)
        self.ba = [dis.calc(g[i + 1], g[i], None) for i in range(len(keys) - 1)]   # B(x) ~ A(x + ba)

    def curve(self, n, var):
        t = (np.arange(n) / n - var.blink_at) % 1.0
        return (self.peak * np.sin(np.pi * t) ** 3).astype(np.float32)

    def at(self, weight):
        pos = float(np.clip(weight, 0, 1)) * (len(self.keys) - 1)
        i = min(int(pos), len(self.keys) - 2)
        t = pos - i
        if t <= 1e-3:
            return self.keys[i]
        A, B, ab, ba = self.keys[i], self.keys[i + 1], self.ab[i], self.ba[i]
        a = cv2.remap(A, self.xx + t * ba[..., 0], self.yy + t * ba[..., 1], cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE)
        b = cv2.remap(B, self.xx + (1 - t) * ab[..., 0], self.yy + (1 - t) * ab[..., 1], cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE)
        return (1 - t) * a + t * b


def render(look, settings, var, keys=None):
    """The frames of one loop. `keys`, if given, is an expression morph (see smile.py) for the person layer."""
    n = round(var.secs * settings.fps)
    frames = []
    weights = keys.curve(n, var) if keys is not None else None
    for i, (x, y, shade, bg) in enumerate(frame_maps(look, settings, var, n)):
        src = keys.at(weights[i]) if keys is not None else look.rgb
        f = cv2.remap(src, x, y, cv2.INTER_LINEAR, borderMode=cv2.BORDER_REFLECT).astype(np.float32)
        if shade is not None:
            f *= shade[..., None]
        if bg is not None:
            al = cv2.remap(look.alpha, x, y, cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE)[..., None]
            b = cv2.remap(look.background, *bg, cv2.INTER_LINEAR, borderMode=cv2.BORDER_REFLECT).astype(np.float32)
            f = al * f + (1 - al) * b
        frames.append(np.clip(f, 0, 255).astype(np.uint8))
    return frames


def encode(frames, path, fps, ffmpeg='ffmpeg', crf=23):
    """H.264 in MP4, 4:2:0, no sound and no metadata, as Alcova keeps it."""
    import subprocess
    h, w = frames[0].shape[:2]
    subprocess.run([ffmpeg, '-v', 'error', '-y', '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-s', f'{w}x{h}', '-r', str(fps), '-i', '-',
                    '-an', '-c:v', 'libx264', '-preset', 'slow', '-crf', str(crf), '-pix_fmt', 'yuv420p',
                    '-map_metadata', '-1', '-movflags', '+faststart', path],
                   input=b''.join(f.tobytes() for f in frames), check=True)
