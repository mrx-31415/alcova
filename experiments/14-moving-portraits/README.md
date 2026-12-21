# Moving performer portraits, as a plugin

A worker plugin that turns a performer's photo into a short seamless loop: a slow camera drift with parallax, a
gentle sway of the head with its hair, a blink, and optionally a soft smile. A trial for
[X11](https://github.com/mrx-31415/alcova/issues/100), built on the contract of
[plugin-made media](../../docs/v1/plugin-media.md) and the worker protocol of
[experiment 13](../13-supervised-worker/README.md). Findings: [section 16](../../docs/findings.md#16-moving-portraits-as-a-plugin).

| | |
|---|---|
| [`plugin/`](plugin) | The plugin as Alcova installs it: [`plugin.toml`](plugin/plugin.toml), the launcher `portraits`, the worker [`portraits.py`](plugin/portraits.py) |
| [`plugin/moving/engine.py`](plugin/moving/engine.py) | The models, what may move in a photo, the layers, the motion and the encoding |
| [`plugin/moving/smile.py`](plugin/moving/smile.py) | The optional soft smile, from LivePortrait, with MediaPipe in place of InsightFace |
| [`checks/measure.py`](checks/measure.py) | Time, memory and size, and the two checks: hair after aligning on the face, and the warp's stretch |
| [`checks/in_alcova.py`](checks/in_alcova.py) | The plugin inside a real Alcova server, from turning it on to the served clip |
| [`tests/`](tests/test_portraits.py) | The skip rules, the loop, the clip rules, the store, the protocol, and golden values for the checks |
| [`portraits/`](portraits/SOURCES.md) | Public-domain paintings, the only pictures used |
| [`report/`](report) | Frames of each loop and the measurements of section 16 |

## Running it

Needs Python 3.10, ffmpeg and ffprobe. The setup makes a virtual environment in `plugin/venv` and downloads four
models (about 330 MB), each checked against its hash in [`plugin/models.txt`](plugin/models.txt):

```sh
cd experiments/14-moving-portraits
plugin/setup.sh
plugin/venv/bin/python -I -m unittest discover -s tests -v          # about two minutes
plugin/venv/bin/python -I checks/measure.py --frames report --json report/measure.json portraits/*.jpg
python3 checks/in_alcova.py ../../target/release/alcova              # any Alcova with plugin-made media
```

To use it, link or copy `plugin/` to `data/plugins/moving-portraits/` and turn it on under Settings, Plugins.

| Setting | | |
|---|---|---|
| `strength` | 1.0 | One scale for all motion: 0 still, 2 the most |
| `head` | true | The head sways, hair included |
| `blink` | true | One blink per loop |
| `smile` | false | A soft smile half a loop after the blink. Needs the separate download below; without it, the loop is made without one |

**The soft smile** needs [FasterLivePortrait](https://github.com/warmshao/FasterLivePortrait) (MIT) at
`plugin/smile/FasterLivePortrait`, with LivePortrait's ONNX weights in its `checkpoints/liveportrait_onnx/`, its
requirements installed in the same environment (PyTorch for CPU among them), and LivePortrait's vendored copy of
InsightFace's Python code at `plugin/smile/shim/insightface`. Of InsightFace only the code is imported; its detection
weights, whose licence forbids commercial use, are never loaded: MediaPipe's landmarks find the face instead. The
trial also used the warping network cut in two (`plugin/smile/split/`), which is optional and a quarter faster.

## How it works

Once per photo: depth (Depth Anything V2 Small), face landmarks and segmentation (MediaPipe), a soft person matte
refined along the picture's edges, and the background with the person painted out (LaMa). The result is kept in the
plugin's store under the photo's hash, so a changed setting renders again in about a second without the models.

Per frame: the person goes through zoom, head sway and blink as one backward warp, the background through its own
depth parallax, and the two are composited through the warped matte. Each loop's length (3.5 to 5 seconds), camera
path, head phases and blink come from a seed made from the photo's hash: a grid never moves in step, and one photo
always moves the same way.

| The photo has | What moves |
|---|---|
| One face, turned at most 40 degrees | Everything |
| Eyes already closed | Everything but the blink |
| No face, a profile, several faces of similar size, or a face under 12% of the height | The camera drift only, as one layer |
| A long side under 256 pixels | Nothing |
