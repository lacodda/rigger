//! `rigger task`: making, finding and showing task cards, their status, and taking them from kasl's inbox.

use anyhow::{Result, bail};

use crate::card;
use crate::commands::card::{activity_lines, describe_idle, handoff_lines, idle_days, render_card, tray_state};
use crate::commands::why::answer_for_a_line;
use crate::commands::{first_line, plural, print_card_json, print_json, print_task_json, working_project};
use crate::context;
use crate::db;
use crate::db::Db;
use crate::desk;
use crate::handoff;
use crate::kasl;
use crate::sync;
use crate::tray;

/// The setting that names the card in hand, and when it was taken up.
const ACTIVE_CARD: &str = "active_card";

const ACTIVE_SINCE: &str = "active_since";

/// A card left open this long is not in hand any more: a desk that forgot
/// to close it yesterday must not be told today that it is.
const STALE_HOURS: i64 = 8;

/// A card by whatever names it, or a clear refusal.
pub(crate) fn find_card(db: &Db, text: &str) -> Result<card::Card> {
    match db.card_by_ref(text)? {
        Some(card) => Ok(card),
        None => match text.trim().parse().ok().map(|id| db.task_facts(id)).transpose()?.flatten() {
            Some(line) => bail!(
                "[{}] is a line of a plan, not a card; `rigger why {}` prints what the record knows of it",
                line.id,
                line.id
            ),
            None => bail!("no card named '{text}'; `rigger task find` looks one up, `rigger task new` makes one"),
        },
    }
}

/// The task a reference means - a card by key or alias, or a plain task
/// of a project by id - with the project it belongs to.
fn find_task(db: &Db, text: &str) -> Result<(i64, i64)> {
    if let Some(card) = db.card_by_ref(text)? {
        return Ok((db.desk_project()?.id, card.id));
    }
    if let Ok(id) = text.trim().parse::<i64>()
        && let Some(project_id) = db.task_owner(id)?
    {
        return Ok((project_id, id));
    }
    bail!("no task named '{text}'; a card's key, or the id the packet lists")
}

/// Gives tasks a status, all of them or none.
pub(crate) fn task_status(tasks: &[String], status: &str, json: bool) -> Result<()> {
    let db = Db::current()?;
    let found = tasks.iter().map(|task| find_task(&db, task)).collect::<Result<Vec<_>>>()?;
    let given = db.set_task_statuses(&found, status)?;
    if !db::is_open_status(status) {
        for (_, id) in &found {
            let_go_of(&db, *id)?;
        }
    }
    if json {
        return match found.as_slice() {
            [(_, id)] => print_task_json(&db, *id),
            several => {
                let written = several.iter().map(|(_, id)| db.task_written(*id)).collect::<Result<Vec<_>>>()?;
                print_json(&serde_json::json!({ "tasks": written }))
            }
        };
    }
    for (task, (title, was)) in tasks.iter().zip(&given) {
        println!("{}", status_line(task, title, was, status));
    }
    Ok(())
}

/// What is said of a task given a status.
pub(crate) fn status_line(task: impl std::fmt::Display, title: &str, was: &str, status: &str) -> String {
    match was == status {
        true => format!("Task {task} was already {status}: {title}"),
        false => format!("Task {task} is now {status} (was {was}): {title}"),
    }
}

/// Lets go of the card in hand if it is this task: work put down is not
/// work in hand.
fn let_go_of(db: &Db, task_id: i64) -> Result<()> {
    if db.setting(ACTIVE_CARD)?.as_deref() == Some(&task_id.to_string()) {
        db.set_setting(ACTIVE_CARD, None)?;
        db.set_setting(ACTIVE_SINCE, None)?;
    }
    Ok(())
}

