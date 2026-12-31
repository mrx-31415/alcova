<div align="center">

<img src="server/web/public/icon.svg" width="96" height="96" alt="">

# Alcova

**A fast, good-looking home for your video library.**<br>
Browse, search and play it from your phone, tablet, TV or desk. On its own, or alongside the Stash you already have.

[Get started](#get-started) · [How to use it](docs/guide.md) · [Use it with Stash](#use-it-with-stash) · [How fast is it?](#how-fast-is-it) · [Roadmap](docs/roadmap.md)

![The scenes page: covers in a grid, with filters at the side](docs/images/scenes.webp)

<sub>The library in these pictures is made up, and the stills in it are AI-generated.</sub>

</div>

Alcova is a video library manager and player that runs on your own computer. Point it at your folders and it finds your videos,
makes previews, looks up the details and keeps up as files come and go. It is one program with nothing else to install, and it only reads
your video files, unless you turn on the trash folder for files that can go.

It is inspired by [Stash](https://github.com/stashapp/stash), which showed how good a personal library can be when a community cares for it.
Alcova is a separate project with its own code and its own taste.

> **Early days.** Browsing, playing, metadata, editing and the Stash connection work today. So do the first plugins; what plugins can do
> is still growing.

## Find it, and press play

![Picking two tags, then a preview playing under the mouse](docs/images/browse.webp)

- **Filter by nearly anything**: tags, performers, studios, ratings, length, or one performer who fits everything. Leave things out, join
  choices with "or", and save the filters you come back to.
- **Preview before you open.** Hover, or hold on a touch screen. The timeline shows pictures as you move along it.
- **Moments** mark the good parts of a scene, with a page of their own to browse them.
- **Plays what you have.** Files play as they are when your device can handle them. Otherwise only the part it can't is converted, while you watch.

## Made for every screen

![Alcova on a TV with a remote, on a laptop with a mouse and on a phone by touch, all in use](docs/images/devices.webp)

One app that adapts to what you hold. On a phone the menu sits by your thumb, and holding a cover plays its preview. On a TV, open Alcova in
the browser: text gets larger, and the arrow keys on the remote are enough to browse, play and go back.
On an iPhone or iPad, [add it to the Home Screen](docs/guide.md#put-it-on-a-home-screen) and it opens like an app.

Android TVs and Android phones have an app of their own from 0.5.0 on. Download `alcova-tv-….apk` or `alcova-phone-….apk` from the
[releases](https://github.com/mrx-31415/alcova/releases) and install it. It finds Alcova at home by itself. You sign in with a code: on a TV with your phone, and
on a phone in its browser. The phone app has everything the web app has, and can be locked with a code or a pattern. The TV app is for watching, made for a remote. Once a day they ask
GitHub whether there is a newer version, which you can turn off.

Several people can use it, each with their own ratings, favourites and history, and one switch makes the screen safe for work.

## Make it yours

![The same page in eight different themes, each with its own backdrop](docs/images/themes.webp)

Over thirty themes, eight card layouts and a choice of backdrops. Make your own theme with colour pickers, share it, or pick one
[others have made](https://github.com/mrx-31415/alcova-themes).

## Use it with Stash

Connect Alcova to your Stash and choose how close the two should be:

| | What happens |
|---|---|
| **Try it** | Alcova copies your library: scenes, performers, tags, studios, markers, ratings and history. Stash is only read. |
| **Stash → Alcova** | Changes in Stash keep coming over. Use Alcova as a new face for the Stash you have. |
| **Stash ↔ Alcova** | What you change in Alcova goes back to Stash too. It's off until you turn it on, and first shows what would be sent. If both changed the same thing, you choose. |
| **On its own** | Alcova doesn't need Stash. Start from your folders, or stop syncing whenever you like. |

## It fills in the details

With a key for StashDB, ThePornDB or FansDB, Alcova looks up new files as they are found.

**When it's certain, it just does it.** It recognises the video itself, whatever the file is called, and fills in title, studio, date,
performers with photos, description and tags.

![Three files with names like IMG_4471.mp4 become scenes with titles, studios, dates and performers](docs/images/match-certain.webp)

**When it isn't, it asks you.** One question at a time: your file, the likely matches, and what speaks for each. Or search with your own words.

![Comparing two possible matches for a file, saying who a performer is, and choosing one](docs/images/match-choose.webp)

What you filled in yourself is never replaced, and everything can be undone.

## Tags that stay tidy

![Opening a tree of tags from Place down to Beach, then merging three tags that mean the same](docs/images/tags.webp)

- **A tree, not a pile.** Put Beach under Sea and Sea under Outdoors, and a filter on Outdoors finds them all.
- **Tidy up** finds tags that mean the same, are spelled two ways, or are hardly used, and compares them with StashDB. Merge them in a click or two;
  the old names keep working in search.

## It does the chores

- **New files appear by themselves.** Checking 25,000 files takes well under a second when nothing has changed, so Alcova can look
  every five minutes. Files you move or rename keep everything known about them.
- **Previews in seconds.** Cover, preview clip and timeline pictures are made together in one go: about 2 seconds for a half-hour video.
- **Library health** gathers what could use some care: missing details, scenes without a match, files that are gone.

## Built to grow

- **Background work that stays out of the way.** Everything heavy goes through a queue with priorities, survives a restart, and shows its progress.
- **Plugins.** Install, update and remove them under Settings → Plugins, each with only the access you allow. A plugin can find moments,
  suggest what to watch, make portraits move, and add pages of its own, drawn with Alcova's own building blocks.
  [Auto Seek](https://github.com/mrx-31415/stash-auto-seek) goes through your videos and shows what happens when.
  [Sharper pictures](https://github.com/mrx-31415/alcova-sharper-pictures) makes small photos and covers larger and sharper.
- **Worker machines.** Let another computer with a graphics card take the plugins' heavy jobs. It joins with one line. Workers run on
  **Linux**, or **Windows** and **Mac** (Apple chips), which are in beta. Alcova itself runs on all three.

## How fast is it?

| With 25,157 files on a NAS | Typical |
|---|---|
| Open a page of 60 scenes | 2.8 ms |
| Filter by four things at once | 3.7 ms |
| Search for a word | 2.3 ms |
| Look for new files | 0.13 s |
| Check every single file | 0.58 s |
| Make cover, preview and timeline for a 28-minute video | 2.1 s |
| Start the server | 0.3 s |
| Memory in use | 253 MB |

<sub>Server times on a 12th-generation Intel laptop processor; your network and screen come on top.
Pages, start and memory were measured again with 0.3.0; scans and pictures are from an earlier version.
[All measurements](docs/findings.md), or try your own library with `scripts/speed.py`.</sub>

## Get started

### With Docker Compose

Save this as `compose.yaml`, or [download it](compose.yaml), and change the videos folder to yours:

```yaml
services:
  alcova:
    image: mrx31415/alcova:latest
    restart: unless-stopped
    init: true
    user: "1000:1000"                # has to be able to read your videos
    ports:
      - "8600:8600"
    volumes:
      - alcova:/data                 # the database, previews and settings
      - /path/to/videos:/videos:ro   # only read; leave out :ro to use the trash folder

volumes:
  alcova:
```

```sh
docker compose up -d
docker compose logs alcova           # prints the link to set it up
```

### Without Docker

[Download Alcova](https://github.com/mrx-31415/alcova/releases) for Linux, Windows or Mac (Apple chips). It is one file, with nothing else to
install. Start it, and open the link it prints:

```sh
./alcova --data ~/alcova serve --listen 0.0.0.0:8600
```

Leave out `--listen` to reach it only from the same computer.

### Then

The first page asks for a name and password, and takes you through the rest: where your videos are (`/videos` with Docker, or in Stash), how
often to look for new ones, and which previews to make. You can skip it, and change all of it later in Settings.

If your Stash doesn't run any more, the setup can take the library from its database file: choose **In Stash**, then
**My Stash doesn't run any more**. With Docker, first add a line for Stash's folder: `- /path/to/stash:/stash:ro`.

<details>
<summary><b>Move from Stash's database file on the command line</b></summary>

The same move without a browser, for example in a script. You need Stash's database and its `blobs` folder. Both are only read. Do this
before the first start:

```sh
./alcova --data ~/alcova move-from-stash stash-go.sqlite --pictures /path/to/blobs
```

This only looks, and tells you what it found. Add `--start` to move. If Stash knows your folders by other names, for example because it
runs in Docker, add `--map /data=/mnt/videos`. If you run Alcova in Docker, the videos need the same path in the container as they had then.

Afterwards your folders are there already, and Alcova waits with looking for new files until you choose how often in Settings → Folders and files.
If Stash was told to skip some files, name those there first.
</details>

<details>
<summary><b>Settings</b></summary>

They go in `config.toml` in Alcova's own folder, and none are required:

```toml
listen = "0.0.0.0:8600"                  # who can reach it; only this computer if left out
hosts = ["alcova.example.org"]           # names it is reached by, besides addresses
stash_generated = '/path/to/generated'   # uses the previews Stash made, where Alcova has none of its own
announce = false                         # not found by the apps; it tells your network the computer's name and port if left out
timings = true                           # keeps how long requests take, to find what is slow; see below

[folders]                                 # where the files Alcova makes are kept, if not in its own folder
all = '/path/to/another/disk'             # or one for each: previews, small, pictures, vectors, archive
```

With `timings`, Settings, System, Log has **Save timings**: a file with how long each kind of request and page took. It has no
names, titles, search words or addresses in it, so it can go with a report that something is slow.

Everything else is in the app, under Settings. On Windows, write folders in single quotes: `'D:\Videos'`.
</details>

<details>
<summary><b>Windows and Mac say the developer is unknown</b></summary>

The programs aren't signed, as that takes paid certificates. On Windows, choose "More info" and then "Run anyway". On a Mac, run
`xattr -d com.apple.quarantine alcova` once.
</details>

## Take part

The [roadmap](docs/roadmap.md) says what's next. To work on Alcova, start with the [development notes](docs/development.md) and
[AGENTS.md](AGENTS.md); the [decisions](docs/decisions.md) say why things are the way they are.

## Licence

[AGPL-3.0-or-later](LICENSE). Alcova stands on the work of others, above all ffmpeg, SQLite and Svelte: [the whole list](THIRD-PARTY.md).
