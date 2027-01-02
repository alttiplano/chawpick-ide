use crate::{Error, Result, Snapshot};

pub(super) fn commit(
    review: &Snapshot,
    current: &Snapshot,
    message: String,
    write: impl FnOnce(&[&str], String) -> Result<()>,
) -> Result<()> {
    if current.operation_pending
        || message.trim().is_empty()
        || message.contains('\0')
        || !review.matches_review(current)
        || !current.changes.iter().any(|c| c.staged())
        || current.changes.iter().any(|c| c.conflict)
    {
        return Err(Error::Changed);
    }
    write(&["commit", "-F", "-"], message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::changes::tests::sample;

    #[test]
    fn first_commit_only_requires_staged_files_and_a_message() {
        let mut data = sample('.', '?');
        data.head = None;
        let run = |data: &Snapshot| {
            commit(data, data, "first".into(), |args, message| {
                assert_eq!(args, ["commit", "-F", "-"]);
                assert_eq!(message, "first");
                Ok(())
            })
        };
        assert_eq!(run(&data), Err(Error::Changed));
        data.changes[0].index = 'A';
        data.changes[0].worktree = '.';
        assert_eq!(run(&data), Ok(()));
    }

    #[test]
    fn local_message_is_exact_and_only_sent_on_request() {
        let data = sample('M', 'M');
        let text = "🌱 更新\n\nmessage\n".repeat(8000);
        for message in ["  \n", "\0"] {
            assert_eq!(
                commit(&data, &data, message.into(), |_, _| panic!()),
                Err(Error::Changed)
            );
        }
        let mut writes = 0;
        commit(&data, &data, text.clone(), |args, input| {
            writes += 1;
            assert_eq!(args, ["commit", "-F", "-"]);
            assert_eq!(input, text);
            Ok(())
        })
        .unwrap();
        assert_eq!(writes, 1);
    }
}

#[cfg(test)]
mod validation {
    use super::*;
    use crate::changes::tests::sample;
    #[test]
    fn rejects_changed_index_head_branch_conflict_and_incompatible_operation() {
        let reviewed = sample('M', '.');
        for variant in 0..6 {
            let mut current = sample('M', '.');
            match variant {
                0 => current.changes[0].index_entry.push(2),
                1 => current.head = Some("other".into()),
                2 => current.branch = None,
                3 => current.changes[0].conflict = true,
                4 => current.operation_pending = true,
                _ => current.changes.clear(),
            }
            assert_eq!(
                commit(&reviewed, &current, "test".into(), |_, _| panic!()),
                Err(Error::Changed)
            );
        }
        for failure in [Error::Identity, Error::Failed, Error::Cancelled] {
            assert_eq!(
                commit(&reviewed, &reviewed, "test".into(), |_, _| Err(failure)),
                Err(failure)
            );
        }
    }
}
