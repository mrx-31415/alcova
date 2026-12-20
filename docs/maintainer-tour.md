# Maintainer tour

Use a disposable checkout and synthetic media. The **release smoke** is S1, L1, P1, F1 and N1. For a **full review**, walk all IDs and the route table. Record elapsed time separately for fixture generation and the walk.

## Start and reset

From the repository root, with the [development prerequisites](development.md) installed and a built binary:

```sh
tour=$(mktemp -d)
alcova="$PWD/target/debug/alcova"
time python3 server/fixtures/library.py "$alcova" "$tour/library"
"$alcova" --data "$tour/library/data" serve --listen 127.0.0.1:8650
```

Open http://127.0.0.1:8650 in a new private window or browser context. For R1 and R2, start `python3 server/fixtures/box.py 8651 "$tour/library/sprite.jpg"` from the repository root in another terminal, with the same value of `tour`. Use only the local fake. The fixture disables fetching link icons.

For a live-code preview, stop the direct server and use `python3 scripts/dev.py "$tour/library/data" 8601 --fresh` in the disposable checkout only. It replaces that checkout's `data/dev`, opens Vite to the network and disables automatic checking on the copy. Use the direct loopback server for scan and work checks.

Before resetting, stop the server and fake, and close the browser context. Rerun the same fixture command to reset the seeded library. The generator replaces the output only if it finds its `made-up` marker. Always point it at the exact generated fixture directory. Start the server and open a fresh context again. For the empty server, use a new path such as `"$tour/empty"` with the same serve command and port. The root path starts with an empty database when that data directory is new.

## Route and role map

| Route | Signed out | Read-only member | Editor | Administrator | Start / checkpoint |
| --- | --- | --- | --- | --- | --- |
| `/`, `#/setup/<token>` | Setup or Sign in | Signed-in app | Signed-in app | Signed-in app | S1, E1 |
| `#/scenes`, `#/scene/:id` | Sign in | Shared scenes only | Shared scenes with edit controls | Browse and edit | L1, P1, F1, A1 |
| `#/performers`, `#/performer/:id`, `#/tags`, `#/tag/:id`, `#/moments` | Sign in | Browse visible data | Browse and edit | Browse and edit | L2 |
| `#/new`, `#/changes[/<run>]`, `#/tags/tidy` | Sign in | Review and tidy controls unavailable | Review and tidy available | Review and tidy available | R1, R2, A1 |
| `#/settings/{look,sfw,account,people,devices,keys,api}` | Sign in | Personal settings and API entry | Same | Same | F1, A1 |
| `#/settings/{libraries,metadata,work,log,config,access}` | Sign in | Admin pages unavailable | Admin pages unavailable | Server settings | R1, R2, A1 |

See [App.svelte](../server/web/src/App.svelte) and [Settings.svelte](../server/web/src/Settings.svelte) for guards. The [browser harness](../server/web/e2e/base.ts) also checks for page errors and requests to other sites. [Setup tests](../server/web/e2e/setup.spec.ts) cover first boot, the scan and the local metadata fake.

## Before signing in

| ID | Start and steps | Expected | Reset |
| --- | --- | --- | --- |
| S1 | Before setup, open the root, then `#/setup/wrong`. Try Robin / made-up password. Follow the setup link printed by the server, create Robin with that password, then sign out in Account. Try a wrong password, then the correct one. | “Almost there” at first, obsolete-link error, successful setup, then wrong-password feedback followed by sign-in. Seeded setup opens the scene list. | Regenerate the fixture for a new token. |
| E1 | Repeat setup against the separate empty data directory and open Scenes. | “There are no videos here yet” and “Choose a folder” as admin. | Stop the server and use a new empty directory. |

## Seeded, signed in as Robin

