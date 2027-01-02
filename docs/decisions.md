# Decisions

What the tests and discussions settled, and why. Change them when there's a reason, but know the reason.

## Foundation
- **Licence:** AGPL-3.0-or-later. Version 1 has no code from Stash.
- **One file that needs nothing installed**, for every common system, with ffmpeg inside. Docker is a choice, not a must.
- **Rust server, SQLite only, one HTTP API, Svelte UI.** Design mattered more than language: most gains
  came from asking in parallel, answering from memory and sending less. Postgres was rejected because
  it doubles queries, search and migrations for a single-household app.
- **Filters are answered from memory, SQLite is the truth.** So every change goes through the API.
- **libav inside our own helper processes**, not the `ffmpeg` program. The price: building needs
  ffmpeg's headers, and a major ffmpeg upgrade means rebuilding.
- **Phashes stay fixed and bit-identical**, since shared databases depend on them.
- **The media library is only read, with one exception that is off.** An administrator can turn on a trash folder. Then files that can
  go, because their scene has the same or a better one, are moved to `.alcova-trash` in the folder of the library, on the same disk. They
  come back with one press, and are deleted only when someone empties the trash. Before moving and before deleting, the server checks on
  the disk that the file to keep is there and has its size, so a scene never loses its last file. Mounted read-only, nothing can be moved.
  Files that can't be read may go too, also a scene's only one, as it plays nothing. Each is tried again just before, and stays if it reads,
  or if it can't be reached or opened, since then nothing is known about what is in it.
- **Everything else only reads the media library.**

## Work in the background
- A durable queue with lanes per resource, priorities, leases and checkpoints. Everyone may always run
  one job per lane, so nobody blocks anybody. Playback cuts background work to one job per lane.
