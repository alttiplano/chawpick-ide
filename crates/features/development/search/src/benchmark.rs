use super::*;
use std::fs;

#[test]
#[ignore = "creates up to 100000 temporary files for release measurements"]
fn project_benchmark() {
    use std::hint::black_box;
    for n in [1000, 10000, 100000] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for i in 1..=n {
            let folder = root.join(format!("{:04}", (i - 1) / 100));
            if i % 100 == 1 {
                fs::create_dir(&folder).unwrap();
            }
            let marker = if i % 100 == 0 {
                "// TODO: Review\n"
            } else {
                "// ready\n"
            };
            let last = if i == n { "// unique_hit\n" } else { "" };
            fs::write(
                folder.join(format!("{i:06}.rs")),
                format!("fn probe() {{}}\n// cache cache\n{marker}{last}"),
            )
            .unwrap();
        }
        let query = Query::compile("cache", Options::default()).unwrap();
        measure(n, "walk", || {
            let mut files = 0;
            assert_eq!(
                scanner::walk(
                    root,
                    || false,
                    |path| fs::read_to_string(root.join(path)).ok(),
                    |_| {
                        files += 1;
                        true
                    }
                ),
                Ok(0)
            );
            assert_eq!(files, n);
        });
        measure(n, "match in memory", || {
            let mut count = 0;
            for _ in 0..n {
                query.visit(
                    black_box("fn probe() {}\n// cache cache\n// ready\n"),
                    || false,
                    |h| {
                        black_box(h);
                        count += 1;
                        true
                    },
                );
            }
            assert_eq!(count, n * 2);
        });
        let mut first = Vec::new();
        let mut release = Vec::new();
        for _ in 0..6 {
            let start = Instant::now();
            let mut stopped = None;
            let mut reads = 0;
            let outcome = search(
                root,
                &query,
                |path, _| Ok((fs::read_to_string(root.join(path)).unwrap(), ())),
                || false,
                |batch| {
                    reads += batch.len();
                    stopped = Some(Instant::now());
                    false
                },
            );
            let end = Instant::now();
            assert_eq!(outcome, Outcome::Cancelled);
            assert_eq!(reads, 1);
            let stop = stopped.unwrap();
            first.push(stop.duration_since(start).as_micros());
            release.push(end.duration_since(stop).as_nanos());
        }
        report(n, "first batch", &mut first[1..], "us");
        report(n, "cancel after first batch", &mut release[1..], "ns");
        for (pat, limit, expected) in [
            ("cache", usize::MAX, n * 2),
            ("cache", RESULT_LIMIT, n * 2),
            ("unique_hit", RESULT_LIMIT, 1),
            ("absent_token", RESULT_LIMIT, 0),
            ("TODO:", RESULT_LIMIT, n / 100),
        ] {
            let q = Query::compile(pat, Options::default()).unwrap();
            measure(n, &format!("{pat} limit {limit}"), || {
                let mut count = 0;
                let outcome = search_with_limit(
                    root,
                    &q,
                    limit,
                    |path, _| Ok((fs::read_to_string(root.join(path)).unwrap(), ())),
                    || false,
                    |batch| {
                        count += batch.iter().map(|f| f.hits.len()).sum::<usize>();
                        true
                    },
                );
                assert_eq!(count, expected.min(limit));
                assert_eq!(
                    outcome,
                    if expected > limit {
                        Outcome::Truncated { skipped: 0 }
                    } else {
                        Outcome::Complete { skipped: 0 }
                    }
                );
            });
        }
    }
}

fn measure(n: usize, label: &str, mut job: impl FnMut()) {
    job();
    let mut times = [0u128; 5];
    for elapsed in &mut times {
        let start = Instant::now();
        job();
        *elapsed = start.elapsed().as_micros();
    }
    report(n, label, &mut times, "us");
}

fn report(n: usize, label: &str, times: &mut [u128], unit: &str) {
    times.sort_unstable();
    println!("{n} {label} median={}{unit} max={}{unit}", times[2], times[4]);
}
