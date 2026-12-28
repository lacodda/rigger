//! A project's screen: what it is, where it stands, what it has written.
//!
//! The hub's README was the surface a person read to remember a project -
//! and it is generated from the record, lives in a notes vault, and is
//! opened in another application. Everything on it the record already
//! holds, so it can be printed where the work happens instead.
//!
//! This is not the context packet. The packet is written for an assistant
//! and spends its budget on recent events, because that is what a session
//! has to catch up on. A person opening a project wants the opposite: what
//! the thing is, what state it is in, what has been written down about it,
//! and the one line saying what is next.

use std::fmt::Write;

use anyhow::Result;
use serde::Serialize;

use crate::context::{Alpha, Assembled};
use crate::db::{Asked, Db, DocLine, Project, Task};
use crate::link;

#[derive(Debug, Serialize)]
pub struct Screen {
    pub name: String,
    pub about: Option<String>,
    pub path: String,
    /// A repository, a folder with no repository, or a place the record
    /// keeps for itself - which says whether `path` and `remote` can be
    /// read as git's.
    pub kind: crate::db::Kind,
    pub remote: Option<String>,
    /// How often it comes round in the queue; 0 leaves it out.
    pub weight: u32,
    /// When it was taken out of the work, if it was; a weight is then beside
    /// the point and is not shown.
    pub retired_at: Option<String>,
    pub gate: Option<String>,
    pub on_session_end: Option<String>,
    pub hub_path: Option<String>,
    pub last_shipped: Option<(String, String)>,
    /// How far the newest shipped version got past its tag, when anyone has
    /// said: the release engine, or GitHub as `sync` read it.
    pub delivery: Option<crate::delivery::Delivery>,
    /// What the newest version's release promised for after the publish and
    /// nobody has said was done.
    pub owed: Vec<crate::delivery::Owed>,
    /// How the checks of its branches stood when GitHub was last asked, the main
    /// one first.
    pub checks: Vec<crate::checks::Checks>,
    /// The newest early build of a version not out yet.
    pub early: Option<crate::db::EarlyBuild>,
    pub versions_planned: u64,
    /// What waits outside the plan.
    pub later: crate::db::LaterCount,
    pub tasks_open: u64,
    pub commits_since_tag: Option<u32>,
    pub stage: Option<Stage>,
    /// Versions with nothing left but their release, the first to go out first.
    pub assembled: Vec<Assembled>,
    /// The milestone built beside the stable line.
    pub alpha: Option<Alpha>,
    pub documents: Vec<DocLine>,
    /// The files its hub keeps that are not texts, as the record holds them.
    pub files: Files,
    pub questions: usize,
    pub wishes: usize,
    /// What this project is tied to, read from its own side.
    pub links: Vec<link::Link>,
    /// The open wishes a neighbour asked for.
    pub asked: Vec<Asked>,
    pub next_step: Option<crate::db::NextStep>,
}

/// How many files the record keeps for a hub, and how large they are.
#[derive(Debug, Default, Serialize)]
pub struct Files {
    pub count: usize,
    pub bytes: u64,
}

#[derive(Debug, Serialize)]
pub struct Stage {
    pub version: String,
    pub title: Option<String>,
    pub milestone: Option<crate::db::Milestone>,
    pub tasks: Vec<Task>,
    pub asleep: Vec<Task>,
    pub set_aside: Vec<crate::db::SetAside>,
}

