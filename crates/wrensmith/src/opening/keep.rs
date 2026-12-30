// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The answers of the person, and what happens when one cannot be kept.

use std::sync::Arc;

use gpui_kit::component::notification::NotificationType;
use gpui_kit::{App, AppContext, Context};
use wrensmith_project::trust::{GitTrust, NotRemembered};
use wrensmith_project::{ChangeError, ProjectRoot};

use super::{Opening, Stage};
use crate::language::Text;
use crate::messages::{self, Message, Topic, words};
use crate::project::{Agreed, Found, Git};
use crate::{projects, tasks};

impl Opening {
    /// Trusts the project, as the button says. Only that button calls it.
    pub(super) fn trust(&mut self, cx: &mut Context<Self>) {
        let file = projects::the(cx).read(cx).trust_file();
        let Some(now) = self.now.as_mut().filter(|now| !now.is_keeping) else {
            return;
        };
        let (Stage::Ask(asked), Some(file)) = (&now.stage, file) else {
            return;
        };
        let number = now.number;
        let (question, game) = (Arc::clone(&asked.question), asked.game.clone());
        let git_is_known = asked.git_is_known;
        now.is_keeping = true;
        let granting = {
            let question = Arc::clone(&question);
            tasks::on_own_thread("trust", move || file.user_trusts(&question), cx)
        };
        now.work = cx.spawn(async move |this, cx| {
            let granted = granting.await;
            // Fails when the app ends.
            drop(this.update(cx, |this, cx| {
                if this.at(number).is_none() {
                    return;
                }
                let Ok(granted) = granted else {
                    // The button is off while a file cannot be read, so only a new look helps.
                    this.look_again(cx);
                    return;
                };
                if let Err(why) = &granted.remembered {
                    tell(why, cx);
                }
                let found = Found {
                    root: question.root.clone(),
                    game,
                    agreed: Some(Agreed {
                        project: granted.project,
                        git: if git_is_known {
                            Git::Known(granted.git)
                        } else {
                            Git::NoAnswer
                        },
                        question,
                        new_ai_files: Vec::new(),
                    }),
                };
                this.open(found, cx);
            }));
        });
        cx.notify();
    }

    /// Opens the project, and runs nothing of it.
    pub(super) fn open_without_trust(&mut self, cx: &mut Context<Self>) {
        let Some(now) = self.now.as_ref().filter(|now| !now.is_keeping) else {
            return;
        };
        if let Stage::Ask(asked) = &now.stage {
            let found = Found {
                root: asked.question.root.clone(),
                game: asked.game.clone(),
                agreed: None,
            };
            self.open(found, cx);
        }
    }

    /// Lets Git run in the project, as the button says. Only that button calls it.
    pub(super) fn allow_git(&mut self, cx: &mut Context<Self>) {
        let file = projects::the(cx).read(cx).trust_file();
        let Some(now) = self.now.as_mut().filter(|now| !now.is_keeping) else {
            return;
        };
        let (Stage::AskGit(asked), Some(file)) = (&now.stage, file) else {
            return;
        };
        let Some((project, _)) = asked.trusted.clone() else {
            return;
        };
        let number = now.number;
        let (question, game) = (Arc::clone(&asked.question), asked.game.clone());
        now.is_keeping = true;
        let granting = {
            let (project, question) = (project.clone(), Arc::clone(&question));
            tasks::on_own_thread(
                "trust",
                move || file.user_trusts_git(&project, &question),
                cx,
            )
        };
        now.work = cx.spawn(async move |this, cx| {
            let granted = granting.await;
            // Fails when the app ends.
            drop(this.update(cx, |this, cx| {
                if this.at(number).is_none() {
                    return;
                }
                let Ok(granted) = granted else {
                    this.look_again(cx);
                    return;
                };
                if let Err(why) = &granted.remembered {
                    tell(why, cx);
                }
                let found = Found {
                    root: question.root.clone(),
                    game,
                    agreed: Some(Agreed {
                        project,
                        git: Git::Known(GitTrust::Trusted(Box::new(granted.git))),
                        question,
                        new_ai_files: Vec::new(),
                    }),
                };
                this.open(found, cx);
            }));
        });
        cx.notify();
    }

    /// Looks at the same folder once more, for example after the person repaired a file.
    pub(super) fn look_again(&mut self, cx: &mut Context<Self>) {
        if let Some(now) = &self.now {
            self.waiting.push_front(now.request.clone());
            self.finish(cx);
        }
    }
}

/// Tells that the app asks about this project again next time.
pub(super) fn tell(why: &NotRemembered, cx: &mut App) {
    tracing::warn!("an answer about trust was not kept");
    let reason = match why {
        NotRemembered::NameIsNoText => Text::new("trust.not_kept.name"),
        NotRemembered::Change(ChangeError::Newer { .. }) => Text::new("trust.not_kept.newer"),
        _ => Text::new("trust.not_kept.what_to_do"),
    };
    messages::show(message(Text::new("trust.not_kept.title"), reason), cx);
}

/// Takes back that a project is trusted, in every window and in the next start.
pub(crate) fn forget(root: ProjectRoot, cx: &mut App) {
    let Some(file) = projects::the(cx).read(cx).trust_file() else {
        return;
    };
    let forgetting = cx.background_spawn(async move { file.forget(&root) });
    let task = cx.spawn(async move |cx| {
        if forgetting.await.is_err() {
            tracing::warn!("the trust in a project was not taken back");
            cx.update(|cx| {
                let title = Text::new("trust.not_taken_back.title");
                let reason = Text::new("trust.not_taken_back.what_to_do");
                messages::show(message(title, reason), cx);
            });
        }
    });
    tasks::keep(task, cx);
}

fn message(title: Text, reason: Text) -> Message {
    Message {
        topic: Topic::TrustNotKept,
        kind: NotificationType::Warning,
        title: words(title),
        lines: vec![words(reason)],
        offers: Vec::new(),
        on_close: None,
    }
}
