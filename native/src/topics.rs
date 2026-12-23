//! Forum topics: the strip above a forum group's messages and the topic
//! that is open. Mirrors `folders.rs` for the model plumbing.

use std::cell::RefCell;

use oxigram_core::chats::{self, TopicRow};
use slint::{ModelRc, VecModel};

use crate::{AppWindow, FolderTab, run, tg, with_app};

struct State {
    rows: Vec<TopicRow>,
    forum: bool,
}

thread_local! {
    static STATE: RefCell<State> = const { RefCell::new(State { rows: Vec::new(), forum: false }) };
}

pub fn is_forum() -> bool {
    STATE.with(|state| state.borrow().forum)
}

/// Clears the strip (chat closed, account switched, another chat opened).
pub fn reset() {
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        state.rows.clear();
        state.forum = false;
    });
    if let Some(ui) = crate::ui() {
        ui.set_chat_forum(false);
        ui.set_topic_tabs(ModelRc::new(VecModel::from(Vec::new())));
    }
}

pub fn wire(window: &AppWindow) {
    window.on_pick_topic(|index| {
        let id = STATE.with(|state| state.borrow().rows.get(index as usize).map(|row| row.id));
        let Some(id) = id else { return };
        let Some(peer) = with_app(|app| app.chat).flatten() else { return };
        crate::open_forum_topic(peer, id);
    });
    window.on_topic_new_created(|title| {
        let title = title.trim().to_owned();
        if title.is_empty() {
            return;
        }
        let Some(Some((peer, generation))) =
            with_app(|app| app.chat.map(|peer| (peer, app.generation)))
        else {
            return;
        };
        run(
            async move { chats::create_forum_topic(tg(), peer, &title).await },
            move |created| {
                let Ok(id) = created else {
                    crate::menus::toast(&crate::tr!("Could not create the topic"));
                    return;
                };
                // Refresh the strip from the server, then open the new topic.
                run(
                    async move { chats::forum_topics(tg(), peer).await },
                    move |topics| {
                        let open = with_app(|app| {
                            if app.chat != Some(peer) || app.generation != generation {
                                return false;
                            }
                            if let Ok(rows) = topics {
                                STATE.with(|state| {
                                    let mut state = state.borrow_mut();
                                    state.rows = rows;
                                    state.forum = true;
                                });
                            }
                            true
                        })
                        .unwrap_or(false);
                        if open {
                            crate::open_forum_topic(peer, id);
                        }
                    },
                );
            },
        );
    });
}

/// Probes whether `peer` is a forum group: if so, fills the strip and opens
/// General (1). Otherwise runs `fallback` (the normal history load).
pub fn load(peer: i64, generation: u64, jump_after: Option<i32>) {
    run(async move { chats::forum_topics(tg(), peer).await }, move |found| {
        let rows = match found {
            Ok(rows) if !rows.is_empty() => rows,
            _ => {
                crate::load_history(peer, generation, jump_after);
                return;
            }
        };
        let open = with_app(|app| {
            if app.chat != Some(peer) || app.generation != generation {
                return false;
            }
            STATE.with(|state| {
                let mut state = state.borrow_mut();
                state.rows = rows;
                state.forum = true;
            });
            true
        })
        .unwrap_or(false);
        if open {
            crate::open_forum_topic(peer, 1);
        }
    });
}

/// Redraws the strip; `active` is the topic whose messages are shown.
pub fn refresh(active: Option<i32>) {
    let (tabs, forum) = STATE.with(|state| {
        let state = state.borrow();
        let tabs: Vec<FolderTab> = state
            .rows
            .iter()
            .map(|row| FolderTab {
                title: row.title.as_str().into(),
                unread: row.unread,
                on: Some(row.id) == active,
            })
            .collect();
        (tabs, state.forum)
    });
    if let Some(ui) = crate::ui() {
        ui.set_chat_forum(forum);
        ui.set_topic_tabs(ModelRc::new(VecModel::from(tabs)));
    }
}
