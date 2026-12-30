# Workers: plugin work on any computer

A plugin's heavy work, such as making moving portraits with a generative model or finding events in videos, should
run where it runs best: on the server, or on another computer with a graphics card that is only sometimes on. This
is the design for one bridge that carries that work, which every plugin uses without doing anything of its own.

It builds on what was tried: the worker protocol of [X5](../findings.md#15-plugin-work-in-a-supervised-process),
the media a plugin adds of [X10](plugin-media.md), the portraits of
[X11](../findings.md#16-moving-portraits-as-a-plugin), and the leases of
[X12](https://github.com/mrx-31415/alcova/issues/101).

## Goals

1. **One path.** A plugin's job runs the same way here and elsewhere. Running here is a worker on the same computer.
   So every plugin can run elsewhere, and the two can't drift apart.
2. **Nothing is trusted that comes back.** The server checks every result as it checks a result from here, and a
   worker sees only what the job it holds needs.
3. **Any system.** A Linux server with a Windows worker, or the other way round. Nothing in the bridge depends on
   both being the same.
4. **Almost nothing to set up.** From a bare computer to its first job: **one line, pasted once.** Everything
   else is Alcova's job. This is tested, not hoped for (see [The bootstrapping test](#the-bootstrapping-test)).

## For the person setting it up

1. In Alcova: Settings, Background work, **Add worker machine**, with a name. Alcova shows a line that works once and
   for ten minutes: `curl -fsSL http://alcova.example:8600/api/v1/work/join/K7Q4MX2P | sh`. Making it is the
   administrator's say-so, so there is nothing to allow afterwards.
2. On the other computer: paste that line into a terminal. It fetches the program from Alcova itself, so there is no
   separate download. Windows gets a line for its PowerShell instead: `irm 'http://…/K7Q4MX2P?on=windows' | iex`.
3. On each plugin's page, switch on the machines it may use.

Then, by itself: the worker keeps its key, offers to start with the computer, fetches the plugin and what it runs
on, downloads its models, and takes jobs. Background work shows each machine as **Setting up** (with what it is
doing, such as "downloading models, 60%"), **Ready**, **Working**, **Asleep** or **Needs attention**, with the
reason in plain words. Nothing has to be read in a terminal.

### Linux, Mac and Windows

Windows and Mac workers are **beta**: they are tried on GitHub's machines before each release, but little used on real ones.

| | Starts | Kept in |
|---|---|---|
| Linux | With the computer, as a user's service (systemd) | `~/.local/share/alcova-worker` |
| Mac, Apple chips | When its user logs in, as a login item | `~/.local/share/alcova-worker` |
| Windows, 64-bit | When its user logs in, without a window | `%LOCALAPPDATA%\alcova-worker` |

- None needs an administrator. Its log is in the system's journal on Linux, and in `worker.log` in that folder elsewhere.
- The program for another system than the server's is the one of the same version from Alcova's releases. The server
  fetches it when a machine first asks, and checks it against the checksum released with it. For a server without internet, or one that
  runs something that wasn't released, put it in the data folder as `programs/windows-x86_64/alcova.exe`,
  `programs/macos-aarch64/alcova`, `programs/linux-x86_64/alcova` or `programs/linux-aarch64/alcova`.
- A computer that works for another Alcova already isn't taken over: the setup line says so and changes nothing, unless
  `ALCOVA_WORKER_REPLACE=1` is set.
- Not every plugin runs everywhere. One that can't says so under *Needs attention*.

### Waking a machine that sleeps

A machine that isn't heard for two minutes shows as **Asleep or off**. If you know a command that wakes it, put it in
`workers.toml` in the server's data folder, under the machine's name as Alcova shows it:

```toml
["Upstairs"]
wake = "wakeonlan 00:00:5e:00:53:01"
```

- Alcova runs it when a job waits that only a sleeping machine can take, as the user the server runs as, with `sh`
  (or `cmd` on Windows). With Docker it runs inside the container, so what it calls has to be there.
- A command may take five minutes and should end without an error. If it fails, or the machine doesn't answer within
  two minutes, Background work says so and Alcova tries again after 2, 4, 8 minutes and so on, up to an hour. The
  jobs wait meanwhile and don't fail. A changed command is used at once.
- Nothing is woken while work is paused, or for a plugin that may also run on the server.
- The file is edited on the server only. The app shows that there is a command, never the command, and can't change
  it: otherwise whoever reaches the app as an administrator could run programs on the server.

### When a plugin can't start

A plugin's program can be missing, stop before it says `ready`, stay silent, or speak another protocol. That says nothing
about its jobs, so they wait and none fails or counts as a try. It works the same on the server and on a worker machine:

- No more of the plugin's jobs go to that computer for a while: 30 seconds, then 1, 2, 5 and 15 minutes, then half an
  hour each time. Other plugins and other work go on.
- Background work and the plugin's settings show one message: what went wrong, the last line the program wrote to
  stderr, and when it is tried again. So a plugin should end with a line that says what is missing.
- **Try now** (`POST /plugins/{id}/try`), a change of its settings or where it runs, and an update each try at once.
- A plugin with a `runtime` and a `setup` that nobody set up on the server isn't started there. A worker machine sets it
  up itself, and says which ones it couldn't.
- A machine that sleeps isn't woken for a plugin that couldn't start there, until one of those happens. It tries again
  when it is awake anyway.
- The pauses are forgotten when the server starts again. The jobs aren't.

A plugin that did start and then fails, crashes or takes too long on one job fails that job only.

### How busy they are

Under Background work, **Machines** shows this server and each machine that is awake: how much of the processor, the
memory and the graphics card is in use. They measure every five seconds and say it every ten; the processor and the
graphics card are averaged over the last minute. It is kept in memory only. A graphics card is shown when
`nvidia-smi` answers. A server in Docker shows the whole computer, not only its container.

### A machine that has the library itself

A worker fetches a job's files from Alcova. A machine that has the library too, such as over a network share, can read
them there. Say where in the same `workers.toml`, the path on the server first:

```toml
["Upstairs".folders]
"/mnt/videos" = "/media/videos"
```

- Several folders can be listed, and the closest one counts. On Windows a path is written with single quotes, as in
  `'V:\videos'`. The paths are the ones each side sees: with Docker, the server's are those in the container.
- The worker compares the file's size and a little of its start, middle and end with the server's. If they differ, or
  the folder is missing or takes over ten seconds to answer, it copies the file as before, and the job's line says why.
- Background work shows whether the machine finds each folder. A change is used from the next job on.
- A file there is only read. A plugin gets its path, as it does on the server, so sharing the folder read-only is best.

What can't be automatic is said plainly, never failed on silently:
- **A graphics driver.** Without one the worker says "The graphics card needs its driver" and works on the
  processor meanwhile.
- **Firewalls.** The worker only connects to Alcova, never the other way round, so usually nothing needs opening.

## The layers

### 1. Jobs: kinds own their inputs and results

Alcova defines what a job of each kind needs and how its result is checked. A plugin serves kinds its manifest
names, within its permissions. The first kind is the portrait clip of X10; the next is AutoSeek's moments.

| Part of a kind | Portrait clip | Moments (planned) |
|---|---|---|
| Fields of the job | `kind`, the photo's hash | `kind`, the scene's length |
| Files of the job | `photo` | `video` |
| Its result | `media: {file}` or `null` | `moments: [...]` |
| The check | The media helper's clip rules ([plugin-media](plugin-media.md#format-and-limits)) | Times within the video, labels, at most 1,000 |

The kind, not the bridge, knows any of this. A new kind needs only its two parts.

### 2. The channel: protocol 1, carried

The worker protocol stays as it is: `start`, `progress` (with `note` and `picture`), `cancel`, `result`, `error`.
Here it runs over a plugin's stdin and stdout. Between computers the same messages run over one WebSocket per
worker, which the worker opens to Alcova: progress, pictures and cancels arrive as they happen, and a worker
behind a router needs no open port.

A job is held with a **lease**. Every message renews it. A worker that sleeps, is shut down or loses the network
loses the job when the lease runs out: it waits again, and fails after three tries. Whatever the old worker sends
about it later is dropped. X12 tried this with plain requests and it held: a dead worker's job ran here 130 s
later, and late and second results were refused.

A worker keeps a plugin's program running between its jobs, so its models stay loaded. Before a job of another plugin
it stops that program: two sets of models seldom fit on one graphics card. A program that had no job for five minutes
is stopped too, on a worker and on the server: it would keep its share of the graphics card and memory from other
programs, and may keep the computer from going to sleep. The next job starts it again, which takes as long as loading
its models.

### 3. Data: named files, by hash

A job lists its files by name. The worker fetches each one by its hash, in parts and resumable, and keeps it in a
cache, so a model or a photo is sent once. A large file such as a scene's video is read in ranges, so work starts
before all of it arrived. The plugin gets local paths, made by the worker in its own system's form. The server sends a
path only for a folder that `workers.toml` says the machine has, and never one of its own.

What a job may have is what its grant says: `reads = ["scene.video"]` is that scene's file, and nothing else of
the library. Results come back the same way: files by name, then the plugin's result line, which the kind checks.

### 4. Code: plugins and their runtimes, delivered

The worker gets each plugin from Alcova, the same version as the server's, checked against its hash. A worker never
runs anything that wasn't installed and allowed on the server, and never something sent with a job.

A plugin that is off, or no longer picks this worker, keeps its files here. Ten minutes after it is uninstalled on the
server, the worker deletes them, with the models it downloaded.

A plugin says what it runs on, and the worker sets that up in its own cache, outside the system:

```toml
platforms = ["linux-x86_64", "linux-aarch64", "macos-arm64", "windows-x86_64"]
runtime = "python-3.11"            # set up with uv; "none" for a plugin that is one program
requirements = "requirements.txt"
models = "models.txt"              # file, hash, address and licence, downloaded from the sites the manifest lists
gpu = true                         # used when there is one; the worker says when there isn't

[command]                          # only when it differs per system
windows = "portraits.cmd"
```

A worker tells Alcova its system, processor and graphics card when it connects. It gets only the jobs of plugins
that support it. A Python plugin with ONNX models is the same everywhere; a plugin with a program of its own carries
one per system (`bin/windows-x86_64/…`), each under its own hash.

Of this, `runtime`, `gpu` and different files per system are there now. The last goes by their names: see
[Setting a plugin up](plugin-media.md).

When Alcova is updated, its workers update themselves to the same version, and their plugins with them.

## Trust

| | Trusts | Because |
|---|---|---|
| The server | Nothing a worker returns | Every result goes through its kind's check, as a result from here does |
| A worker | The server's plugins | They are pinned by hash and were allowed by an administrator. A worker's key is shown once, kept by the worker, and good for its plugins' jobs only |
| A plugin on a worker | Nothing | It gets the job's files and its own folders, an empty environment (on Windows the few variables it needs), and is stopped with everything it started |

Confining a plugin on its computer (files, network, memory) is as findings section 15 lists, per system, and matters
more on a worker: there the plugin runs next to someone's own files. Memory gets a cap, which section 16 showed a
need for: the soft smile held 4.8 GB.

## Any system

Nothing in the bridge depends on the server and the worker being the same: the channel is JSON over a WebSocket,
files are bytes by hash, and paths are made on the worker.

- **The worker is part of Alcova:** `alcova worker`, built for every system Alcova is, so nothing else needs
  installing. On Windows it stops a plugin with a job object, and a second process starts the worker again when it stops; on Linux and Mac with its process group.
- **What differs per system** is said in the manifest (above), never guessed.
- **What stays the plugin's** is running on that system: experiment 14's portraits need a Windows launcher and a
  bundled encoder, and PyTorch for the smile has builds with CUDA for Windows.

## The bootstrapping test

The promise is a test, in CI, on every system there is a runner for:

1. Start Alcova with the test plugin (a program of its own, and a small Python one), made-up library.
2. On a clean machine or container with nothing but the downloaded `alcova`: run the pairing line Alcova shows.
3. Allow the worker in Alcova. Without anything else, the worker sets the plugins up and finishes a job of each,
   and Background work shows the machine go from Setting up to Ready to Working and back.

It fails if a step needs anything else: a package, a path, an environment variable or a file edited by hand.

## Stages

Each is its own pull request, and everything works after each.

| Stage | Issue | What |
|---|---|---|
| 1 | [X12](https://github.com/mrx-31415/alcova/issues/101) (#119) | Kinds own their inputs and results; named files fetched by hash, in ranges; a worker that knows no kinds. The portrait clip is the first kind |
| 2 | [X13](https://github.com/mrx-31415/alcova/issues/121) (Linux done, over plain requests; the WebSocket and running here through it to come) | `alcova worker`; pairing with a one-time link; the WebSocket channel; status under Background work; running here through the same path |
| 3 | [X14](https://github.com/mrx-31415/alcova/issues/122) | Plugins and their runtimes delivered to workers, pinned by hash; models downloaded and cached; updates with Alcova; the bootstrapping test |
| 4 | [X15](https://github.com/mrx-31415/alcova/issues/123) | Confinement and memory caps per system; start with the computer (done); waking a sleeping worker (done, with a command of your own); a Windows worker for real (done on GitHub's machines); AutoSeek's moments as the second kind |

## Not in scope

- Running anything that isn't an installed, allowed plugin.
- Graphics drivers and CUDA: the worker finds them or says they're missing.
- Finding workers on the network, or spreading one job over several: a worker is added by hand and works on one job at
  a time.