- Previews are made ahead. On demand only moves them to the front.
- The source of every value is recorded. Automation fills empty fields and never overwrites a person.
- Only certain matches are applied; unclear ones wait for review. What a service knew nothing of is remembered, to filter on. Unknown tags are counted, not created.
- **What makes a match certain** (the rules of the Scene Import plugin, which proved stricter than the prototype's):
  - The same MD5, if Stash had one. Then the same oshash with a length within 1 second. Then a phash within 8 bits
    with a length within 5 seconds. Only the strongest kind found is compared, and there it has to be the only one.
  - A phash doesn't count if the scene's own length disagrees: people report fingerprints for the wrong scene.
  - How many people reported a fingerprint never settles a tie. A single answer without such evidence isn't certain.
  - **Then the file name**, when the file itself isn't known. It's certain when studio, date, a performer or the title,
    and a length within 5 seconds all agree with one scene only. Less than that, or a service that gives no length, is a
    suggestion. A setting can limit names to suggestions or turn them off. (The plugin leaves names out; see
    [findings](findings.md#11-file-names) for why we don't.)
  - The evidence is checked again just before saving. A scene already linked to another one waits for a person.
  - The first service with a certain match fills in the details, the next ones only add their link. A scene stays
    in the queue until every service has answered, and can be asked about again later.
  - Performers known by a first name only are never added or linked on their own. Tags and studios are also
    recognised by their other names. Men are left off unless the setting says otherwise.

## Plugins
- **Two kinds, one set of rules (2026-12-19).** Most plugins are **WebAssembly components inside the server**:
  one file for every system, written in any language that builds components, calls in microseconds, and
  a sandbox: a plugin has only what the server hands it, and a failure, endless loop or memory hunger stops
  that plugin's call alone ([trial](../experiments/12-wasm-plugins/README.md), [numbers](findings.md#13-plugins-inside-the-server)).
  What needs native libraries, a graphics card or long work, such as recognising faces or picking covers with a
  model, is a **process the server starts and watches**, as below. Both describe themselves with the same
  manifest and interface as data, and both are limited the same way.
- The interface between them is written in WIT, from which each language gets its own library. Native
  libraries loaded into the server (a DLL or `.so`) were ruled out: Rust has no stable interface for them, one
  crash takes the server down, every system needs its own build, and they can do anything the server can.
- Processes are long-lived, not a program started per request, talking plain JSON lines.
- **Replaceable parts are slots with one provider, chosen by the user.** Installing never takes over a
  slot, and the built-in way is always the fallback.
- **Interface described as data** (badges, actions, forms, settings), drawn by each client. Meanings
  such as "good" or "bad", not colours, so themes keep working.
- **Vectors of videos are in Alcova's own files, without a vector database (2026-12-26).** Plugins make them, Alcova keeps and
  searches them, so searching works while a worker machine sleeps and hidden scenes are left out before anything is compared.
  Comparing every vector took 9 ms for 262,000 frames on eight threads, and 158 ms for 4.4 million (the same ones, 17 times).
  Qdrant would be a second program to install, secure and back up. An index can come behind the same requests if
  a larger library needs one ([how](v1/visual-index.md)).
- The server makes a plugin's changes, limited to the scene it was asked about.
- No public index before there is a sandbox. **Alcova's own plugins are the exception (2026-12-26):** their lists are
  built into the program, so they can be found without editing a file. Nobody else can add to them, installing one is
  an administrator's choice, and `built_in = false` in `plugins.toml` leaves them out.
- **Sources are named on the server, never in the app.** A plugin that is a program can do what the server can, so
  whoever can add a source can run programs there. With signing in off that would be everyone on the network. The app
  installs, updates and removes only what those and the sources in `plugins.toml` list, as with the commands in `workers.toml`.

## Metadata
- **Our own scrapers are data made by clicking**, never code from someone else.
- The old community scrapers aren't supported. Details come from stash-boxes and from our own scrapers.
- **What can be worked out isn't tagged.** Age and body groups come from the performer's own facts. The tags a
  Stash plugin made for that are left behind in the move: they were partly out of date, and most performers
  ended up as "medium".
- The extension works from the user's own browser, slowly, and stops at any human check. No tools for
  getting around blocks.

## People and keys
- **Several people from the start in the data and the API, few screens in version 1.** Adding an owner to
  ratings and history later would touch the schema, every query and every client.
- Shared: files, titles, tags, performers, markers, covers. Personal: plays, resume points, ratings,
  favourites, saved filters, settings.
- The server knows who is asking from the sign-in. Requests never name a user, except in administration.
- **Ratings are personal** (decided). Those from Stash go to the person who does the move.
- **Sign-in can be off when there is only one person** (decided). Every request then acts as that person.
  Adding a second person requires setting passwords first. Without sign-in the server still refuses
  requests that other websites make through the browser, and warns if it can be reached from the internet.
- Two roles: administrator and member, where a member may or may not edit the library.
- **Libraries, not personal copies** (decided). A library is a named set of folders, seen by everyone or
  only by chosen people. A private library is one that only its owner sees. Titles, tags and performers
  stay one shared set, so nothing is scraped or corrected twice.
- What someone may not see must not show anywhere: lists, counts, suggestions, performers and tags found
  only there, covers, jobs, plugins' answers. So access is applied in one place, below every query. In the
  index it is one more bitmap per library.
- **A mood uses the same place.** It is a filter that someone gave a name, and the scenes that fit go on the `Viewer` with the
  libraries. It is a choice, not a lock: it limits what is listed, while one thing that is asked for is still shown.
- A scene with files in several libraries is visible to anyone who can see one of them.
- The in-memory index keeps personal columns per person, and cached results are per person.
- **People** sign in with a password (stored with Argon2id) and get a session that can be ended. A TV shows
  a code that is confirmed on a phone.
- **API keys** are for scripts: named, many per person, limited to read, edit or administer, with an optional
  end date and a last-used time. Shown once, stored only as a hash, with a recognisable start (`alc_`).
  A key never allows more than its owner may do. It goes in a header, never in an address.
- Other players get a signed link to one file that expires.
- **Plugins** get their own key when they start, limited to what their manifest asks for and the user allowed.
- **Keys for other services**, such as StashDB, must be readable by the server. They live in a separate
  file only it can read, outside the database and its backups. The interface can replace but not show them,
  and plugins never see them.

## Look
Three directions were tried with a real library; this is what was chosen from them.
- **Dark by default, with a light version.** The main theme is Aurora: night blue, with the green and violet of northern lights as small accents. Covers bring the other colours. The first look, deep petrol with lilac, stays as a theme. Its id is still `alcova`, as theme files are based on it, and what a theme leaves out comes from it.
- **Archivo** for everything, in its condensed cut for headings and names. One font file, served locally.
- **Collections** are scenes that belong together, such as a series, in an order of their own. They are everyone's, and
  whoever may edit changes them, like studios and tags. One isn't put inside another. Groups in Stash stay there for now.
- **Custom fields** are shown on scenes and performers, with the type they have: a number is one only if it is written like
  one, and a text that looks like a number stays text. Changes stay here, as the sync with Stash doesn't cover them.
  The next part starts by itself only while someone goes through the collection, and says so first. A chosen picture is the
  cover of a scene in it, so nobody sees one of a scene that is hidden from them.
  They are filtered on like any other field: more and less for one that holds only numbers, words for the rest.
- **Captions** are files beside the video with its name, looked for when it is played, so a file put
  there later is simply there. A scan only notes which videos have some, to filter by it. Those inside a video file aren't shown yet.
- **Scene cards** show studio, date, title and performers. No tags: they made the cards heavy.
- **Themes** (Settings, Look) are chosen per device, apart from dark or light. Each has three accents: the main one, a
  second for moments and a third for ratings; the last two never sit behind text. A theme may also change corners, the
  bar's glass, heading width and glow, a backdrop glow or grid, and the font, but never where things are: card layouts
  are a setting of their own. Status colours are named by meaning (`--good`, `--warn`, `--bad`, `--info`).
- **Touches** live in `touches.css`, follow the theme and stop when the device asks for less motion. A scene or performer page takes a blurred wash from its own picture, never in SFW mode or High contrast. A card rises a little under the mouse or keyboard focus, gets an accent ring and says what it holds. The page colour is painted by `html` only, so backdrops behind the content (`z-index:-1`) show. While background work runs, the logo breathes and leads to the jobs, in place of a separate icon in the bar. A list's first load shows shimmering placeholders after a third of a second; empty lists draw the arch in line above what to do next, and only once the list has answered. People without a photo get their initials on a tile in one of the theme's colours, always the same one, with the arches faint behind. Film grain is a backdrop a theme can set (`--grain`). It has one faint speck for each pixel of the screen, made in `lib/grain.ts`: the first one, a filter with larger and stronger specks, looked crude. Hearth, Monolith and Ink wash have soft light instead: wide faint glows in their own colours, with a hint of that grain.
- **Corners** come from the theme: `--r` for cards and panels, and `--rs`, its ratio to 12 px, multiplies every other fixed rounding (buttons, fields, menus, the top bar). A new rounding is written `calc(Npx * var(--rs))`.
- **Your own theme** is a small file on the device, made with pickers or by hand. It is checked whole before it is used: plain colours, numbers in a range, words from a list, and a warning, not a refusal, when text is hard to read on its background. A broken file changes nothing. ([Findings](findings.md#19-your-own-theme)) A device keeps several. What a newer version added to the file is left out and said, not refused, so shared themes keep opening in older versions.
- **Shared themes** (Look, More themes) come from one public list, [alcova-themes](https://github.com/mrx-31415/alcova-themes), where a bot checks each with this app's own code. The server asks for the list, only when someone opens it and at most every ten minutes; the browser never goes there, and every file is checked again before it is used. Share opens a filled-in form there: Alcova sends nothing itself.
- **The phone app shows the web pages.** An app with screens of its own was built first. It lacked much of what the web app has, and would have needed every change twice. So the pages come from the server, and the app adds what a page can't do: finding the server, signing in with the app's own token, the lock, Android's Back, full screen, and its own updates.
  A page asks it for little, in `lib/phone-app.ts`. Other websites open in the browser. When Android stopped the page meanwhile, a picture of how it looked covers it until it is drawn again. That picture only stays in memory, and lies under the lock.
- **The TV app has screens of its own**, as a remote needs its own controls and a TV plays more kinds of video through Android's player. It looks like the web app: the font, paintings, theme colours, corners and heading widths are the web app's own files, read when it is built. The paintings stand still.
  A plugin's page is drawn from its blocks. A block the app is too old for is left out, and the rest of the page is there.
- **A lock in the apps** is a code, or on a phone also a pattern, asked for whenever the app comes back. It is kept on the device as a salted hash, and wrong tries wait ever longer. The list of recent apps shows no picture of it.
- **The apps look for their own updates**, as people install it by hand. Once a day it asks GitHub for the latest release, and sends no more than any visitor does: no version, no server, no token. It can be turned off. It downloads only
  when someone presses the button, checks the file against the sum GitHub gives, and Android asks once more and takes only the same key. The server isn't involved.
- **Card layouts** are their own choice under Look, apart from colours: text below, on the picture, a glass label, big first, a list, a picture wall, a storyboard or a table. The storyboard cuts its frames out of the sheet the timeline already has, so it makes no new files, and asks for a sheet only when its card comes near. No theme changes it: up to 0.4 each suggested one, so trying a theme for its colours also moved everything around. They change only scene grids, by `data-cards` on the page; strips of cards keep the text below. Text on the picture is the first choice. Performer and studio lists follow the layout where it fits them (on the picture, glass, list). **Size** (small, medium, large) is a choice of its own: it scales the width of a column in scene, performer and studio lists. Phones start at large, bigger screens at medium.
- **Backdrop** is one more choice under Look: plain, film grain, scenes with depth (aurora, sunrise, window, arches, ridgelines, swell, prism, spiral, contours, and those below), or large flat shapes: soft light, a gradient, facets, layers, rings, beams, silk, bokeh, halftone, a constellation. A theme can name one (`backdrop` in its file); otherwise it shows its own glow, grid or grain. The shapes are large, drawn by the app from a fixed seed in the theme's colours, and stay close to the page's own colour so text on them is readable. Small repeating patterns (dots, lines, waves) were tried and looked dated. The scenes are planes (`lib/planes.ts`) that shift a little as the page scrolls, not on a TV or when the device asks for less motion. Aurora is Alcova's own: northern lights over the whole sky with nothing in front, as an arch cut them off (`lib/lights.ts`). They wave, fold and curl slowly, in a small canvas that is stretched, about 24 times a second, and stand still on a TV, when the device asks for less motion and while a video plays. Sliding finished pictures past each other was cheaper, but too subtle to see. A narrow screen gets all of them, closer together. Text right on them gets an edge in the page's own colour. Over any backdrop, panels are glass (`--pane`): translucent and a little blurred, as sharp stars between the letters were hard to read past. Tiles are not blurred, as there can be hundreds, and nothing is on a device that turns out slow with it. In light mode the theme has a sunrise instead, as a night sky looks odd on white: long clouds lit from below that drift as slowly, with colours of its own rather than the accents, which turn grey in a pale sky. Window is the view from inside an alcove, through its arch, at the stars. Arches is the alcove from outside. A shape has one of the accents, as opposite ones turn grey where they mix, and a narrow screen shows the part that matters. Most themes show what they are named after (`lib/scenes.ts`): an old forest with tall stems, after John Bauer, for Forest, marble for Onyx, slabs for Monolith, the phases of the moon for Midnight, dunes for Amber, and so on. Such a pair is what makes a theme feel whole, so a new theme gets a scene of its own rather than sharing one; patterns that fill the page, such as fish scales, were tried and distracted. Drawn objects, such as a fireplace, palms or coral, looked neither simple nor finished, so a drawing here is light, depth and one large shape (`lib/lands.ts`), and what needs more is a painting (`lib/paintings.ts`, `src/backdrops`). Every theme but Night drive and High contrast has one by default; the drawings stay in the list. The paintings are made with an image model, each in a dark and a light version. They are flat and soft on purpose: glossy, textured or three-dimensional ones looked cheap, and detail draws the eye from the page. Each has a composition of its own, as hills in front and something small to the right in all of them became a pattern. They are in layers so that they still have depth: cut below a ridge, where a layer only moves up over what is behind it, or painted on their own, as leaves, trunks and branches are. Between them lie the live lights of Aurora, its clouds at sunrise, constellations, sparks and the glow of a fire. All of that stands still on a TV, when asked for less motion and while a video plays. A veil in the page's own colour lies over the top and the left, where text is right on them. It is a tint and not transparency, which took a quarter longer to draw. A painting keeps its own colours in every theme, and has only strength, movement and mirrored to adjust. In light mode the accents are dark, to be read as text, and turn grey in a pale picture, so there the backdrops have brighter colours of their own (`.behind` in `touches.css`), as they have for lamps, moonlight and mist. Each can be adjusted: another drawing, how many, one trait of its own, strength, movement, which accent leads, mirrored. These are whole numbers (`lib/tune.ts`), kept on the device for each backdrop, or in a theme file under `[backdrop]`, so a shared theme can carry them without carrying a drawing. Adjusting makes the backdrop the person's own pick, so a theme changes nothing they set.
- **Photos are plain rounded rectangles.** Arches were a nice idea and looked worse. The arch stays in the logo.
- **The logo is the arch drawn as an A**, with a crossbar across its opening and a soft sheen at the top. It takes the
  accent of the theme, so it changes with it. Chosen over portals, bands and monograms because it reads at 16 px.
- Filters stay open at the side on wide screens and are a sheet on phones, which have a bar at the bottom.
- **Two kinds of search.** The one at the top of a page searches that page. "Search everything", at the bottom on
  phones and Ctrl K on a computer, covers scenes, performers, tags and studios. Names rank above aliases.
- **Going through a video with a finger** has two ways. The line below the video is for far, and a wheel around where the
  finger was put down for near: ten seconds a turn in the middle, 45 around it. Both show the frame as large as the
  video. A third, faster circle was larger than the video on a phone. Sliding with several speeds and a grid of pictures
  were less exact or slower. The page doesn't scroll from the picture. Frames come from a helper that keeps the file open.
  A fine turn asks for frames `near` a place: the helper decodes on from where it is and keeps some it passed, for turning
  back. The nearest keyframe alone was up to ten seconds off.
- **A moment's start and end are set the same way**, with the wheel on the picture and a line below it, for whichever of the
  two is chosen. Buttons for fixed steps took many presses and showed nothing on the way. For a keyboard or a remote the picture and the line are two sliders, a tenth of a second and a second a press.
- **On a computer** a mouse turns the same wheel, and two fingers slide sideways on a touchpad, where holding a button while
  turning is awkward. Its speed sets how far it goes. Up and down stay with the page. It follows the scrolling of the
  computer, so to later is where a page would go right.
- **A faint wheel shows that there is one**: on the picture where a moment is set until it is touched, and in the player for two seconds after
  a press pauses it, three times at most. Turning it twice ends it, in each place by itself. Nothing about it can be pressed.
- **Every filter list can include and exclude.** Tap a name to include it, the minus to exclude it. Tags and
  scene performers can mean all or any of the chosen ones. Studio, cup, hair and country always mean any.
- **A scene's page** is the player first, with title, rating and performers (and their age then) beside it, or
  below it on phones, where the player stays in view while scrolling. Then markers, text, tags, file, and more
  with the same performers.
- **Own player controls**, since browsers' own can't show markers on the timeline. Two taps at a side skip 10 seconds.
- **Tags on a scene are grouped by their outermost parent**, rarest first. Groups of one or two share a last line.
- **Going back returns to the same place** in the list, with everything still loaded.
- **Marker pictures** take 0.3 to 0.5 s each when made one by one, so make them with the other pictures of a file.
- **What is chosen is always listed at the top of the filter panel**, and above the results.
- **Combined filters are sets with "or" between them.** Within a set everything has to fit. Numbers have a from and a
  to. This covers what people ask for without brackets or a query language.
- **Markers are called moments in the interface.** The database and API keep "markers".
- **Moments play by themselves when in view**, with a switch to show pictures only (then they play under the mouse).
  Off from the start for people who ask their device for less motion or less data. The picture stays until the clip
  moves, and at most four load at a time. A clip is 6 silent seconds, 480 pixels wide: about 150 KB and 1 s to make,
  3 per second with four at once. All 63,717 would be about 10 GB and 6 hours, so v1 makes them as a background job.
- **Cup and hips have a from and a to.** Cups are compared by step, so DD and E count as the same size, and so do DDD
  and F. The band is left out here; the breast size groups include it.
- **One editor for scenes and performers, which lookups fill in.** Empty fields are filled and marked with where the
  value came from, each with an undo. Where a value exists, the other one is offered beside it, never put in.
- **What a scan does with new files is a setting**, shown under Metadata and on the New scenes page: add details when
  the match is certain (the start value), look them up but ask first, or only list the files. With the last two,
  all or some can be looked up and added in one go, and that can be undone in one go.
- **New scenes have their own page** with three parts: which one is it, nothing found, and filled in. Only the first
  two need a person and are counted in the menu. Choosing can be undone.
- **New performers on a scene** are shown with what was found about them: add with details, add the name only, use
  someone already there, or leave out. Their details can be checked first without leaving the scene.
- **Performers can also be added on their own.** That starts with the name and shows who is already in the library
  first, so nobody is added twice.
- **Several can be handled together** on Scenes, Performers and New scenes: find details, edit, or take the first
  suggestions. Also everything a filter gives. Finding asks which fields, and whether to replace what is there; what
  a person typed is always kept. Each run can be undone as a whole.
- **What is missing is a filter** on performers, and everyone it finds can be looked up at once.
- **SFW mode is built in** and reachable everywhere: the top bar, the menu, the player and Alt+S. It covers pictures,
  videos, names and tags, turns the sound off, keeps titles out of the browser tab, and all open tabs follow. It's a
  choice of the device, set before the page is drawn, so nothing shows first. It hides what is on the screen; it is
  not a lock.
- **Settings are in three parts:** yours, the library, and the server (the last two only for administrators). Each page
  says whom it counts for: this device, all your devices, or everyone. A page that moves keeps its old address. They are described as
  data, so one search finds them all, and plugins' settings can join. Phones show the list first, then one part.
- **The menu is grouped by what a line is for:** pages to browse that the bar has no room for, one line for each plugin
  under its own name, Library (new scenes, health and changes, as tabs), and a strip of quick settings that leaves
  the menu open. A tag shows its scenes, or its moments. Counts include the tags
  below it. Fake or natural is a fact of its own beside the measurements.
- **Pictures come in three widths** (480, 960, 1440), and the browser picks one for the screen. The prototype's
  single 480 looked soft. As WebP a cover is about 18, 49 and 72 KB, so all three for 24,000 scenes take about
  3.5 GB. Make 960 ahead and the others when first asked for.
- **Nothing blinks.** The old results stay until the new ones and their first pictures are ready (at most a
  quarter of a second), and items that are in both stay in place.

## Version 1
In: complete move from Stash, automatic library, metadata from stash-boxes, clicked scrapers and Stash,
performers (including age now and at the scene, and measurements), scenes page with search and filters,
hand editing, watch progress, backups, setup without a config file, a proper modern theme.

Proposed for later: public plugin index, pages for groups and images, TV app, hardware conversion.

The move must copy everything, even what has no page yet. The prototype doesn't copy: performer
details, photos, links and aliases; scene links and custom fields; single play dates; groups, images
and saved filters.

Suggested order: move from Stash, design and theme, performers, metadata review and scrapers, setup and
release.

## Looking for new files
- **A scan never deletes.** Files that are gone are marked, and a person decides. An empty or missing folder is taken for a disk
  that is off. When over a fifth of the files (and more than 50) are gone, nothing changes until someone confirms it.
- **Every five minutes is the default**, as a scan where nothing changed costs a fraction of a second. After a move from Stash it starts
  as "never": Stash's list of names to skip isn't in its database, and those files would all show up as new.
- **Duplicates** (Library, Health) are three different things: the very same file, videos that look alike and are as long, and
  those that look alike at another length, which are often a cut version. They are never mixed, and a file someone can't
  see never makes another look like a copy. Which to keep is a suggestion: the best picture first, then the smaller file
  if they are about as good, then the scene with the most filled in. Alcova doesn't remove video files.
- **Making one scene of duplicates** keeps what the scene that stays says itself, and fills in or adds the rest. Someone's own
  rating of it counts over that of the other, plays are added up, and a moment both have at the same second is there once.
  The whole scene that goes is kept with the change, so undoing it brings back every row. Only scenes in one library and of
  the same length can be merged. In a connected Stash both stay: the one that went is no longer in step with it.
  Files that a merged scene has too many are listed under "Can go", for a person to delete.
- **Performers there twice** (Library, Duplicates) are found by an entry at a database that both are tied to, or by the same full
  birthday and the same name, also when it is another name of one of them and no database has a page for each. What is only
  another name of both says nothing: many share a first name, and sisters can go by one name as two. A shared full name with
  one birthday unknown is listed last. The one that stays keeps what it
  says itself, as with scenes, and undoing brings the other back whole. In a connected Stash both stay, and both are the one
  performer here, so a sync neither changes their scenes nor brings anyone back.
- **A database can have one person twice**, so another entry with the same name and full birthday is asked about, not added.
  A run over many scenes has nobody to ask, so it takes the one who is here.
- **The same file twice is one scene within a library, and two across libraries.** Otherwise one library would tell about another.
- **Previews are made ahead**, when a file is new. About 9 seconds of film and 1 MB each.
- **Playing comes first.** While someone watches, one file at a time is read, with a quarter of the processor.
- **Videos are read in a separate process**, so a damaged file can't take the server down.

## Name
**Alcova** (al-KO-va), Italian for alcove, for now. Vitrine was hard to say and Velvet too crowded. On a
quick look in December 2026 the name was free on crates.io, npm and PyPI, with `alcova` taken on GitHub
but `alcova-media` free. An AI company uses `Alcova-AI`. Not a trademark check.

The extension still has its old internal id, because a new one would count as a different add-on. Change
it before signing the first version.

## Settings are a file (2026-12-18)
The server's settings live in `config.toml` in the data folder, not in the database, so they can be edited while Alcova is stopped, kept in a backup or in git, and read by people. Alcova writes to it when a setting changes there, keeping comments, and uses changes made elsewhere within a few seconds. A file with a mistake is refused and the last good settings stay. Keys stay in `secrets.toml`; libraries, people and whether signing in is asked stay in the database, as they belong with the data.

**Files Alcova makes can be kept elsewhere.** `[folders]` in `config.toml` says where, together or by kind, and Alcova moves them itself. Files are copied, then used, then deleted from the old place, so stopping or a crash loses nothing. A hidden file in the folder says whose it is, so a network disk that is off isn't taken for an empty folder. The database never goes there: SQLite's locks can't be relied on over a network. Plugins stay too, as their Python environments don't survive a move.

## Tags are matched with StashDB's whole list (2026-12-19)
StashDB's tags have no tree, only a group and a category. Alcova reads each service's whole list of tags (a few thousand, about
30 requests) when a key is added and then weekly, and keeps it, so that unlinked tags can be matched by name and other name
without asking again. The tree on the Tags page shows the group and category on top and the library's own tree inside them.
Tags that may mean the same are found by rules: the same name in other letters or plural, the same tag on a service, or one name
with a word such as girl or sex added. A language model was considered and left out for now: the services' other names do most
of it, rules are instant and never wrong in a hidden way, and a model would be a large download on every system.
Body shapes follow FFIT, and height groups StashDB's Height category, by gender.

## Moments have their own page, filtered like scenes (2026-12-19)
A filter on tags means the moment's own tags; everything else (performers, studio, a performer who fits) is about the
scene it is in, so the scene panel is reused as it is. Each moment shows a picture and plays a few silent seconds while in
view, at most four loading at once, off with reduced motion or when saving data. Stash's files in `generated/markers` are
used where present; Alcova makes the missing ones in the same pass as a scene's other pictures, into
`cache/moments`, and clips only when previews are made. Scenes and moments keep separate filters.

## Services without tag categories are only linked to (2026-12-19)
ThePornDB's tags have no categories, other names or tree. Only services whose tags have categories, such as StashDB and
FansDB, decide names, merges and categories when tidying. The others get their own group of links, so what is found there
lands on the right tags, and linking to them never renames a tag.

## A file Stash made that this program may not read is missing (2026-12-19)
Stash's files can be on a share where only root may read them. The list of them made at start skips those, by their
permission bits (opening each over a network disk took minutes), and logs how many. They are made again like missing ones.

## Connecting to Stash starts with a whole copy made like the move (2026-12-21)
The first copy from a connected Stash reads its database file when Alcova may, and otherwise its web API, which is written into the
shape of Stash's own tables. Both then go through the move's mapping and its comparison of every value, so there is one way from Stash
to Alcova. The checked copy is added to the library in use in one transaction: folders inside a library here keep their scenes, matched
by place and then by oshash, and only get what they lack. New things keep Stash's numbers where those are free, so a copy into an empty
Alcova is the same as the move. Each item remembers its Stash id for keeping both in step later, and the copy is one run that undo takes
away as a whole.
Without access to Stash's files, Alcova asks Stash for a backup of its database and downloads it, rather than reading everything
through the web API: the backup is Stash's whole database at one moment, so the copy is checked against the very file the move
reads. The web API is only for a Stash that can't make one.

## Keeping in step with Stash compares each field with what both last agreed (2026-12-21)
Each sync reads all of Stash the way the first copy does, through the same mapping and the same comparison of every value, rather than
asking Stash what changed: Stash keeps no reliable record of edits or deletions, and one way in means one set of rules. Items stay
linked by their Stash id. For each linked field Alcova keeps the value both sides last agreed on. Only Stash changed it: it comes. Only
Alcova changed it: it stays, ready to be sent back once Alcova writes to Stash. Both changed it: neither is overwritten and someone
chooses. Choosing either side makes Stash's value the agreed one, so the question doesn't come back. A tag or studio renamed in Stash to
a name taken here is a choice too. What is gone from Stash is marked, like a missing file, and never deleted. Plays and Os are events
with a time, so only those newer than the last sync come, and plays on both sides all stay. A sync with no change writes nothing, and
one that stops halfway keeps nothing. Each sync with changes is its own run, so it can be undone without undoing the copy.

## Sending to Stash checks each change against Stash first (2026-12-21)
Sending changes back follows the protocol tried in [findings](findings.md#17-sending-changes-back-to-stash): Stash can't make a
write conditional, so each change is read from Stash just before it is written and written only while Stash has the value both last
agreed on, journaled first and read back after. It starts off and is turned on after a dry run. It runs after each sync, so what
Stash changed too is a choice by then. Linking a library in use must not push its own old values into Stash, so where Alcova had a
value of its own when an item was linked, that value is kept beside the agreed one and sent only once it changes here, or is chosen
over Stash's. Lists send what Alcova links and keep the rest of Stash's list, such as tags left behind at the copy. What was sent is a
run under Changes; undoing it changes Alcova back, and the next turn sends that like any change, so undo never writes to Stash by
itself. Creating and deleting items in Stash wait for their own confirmed step.

## Moving for good copies what Stash made before it ends the connection (2026-12-27)
Alcova shows previews, timelines and pictures of moments straight from Stash's `generated` folder where it has none of its own. They
go when Stash does, so moving for good offers to copy them first. The key is forgotten and syncing ends only when every file is here:
a full disk, or a Stash folder that can't be read, leaves the connection as it was. A single file that is gone is only counted, as
Alcova can make its own. Stash's ids and the values both last agreed on stay, so connecting the same Stash again carries on instead of
copying everything twice. Syncing is off then, because Stash may have changed a lot. What still differs is shown before, not refused:
someone who is done with Stash may not care. Clips of moments are the exception to copying: Alcova makes its own unless told to copy, so
the library ends up as if it had been set up without Stash, with one length for all. Stash's play until each new one is ready.

## Moving from Stash's database file is the same copy, without an address (2026-12-29)
For someone whose Stash is gone, the setup was going to run the command line's move as a job of its own. The copy already reads the
same file through the same mapping and comparison, can be stopped and undone, and keeps Stash's ids. So the setup only got a way to
choose the file, and there is one kind of copy. The file is looked for where Stash and containers keep it, for a few seconds, and only
read. Stash's kind of database can't be opened in a folder shared read-only, so there it is read as it stands, unless changes still wait
in a file beside it: then it says to stop Stash first. The command line stays for moving without a browser.

## Stash's covers and photos stay where they are until Alcova moves for good (2026-12-27)
The copy used to ask Stash for a backup with every picture in it. Stash says nothing until such a file is ready, which takes a large
library very long, and nothing could be used before. Now the copy asks for the database alone, and is done in the time that takes.
Stash names a picture after what is in it, as Alcova does, so while the two are connected Alcova shows it from Stash's `blobs` folder.
Only small versions are kept. The folder is looked for in likely places and told from an old copy by Stash's newest pictures. Where
it can't be read, pictures are fetched one by one after the copy. The price is that a picture is gone here when Stash deletes it, or
its disk is off, so copies can be chosen from the start, and moving for good always makes them before the connection ends. A picture
Stash answers it doesn't have is cleared on both sides of the comparison, so it is never sent back as a change; a refusal or a lost
answer clears nothing. A connection from before this keeps its copies. Sending both ways can be chosen before the copy only for an
empty library: everything in it then came from Stash, so there is nothing for a dry run to show.

## What Stash skips is skipped here too, as names where that says the same (2026-12-28)
A library copied from Stash was looked through right away, and every file Stash had been told to skip showed up as new, such as the
originals kept beside converted videos. The copy now takes Stash's patterns along before the folders are here. Most only look at the
end of a name, so they become names in Alcova's own list, which people can read and change. A pattern is turned into names only if
they leave out the same files: what looks at the whole path stays a regular expression, in a setting of its own shown below the
list. Those are tried on the path as Stash knows it, because a pattern may start with a folder that is called something else here.
Names also fit folders, where a pattern for the end of a file's name doesn't; a folder named like that holds the same kind of files.
Stash's database file doesn't have the patterns, so that way asks to name them by hand.

## What Stash made is found and used from the start (2026-12-27)
Stash's `generated` folder could only be named in `config.toml`, so a library set up in the browser queued every scene to be made
again, though Stash had nearly all of it. The folder is now looked for beside Stash's pictures and under the name Stash gives it,
and told by a few scenes' files being in it: one is enough, as Stash doesn't make them for each. After the copy it is listed once,
many files at a time, and only the scenes that lack something are queued. That, and asking for the size of each cover, can take
minutes on a network disk that has other things to do, so both are work of their own while the library is in use; the copy itself
tries a few covers. Stash names what it makes of a moment by the whole second. For a moment from Stash that starts in between,
those files count too, if it is the only one in that second. Any other gets its own, so two moments never show the same picture.
`config.toml` still goes first. The folder keeps being used after moving for good without copying, as the one in `config.toml`
was.

## Stash is read while its owner still looks at what was found (2026-12-28)
Reading and checking a large library takes most of the time of a copy, and depends only on which folders come along and what they
are called here. So that starts as soon as every folder is known. Nothing of it is in the library before **Copy my library** is
pressed. Another choice throws it away, and so do five minutes without one, as Stash goes on meanwhile. What happens after the copy
doesn't change the copy, so it is asked while that runs, and arranged whenever both are there. Moving for good chosen afterwards
first syncs once more, so what changed in Stash in between isn't left behind.

## A Stash nearby is found by asking, not by scanning everything (2026-12-28)
Stash doesn't announce itself, but it answers one harmless question on its usual port, or refuses it in a way of its own. The setup
asks this computer, the names Stash has where containers run, and the addresses this computer talked to already. Looking further
waits for a press, because trying a whole network can set off alarms. Even then only the 254 addresses around each known one are
tried, at most eight times: a computer remembers about a thousand neighbours, and trying a large network at once would push out
those it needs. Only private addresses are tried, and none can be given from outside.

## Keys for databases come over from Stash, but only when asked (2026-12-28)
Stash gives its keys for StashDB and others to whoever may administer it, so Alcova can use the same ones. They go from Stash to
this server and to the database they are for, never to the browser, and one that doesn't work isn't kept. A key Alcova has already
stays. Stash's database file doesn't hold them, so without a connection they are typed in. Before the setup asked what happens
with new videos, no database is asked about any. What was found by then goes by that choice.

## Tags a library lacks come with the scenes that have them, if one wants that (2026-12-28)
Tags are a library's own words, so by default a lookup only uses those it has. In a library without any, no scene would ever get
one, so there the setup turns on adding them. They come one by one with the scenes that have them, each tied to its database.
A database's whole list would put thousands of tags in the filters that no scene has. If two tags here go by the same other name,
nothing is added, as nobody knows which is meant. Undoing the details takes tags away again that nothing else uses. A library from
Stash has its tags, so there it stays off.

## The setup offers one plugin, and asks before anything is fetched (2026-12-28)
Auto Seek is what most libraries gain from at once, so the setup shows it, turned off. Turning the switch only shows what the plugin
may do. It is fetched and turned on by one press that says both, as in Settings. Where it runs comes next, because on a processor
an hour of video can take longer than an hour. The speed test goes on while the setup does, and what it suggests is taken when it
ends, as nobody chose anything else yet. A server without internet says that the list can't be shown, and goes on. Previews are
made as soon as it was chosen which, so they no longer wait for the steps after that.

## The tour points at the real page (2026-12-28)
It lights up the controls themselves instead of showing pictures of them, so it can't go out of date without a test noticing. What
is lit can be tried where that is harmless, and SFW mode is put back afterwards. It is offered once, when the setup is done.

## The code for a phone holds only the address (2026-12-28)
It is made in the page, so no other site learns the address. A picture of it lets nobody in: a phone signs in as any other device.
Opened as `localhost`, the page has no address a phone could use, so it says that instead of showing a code that can't work.

## The tree of folders is counted beside the scan, and only in memory (2026-12-28)

Scans that go through everything draw the folders, so one sees where the videos are and which folder is empty or can't be
read. Listing every path would be a flicker at thousands a second, and too much for a page. So the server counts per folder,
five levels deep, and gives the page the largest twelve with seven in each. Quick scans only see what changed, so they leave
the tree as it is. It is gone after a restart, and the setup then shows its wall of covers instead.

## Pages explain themselves when there is something to show (2026-12-28)

The setup had a practice for uncertain matches, with made-up films. It felt like a lesson in the middle of choices, and came
long before anyone needed it. Help with a page is now offered on that page, the first time it has something to show, and
points at one's own things. It never starts by itself, is offered once per person on whichever device, and a **?** starts it
again.
