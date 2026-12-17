import stash_next as sn

QUESTIONS = [
    {"key": "picture", "label": "Picture quality", "type": "number", "default": 3, "min": 1, "max": 5},
    {"key": "story", "label": "Scene itself", "type": "number", "default": 3, "min": 1, "max": 5},
    {"key": "again", "label": "Would watch again", "type": "toggle", "default": False},
]


def action(action, scene, form):
    if not form:
        return {"message": f"Rate “{scene['title'] or 'this scene'}”", "form": QUESTIONS}
    score = (form["picture"] + 2 * form["story"]) / 3 + (0.5 if form["again"] else 0)
    score += {"Generous": 0.5, "Normal": 0, "Strict": -0.5}[sn.settings["strict"]]
    rating = round(max(1, min(5, score)) * 20)
    return {"message": f"Rated {rating / 20:.1f} out of 5", "tone": "good", "edit": {"set": {"rating": rating}}}


sn.run(action=action)
