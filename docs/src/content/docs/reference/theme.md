---
title: theme
description: Say which tasks of a plan make up one thing.
---

A theme is one coherent thing: a few tasks of a plan that are done together, in one turn. A version is some six to ten of them under one title. `theme set` says which tasks belong together, and from then on the plan, the [context packet](/rigger/reference/context/) and the [forecast of the queue](/rigger/reference/queue/#queue-ahead) go by themes.

A task in no theme is a theme of its own, so a plan that names none reads as it always did.

```
rigger theme set <TITLE> <ID>... [--json]
rigger theme clear <ID>... [--json]
rigger theme rename <ID> <TITLE> [--json]
rigger theme close <ID> [--json]
```

## `theme set`

Puts tasks of one version under a theme. The ids are the ones [`version show`](/rigger/reference/version/#version-show) prints, and are the whole address: no project and no version is named.

```console
$ rigger theme set "Search" 4 6
Search [theme 3]: 2 tasks

$ rigger version show sample
sample v0.3.0 · Search and sync

themes     2 open of 2
tasks      2 open of 3
  Search [theme 3]
    [4] done    full-text index
    [6] active  ranking
  [5] new     a query language
```

The version's theme of that title is used when it has one, so tasks are added to a theme by saying the same title again. A task already in another theme moves. The theme stands in the plan where its first task does, with the others behind it.

Tasks of two versions are refused: a theme is what is done in one turn, and a version is released whole. A title is one line, and takes no `**`.

A stage can be planned with its themes at once: `version add` takes [`--theme`](/rigger/reference/version/#version-add) for the tasks it is given.

### A theme split by a release

A theme does not say which version it is in; its tasks do. When a version ships with half a theme done and the rest moves to the next one, both versions show the theme, each with its own half. A theme whose last task leaves it is gone.

## `theme clear`

Takes tasks out of the theme they are in. They stay in the plan, each a theme of its own.

```console
$ rigger theme clear 6
1 task out of a theme
```

## `theme rename`

Gives a theme another title, in every version that has a part of it. The id is the one after its title.

```console
$ rigger theme rename 3 "Full-text search"
Search is now Full-text search
```

## `theme close`

Marks every task of a theme still open done, which is how a turn that finished the theme says so. Over MCP it is `close_theme`.

```console
$ rigger theme close 3
Closed Full-text search: 1 task
```

A theme is done when all its tasks are; there is no word of its own to set, so the two can never disagree. Part of a theme is closed task by task, with [`task status`](/rigger/reference/task/#task-status).

## In a hub

An [export](/rigger/reference/export/) writes a theme as a bold line of the list, its tasks indented beneath it:

```markdown
## v0.3.0 · Search and sync

- **Search**
  - [x] full-text index
  - [ ] ranking
- [ ] a query language
```

[`import`](/rigger/reference/import/) reads the same. A plan written before there were themes has none, and a line read back outside any theme keeps the one the record gave it: a hub that says nothing of themes is not a word against them.

## JSON

<!-- json: theme set -->
| Field | Type | Meaning |
| --- | --- | --- |
| `theme` | object | The theme the tasks are in now. |
| `theme.id` | integer | Its id. |
| `theme.title` | string | Its title. |
| `tasks` | array | The tasks asked for. |
| `tasks[]` | integer | One task's id. |

<!-- json: theme clear -->
| Field | Type | Meaning |
| --- | --- | --- |
| `tasks` | array | The tasks asked for. |
| `tasks[]` | integer | One task's id. |
| `taken_out` | integer | How many of them were in a theme. |

<!-- json: theme rename -->
| Field | Type | Meaning |
| --- | --- | --- |
| `theme` | object | The theme. |
| `theme.id` | integer | Its id. |
| `theme.title` | string | Its title now. |
| `was` | string | The title it had. |

<!-- json: theme close -->
| Field | Type | Meaning |
| --- | --- | --- |
| `theme` | object | The theme. |
| `theme.id` | integer | Its id. |
| `theme.title` | string | Its title. |
| `closed` | array | The tasks this closed; empty when it was done already. |
| `closed[]` | integer | One task's id. |

## Related

- [`version`](/rigger/reference/version/) - the stage the themes make up.
- [`task`](/rigger/reference/task/) - one line of it.
- [`queue`](/rigger/reference/queue/) - whose turn it is.