pub fn build(db: &Db, project: &Project, about: Option<String>) -> Result<Screen> {
    let activity = db.activity(project.id)?;
    let plan = db.plan_now(project.id)?;
    let stage = plan.current.map(|s| Stage {
        version: s.version,
        title: s.title,
        milestone: s.milestone,
        tasks: s.tasks,
        asleep: s.asleep,
        set_aside: s.set_aside,
    });
    Ok(Screen {
        name: project.name.clone(),
        about,
        path: project.path.clone(),
        kind: project.kind,
        remote: project.remote.clone(),
        weight: project.weight,
        retired_at: project.retired_at.clone(),
        gate: crate::gate::stated(project).map(|gate| gate.command),
        on_session_end: project.on_session_end.clone(),
        hub_path: project.hub_path.clone(),
        last_shipped: db.last_shipped_version(project.id)?,
        delivery: db.latest_delivery(project.id)?.and_then(|d| d.delivery),
        owed: crate::delivery::owed_by_newest(db, project)?,
        checks: db.checks(project.id)?,
        early: db.early_ahead(project.id)?,
        versions_planned: db.count_versions(project.id, "planned")?,
        later: db.later_count(project.id)?,
        tasks_open: db.count_open_tasks(project.id)?,
        commits_since_tag: activity.as_ref().map(|a| a.commits_since_tag),
        stage,
        assembled: plan.assembled.into_iter().map(Assembled::from).collect(),
        alpha: plan.alpha.map(Alpha::from),
        documents: db.document_lines(project.id)?,
        files: {
            let kept = db.attachments(project.id)?;
            Files {
                count: kept.len(),
                bytes: kept.iter().map(|f| f.bytes).sum(),
            }
        },
        questions: db.open_events(project.id, "question")?.len(),
        wishes: db.open_events(project.id, "wish")?.len(),
        links: db.links_of(project.id)?,
        asked: db.asked_wishes(project.id)?,
        next_step: db.next_step(project.id)?,
    })
}

/// What is being built, a line each, by theme.
fn render_stage(milestone: Option<&crate::db::Milestone>, tasks: &[Task], asleep: &[Task], set_aside: &[crate::db::SetAside]) -> String {
    let mut out = String::new();
    if let Some(milestone) = milestone {
        if let Some(promise) = &milestone.promise {
            let _ = writeln!(out, "  {promise}");
        }
        for condition in &milestone.conditions {
            let met = if condition.met_at.is_some() { "met" } else { "not met yet" };
            let _ = writeln!(out, "  ready when: {} ({met})", trim_to(&condition.text, 96));
        }
    }
    for (theme, tasks) in crate::db::by_theme(tasks) {
        if let Some(theme) = theme {
            let _ = writeln!(out, "  {}", theme.marked());
        }
        let indent = if theme.is_some() { "  " } else { "" };
        for task in tasks {
            // The first line of a task, because a task of these plans is a
            // paragraph with the point in its opening clause.
            let first = task.title.lines().next().unwrap_or("").trim();
            let back = if task.woke.is_some() {
                format!(" ({})", crate::context::BACK)
            } else {
                String::new()
            };
            let _ = writeln!(out, "  {indent}{} {}{back}", mark(&task.status), trim_to(first, 96));
        }
    }
    for line in crate::context::put_down_lines(asleep, set_aside) {
        let _ = writeln!(out, "  ({line})");
    }
    out
}

