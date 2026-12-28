//! `rigger show` and `rigger context`: a project's screen, and the packet an assistant starts from.

use anyhow::Result;

use crate::commands::project_here;
use crate::context;
use crate::db::Db;
use crate::repo;
use crate::show;

pub(crate) fn show_project(project: Option<&str>, json: bool) -> Result<()> {
    let db = Db::current()?;
    let project = project_here(&db, project)?;
    let about = repo::about(&project);
    let screen = show::build(&db, &project, about)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&screen)?);
        return Ok(());
    }
    print!("{}", show::render(&screen));
    Ok(())
}

pub(crate) fn show_context(project: Option<&str>, json: bool, explain: bool, budget: usize) -> Result<()> {
    let db = Db::current()?;
    let project = project_here(&db, project)?;
    let packet = context::build(&db, &project, budget)?;

    if json {
        println!("{}", serde_json::to_string_pretty(&packet)?);
        return Ok(());
    }
    let text = context::render(&packet);
    print!("{text}");
    if explain {
        println!("\n## Cost");
        for cost in context::costs(&packet) {
            println!("{:<14} {:>5} tokens", cost.section, cost.tokens);
        }
        println!("{:<14} {:>5} tokens of {budget}", "total", context::estimate_tokens(&text));
        // What the budget refused, by name. The packet says how many
        // events it dropped; this says which, so that "there is something
        // you have not seen" can be acted on.
        print!("{}", context::render_dropped(&packet));
    }
    Ok(())
}
