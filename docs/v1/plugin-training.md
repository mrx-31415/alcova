# Training a plugin's own model

Built. A plugin can train a model of its own on the computer it runs on. That takes hours and can always wait, so it is
the last in the queue and makes way for anything else that computer has to do.

```toml
adds = ["training"]
gpu = true
```

An administrator starts it under Settings, Plugins, where it also says how far it is. It is under Background work like
any other job. Nothing starts it by itself.

To train on a worker machine, the plugin has to be set to work there, and that machine has to be chosen for it. Until
then the training waits, and its `held` says `no_machine`. The machine fetches the plugin's current files before each
turn.

## A turn

```json
{"type":"start","job":"job-3","input":{"kind":"training","store":"/abs/store","out":"/abs/out/job-3/"},"settings":{}}
{"type":"progress","job":"job-3","done":0.31,"note":"Step 750 of 2,400"}
{"type":"pause","job":"job-3"}
{"type":"result","job":"job-3","more":true}
```

- `done` counts all of the training, not this turn. It may not go back within a turn.
- **On `pause`** it saves what it needs to go on in its store, and answers `"more": true` within two minutes. The job
  waits for its next turn, which begins with a new `start`. A pause isn't a failure, however many there are.
- **`"more": false`** ends the training.
- On `cancel` it has two seconds, as in any job. Someone stopped it, or its machine lost the job. What it saved before
  stays, and a later start goes on from there, so it should save now and then without being asked.
- It says something at least every minute, also while its model loads.

## When it pauses

- **On a worker machine**, once the machine took another job. It asks for one while it trains, and has its files when the
  training has made way. A job it can't do is no reason to pause.
- **On the server**, as soon as another plugin's job could begin there.
- When all background work is paused.
- After an hour, so a turn never lasts long. Without anything else to do the next follows at once.

Another plugin's program is stopped before a turn begins, and the training's before another plugin's job, so the graphics
card is free each time. Loading a large model again takes a while: many small jobs with time between them slow a
training down, and never the other way around.

## What to save

The weights, the optimizer's state, the step, and the state of what picks the next example. With a hash of the examples a
plugin notices that they changed meanwhile, and can begin anew instead of going on with something else. They are private:
they stay in the store, and out of notes and logs.
