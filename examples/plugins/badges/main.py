import stash_next as sn


def badges(scenes):
    out = {}
    for s in scenes:
        b = []
        if sn.settings["untagged"] and not s["tags"]:
            b.append({"text": "No tags", "tone": "bad"})
        if (s["duration"] or 0) >= sn.settings["long"] * 60:
            b.append({"text": f"{s['duration'] / 3600:.1f} h", "tone": "accent"})
        if sn.settings["word"] and not s["play_count"]:
            b.append({"text": sn.settings["word"], "tone": "good"})
        out[s["id"]] = b
    return out


sn.run(badges=badges)
