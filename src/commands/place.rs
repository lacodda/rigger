//! What a command is about: a project, or a card of the desk.
//!
//! A card answers to its key, a former key or an alias wherever a project
//! answers to its name. A desk thinks in tickets, and a command that knows only
//! the repository a ticket is worked in has to be told twice.

use anyhow::{Result, bail};

use crate::activity;
use crate::card::{self, Card};
use crate::commands::task::active_card;
use crate::commands::{open_project, project_here};
use crate::db::{Db, On, Project, Session};
use crate::git;
use crate::profile;

#[derive(Debug, Clone)]
pub(crate) struct Place {
    /// The project, or the desk the card is on.
    pub(crate) project: Project,
    pub(crate) card: Option<Card>,
}

impl From<Project> for Place {
    fn from(project: Project) -> Place {
        Place { project, card: None }
    }
}

impl Place {
    /// What it is called: what names it to the next command.
    pub(crate) fn name(&self) -> &str {
        match &self.card {
            Some(card) => &card.key,
            None => &self.project.name,
        }
    }

    pub(crate) fn on(&self) -> On {
        On {
            project: self.project.id,
            card: self.card.as_ref().map(|card| card.id),
        }
    }

    /// The projects the work on it is in: the project itself, or the
    /// repositories a card is worked in.
    pub(crate) fn worked_in(&self, db: &Db) -> Result<Vec<Project>> {
        let Some(card) = &self.card else {
            return Ok(vec![self.project.clone()]);
        };
        let links = db.card_links(card.id)?;
        Ok(links
            .iter()
            .filter_map(|link| db.project_by_name(&link.project).transpose())
            .collect::<Result<Vec<_>>>()?
            .into_iter()
            .filter(|project| project.ensure_working().is_ok())
            .collect())
    }
}

/// What a name means. A project comes first: its name was given on purpose.
pub(crate) fn named(db: &Db, name: &str) -> Result<Place> {
    if db.project_by_name(name)?.is_none() {
        if let Some(card) = db.card_by_ref(name)? {
            return on_the_desk(db, card);
        }
        if let [key] = card::parse(name).ids.as_slice()
            && key.eq_ignore_ascii_case(name.trim())
        {
            bail!("no card named '{key}'; `rigger task take {key}` makes one from kasl's inbox, `rigger task new \"<title>\" --id {key}` makes it by hand");
        }
    }
    Ok(open_project(db, name)?.into())
}

/// What is named, or what the working directory is.
///
/// At a desk a repository on a ticket's branch is that ticket, and a directory
/// of no project - the one that holds all of them, where a ticket worked in
/// several is worked from - is the card in hand.
pub(crate) fn here(db: &Db, name: Option<&str>) -> Result<Place> {
    if let Some(name) = name {
        return named(db, name);
    }
    let project = project_here(db, None);
    if !profile::at_a_desk()? {
        return Ok(project?.into());
    }
    let card = match &project {
        Ok(project) => card_of_branch(db, project)?,
        Err(_) => active_card(db)?,
    };
    match card {
        Some(card) => on_the_desk(db, card),
        None => Ok(project?.into()),
    }
}

/// What a sitting is about.
pub(crate) fn of_sitting(db: &Db, session: &Session) -> Result<Place> {
    Ok(Place {
        project: db.project_of_sitting(session.id)?,
        card: session.card.map(|id| db.card(id)).transpose()?.flatten(),
    })
}

pub(crate) fn on_the_desk(db: &Db, card: Card) -> Result<Place> {
    Ok(Place {
        project: db.desk_project()?,
        card: Some(card),
    })
}

/// The card a repository is on: the one its branch was linked to, or is named
/// after. A branch that names several is none of them.
fn card_of_branch(db: &Db, project: &Project) -> Result<Option<Card>> {
    if !project.kind.reads_git() {
        return Ok(None);
    }
    let Some(branch) = git::open(&project.path).ok().and_then(|repo| repo.head().ok()?.branch) else {
        return Ok(None);
    };
    let mut meant = Vec::new();
    for card in db.cards(Some("open"))? {
        let named = activity::needles(&card).iter().any(|name| activity::names(&branch, name));
        if named
            || db
                .card_links(card.id)?
                .iter()
                .any(|link| link.project == project.name && link.branch.as_deref() == Some(&branch))
        {
            meant.push(card);
        }
    }
    Ok(if meant.len() == 1 { meant.pop() } else { None })
}
