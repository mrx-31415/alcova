# Alcova

**A fast, good-looking home for your video library, on your own computer.** Browse it from your phone, tablet, TV or desk,
find what you're in the mood for, and press play.

![The scenes page, with filters at the side](docs/images/scenes.webp)

Alcova is inspired by [Stash](https://github.com/stashapp/stash), which showed how good a personal library can be when a community
cares for it. Alcova is a separate project with its own code and its own taste: a small, quick program that feels at home on a phone.
If you already use Stash, you can bring everything along, and keep using both.

> **Early days.** Today Alcova finds, shows, searches and plays your videos. It looks up the details of new scenes at StashDB
> and others like it. Editing details by hand is what's being built now.

## What it does

- **Finds things quickly.** Filters and search answer in milliseconds, also with tens of thousands of scenes. Include or
  leave out tags, studios and performers, join choices with "or", and ask for one performer who fits everything.
- **Keeps itself up to date.** New files appear by themselves, with a cover, a preview and pictures for the timeline. Files you
  move or rename keep everything known about them.
- **Fills in the details.** With a key for StashDB, ThePornDB or FansDB, new scenes get their title, performers, studio and cover.
  What is certain is filled in, the rest asks you, and all of it can be undone.
- **Plays what you have.** Files play as they are whenever your device can handle them. Otherwise only the part it can't
  handle is converted, while you watch.
- **Fits every screen.** One app for phone, tablet, desktop and TV remotes, dark or light.
- **Is yours.** Ratings, favourites and history are personal, and sign-in is optional if you live alone. One switch makes
  the screen safe for work.
- **Keeps its hands off.** Your video files are only read, unless you turn on the trash folder for duplicates, and nothing is sent anywhere unless you ask for it.
- **Is open to your own scripts.** Everything the app does goes through a described API, which you can try out at `/api`.

<img src="docs/images/phone.webp" alt="On a phone: the scenes page, and choosing filters" width="520">

**[How to use it](docs/guide.md)**: browsing, filtering, playing, moments, and putting things right, one task at a time.

## Speed

Being quick is a main goal of Alcova, so it is measured. This is version 0.2.0 with a real library of 24,371 scenes, 2,425 performers and
633,013 tags on scenes:

| | Typical | Slowest 5% take over |
|---|---|---|
| Open a page of 60 scenes, anywhere in the list | 2.8 ms | 5.6 ms |
| Filter by a tag and the tags below it | 3.0 ms | 4.1 ms |
| Filter by four things at once | 3.7 ms | 4.5 ms |
| Search for a word | 2.3 ms | 3.6 ms |
| Count what is left beside every filter | 3.3 ms | 5.5 ms |
| Open a scene | 3.4 ms | 6.0 ms |

| | Typical |
|---|---|
| Look for new files, every 5 minutes | 0.13 s |
| Look at every one of 25,157 files, once a night | 0.58 s |
| Make the cover, preview and timeline pictures of a new video (28 minutes long) | 2.1 s |
| Start the server | 0.18 s |
| Memory in use | 184 MB |

Measured on a 12th-generation Intel laptop processor with 8 threads, with the videos on a NAS. The first table is how long the server
takes to answer; your network and your screen come on top. Try it with your own library: `scripts/speed.py` works on a copy
of the database, and [what we measured](docs/findings.md) has the details.

**Coming next:** editing, and pages for performers, moments and tags.

## Get started

1. **Download** the program from the [releases](https://github.com/mrx-31415/alcova/releases). It is one file, and nothing else has
   to be installed. There is one for Linux (Intel/AMD and arm64, Ubuntu 22.04 or newer and the like), Windows, and Mac (Apple chips).

2. **If you use Stash, bring your library along.** Otherwise skip this step. You need Stash's database and its `blobs` folder. Both are only read.

   ```sh
   ./alcova --data ~/alcova move-from-stash stash-go.sqlite --pictures /path/to/blobs
   ```

   This only looks, and tells you what it found. Add `--start` to move. If Stash knows your folders by other names, for
   example because it runs in Docker, add `--map /data=/mnt/videos`.

3. **Start it**, and open the link it prints to choose your name and password.

   ```sh
   ./alcova --data ~/alcova serve --listen 0.0.0.0:8600
   ```

   Leave out `--listen` to reach it only from the same computer.

4. **Choose your folders** in Settings → Folders and files. After a move from Stash they are there already, and Alcova waits with looking
   for new files until you choose how often. If Stash was told to skip some files, name those there first.

<details>
<summary><b>With Docker</b></summary>

If you bring a library from Stash, move it first, with the program or the same image. The videos need the same path in the container
as they had then.

```sh
docker run -d --name alcova -p 8600:8600 --user 1000:1000 \
  -v ~/alcova:/data -v /mnt/videos:/mnt/videos:ro ghcr.io/mrx-31415/alcova
docker logs alcova    # prints the link to set it up
```

`:ro` lets Alcova only read the videos. Leave it out if you want to use the trash folder for duplicates.
</details>

<details>
<summary><b>Settings</b></summary>

They go in `config.toml` in Alcova's own folder, and none are required:

```toml
listen = "0.0.0.0:8600"                  # who can reach it; only this computer if left out
hosts = ["alcova.example.org"]           # names it is reached by, besides addresses
stash_generated = '/path/to/generated'   # uses the previews Stash made, where Alcova has none of its own
```

Everything else is in the app, under Settings. On Windows, write folders in single quotes: `'D:\Videos'`.
</details>

<details>
<summary><b>Windows and Mac say the developer is unknown</b></summary>

The programs aren't signed, as that takes paid certificates. On Windows, choose "More info" and then "Run anyway". On a Mac, run
`xattr -d com.apple.quarantine alcova` once.
</details>

## Take part

See the [product roadmap](docs/roadmap.md) for priorities, open decisions and scoped work packages.

Read the [shared workflow](AGENTS.md) and [development notes](docs/development.md) for the code map and commands. To know why something is
the way it is, read the [decisions](docs/decisions.md), [what we measured](docs/findings.md), and the notes on
[the database](docs/v1/database.md) and [the API](docs/v1/api.md). The [prototype](docs/prototype.md) is still here too.

## Licence

[AGPL-3.0-or-later](LICENSE). Alcova stands on the work of others, above all ffmpeg, SQLite and Svelte: [the whole list](THIRD-PARTY.md).