/// Puts a task to sleep until a day, or wakes it when `until` is `None`.
pub(crate) fn task_snooze(task: &str, until: Option<&str>, json: bool) -> Result<()> {
    let db = Db::current()?;
    let (project_id, id) = find_task(&db, task)?;
    let today = db::today();
    let day = match until {
        Some(text) => {
            let day = db::parse_day(text, &today)?;
            if day <= today {
                bail!("{day} is not after today; a task sleeps until a day still to come");
            }
            Some(day)
        }
        None => None,
    };
    let (title, _, was) = db.set_snooze(project_id, id, day.as_deref())?;
    if day.is_some() {
        let_go_of(&db, id)?;
    }
    if json {
        return print_task_json(&db, id);
    }
    match (&day, was) {
        (Some(day), _) => {
            println!("Task {task} sleeps until {day}: {title}");
            println!("  out of the packet, the list and the hand until then; `rigger task unsnooze {task}` wakes it sooner");
        }
        (None, Some(was)) => println!("Task {task} is awake (it slept until {was}): {title}"),
        (None, None) => println!("Task {task} was not asleep: {title}"),
    }
    Ok(())
}

/// Sets a task aside on purpose. The reason is the point: a frozen task
/// that does not say why is a question for whoever finds it.
pub(crate) fn task_freeze(task: &str, why: Option<&str>, json: bool) -> Result<()> {
    let db = Db::current()?;
    let (project_id, id) = find_task(&db, task)?;
    let (title, was) = db.set_task_status(project_id, id, "frozen")?;
    if let Some(why) = why.map(str::trim).filter(|w| !w.is_empty()) {
        db.record_task_event(project_id, id, "decision", &format!("{}{why}", desk::SET_ASIDE), &db::now(), "assistant")?;
    }
    let_go_of(&db, id)?;
    if json {
        return print_task_json(&db, id);
    }
    match was.as_str() {
        "frozen" => println!("Task {task} was already frozen: {title}"),
        _ => println!("Task {task} is frozen (was {was}): {title}"),
    }
    println!("  `rigger task status {task} active` takes it up again");
    Ok(())
}

/// Hands a card over to the team that owns the fix. The first run writes
/// the form into the card's tray; the run after it is filled makes both
/// texts, marks the card as waiting on that team, and says so on the card.
pub(crate) fn task_handoff(task: Option<&str>, to: &str, json: bool) -> Result<()> {
    let db = Db::current()?;
    let card = card_or_in_hand(&db, task, "task handoff")?;
    let to = handoff::slug(to);
    if to.is_empty() {
        bail!("say who it goes to with --to: a product or a team, such as alerts-api");
    }
    let tray = tray::locate(&tray::root()?, &card)?;
    let files = handoff::files_for(&tray, &to, &db::today())?;
    if !files.form.is_file() {
        let material: Vec<String> = card
            .summary
            .iter()
            .map(|s| format!("summary: {s}"))
            .chain(
                db.task_events(card.id)?
                    .iter()
                    .filter(|e| matches!(e.kind.as_str(), "finding" | "decision" | "pitfall"))
                    .map(|e| format!("{} · {}: {}", e.date, e.kind, e.body.trim())),
            )
            .collect();
        handoff::ensure_form(&files, &handoff::blank_form(&card, &to, &material))?;
        if json {
            println!("{}", serde_json::to_string_pretty(&serde_json::json!({ "state": "form", "files": files }))?);
            return Ok(());
        }
        println!("Wrote the form for a handoff of {} to {to}:", card.key);
        println!("  {}", files.form.display());
        println!("Fill it in, then run `rigger task handoff {} --to {to}` again to make the texts.", card.key);
        return Ok(());
    }
    let (parts, text) = handoff::send(&files)?;
    let desk = db.desk_project()?;
    let (_, was) = db.set_task_status(desk.id, card.id, "waiting-handoff")?;
    let rel = files
        .markdown
        .strip_prefix(&tray)
        .unwrap_or(&files.markdown)
        .display()
        .to_string()
        .replace('\\', "/");
    db.record_task_event(
        desk.id,
        card.id,
        "change",
        &format!("Handed over to {to}: {} ({rel})", parts.title().unwrap_or_default()),
        &db::now(),
        "assistant",
    )?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({ "state": "sent", "files": files, "status": "waiting-handoff", "text": text }))?
        );
        return Ok(());
    }
    print!("{text}");
    println!();
    println!("Made the texts for {to}:");
    println!("  {}", files.markdown.display());
    println!("  {}", files.jira.display());
    match was.as_str() {
        "waiting-handoff" => println!("{} was already waiting on a handoff.", card.key),
        _ => println!("{} is now waiting-handoff (was {was}); nothing was sent - that is yours to do.", card.key),
    }
    Ok(())
}