| ID | Start and steps | Expected | Reset |
| --- | --- | --- | --- |
| L1 | Open Scenes with no filters. Enter `fixture-no-match-xyz` in search and clear it. | 150 scenes initially, “Nothing matches” for the search, then 150 again. | Clear search and any filter. |
| L2 | Open Performers and a performer, Tags and a tag, then Moments and a moment. As admin visit Account, Access, Log, Config and the other Settings pages. | Detail links work. A moment opens its scene at the marked time. Settings controls fit and are visible to admin. | Back to Scenes. |
| P1 | Scroll Scenes, open a playable scene and press Play. Go Back. Open `#/scene/5`. | Playback advances on a supported browser, or an explicit player error appears. Back restores list position. Scene 5 reports a missing file. | Back to Scenes. |
| F1 | Toggle SFW in the top bar (on phone, in Menu). Reload. | Pictures and words blur, and the setting persists on reload. | Toggle SFW off. |
| N1 | On a phone viewport, open and close Filter, then reach Moments and Tags via Menu. Check for sideways scrolling. On a TV viewport or device, use arrows to advance between scene cards and scroll the list, Enter to open and Back/Escape to return. | Controls remain reachable on the phone and pages fit horizontally. On TV focus stays visible, and the scene opens and closes without a pointer. | Return to Scenes, clear filters and close the menu. |
| R1 | Keep a Scenes tab open. In a second tab go to Settings → Libraries, Add folder and enter `$tour/library/more` with the variable expanded. Use this folder, then open Work. | The job shows progress if still running, then “Nothing to do.” The first tab updates to 151 without a reload. | Regenerate the library. Run R2 first if doing both. |
| R2 | After R1, open Metadata, add `http://127.0.0.1:8651/graphql` and try a wrong key, then `made-up-key`. In New scenes, Find details on Fresh start.mp4, Undo all, then Add the ready result and Undo. For Changes, select that scene in Scenes, use Find details and follow See what changed. | Key rejection then acceptance. The Morning Ferry with Nell Harrow fills in. Undo removes applied metadata and returns the candidate for review. Changes lists the run and its Undo marks the entry Undone. | Regenerate the library. |
| A1 | Prepare the restricted fixture below. In separate contexts as Reader and Editor, open Scenes, then visit `#/scene/1`, New, Changes, Tags tidy and Settings → Libraries directly. | Reader sees zero scenes and scene 1 returns unavailable (404 from `/api/v1/scenes/1`). Editor sees 150 scenes, can open scene 1, and can open review and tidy. Libraries is unavailable to both. | Sign out or close the member context. |

## Additional fixture states

For A1, complete S1 as Robin with the documented synthetic password, then stop the server. In the same shell, run this against the disposable fixture only. Reader and Editor use Robin's synthetic password. Regenerate the fixture afterward to restore its default visibility and accounts.

```sh
python3 - "$tour/library" <<'PYTHON'
from pathlib import Path
import sqlite3
import sys

library = Path(sys.argv[1])
assert (library / 'made-up').is_file(), 'Use the generated library'
with sqlite3.connect(library / 'data/alcova.db') as db:
    db.executescript("""
        INSERT INTO people(name,password,role,can_edit,created_at)
        SELECT 'Reader',password,'member',0,0 FROM people WHERE name='Robin'
        UNION ALL SELECT 'Editor',password,'member',1,0 FROM people WHERE name='Robin';
        UPDATE libraries SET everyone=0 WHERE name='Main';
        INSERT INTO library_people(library_id,person_id)
        SELECT libraries.id, people.id FROM libraries, people
        WHERE libraries.name='Main' AND people.name IN ('Robin','Editor');
    """)
PYTHON
```

Restart the server. To review a member who sees a mixture of shared and private scenes, use separate libraries as in the [two-person backend fixture](../server/src/tests.rs). The role smoke above denies Reader the whole fixture library.

E1 requires a separate empty data directory. To review a sustained busy state, add more copies of synthetic media to the disposable `more` folder before R1. The default one-file job can finish before Work opens. Scene 5 covers a missing file. Simulating a disconnected drive needs a separate synthetic root that can be taken offline.

## Verification baseline

On Linux with a prebuilt debug binary, fixture generation took 4.82 s and resetting the same generated directory took 4.86 s. The empty, seeded search and restricted-role Chromium walks took 1.37 s, 1.72 s and 1.81 s respectively, including browser startup.

A focused Playwright walk on a newly generated fixture took 89 s end to end. It exercised first boot, the scan and local fake, review and undo, list/detail pages, playback or explicit player error, scene 5, SFW and TV arrows. It passed 21 of 22 cases. On the emulated Android phone, the moment opened at the expected time, then the moment Play button click timed out because the player overlay or bottom dock intercepted it. The TV moment case passed. The sustained busy state, a disconnected drive, the live-code preview and physical devices were outside this run.

## Review note

```text
Scenario ID:
Route:
Device:
Steps:
Expected:
Actual:
Severity:
```
