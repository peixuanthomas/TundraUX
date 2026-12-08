use super::super::{Supervisor, tests::start_worker};
use super::*;
use std::io::{BufRead, BufReader, Read, Write};
use workspace_protocol::{ProcessGeneration, RunId, SessionId, WorkerId, WorkerRole};

const WORKER: WorkerId = WorkerId {
    run: RunId(1),
    role: WorkerRole::App(SessionId(1)),
    generation: ProcessGeneration(1),
};

#[test]
fn retiring_resource_is_released_after_a_late_descendant_exits() {
    let mut supervisor = Supervisor::new(WORKER.run);
    let (owner, connection) = start_worker(&mut supervisor, WORKER, "retirement-owner");
    let mut connection = BufReader::new(connection);
    let mut leader = String::new();
    connection.read_line(&mut leader).unwrap();
    let id = unix_session(leader.trim().parse().unwrap()).unwrap();
    supervisor.register_resource(WORKER, id).unwrap();
    connection.get_mut().write_all(b"R").unwrap();
    let mut ready = [0; 2];
    connection.read_exact(&mut ready).unwrap();
    ready.sort_unstable();
    assert_eq!(ready, *b"!L");

    supervisor.unregister_resource(WORKER, id).unwrap();
    let process = &mut supervisor.workers.get_mut(&WORKER).unwrap().process;
    let handle = Arc::downgrade(&process.resources.lock().unwrap()[&id].1);
    let started = Instant::now();
    process.check_retired(started).unwrap();
    assert!(process.retirement.is_some());
    while process.retirement.is_some() {
        assert!(started.elapsed() < Duration::from_secs(3));
        process.check_retired(started).unwrap();
        thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(process.resources.lock().unwrap()[&id].0, owner);
    process
        .check_retired(started + RETIREMENT_INTERVAL / 2)
        .unwrap();
    assert!(process.retirement.is_none());

    connection.get_mut().write_all(b"C").unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while process.resources.lock().unwrap().contains_key(&id) {
        assert!(Instant::now() < deadline, "empty session was not retired");
        process.check_retired(Instant::now()).unwrap();
        thread::sleep(Duration::from_millis(5));
    }
    assert!(!process.root_exited().unwrap());
    assert!(process.retiring.is_empty());
    assert!(handle.upgrade().is_none());
}

#[test]
fn retirement_error_does_not_discard_other_results_or_prevent_retry() {
    let mut supervisor = Supervisor::new(WORKER.run);
    let (_, _connection) = start_worker(&mut supervisor, WORKER, "ignore-close");
    let process = &mut supervisor.workers.get_mut(&WORKER).unwrap().process;
    let [finished_first, failed, finished_last, alive] =
        [2, 3, 4, 5].map(|leader_pid| ProcessResource::UnixSession {
            leader_pid,
            birth: 1,
        });
    process
        .retiring
        .extend([finished_first, failed, finished_last, alive]);
    let now = Instant::now();
    process.next_retirement_check = Some(now + RETIREMENT_INTERVAL);
    let (report, receive) = mpsc::channel();
    process.retirement = Some(receive);
    report
        .send(vec![
            (finished_first, Ok(true)),
            (failed, Err(io::ErrorKind::Interrupted.into())),
            (finished_last, Ok(true)),
            (alive, Ok(false)),
        ])
        .unwrap();
    assert_eq!(
        process.check_retired(now).unwrap_err().kind(),
        io::ErrorKind::Interrupted
    );
    assert_eq!(process.retiring, BTreeSet::from([failed, alive]));
    process.check_retired(now).unwrap();
    assert!(process.retirement.is_none());
    process.check_retired(now + RETIREMENT_INTERVAL).unwrap();
    assert!(process.retirement.is_some());
}
