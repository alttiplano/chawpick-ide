use super::*;
use std::fs;

#[test]
fn partial_and_truncated_are_distinct_and_batches_are_bounded() {
    let dir = tempfile::tempdir().unwrap();
    for p in ["a", "b", "c", "d"] {
        fs::write(dir.path().join(p), "").unwrap();
    }
    let q = Query::compile("x", Options::default()).unwrap();
    for (limit, expected) in [
        (129, Outcome::Complete { skipped: 2 }),
        (128, Outcome::Truncated { skipped: 2 }),
    ] {
        let mut count = 0;
        let outcome = search_with_limit(
            dir.path(),
            &q,
            limit,
            |path, _| match path.to_str().unwrap() {
                "a" => Err(Skip::Unavailable),
                "b" => Err(Skip::NonText),
                "c" => Ok(("x".repeat(MAX_FILE_BYTES + 1), ())),
                _ => Ok(("x".repeat(129), ())),
            },
            || false,
            |batch| {
                let n = batch.iter().map(|f| f.hits.len()).sum::<usize>();
                assert!((1..=64).contains(&n));
                count += n;
                true
            },
        );
        assert_eq!(outcome, expected);
        assert_eq!(count, limit);
    }
}

#[test]
fn closing_consumer_stops_before_the_next_file() {
    let dir = tempfile::tempdir().unwrap();
    for p in ["a", "b"] {
        fs::write(dir.path().join(p), "hit").unwrap();
    }
    let q = Query::compile("hit", Options::default()).unwrap();
    let files = std::cell::Cell::new(0);
    let result = search_with_limit(
        dir.path(),
        &q,
        10,
        |path, _| {
            files.set(files.get() + 1);
            Ok((fs::read_to_string(dir.path().join(path)).unwrap(), 42))
        },
        || false,
        |batch| {
            assert_eq!(batch[0].version, 42);
            false
        },
    );
    assert_eq!(result, Outcome::Cancelled);
    assert_eq!(files.get(), 1);
}

#[test]
fn cancellation_during_a_dense_file_stops_before_the_next_batch() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("dense"), "").unwrap();
    let q = Query::compile("x", Options::default()).unwrap();
    let stop = std::cell::Cell::new(false);
    let result = search(
        dir.path(),
        &q,
        |_, _| Ok(("x".repeat(100_000), ())),
        || stop.get(),
        |batch| {
            assert!(!stop.replace(true));
            assert_eq!(batch[0].hits.len(), 1);
            true
        },
    );
    assert_eq!(result, Outcome::Cancelled);
    assert!(stop.get());
}