pub fn render(screen: &Screen) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "{}", screen.name);
    if let Some(about) = &screen.about {
        let _ = writeln!(out, "{about}");
    }
    out.push('\n');

    match screen.kind {
        crate::db::Kind::Repo => {
            let _ = writeln!(out, "{:<10} {}", "path", screen.path);
        }
        crate::db::Kind::Folder => {
            let _ = writeln!(out, "{:<10} {} - a folder, no repository", "path", screen.path);
        }
        crate::db::Kind::Service => {
            let _ = writeln!(out, "{:<10} none - a place the record keeps for itself", "path");
        }
    }
    if let Some(remote) = &screen.remote {
        let _ = writeln!(out, "{:<10} {remote}", "remote");
    }
    if let Some(hub) = &screen.hub_path {
        let _ = writeln!(out, "{:<10} {hub}", "hub");
    }
    if let Some(at) = &screen.retired_at {
        let day = crate::db::day_of(at);
        let _ = writeln!(out, "{:<10} since {day} - its history reads, nothing new is recorded", "retired");
    } else {
        let _ = writeln!(out, "{:<10} {}", "weight", screen.weight);
    }
    if let Some(gate) = &screen.gate {
        let _ = writeln!(out, "{:<10} {gate}", "gate");
    }
    if let Some(hook) = &screen.on_session_end {
        let _ = writeln!(out, "{:<10} {hook}", "on end");
    }

    out.push('\n');
    match &screen.last_shipped {
        Some((version, day)) => {
            let _ = write!(out, "Last shipped {version} on {day}");
            let delivery = screen.delivery.iter().map(|delivery| delivery.describe());
            let said = delivery.chain(screen.owed.iter().map(|owed| owed.describe())).collect::<Vec<_>>();
            if !said.is_empty() {
                let _ = write!(out, " - {}", said.join(", "));
            }
            match screen.commits_since_tag {
                Some(0) | None => out.push('\n'),
                Some(1) => out.push_str(", 1 commit since\n"),
                Some(n) => {
                    let _ = writeln!(out, ", {n} commits since");
                }
            }
        }
        None => out.push_str("Nothing shipped yet\n"),
    }
    for checks in &screen.checks {
        let _ = writeln!(out, "Checks: {}, asked on {}", checks.line(), crate::db::day_of(&checks.read_at));
    }
    if let Some(early) = &screen.early {
        let _ = writeln!(out, "Early build {} on {}", early.version, early.shipped_at);
    }
    let _ = writeln!(
        out,
        "{} planned, {} open",
        crate::commands::plural(screen.versions_planned as usize, "version", "versions"),
        crate::commands::plural(screen.tasks_open as usize, "task", "tasks")
    );
    if let Some(later) = screen.later.told() {
        let _ = writeln!(out, "Later: {later}");
    }
    if screen.questions > 0 || screen.wishes > 0 {
        let _ = writeln!(
            out,
            "{} waiting on you, {} unsorted",
            screen.questions,
            crate::commands::plural(screen.wishes, "wish", "wishes")
        );
    }

    if !screen.assembled.is_empty() {
        let _ = write!(out, "\n{}", crate::context::assembled_line(&screen.assembled));
    }
    if let Some(stage) = &screen.stage {
        let _ = writeln!(out, "\nCurrent stage: {}", crate::context::named(&stage.version, stage.title.as_deref()));
        out.push_str(&render_stage(stage.milestone.as_ref(), &stage.tasks, &stage.asleep, &stage.set_aside));
    }
    if let Some(alpha) = &screen.alpha {
        let _ = writeln!(out, "\nAlpha, beside it: {}", crate::context::named(&alpha.version, alpha.title.as_deref()));
        out.push_str(&render_stage(Some(&alpha.milestone), &alpha.tasks, &alpha.asleep, &[]));
    }

    let neighbours = render_neighbours(screen);
    if !neighbours.is_empty() {
        out.push('\n');
        out.push_str(&neighbours);
    }

    if !screen.documents.is_empty() || screen.files.count > 0 {
        out.push('\n');
        out.push_str("Written down:\n");
        let (documents, omitted) = crate::db::foremost(screen.documents.clone());
        for doc in &documents {
            let _ = writeln!(
                out,
                "  {:<9} {:<34} {}  rigger doc show {} {}",
                doc.kind,
                trim_to(&doc.title, 34),
                crate::db::day_of(&doc.updated_at),
                screen.name,
                doc.slug
            );
        }
        if omitted > 0 {
            let _ = writeln!(out, "  {}", crate::db::more_documents(omitted, &screen.name));
        }
        // The files are one line, not one each: a hub keeps a folder of
        // samples or a scrape in parts, and the screen is for finding them.
        if screen.files.count > 0 {
            let kept = format!(
                "{} kept, {}",
                crate::commands::plural(screen.files.count, "file", "files"),
                crate::commands::doc::size_of(screen.files.bytes)
            );
            let _ = writeln!(out, "  {:<9} {:<34}             rigger doc files {}", "files", kept, screen.name);
        }
    }

    if let Some(next) = &screen.next_step {
        out.push('\n');
        out.push_str("Next step\n");
        let _ = writeln!(out, "  {}", trim_to(next.text.lines().next().unwrap_or("").trim(), 96));
        let _ = writeln!(out, "  ({})", next.standing());
    }
    out
}

