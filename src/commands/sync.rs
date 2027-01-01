//! `rigger sync`: tags and commits read into facts.

use super::NO_PROJECT;
use anyhow::{Context, Result};

use crate::checks;
use crate::commands::{first_line, plural, working_project};
use crate::db;
use crate::db::Db;
use crate::github::Unread;
use crate::sync;

/// Reads git for one project, or for every recorded project.
pub(crate) fn sync_projects(project: Option<&str>, json: bool) -> Result<()> {
    let db = Db::current()?;
    let mut projects = match project {
        Some(name) => vec![working_project(&db, name)?],
        None => db.projects()?,
    };
    if projects.is_empty() && !json {
        println!("{NO_PROJECT}");
        return Ok(());
    }
    // Git first: where a repository is comes before what is asked of it there.
    let read: Vec<_> = projects.iter().filter(|project| project.kind.reads_git()).collect();
    let git_says = sync::sync_all(&db, &read)?;
    for report in &git_says {
        if let (Some(remote), Some(project)) = (&report.remote, projects.iter_mut().find(|project| project.name == report.project)) {
            project.remote = Some(remote.clone());
        }
    }
    let mut git_says = git_says.into_iter();
    let mut reports = Vec::new();
    // Why GitHub stopped being asked, once it has. Offline, every project
    // would fail the same way, and eighteen lines saying so hide the one
    // project that changed; the first failure ends the asking for the run.
    let mut unreachable: Option<String> = None;
    // One question for all of them, and the first of the run.
    let mut stand = match checks::read(&db, &projects, jiff::SignedDuration::ZERO)? {
        Ok(read) => read,
        // No `gh` is a way of working, not a failure: the tag stays the fact it
        // always was, and nothing is said.
        Err(Unread::NoGh) => {
            unreachable = Some(String::new());
            Vec::new()
        }
        Err(Unread::Failed(why)) => {
            unreachable = Some(why);
            Vec::new()
        }
    };
    for project in &projects {
        // A place the record keeps for itself has no repository, and asking
        // git about it would warn on every run about a project working
        // exactly as intended. Named on its own it says so once, rather
        // than failing at something it was never meant to do.
        if !project.kind.reads_git() {
            if projects.len() == 1 {
                match project.kind {
                    db::Kind::Folder => println!("{} is a folder with no repository; there is no git to read", project.name),
                    _ => println!("{} is a place the record keeps for itself; there is no repository to read", project.name),
                }
            }
            continue;
        }
        let mut report = git_says.next().context("a repository nobody read")?;
        if unreachable.is_none() {
            match sync::read_delivery(&db, project)? {
                Ok(note) => report.delivery = note,
                Err(Unread::NoGh) => unreachable = Some(String::new()),
                Err(Unread::Failed(why)) => unreachable = Some(why),
            }
        }
        report.checks = stand.extract_if(.., |read| read.project == project.id).collect();
        reports.push(report);
    }

    if json {
        println!("{}", serde_json::to_string_pretty(&reports)?);
        return Ok(());
    }
    let many = projects.len() > 1;
    let said = reports.iter().filter(|report| print_sync(report, many)).count();
    if said == 0 && many {
        println!("Nothing changed in {}", plural(reports.len(), "project", "projects"));
    }
    if let Some(why) = unreachable.filter(|w| !w.is_empty()) {
        println!(
            "GitHub was not read, so checks, releases and publish runs were not looked at: {}",
            first_line(&why)
        );
    }
    Ok(())
}

/// One project's sync, as a line or as a paragraph.
///
/// A quiet project prints nothing when several are synced at once: a run
/// across the whole line is read for what changed, and seventeen "nothing
/// changed" lines hide the two that did. Whether it said anything comes back,
/// so that a run in which nothing did is not silent.
fn print_sync(report: &sync::Report, many: bool) -> bool {
    let quiet =
        !report.changed() && report.untagged.is_empty() && report.warnings.is_empty() && report.short_delivery().is_none() && !report.checks_call_for_work();
    if many && quiet {
        return false;
    }
    println!("{}:", report.project);
    for warning in &report.warnings {
        println!("  note: {warning}");
    }
    if let Some(remote) = &report.remote {
        println!("  address    {remote}");
    }
    let newly: Vec<&sync::Shipped> = report.shipped.iter().filter(|s| s.newly).collect();
    for shipped in &newly {
        let unplanned = report.unplanned.contains(&shipped.version);
        let note = if unplanned { "  (not in the plan)" } else { "" };
        println!("  shipped    {} on {}{note}", shipped.version, shipped.date);
    }
    if report.other_tags > 0 && report.shipped.is_empty() {
        println!(
            "  tags       {} here, and none names a release of {}",
            plural(report.other_tags as usize, "tag", "tags"),
            report.project
        );
    }
    for early in report.early.iter().filter(|e| e.newly) {
        println!("  early      {} on {}", early.version, early.date);
    }
    for version in &report.reopened {
        println!("  reopened   {version}: an early build of it had closed it");
    }
    if report.changes_recorded > 0 {
        let read = plural(report.changes_recorded as usize, "change", "changes");
        println!("  read       {read} from commit messages");
    }
    if report.changes_found_again > 0 {
        println!(
            "  rewritten  {} found again under the commits' new hashes",
            plural(report.changes_found_again as usize, "change", "changes")
        );
    }
    // Said on every run until somebody settles it, so in one line however many
    // there are.
    match report.untagged.as_slice() {
        [] => {}
        [version] => println!("  no tag     {version} is closed in the plan"),
        [version, rest @ ..] => println!(
            "  no tag     {version} and {} more are closed in the plan; `rigger doctor` names them",
            rest.len()
        ),
    }
    // A short delivery is said on every run until it is fixed: it is not
    // news but a standing fault, and the calendar counts the version as
    // shipped all the while. A full one is said once, when it is learnt.
    if let Some(note) = &report.delivery
        && (note.state.is_short() || note.newly)
    {
        println!("  delivery   {}: {}", note.version, note.state.describe());
    }
    // So is a branch that is red or was not checked to the end; that it is
    // green again is said once.
    for read in report.checks.iter().filter(|read| read.checks.call_for_work() || read.mended()) {
        println!("  checks     {}", read.checks.line());
    }
    // Activity is state, not news: it says the same thing on every run until
    // someone commits. Printed when there is something else to say, so a run
    // that changed nothing does not end with a line that looks like it did.
    if report.commits_since_tag > 0 && !quiet {
        let since = match report.shipped.iter().max_by_key(|s| db::version_order(&s.version)) {
            Some(newest) => format!(" since {}", newest.version),
            None => String::new(),
        };
        let when = report.last_commit_at.as_deref().unwrap_or("unknown");
        let commits = report.commits_since_tag;
        let plural = if commits == 1 { "commit" } else { "commits" };
        println!("  activity   {commits} {plural}{since}, last on {when}");
    }
    // A card is news when this read tied it to the repository or found new
    // commits for it; a branch already known is state, like activity.
    for card in report.cards.iter().filter(|c| c.linked_now || c.new_commits > 0) {
        let mut said = Vec::new();
        if card.new_commits > 0 {
            let plural = if card.new_commits == 1 { "commit" } else { "commits" };
            said.push(format!("{} new {plural}", card.new_commits));
        }
        if card.branches > 0 {
            let plural = if card.branches == 1 { "branch" } else { "branches" };
            said.push(format!("{} {plural}", card.branches));
        }
        if card.linked_now {
            said.push("linked now".to_string());
        }
        println!("  card       {}: {}", card.key, said.join(", "));
    }
    if quiet {
        println!("  nothing changed");
    }
    true
}