pub(crate) fn task_new(
    title: &str,
    key: Option<&str>,
    aliases: &[String],
    projects: &[String],
    branch: Option<&str>,
    summary: Option<&str>,
    json: bool,
) -> Result<()> {
    let db = Db::current()?;
    if title.trim().is_empty() {
        bail!("a card needs a title");
    }
    let card = db.new_card(key, title, aliases)?;
    if let Some(summary) = summary {
        db.set_card_summary(card.id, summary)?;
    }
    link_and_hold(&db, &card, projects, branch)?;
    if json {
        return print_card_json(&db, card.id);
    }
    println!("Made card {} and opened it: {}", card.key, card.title);
    if key.is_none() {
        println!("  a local key; `rigger task rename {} <ID>` when the tracker names it", card.key);
    }
    print_links(&db, card.id)?;
    Ok(())
}

/// Links a card to the projects given and puts it in hand: nobody makes a
/// card for a task they are not about to work on.
fn link_and_hold(db: &Db, card: &card::Card, projects: &[String], branch: Option<&str>) -> Result<()> {
    for name in projects {
        let project = working_project(db, name)?;
        db.link_card(card.id, project.id, branch, None)?;
    }
    // The branch is often there before the card is.
    sync::cards(db)?;
    hold(db, card.id)
}

fn print_links(db: &Db, task_id: i64) -> Result<()> {
    for link in db.card_links(task_id)? {
        let branch = link.branch.as_deref().map(|b| format!(" on {b}")).unwrap_or_default();
        let role = link.role.as_deref().map(|r| format!(" - {r}")).unwrap_or_default();
        println!("  {} ({}){branch}{role}", link.project, link.path);
    }
    Ok(())
}

pub(crate) fn task_find(query: &str, json: bool) -> Result<()> {
    let db = Db::current()?;
    let parsed = card::parse(query);
    let cards = db.cards(None)?;
    let (hits, verdict) = card::find(&parsed, &cards, 8);
    // The weak trail: an id or a case number mentioned in the text of
    // other cards - a task that moved leaves its old number behind.
    let shown: Vec<String> = hits.iter().map(|h| h.key.clone()).collect();
    let mut mentions = Vec::new();
    for needle in parsed.ids.iter().chain(parsed.numbers.iter()) {
        for (key, title) in db.cards_mentioning(needle, &shown)? {
            mentions.push((needle.clone(), key, title));
        }
    }

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "verdict": verdict,
                "hits": hits,
                "mentions": mentions.iter().map(|(n, k, t)| serde_json::json!({ "needle": n, "key": k, "title": t })).collect::<Vec<_>>(),
            }))?
        );
        return Ok(());
    }
    if cards.is_empty() {
        println!("No cards yet. Make one with: rigger task new \"<title>\" [--id <KEY>]");
        return Ok(());
    }
    if hits.is_empty() {
        println!("No match among {} cards.", cards.len());
    } else {
        let width = hits.iter().map(|h| h.key.len()).max().unwrap_or(0);
        for h in &hits {
            println!("{:>3}  {:width$}  {:<16} {}  ({})", h.score, h.key, h.status, h.title, h.why);
        }
    }
    for (needle, key, title) in &mentions {
        println!("mentioned {needle}: {key} - {title}");
    }
    println!(
        "\n{}",
        match verdict {
            card::Verdict::Take => format!("take {}: it is the one.", hits[0].key),
            card::Verdict::Ask => "ask: show these and let the owner pick, or say it is new.".to_string(),
            card::Verdict::New => "new: nothing is close; make a card.".to_string(),
        }
    );
    Ok(())
}

