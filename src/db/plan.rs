//! Where a plan stands: what waits for its release, what is being built, and
//! what is built beside it.

use anyhow::Result;

use super::tasks::{row_to_task, task_columns};
use super::theme::PLAN_ORDER;
use super::{Db, Kind, Milestone, SetAside, Task, today, version_order};

/// A version being built and the tasks still open under it.
#[derive(Debug)]
pub struct CurrentStage {
    pub version: String,
    pub title: Option<String>,
    /// Something is written about it beyond its tasks.
    pub noted: bool,
    /// What it promises, when it is a milestone.
    pub milestone: Option<Milestone>,
    /// The open tasks that are awake.
    pub tasks: Vec<Task>,
    /// The open tasks put to sleep, each with its day.
    pub asleep: Vec<Task>,
    /// Earlier versions passed over because every task still open in them
    /// is frozen or asleep, lowest first.
    pub set_aside: Vec<SetAside>,
    /// How many of its tasks are done.
    pub closed: usize,
}

impl CurrentStage {
    /// Every task of it is closed and every condition met: what is left of it
    /// is its release. A version planned without tasks says nothing about how
    /// far it has got.
    pub fn is_assembled(&self) -> bool {
        self.closed > 0 && self.tasks.is_empty() && self.asleep.is_empty() && self.milestone.as_ref().is_none_or(|m| m.unmet() == 0)
    }

    /// There is work open in it, and all of that was put down on purpose.
    pub fn is_put_down(&self) -> bool {
        !(self.tasks.is_empty() && self.asleep.is_empty()) && self.tasks.iter().chain(&self.asleep).all(Task::is_put_down)
    }
}

/// Where a plan stands.
#[derive(Debug, Default)]
pub struct PlanNow {
    /// Versions with nothing left but their release, the first to go out first.
    pub assembled: Vec<CurrentStage>,
    /// The stage being built on the stable line.
    pub current: Option<CurrentStage>,
    /// The milestone built beside it.
    pub alpha: Option<CurrentStage>,
}

impl PlanNow {
    /// What goes out next on the stable line: what waits for its release, or
    /// else the stage being built.
    pub fn next_out(&self) -> Option<&CurrentStage> {
        self.assembled.first().or(self.current.as_ref())
    }
}

impl Db {
    /// Where a project's plan stands.
    ///
    /// The stage being built is the lowest version number still to be done: by
    /// number, not by row, because a plan lists its stages in whatever order
    /// the owner wrote them. One with nothing left but its release is not being
    /// built any more, and work goes on with the one after it.
    ///
    /// A folder's version ends when its rules say so and not in a tag, so in a
    /// folder nothing waits for a release.
    pub fn plan_now(&self, project_id: i64) -> Result<PlanNow> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, name, title FROM versions WHERE project_id = ?1 AND status = 'planned'")?;
        let rows = stmt.query_map([project_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        let mut planned: Vec<(i64, String, Option<String>)> = rows.collect::<rusqlite::Result<_>>()?;
        planned.sort_by_key(|(_, name, _)| version_order(name));
        let mut now = PlanNow::default();
        if planned.is_empty() {
            return Ok(now);
        }
        let kind: String = self.conn.query_row("SELECT kind FROM projects WHERE id = ?1", [project_id], |r| r.get(0))?;
        let folder = kind == Kind::Folder.as_str();
        let alpha = self.alpha_of(project_id)?;

        let mut set_aside = Vec::new();
        let mut first_put_down = None;
        for (id, version, title) in planned {
            if alpha == Some(id) {
                now.alpha = Some(self.stage(id, version, title)?);
                continue;
            }
            if now.current.is_some() {
                continue;
            }
            let mut stage = self.stage(id, version, title)?;
            // A version whose every open task was put down on purpose is not
            // being built: holding it current would keep the packet naming
            // a stage nobody works on while the next one is.
            if stage.is_put_down() {
                let open = || stage.tasks.iter().chain(&stage.asleep);
                set_aside.push(SetAside {
                    version: stage.version.clone(),
                    title: stage.title.clone(),
                    frozen: open().filter(|t| t.status == "frozen").count() as u32,
                    asleep: open().filter(|t| t.status != "frozen" && t.snoozed_until.is_some()).count() as u32,
                    unseen: open().filter(|t| t.status != "frozen" && t.snoozed_until.is_none()).count() as u32,
                });
                first_put_down.get_or_insert(stage);
            } else if !folder && stage.is_assembled() {
                now.assembled.push(stage);
            } else {
                stage.set_aside = std::mem::take(&mut set_aside);
                now.current = Some(stage);
            }
        }
        // Everything still to be built was put down. There is no other stage to
        // be on, so the first of them stays current, and says why it is quiet.
        if now.current.is_none()
            && let Some(mut stage) = first_put_down
        {
            stage.set_aside = set_aside.split_off(1);
            now.current = Some(stage);
        }
        Ok(now)
    }

    /// The stage being built on the stable line.
    pub fn current_stage(&self, project_id: i64) -> Result<Option<CurrentStage>> {
        Ok(self.plan_now(project_id)?.current)
    }

    fn stage(&self, id: i64, version: String, title: Option<String>) -> Result<CurrentStage> {
        let today = today();
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {} WHERE t.version_id = ?1 AND t.status <> 'dropped' ORDER BY {PLAN_ORDER}",
            task_columns()
        ))?;
        let all: Vec<Task> = stmt.query_map([id], |r| row_to_task(r, &today))?.collect::<rusqlite::Result<_>>()?;
        let (closed, open): (Vec<Task>, Vec<Task>) = all.into_iter().partition(|t| t.status == "done");
        let (asleep, tasks) = open.into_iter().partition(|t| t.snoozed_until.is_some());
        Ok(CurrentStage {
            version,
            title,
            noted: self
                .conn
                .query_row("SELECT trim(COALESCE(notes, '')) <> '' FROM versions WHERE id = ?1", [id], |r| r.get(0))?,
            milestone: self.milestone(id)?,
            tasks,
            asleep,
            set_aside: Vec::new(),
            closed: closed.len(),
        })
    }
}
