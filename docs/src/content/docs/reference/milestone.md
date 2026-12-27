---
title: milestone
description: Say what a major version promises and when it is ready, and build one beside the stable line.
---

A milestone is a major version, `vN.0.0`: one named large thing. It says in a line what it will be, and in a few conditions when it is ready. A condition is a state somebody can go and look at, never a day.

```
rigger milestone set <PROJECT> <VERSION> [--promise <TEXT>] [--condition <TEXT>]... [--json]
rigger milestone met <ID> [--not] [--json]
rigger milestone drop <ID> [--json]
rigger milestone alpha <PROJECT> <VERSION> [--json]
rigger milestone alpha <PROJECT> --off [--json]
```

The version has to be in the plan first: [`version add`](/rigger/reference/version/#version-add) puts it there. Any other version is refused, because a promise on every version is a promise on none.

## `milestone set`

Says what a milestone promises, and adds conditions it is ready by. A promise given again replaces the one before; a condition in the same words is the one there is.

```console
$ rigger milestone set sample v1.0.0 --promise "The report is made by itself" --condition "It runs at night" --condition "It is read in the morning"
sample v1.0.0 · By itself

promise    The report is made by itself
ready when 0 of 2 conditions are met
  [1] not yet           It runs at night
  [2] not yet           It is read in the morning
tasks      1 open of 1
  [9] new     the schedule
```

Three to five conditions are enough. Each is one line, and so is the promise.

## `milestone met`

Says that a condition is met, once you have seen it so; `--not` takes it back. Over MCP it is `meet_condition`.

```console
$ rigger milestone met 1
Met: It runs at night
```

A milestone waits for its release when its tasks are done **and** its conditions are met. With every task closed and a condition open it is still being built, and the [context packet](/rigger/reference/context/), `version show` and the `plan` tool name what is missing.

## `milestone drop`

Takes a condition off its milestone.

## `milestone alpha`

A milestone takes a long time, and small things should not wait for it. `milestone alpha` makes it the project's second line, built beside the stable one:

```console
$ rigger milestone alpha sample v2.0.0
sample builds v2.0.0 as its alpha, beside the stable line
```

From then on the two never stand in each other's way:

- The stage being built is the next one of the stable line, over the milestone. `version show` without a version, which is what a release engine asks, names what goes out next on the stable line.
- The packet, [`show`](/rigger/reference/show/), the `plan` tool and the [queue](/rigger/reference/queue/) show the alpha beside it, with its promise, its conditions and its themes.
- [`go`](/rigger/reference/go/) tells the assistant of both: a turn is the milestone's, unless something is broken on the stable line or three small things have gathered there.
- A project with nothing on its stable line works on its alpha, and has not run out of plan.
- [Early builds](/rigger/reference/sync/#early-builds) of it, such as `v2.0.0-alpha.1`, are read from their tags and close nothing.

A project has one alpha. When the milestone goes out it is a release like any other, and the project has none until the next is named. `--off` puts the milestone back into the order of the plan, where its number is.

## In a hub

An [export](/rigger/reference/export/) writes the promise as a quoted line under the heading, and the conditions as a numbered list of boxes:

```markdown
## v1.0.0 · By itself

> The report is made by itself

1. [x] It runs at night
2. [ ] It is read in the morning

- [ ] the schedule
```

[`import`](/rigger/reference/import/) reads the same, under a major version only. A full box is read as met; an empty one takes nothing back, and a condition the file leaves out stays.

## JSON

<!-- json: milestone set -->
| Field | Type | Meaning |
| --- | --- | --- |
| `project` | string | The project. |
| `version` | string | The milestone. |
| `milestone` | object | What it promises now. |
| `milestone.promise` | string or null | What it will be, in one line. |
| `milestone.conditions` | array | What has to be true for it to go out. |
| `milestone.conditions[]` | object | One condition. |
| `milestone.conditions[].id` | integer | Its id, which `milestone met` takes. |
| `milestone.conditions[].text` | string | Its words. |
| `milestone.conditions[].met_at` | string or null | When it was said to be met, in RFC 3339 UTC; `null` while it is not. |

<!-- json: milestone met -->
| Field | Type | Meaning |
| --- | --- | --- |
| `condition` | object | The condition as it stands now. |
| `condition.id` | integer | Its id. |
| `condition.text` | string | Its words. |
| `condition.met_at` | string or null | When it was said to be met, in RFC 3339 UTC; `null` when it is not. |
| `changed` | boolean | Whether this was news. |

<!-- json: milestone drop -->
| Field | Type | Meaning |
| --- | --- | --- |
| `id` | integer | The id it had. |
| `text` | string | Its words. |

<!-- json: milestone alpha -->
| Field | Type | Meaning |
| --- | --- | --- |
| `project` | string | The project. |
| `alpha` | object or null | The milestone it builds beside its stable line; `null` when there is none. |
| `alpha.version` | string | Its number. |
| `alpha.title` | string or null | Its title. |
| `changed` | boolean | Whether this was news. |

## Related

- [`version`](/rigger/reference/version/) - every other stage of the plan.
- [`theme`](/rigger/reference/theme/) - what a stage is made of.
- [`sync`](/rigger/reference/sync/#early-builds) - the early builds on the way to a milestone.
