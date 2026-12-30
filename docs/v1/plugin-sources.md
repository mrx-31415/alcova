# Where plugins come from

Alcova installs, updates and removes plugins under Settings, Plugins. It gets them from **sources**: lists that anyone
can put on a web server or in a folder. The sources of Alcova's own plugins, Auto Seek and Sharper pictures so far, are built in.

## Naming a source

Sources are named in `plugins.toml` in the server's data folder:

```toml
sources = ["https://plugins.example.org/alcova.toml", "/srv/plugins/list.toml"]
```

- An address needs `https`, or is on the server itself (`http://127.0.0.1:…`). Anything else is a file on the server.
- `built_in = false` leaves out the ones that come with Alcova. Then it asks nobody but the sources named here.
- The file is read each time, so a change counts at once.
- **It is edited on the server only.** Plugins are programs with the server's own rights, so whoever adds a source can
  run programs on the server. The app shows the sources and can't change them.
- Name only sources you trust. A checksum says that a package is the one that was listed, not that it is safe, and
  whoever controls a source can change what it lists.

## The list

```toml
source = 1
name = "Example plugins"

[[plugin]]
id = "finder"
name = "Finder"
version = "1.2.0"
needs = 1                          # the version of Alcova's plugin protocol
file = "finder-1.2.0.zip"          # an address, or a name beside this list
sha256 = "…"
adds = ["moments"]                 # as in its manifest, which has to say the same
reads = ["scene.video"]
store = "2 GB"
gpu = true

about = "Finds moments in a video"        # the rest is optional
page = "https://plugins.example.org/finder"
changes = "Finds more, sooner"
systems = ["linux-x86_64"]                # none: every system
withdrawn = ["1.1.0"]
why = "It could stop halfway"
```

A plugin with a program for each system can have an entry for each, with the same `id` and other `systems`. The one for the
server's system is offered.

Fields Alcova doesn't know are skipped, and so is a plugin that is written wrongly. The others stay.

## The package

A zip with the plugin's folder: `plugin.toml`, its program and what that needs, directly or in one folder. `store`,
`media`, `work`, `venv` and `models` belong to the server and can't be in it. At most 1 GB, 4 GB unpacked, and 20,000
plain files. No links, and no names that lead out of the folder.

`python3 scripts/pack-plugin.py FOLDER OUT_FOLDER` makes one from a plugin's folder and prints its entry for the list.

## Installing and updating

1. The package is downloaded, checked against its checksum and unpacked beside the plugin. Its manifest has to say what
   the list said: name, version and everything it asks for. Otherwise it is refused, and nothing has changed.
2. The program stops, the old files and the new ones change places, and it goes on. Only names change on the disk, so
   this takes no time. A job it was doing starts again with the new version.
3. Settings, its store and what it made stay. The version before is kept, for **Go back**.

- **A new plugin is off** until someone looked at what it asks for and turned it on.
- **An update that asks for more** says what is new, and needs a yes first. Until then the version that runs stays on.
- **Broken off,** by a power cut for example, it is undone at the next start.
- **A withdrawn version** can't be installed or gone back to. Where it runs, it goes on, and the page says why it was
  withdrawn. Something older may then be offered in its place.
- **The same plugin in two sources** stays with the one it was installed from. One put there by hand can be taken over
  by any.
- **Worker machines** get the new version from the server by themselves.

Lists are read when someone presses **Check for updates**, and by themselves when the page is opened and the last look
is more than a day ago. Nothing is updated by itself.

## What isn't there yet

- A list of Alcova's own. That waits until programs are confined.
- Signed sources.
- Setting up what a plugin runs on, such as Python, on the server itself. Worker machines do that; on the server it has
  to be there, and the page says so.
- Going back by itself when a new version breaks. The way back is a press.
- A plugin's store isn't taken back with it. A plugin that changes how its store looks has to cope with an older one.
- Progress while a large package downloads.