/// Who this project stands beside, and who is waiting on it.
///
/// This is the half of a project's README that used to be prose - "the agent
/// and its server are two halves of one thing", "the door one built is what
/// the other needs" - written once in each of two hubs and true in
/// neither after a month. Printed from the links instead, so it is as
/// current as the last thing recorded.
///
/// The three kinds get three headings because they are three different
/// facts. Folding them into one list of neighbours would say that an
/// application stands beside its library the way an agent stands beside its
/// server, and the whole point of the distinction is that it does not.
fn render_neighbours(screen: &Screen) -> String {
    let mut out = String::new();
    let heading = |out: &mut String, text: &str| {
        let _ = writeln!(out, "{text}:");
    };

    for (kind, title) in [
        (link::Kind::Pair, "Paired with"),
        (link::Kind::Consumer, "Draws on"),
        (link::Kind::Donor, "Drawn on by"),
    ] {
        let of_kind: Vec<&link::Link> = screen.links.iter().filter(|l| l.kind == kind).collect();
        if of_kind.is_empty() {
            continue;
        }
        heading(&mut out, title);
        for found in of_kind {
            let far = match &found.far.version {
                Some(version) => format!("{} {version}", found.far.project),
                None => found.far.project.clone(),
            };
            // The near version only when there is one: the anchor is what
            // the pair was agreed at, and a blank there reads as a missing
            // version rather than as a tie that has none.
            let near = match &found.near.version {
                Some(version) => format!(" (here: {version})"),
                None => String::new(),
            };
            let note = found.note.as_deref().map(|n| format!(" — {n}")).unwrap_or_default();
            // What a consumer reads, when the tie says: it is what a breaking
            // release of the other end has to reach to move it.
            let reading = match (found.waits, found.reads.is_empty()) {
                (false, true) => String::new(),
                (false, false) => format!(" · reads {}", found.reads.join(", ")),
                (true, _) => " · waits: not read yet".to_string(),
            };
            let _ = writeln!(out, "  {far}{near}{reading}{note}");
        }
    }

    if !screen.asked.is_empty() {
        heading(&mut out, "Neighbours are asking for");
        for wish in &screen.asked {
            let first = wish.body.lines().next().unwrap_or("").trim();
            let _ = writeln!(out, "  [{}] {} — {}", wish.id, trim_to(first, 72), wish.asked_by);
        }
    }
    out
}

/// A task's status as one character, so the list reads as a column.
fn mark(status: &str) -> char {
    match status {
        "done" => 'x',
        "dropped" => '-',
        "active" => '>',
        "frozen" | "waiting-handoff" => '~',
        _ => ' ',
    }
}