/// The card in hand, unless it was left open longer than a working day.
pub(crate) fn active_card(db: &Db) -> Result<Option<card::Card>> {
    let Some(id) = db.setting(ACTIVE_CARD)? else { return Ok(None) };
    if let Some(since) = db.setting(ACTIVE_SINCE)?
        && let Ok(then) = since.parse::<jiff::Timestamp>()
        && (jiff::Timestamp::now().as_second() - then.as_second()) > STALE_HOURS * 3600
    {
        return Ok(None);
    }
    // A card asleep is not in hand, even if it was put to sleep by
    // another tool than `task snooze`.
    Ok(db.card(id.parse().unwrap_or_default())?.filter(|c| c.snoozed_until.is_none()))
}

pub(crate) fn task_open(task: &str, json: bool) -> Result<()> {
    let db = Db::current()?;
    let card = find_card(&db, task)?;
    take_up(&db, &card)?;
    if json {
        return print_card_json(&db, card.id);
    }
    println!("Card {} is in hand: {}", card.key, card.title);
    if let Some(day) = &card.snoozed_until {
        println!("  it slept until {day}, and is awake now");
    }
    Ok(())
}

/// Puts a card in hand to work on it: one nobody had begun is begun, and one
/// put aside or asleep is taken up again.
pub(crate) fn take_up(db: &Db, card: &card::Card) -> Result<()> {
    hold(db, card.id)?;
    let desk = db.desk_project()?.id;
    if matches!(card.status.as_str(), "new" | "frozen") {
        db.set_task_status(desk, card.id, "active")?;
    }
    if card.snoozed_until.is_some() {
        db.set_snooze(desk, card.id, None)?;
    }
    Ok(())
}

fn hold(db: &Db, card: i64) -> Result<()> {
    db.set_setting(ACTIVE_CARD, Some(&card.to_string()))?;
    db.set_setting(ACTIVE_SINCE, Some(&db::now()))
}

pub(crate) fn task_active(json: bool) -> Result<()> {
    let db = Db::current()?;
    let card = active_card(&db)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&card)?);
        return Ok(());
    }
    match card {
        Some(card) => println!("{}  {:<16} {}", card.key, card.status, card.title),
        None => println!("No card is in hand. Open one with: rigger task open <KEY>"),
    }
    Ok(())
}

/// The card named, or the one in hand when none is; `command` is what to
/// name one with when neither is there.
pub(crate) fn card_or_in_hand(db: &Db, task: Option<&str>, command: &str) -> Result<card::Card> {
    match task {
        Some(text) => find_card(db, text),
        None => match active_card(db)? {
            Some(card) => Ok(card),
            None => bail!("no card is in hand; name one: rigger {command} <KEY>"),
        },
    }
}

/// Closes tasks, or the card in hand when none is named.
pub(crate) fn task_close(tasks: &[String], status: &str, json: bool) -> Result<()> {
    if tasks.is_empty() {
        let card = card_or_in_hand(&Db::current()?, None, "task close")?;
        return task_status(&[card.key], status, json);
    }
    task_status(tasks, status, json)
}

