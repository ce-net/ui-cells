use super::*;

#[test]
fn scale_without_compounding_roundoff() {
    let cases = [
        (0, 0, 0),
        (1, 4788, 3112),
        (50, 239400, 155610),
        (500, 2394000, 1556100),
        (5000, 23940000, 15561000),
    ];
    for (n, gross, owner) in cases {
        let e = estimate(n);
        assert_eq!(e.gross.usd_cents, gross);
        assert_eq!(e.owner.usd_cents, owner);
    }
    assert_eq!(
        estimate(50).owner.display(),
        "KES 202,293.00  /  USD 1,556.10"
    );
    assert_eq!(estimate(1).owner.kes_cents, 404586);
    assert_eq!(estimate(5000).owner, estimate(u32::MAX).owner);
    assert_eq!(Money::recorded(1_300_000).usd_cents, 100);
}

#[test]
fn only_real_ledger_amounts_and_partial_coverage() {
    let raw = r#"{"schema":"ce-economy-ledger/v2-real","paid_out_kes":130.0049,"payable_kes":13.005,"org_internal_jobs_served":9000,"avoided_cloud_kes":95000,"paid_jobs_served":2,"verified_vouchers":10,"updated_at":800}"#;
    let ledger = Ledger::parse(raw).unwrap();
    assert!(Ledger::parse(&raw.replace("v2-real", "v1-demo")).is_none());
    assert!(Ledger::parse(&raw.replace("13.005", "-10")).is_none());
    assert!(Ledger::parse("{}").is_none());
    let mut f = Fleet::default();
    assert_eq!(f.totals().ledgers, 0);
    f.nodes.insert(
        "one".into(),
        Counters {
            ledger: Some(ledger),
            work: None,
        },
    );
    f.nodes.insert("two".into(), Counters::default());
    let t = f.totals();
    assert_eq!(t.ledgers, 1);
    assert_eq!(t.jobs, 0);
    assert_eq!(t.payable.kes_cents, 1301);
    assert_eq!(t.paid.kes_cents, 13000);
    assert_eq!(t.paid_jobs, 2);
    assert_eq!(t.internal_jobs, 9000);
}

#[test]
fn job_transitions_deduplicate_and_age_out() {
    let path = std::env::temp_dir().join(format!("ops-work-{}", std::process::id()));
    fs::File::create_new(&path).unwrap();
    fs::write(
        &path,
        r#"{"job_id":"a","ts":980,"status":"running"}
{"job_id":"a","ts":990,"status":"done"}
{"job_id":"b","ts":998,"status":"queued"}
{"job_id":"c","ts":600,"status":"running"}
{"job_id":"d","ts":999,"status":"active"}
{"ts":995,"kind":"compute","title":"anonymous","status":"started"}
{"ts":997,"kind":"compute","title":"anonymous","status":"done"}
partial"#,
    )
    .unwrap();
    let counts = work(&path, 1000).unwrap();
    fs::remove_file(&path).unwrap();
    assert_eq!(
        counts,
        Work {
            active: 1,
            queued: 1,
            done: 2
        }
    );
    assert_eq!(work(&path, 1000), None);
}