pub(crate) fn trim_to(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let cut: String = text.chars().take(limit.saturating_sub(1)).collect();
    format!("{}…", cut.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> Screen {
        Screen {
            name: "sample".into(),
            about: Some("A sample product".into()),
            path: "C:\\dev\\sample".into(),
            kind: crate::db::Kind::Repo,
            remote: None,
            weight: 3,
            retired_at: None,
            gate: Some("cargo test".into()),
            on_session_end: None,
            hub_path: None,
            last_shipped: Some(("v0.2.0".into(), "2026-09-10".into())),
            delivery: None,
            checks: Vec::new(),
            owed: Vec::new(),
            early: None,
            versions_planned: 3,
            later: Default::default(),
            tasks_open: 4,
            commits_since_tag: Some(2),
            stage: None,
            assembled: Vec::new(),
            alpha: None,
            documents: Vec::new(),
            files: Files::default(),
            questions: 0,
            wishes: 0,
            links: Vec::new(),
            asked: Vec::new(),
            next_step: None,
        }
    }

    #[test]
    fn the_screen_opens_with_what_the_project_is() {
        let text = render(&screen());
        assert!(text.starts_with("sample\nA sample product\n"), "{text}");
        assert!(text.contains("Last shipped v0.2.0 on 2026-09-10, 2 commits since"), "{text}");
        assert!(text.contains("cargo test"), "the gate is on the screen: {text}");
    }

    #[test]
    fn a_project_that_has_shipped_nothing_says_so_rather_than_nothing() {
        let mut s = screen();
        s.last_shipped = None;
        s.commits_since_tag = None;
        let text = render(&s);
        assert!(text.contains("Nothing shipped yet"), "{text}");
    }

    #[test]
    fn one_commit_since_the_tag_is_not_pluralised() {
        let mut s = screen();
        s.commits_since_tag = Some(1);
        assert!(render(&s).contains("1 commit since"), "{}", render(&s));
        // And a tag with nothing after it says nothing at all, rather than
        // "0 commits since", which reads as news when it is the opposite.
        s.commits_since_tag = Some(0);
        assert!(!render(&s).contains("commit"), "{}", render(&s));
    }

    #[test]
    fn a_document_carries_the_command_that_opens_it() {
        let mut s = screen();
        s.documents = vec![DocLine {
            kind: "vision".into(),
            slug: "vision".into(),
            title: "Vision of sample".into(),
            updated_at: "2026-09-12T08:00:00Z".into(),
        }];
        let text = render(&s);
        assert!(text.contains("rigger doc show sample vision"), "{text}");
        // The day, not the timestamp: a screen is read, not parsed.
        assert!(text.contains("2026-09-12") && !text.contains("08:00:00"), "{text}");
    }

    fn link_of(kind: link::Kind, far: &str, far_version: Option<&str>, near_version: Option<&str>) -> link::Link {
        link::Link {
            id: 1,
            kind,
            near: link::End {
                project: "sample".into(),
                version: near_version.map(String::from),
                shipped: near_version.map(|_| false),
            },
            far: link::End {
                project: far.into(),
                version: far_version.map(String::from),
                shipped: far_version.map(|_| false),
            },
            note: None,
            reads: Vec::new(),
            waits: false,
        }
    }

    /// The three kinds are three facts, so they get three headings: a
    /// project that draws on another does not stand beside it.
    #[test]
    fn the_neighbours_are_told_apart_by_what_the_tie_is() {
        let mut s = screen();
        s.links = vec![
            link_of(link::Kind::Pair, "sample-server", Some("v0.3.0"), Some("v0.9.0")),
            link_of(link::Kind::Consumer, "widgets", None, None),
            link_of(link::Kind::Donor, "downstream", None, None),
        ];
        let text = render(&s);
        assert!(text.contains("Paired with:\n  sample-server v0.3.0 (here: v0.9.0)"), "{text}");
        assert!(text.contains("Draws on:\n  widgets\n"), "{text}");
        assert!(text.contains("Drawn on by:\n  downstream\n"), "{text}");
    }

    /// A tie that says what it reads says so on the screen, and one whose
    /// reading is still to come says that instead.
    #[test]
    fn what_a_consumer_reads_is_on_its_line() {
        let mut s = screen();
        let mut reads = link_of(link::Kind::Consumer, "widgets", None, None);
        reads.reads = vec!["src/api.rs".into(), "version".into()];
        let mut waits = link_of(link::Kind::Consumer, "gadgets", None, None);
        waits.waits = true;
        s.links = vec![reads, waits];
        let text = render(&s);
        assert!(text.contains("  widgets · reads src/api.rs, version\n"), "{text}");
        assert!(text.contains("  gadgets · waits: not read yet\n"), "{text}");
    }

    /// A project tied to nothing prints no heading at all, rather than an
    /// empty one that reads as a thing gone missing.
    #[test]
    fn a_project_with_no_ties_says_nothing_about_them() {
        let text = render(&screen());
        assert!(!text.contains("Paired with"), "{text}");
        assert!(!text.contains("Neighbours are asking"), "{text}");
    }

    /// A neighbour's wish carries the id that resolves it and the name of
    /// who asked: an order with no sender is one nobody can answer.
    #[test]
    fn a_wish_from_a_neighbour_names_the_neighbour_and_its_id() {
        let mut s = screen();
        s.asked = vec![Asked {
            id: 42,
            body: "A gate for the docs address".into(),
            asked_by: "gadget".into(),
        }];
        let text = render(&s);
        assert!(text.contains("Neighbours are asking for:"), "{text}");
        assert!(text.contains("[42] A gate for the docs address — gadget"), "{text}");
    }

    #[test]
    fn a_long_title_is_cut_and_says_it_was() {
        let long = "я".repeat(200);
        assert_eq!(trim_to(&long, 34).chars().count(), 34);
        assert!(trim_to(&long, 34).ends_with('…'));
    }
}