pub(crate) fn task_show(task: &str, json: bool) -> Result<()> {
    let db = Db::current()?;
    if answer_for_a_line(&db, task, json)? {
        return Ok(());
    }
    let card = find_card(&db, task)?;
    let links = db.card_links(card.id)?;
    let events = db.task_events(card.id)?;
    let activity = db.card_activity(card.id)?;
    let idle = idle_days(&activity);
    let ticket = kasl::ticket_of(&card, &kasl::inbox());
    let tray_dir = tray::locate(&tray::root()?, &card)?;
    let tray = tray::read(&tray_dir)?;
    let handoffs = handoff::list(&tray_dir)?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "card": card,
                "links": links,
                "activity": activity,
                "idle_days": idle,
                "events": events.len(),
                "ticket": ticket,
                "tray": tray,
                "handoffs": handoffs,
            }))?
        );
        return Ok(());
    }
    println!("{} · {}", card.key, card.title);
    println!("  status:   {}", card.status);
    if let Some(day) = &card.snoozed_until {
        println!("  asleep:   until {day}");
    }
    if let Some(day) = &card.woke {
        println!("  woke:     {day}, {}", context::BACK);
    }
    if !card.aliases.is_empty() {
        println!("  aliases:  {}", card.aliases.join(", "));
    }
    println!("  since:    {}", card.created_at);
    if let Some(summary) = &card.summary {
        println!("  summary:  {summary}");
    }
    if let Some(ticket) = &ticket {
        println!("  ticket:   {} (kasl)", ticket.facts());
        if let Some(url) = &ticket.url {
            println!("            {url}");
        }
    }
    if !links.is_empty() {
        println!("  worked in:");
        print_links(&db, card.id)?;
    }
    let mut counts = std::collections::BTreeMap::new();
    for e in &events {
        *counts.entry(e.kind.as_str()).or_insert(0) += 1;
    }
    if !counts.is_empty() {
        let parts: Vec<String> = counts.iter().map(|(k, n)| format!("{n} {k}")).collect();
        println!("  recorded: {}", parts.join(", "));
    }
    if let Some(next) = events.iter().rev().find(|e| e.kind == "next") {
        println!("  next:     {}", first_line(&next.body));
    }
    if !activity.is_empty() {
        println!("  in git:");
        for line in activity_lines(&activity) {
            println!("    {line}");
        }
        if let Some(days) = idle {
            println!("  idle:     {}", describe_idle(days));
        }
    } else if !links.is_empty() {
        println!("  in git:   nothing yet - `rigger sync` reads branches and commits that carry the key");
    }
    if let Some(tray) = &tray {
        println!("  tray:     {} - {}", tray.path, tray_state(tray));
    }
    for line in handoff_lines(&handoffs) {
        println!("  handoff:  {line}");
    }
    Ok(())
}

pub(crate) fn task_context(task: &str, budget: usize, json: bool) -> Result<()> {
    let db = Db::current()?;
    if answer_for_a_line(&db, task, json)? {
        return Ok(());
    }
    let card = find_card(&db, task)?;
    let packet = render_card(&db, &card, budget)?;
    if json {
        return print_json(&serde_json::json!({ "card": card, "packet": packet }));
    }
    print!("{packet}");
    Ok(())
}

pub(crate) fn task_link(task: &str, project: &str, branch: Option<&str>, role: Option<&str>, json: bool) -> Result<()> {
    let db = Db::current()?;
    let card = find_card(&db, task)?;
    let project = working_project(&db, project)?;
    db.link_card(card.id, project.id, branch, role)?;
    if json {
        return print_card_json(&db, card.id);
    }
    println!("{} is worked in:", card.key);
    print_links(&db, card.id)
}

