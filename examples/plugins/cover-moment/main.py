import os, subprocess, uuid
import stash_next as sn


def cover(scene):
    at = (scene["duration"] or 0) * sn.settings["percent"] / 100
    name = f"tmp-{uuid.uuid4().hex}.jpg"
    subprocess.run(["ffmpeg", "-v", "error", "-nostdin", "-threads", "1", "-ss", f"{at:.1f}", "-i", os.path.join(sn.library, scene["path"]),
                    "-frames:v", "1", "-vf", "scale=640:-2", "-threads", "1", name], check=True, timeout=14)
    return {"file": name}


sn.run(cover=cover)
