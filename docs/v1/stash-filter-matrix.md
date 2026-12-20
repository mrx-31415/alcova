# What Alcova should let you filter

Keep the quick filters and add an **Advanced filters** picker for the times you need to diagnose something.
It should let you find a field, choose a comparison, combine conditions and save the result.

## Three searches to design against

| I want to find… | Filters I would use |
|---|---|
| Files in a folder that still need inspection | Path contains my folder and video codec is unknown. Show missing files separately. |
| Organized scenes with incomplete metadata | Organized, plus missing director or zero performers. |
| Why a saved filter stopped matching | Temporarily disable one condition, show the matching count, then restore it without changing the saved filter. |

## Recommended order

1. Build the [searchable field picker](https://github.com/mrx-31415/alcova/issues/47) with fields Alcova can already query. Walk through it on 8601 before expanding the field list.
2. Add [combined conditions](https://github.com/mrx-31415/alcova/issues/48), [path](https://github.com/mrx-31415/alcova/issues/9) and [codec](https://github.com/mrx-31415/alcova/issues/10). Check that old saved filters still return the same results.
3. Add [condition isolation](https://github.com/mrx-31415/alcova/issues/49), then choose the next field family from the troubleshooting questions people actually have.

Stash already provides advanced comparisons and relationship filters. Alcova can build on its existing query API.
The [field-by-field reference](stash-filter-reference.md) records the Stash comparison, supported operators, and fixture checks for implementers.
