"""The soft smile: two expression keyframes, neutral and a soft smile, from LivePortrait, expression only.

A separate download (see README.md): FasterLivePortrait and LivePortrait's ONNX weights in smile/. LivePortrait's
own face detector is InsightFace's, which forbids commercial use; here MediaPipe's landmarks (Apache-2.0) take its
place, so those weights are never needed. The smile is LivePortrait's own expression edit, not a driving video.
"""
import copy
import os
import sys

import cv2
import numpy as np

from . import engine

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CODE = os.path.join(HERE, 'smile', 'FasterLivePortrait')
SPLIT = os.path.join(HERE, 'smile', 'split')
# FasterLivePortrait imports InsightFace's Python code (MIT) even when its detector is unused; LivePortrait vendors it.
SHIM = os.path.join(HERE, 'smile', 'shim')
NOT_USED = ('retinaface_det_static.onnx', 'face_2dpose_106_static.onnx')


def installed():
    return os.path.exists(os.path.join(CODE, 'configs', 'onnx_infer.yaml'))


def smile_offsets(amount):
    """LivePortrait's 'smile' edit (gradio_pipeline.update_delta_new_smile), on the 21 implicit keypoints."""
    d = np.zeros((1, 21, 3), np.float32)
    d[0, 20, 1] += amount * -0.01
    d[0, 14, 1] += amount * -0.02
    d[0, 17, 1] += amount * 0.0065
    d[0, 17, 2] += amount * 0.003
    d[0, 13, 1] += amount * -0.00275
    d[0, 16, 1] += amount * -0.00275
    d[0, 3, 1] += amount * -0.0035
    d[0, 7, 1] += amount * -0.0035
    return d


class MediaPipeFaces:
    """Stands in for InsightFace in FasterLivePortrait: the 478 points of each face, largest first. LivePortrait's
    crop accepts MediaPipe's points as they are (crop.parse_pt2_from_pt478)."""

    def __init__(self):
        import mediapipe as mp
        from mediapipe.tasks.python import BaseOptions
        from mediapipe.tasks.python.vision import FaceLandmarker, FaceLandmarkerOptions
        self.mp = mp
        self.lm = FaceLandmarker.create_from_options(FaceLandmarkerOptions(
            base_options=BaseOptions(model_asset_path=os.path.join(engine.MODELS, 'face_landmarker.task')), num_faces=1))

    def predict(self, img_bgr):
        rgb = np.ascontiguousarray(cv2.cvtColor(img_bgr, cv2.COLOR_BGR2RGB))
        res = self.lm.detect(self.mp.Image(image_format=self.mp.ImageFormat.SRGB, data=rgb))
        h, w = rgb.shape[:2]
        return [np.array([(p.x * w, p.y * h) for p in f], np.float32) for f in res.face_landmarks]


class Smile:
    def __init__(self, amount=1.0, threads=4):
        self.amount = amount
        before = os.getcwd()
        os.chdir(CODE)                 # its configuration names its weights relative to its own folder
        sys.path[:0] = [CODE, SHIM]
        try:
            from omegaconf import OmegaConf
            from src.pipelines.faster_live_portrait_pipeline import FasterLivePortraitPipeline
            cfg = OmegaConf.load('configs/onnx_infer.yaml')
            cfg.infer_params.flag_pasteback = True
            cfg.infer_params.animation_region = 'exp'      # expression only: the loop does the head's motion
            del cfg.models['face_analysis']                # InsightFace: not loaded, not needed
            self.pipe = FasterLivePortraitPipeline(cfg=cfg, is_animal=False)
            self.pipe.model_dict['face_analysis'] = MediaPipeFaces()
            if os.path.exists(os.path.join(SPLIT, 'warp.onnx')):
                self._split(threads)
        finally:
            os.chdir(before)

    def _split(self, threads):
        """The warping network cut in two runs about a quarter faster on a CPU (measured in the earlier trial)."""
        import onnxruntime as ort
        o = ort.SessionOptions()
        o.intra_op_num_threads = threads
        warp = ort.InferenceSession(os.path.join(SPLIT, 'warp.onnx'), o, providers=['CPUExecutionProvider'])
        gen = ort.InferenceSession(os.path.join(SPLIT, 'spade.onnx'), o, providers=['CPUExecutionProvider'])

        def predict(feature_3d, kp_driving, kp_source):
            f = lambda x: np.asarray(x.cpu().numpy() if hasattr(x, 'cpu') else x, np.float32)
            mid = warp.run(None, {'feature_3d': f(feature_3d), 'kp_driving': f(kp_driving), 'kp_source': f(kp_source)})[0]
            return [gen.run(None, {'/Mul_output_0': mid})[0]]
        self.pipe.model_dict['warping_spade'].predictor.predict = predict

    def keys(self, look, cache):
        """Neutral and soft smile at the photo's size; kept in the store with the photo's analysis."""
        if os.path.exists(cache):
            z = np.load(cache)
            return engine.Keys([z['neutral'], z['smile']])
        tmp = cache + '.png'
        cv2.imwrite(tmp, cv2.cvtColor(look.rgb, cv2.COLOR_RGB2BGR))
        try:
            if not self.pipe.prepare_source(tmp, realtime=False):
                return None
        finally:
            os.remove(tmp)
        info = self.pipe.src_infos[0][0]
        x_s = info[0]
        still = {'R': info[2], 'exp': np.zeros_like(x_s['exp']), 't': x_s['t'], 'scale': x_s['scale'],
                 'pitch': x_s['pitch'], 'yaw': x_s['yaw'], 'roll': x_s['roll'], 'kp': x_s['kp']}
        moved = dict(still, exp=smile_offsets(self.amount))
        eyes, lips = np.array([[0.39, 0.40]], np.float32), np.array([[0.0]], np.float32)
        out = []
        for i, m in enumerate([still, moved]):
            _, img = self.pipe.run_with_pkl([copy.deepcopy(m), eyes, lips], self.pipe.src_imgs[0], self.pipe.src_infos[0], first_frame=i == 0)
            img = np.asarray(img.cpu().numpy() if hasattr(img, 'cpu') else img).astype(np.uint8)
            out.append(cv2.resize(img, look.rgb.shape[1::-1], interpolation=cv2.INTER_AREA))
        np.savez_compressed(cache, neutral=out[0], smile=out[1])
        return engine.Keys(out)