pub(crate) fn task_list(status: &str, snoozed: bool, json: bool) -> Result<()> {
    let db = Db::current()?;
    let (cards, asleep): (Vec<card::Card>, Vec<card::Card>) = db.cards(Some(status))?.into_iter().partition(|c| snoozed || c.snoozed_until.is_none());
    if json {
        println!("{}", serde_json::to_string_pretty(&cards)?);
        return Ok(());
    }
    // Every card asleep is not "no cards": the line below says what there is.
    if cards.is_empty() && asleep.is_empty() {
        println!(
            "No cards{}.",
            if status == "all" { "" } else { " that are " }.to_string() + if status == "all" { "" } else { status }
        );
    }
    let width = cards.iter().map(|c| c.key.len()).max().unwrap_or(0);
    for c in &cards {
        let zzz = match (&c.snoozed_until, &c.woke) {
            (Some(day), _) => format!("  (asleep until {day})"),
            (None, Some(_)) => format!("  ({})", context::BACK),
            (None, None) => String::new(),
        };
        println!("{:width$}  {:<16} {}{zzz}", c.key, c.status, c.title);
    }
    if !asleep.is_empty() {
        println!(
            "{} asleep; `rigger task list --snoozed` shows {}",
            plural(asleep.len(), "card", "cards"),
            if asleep.len() == 1 { "it" } else { "them" }
        );
    }
    Ok(())
}

pub(crate) fn task_rename(task: &str, key: &str, json: bool) -> Result<()> {
    let db = Db::current()?;
    let card = find_card(&db, task)?;
    let renamed = db.rename_card(card.id, key)?;
    if json {
        return print_card_json(&db, card.id);
    }
    println!("{} is now {}; {} stays as an alias", card.key, renamed.key, card.key);
    Ok(())
}

pub(crate) fn task_alias(task: &str, alias: &str, json: bool) -> Result<()> {
    let db = Db::current()?;
    let card = find_card(&db, task)?;
    let card = db.add_alias(card.id, alias)?;
    if json {
        return print_card_json(&db, card.id);
    }
    println!("{} also goes by: {}", card.key, card.aliases.join(", "));
    Ok(())
}

pub(crate) fn task_summary(task: &str, text: &str, json: bool) -> Result<()> {
    let db = Db::current()?;
    let card = find_card(&db, task)?;
    db.set_card_summary(card.id, text)?;
    if json {
        return print_card_json(&db, card.id);
    }
    println!("{} summarised", card.key);
    Ok(())
}

/// kasl's inbox, or why it cannot be read: the commands that ask for it
/// by name are told, where a card's screen stays silent. `otherwise` is
/// what the person can do without it.
fn read_kasl_inbox(otherwise: Option<&str>) -> Result<Vec<kasl::Issue>> {
    let otherwise = otherwise.map(|o| format!("\n  {o}")).unwrap_or_default();
    match kasl::inbox() {
        kasl::Inbox::Read(issues) => Ok(issues),
        kasl::Inbox::Absent => bail!("no kasl here to read tickets from; rigger reads them from kasl's inbox (`kasl inbox list --json`){otherwise}"),
        kasl::Inbox::Refused(why) => bail!(
            "kasl did not list its inbox ({why})\n  rigger reads `kasl inbox list --all --snoozed --json`; a kasl without `--json` on its inbox cannot answer it yet{otherwise}"
        ),
    }
}

/// The card a ticket is, by its key or an alias.
pub(crate) fn card_of<'a>(cards: &'a [card::Card], issue: &kasl::Issue) -> Option<&'a card::Card> {
    cards
        .iter()
        .find(|c| c.key.eq_ignore_ascii_case(&issue.key) || c.aliases.iter().any(|a| a.eq_ignore_ascii_case(&issue.key)))
}

/// How many tickets without a card are named before the rest are counted.
const INCOMING_NAMED: usize = 10;

