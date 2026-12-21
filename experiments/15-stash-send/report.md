# Dry run: sending back to the made-up Stash

In Alcova, after a copy: the tag "Beach" renamed to "Beach day", the scene "Windy Morning" retitled "Windy Evening", and "Golden Morning" rated 80.
In Stash meanwhile: "Windy Morning" retitled "Windy Night".

| What | Stash has now | Alcova has | Then |
|---|---|---|---|
| scene 1: rating | null | 80 | would be sent |
| scene 2: title | "Windy Night" | "Windy Evening" | changed in Stash too: needs a choice, nothing sent |
| tag 1: name | "Beach" | "Beach day" | would be sent |

Writes to Stash: 0. Stash's database unchanged by the dry run: yes.
