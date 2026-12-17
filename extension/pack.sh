#!/bin/sh
# Makes the package for Firefox (and Chrome's "Load unpacked" can use the folder as it is).
cd "$(dirname "$0")" && rm -f companion.xpi && zip -qX companion.xpi manifest.json core.js background.js panel.js && echo "$PWD/companion.xpi"
