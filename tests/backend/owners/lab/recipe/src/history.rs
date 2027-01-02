// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn project_with_group(group: &str) -> RecipeProject {
    let mut project = RecipeProject::default();
    project.recipes[0].group = group.to_string();
    project
}

#[test]
fn undo_and_redo_walk_the_recorded_projects_in_order() {
    let mut history = ProjectHistory::default();
    let first = project_with_group("first");
    let second = project_with_group("second");
    let third = project_with_group("third");
    assert!(!history.can_undo());
    assert!(!history.can_redo());
    history.record(first.clone());
    history.record(second.clone());
    assert!(history.can_undo());
    assert_eq!(history.undo(third.clone()), Some(second.clone()));
    assert_eq!(history.undo(second.clone()), Some(first.clone()));
    assert_eq!(history.undo(first.clone()), None);
    assert_eq!(history.redo(first), Some(second.clone()));
    assert_eq!(history.redo(second), Some(third.clone()));
    assert_eq!(history.redo(third), None);
}

#[test]
fn a_new_record_discards_the_redo_trail() {
    let mut history = ProjectHistory::default();
    let first = project_with_group("first");
    let second = project_with_group("second");
    history.record(first.clone());
    assert_eq!(history.undo(second.clone()), Some(first));
    assert!(history.can_redo());
    history.record(project_with_group("third"));
    assert!(!history.can_redo());
    assert_eq!(history.redo(second), None);
}

#[test]
fn repeated_snapshots_do_not_stack_and_the_oldest_steps_are_trimmed() {
    let mut history = ProjectHistory::default();
    let first = project_with_group("first");
    history.record(first.clone());
    history.record(first);
    let mut current = project_with_group("current");
    let mut undone = 0;
    while history.can_undo() {
        let Some(previous) = history.undo(current.clone()) else {
            break;
        };
        current = previous;
        undone += 1;
    }
    assert_eq!(undone, 1);
    for index in 0..(MAX_HISTORY + 5) {
        history.record(project_with_group(&index.to_string()));
    }
    let mut undone = 0;
    while let Some(previous) = history.undo(current) {
        current = previous;
        undone += 1;
        if undone > MAX_HISTORY {
            break;
        }
    }
    assert_eq!(undone, MAX_HISTORY);
}