/// The tickets kasl holds that the desk has not taken, and the cards whose
/// ticket has gone - the two things the inbox says that a card does not.
pub(crate) fn task_incoming(all: bool, json: bool) -> Result<()> {
    let db = Db::current()?;
    let issues = read_kasl_inbox(None)?;
    let cards = db.cards(None)?;
    if json {
        let rows: Vec<serde_json::Value> = issues
            .iter()
            .map(|issue| {
                let mut row = serde_json::to_value(issue).unwrap_or_default();
                row["card"] = match card_of(&cards, issue) {
                    Some(c) => serde_json::json!({ "key": c.key, "title": c.title, "status": c.status }),
                    None => serde_json::Value::Null,
                };
                row
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&serde_json::json!({ "source": "kasl", "issues": rows }))?);
        return Ok(());
    }

    // Taken in kasl first: the person has already said those are theirs.
    let mut without: Vec<&kasl::Issue> = issues
        .iter()
        .filter(|i| !i.is_gone() && !i.is_asleep() && card_of(&cards, i).is_none())
        .collect();
    without.sort_by_key(|i| i.taken_at.is_none());
    let gone: Vec<(&kasl::Issue, &card::Card)> = issues
        .iter()
        .filter(|i| i.is_gone())
        .filter_map(|i| card_of(&cards, i).map(|c| (i, c)))
        .filter(|(_, c)| db::is_open_status(&c.status))
        .collect();

    let present = issues.iter().filter(|i| !i.is_gone()).count();
    println!(
        "kasl's inbox: {} - {} without a card, {} gone with the card still open",
        plural(present, "ticket", "tickets"),
        without.len(),
        gone.len()
    );
    if without.is_empty() && gone.is_empty() {
        println!("Every ticket in it has a card, and no open card's ticket has gone.");
        return Ok(());
    }
    if !without.is_empty() {
        println!("\nWithout a card:");
        let shown = if all { without.len() } else { without.len().min(INCOMING_NAMED) };
        let width = without.iter().map(|i| i.key.len()).max().unwrap_or(0);
        for issue in &without[..shown] {
            let taken = if issue.taken_at.is_some() { "taken" } else { "" };
            let status = issue.status.as_deref().unwrap_or("");
            println!("  {:width$}  {taken:<5}  {status:<14} {}", issue.key, issue.summary);
        }
        if shown < without.len() {
            println!("  and {} more: rigger task incoming --all", without.len() - shown);
        }
        println!("Take one with: rigger task take <KEY>");
    }
    if !gone.is_empty() {
        println!("\nThe ticket has gone - closed or reassigned - and the card is open:");
        let width = gone.iter().map(|(_, c)| c.key.len()).max().unwrap_or(0);
        for (issue, card) in &gone {
            let when = issue.gone_at.as_deref().map(kasl::day).unwrap_or("");
            println!("  {:width$}  {:<16} gone {when}  {}", card.key, card.status, card.title);
        }
        println!("Close one with: rigger task close <KEY>");
    }
    Ok(())
}

/// Makes a card from a ticket in kasl's inbox: the key and the title are
/// the tracker's, so nobody types them twice. A ticket that already has a
/// card is put in hand instead - taking is what the person meant.
pub(crate) fn task_take(key: &str, projects: &[String], branch: Option<&str>, json: bool) -> Result<()> {
    let db = Db::current()?;
    if let Some(card) = db.card_by_ref(key)? {
        link_and_hold(&db, &card, projects, branch)?;
        if json {
            return print_card_json(&db, card.id);
        }
        println!("{} already has a card; it is in hand: {}", card.key, card.title);
        print_links(&db, card.id)?;
        return Ok(());
    }
    let by_hand = format!("`rigger task new \"<title>\" --id {key}` makes the card by hand");
    let issues = read_kasl_inbox(Some(&by_hand))?;
    let Some(issue) = issues.iter().find(|i| i.key.eq_ignore_ascii_case(key.trim())) else {
        bail!("kasl's inbox does not know {key}; `rigger task new \"<title>\" --id {key}` makes the card by hand");
    };
    let card = db.new_card(Some(&issue.key), &issue.summary, &[])?;
    link_and_hold(&db, &card, projects, branch)?;
    if json {
        return print_card_json(&db, card.id);
    }
    println!("Made card {} from kasl's inbox and opened it: {}", card.key, card.title);
    let facts = issue.facts();
    if !facts.is_empty() {
        println!("  ticket: {facts}");
    }
    if let Some(url) = &issue.url {
        println!("          {url}");
    }
    print_links(&db, card.id)?;
    Ok(())
}
