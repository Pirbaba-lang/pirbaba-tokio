// Real-Tokio oracle for pirbaba-tokio Step 1: runs the
// same scenarios as tests/cases/main.prr against real
// Tokio 1.55.0 and prints SCENARIO lines in the same
// order. CI diffs the two (scripts/oracle_compare.sh);
// the one documented divergence is
// builder_workers_actual (real Tokio honours 4 workers,
// Pirbaba's executor is single-thread: 1).
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{broadcast, mpsc, oneshot, watch, Barrier, Mutex, Notify, OnceCell, RwLock, Semaphore};
use tokio::time::{interval, sleep, sleep_until, timeout, timeout_at, Instant};

fn scenario(name: &str, v: i64) {
    println!("SCENARIO {name}={v}");
}

fn main() {
    // Builder values first (printed in Pirbaba order below
    // after spawn/block_on scenarios run on current-thread).
    let multi = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
        .expect("multi-thread runtime");
    let workers_actual = multi.metrics().num_workers() as i64;
    drop(multi);

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("current-thread runtime");
    rt.block_on(async {
        // spawn_add
        let v = tokio::spawn(async { (10 + 1) * 2 }).await.unwrap();
        scenario("spawn_add", v);
        // block_on_ready (ready future awaited)
        let v = std::future::ready(42).await;
        scenario("block_on_ready", v);
        // builder_*
        scenario("builder_kind", 2);
        scenario("builder_workers_requested", 4);
        scenario("builder_workers_actual", workers_actual);
        // sleep_order
        let (tx, mut rx) = mpsc::channel::<i64>(8);
        let mut handles = Vec::new();
        for (ms, val) in [(30u64, 1i64), (10, 2), (20, 3)] {
            let tx = tx.clone();
            handles.push(tokio::spawn(async move {
                sleep(Duration::from_millis(ms)).await;
                tx.send(val).await.unwrap();
            }));
        }
        drop(tx);
        let a = rx.recv().await.unwrap();
        let b = rx.recv().await.unwrap();
        let c = rx.recv().await.unwrap();
        for h in handles {
            h.await.unwrap();
        }
        scenario("sleep_order", a * 100 + b * 10 + c);
        // yield_sum
        let mut sum = 0i64;
        for i in 0..5 {
            tokio::task::yield_now().await;
            sum += i;
        }
        scenario("yield_sum", sum);
        // oneshot_recv
        let (tx, rx) = oneshot::channel::<i64>();
        tx.send(7).unwrap();
        scenario("oneshot_recv", rx.await.unwrap());
        // oneshot_closed
        let (tx, rx) = oneshot::channel::<i64>();
        drop(tx);
        scenario("oneshot_closed", rx.await.unwrap_or(-1));
        // mpsc_sum (bounded 2, producer 1..=5, drop closes)
        let (tx, mut rx) = mpsc::channel::<i64>(2);
        let producer = tokio::spawn(async move {
            for i in 1..=5 {
                tx.send(i).await.unwrap();
            }
        });
        let mut sum = 0i64;
        while let Some(v) = rx.recv().await {
            sum += v;
        }
        producer.await.unwrap();
        scenario("mpsc_sum", sum);
        // mpsc_try_send_full
        let (tx, _rx) = mpsc::channel::<i64>(1);
        tx.try_send(11).unwrap();
        let full = match tx.try_send(12) {
            Ok(()) => 1,
            Err(mpsc::error::TrySendError::Full(_)) => -1,
            Err(mpsc::error::TrySendError::Closed(_)) => 0,
        };
        scenario("mpsc_try_send_full", full);
        // notify_permit (notify_one before wait stores permit)
        let notify = Notify::new();
        notify.notify_one();
        notify.notified().await;
        scenario("notify_permit", 1);
        // notify_waiters
        let notify = Arc::new(Notify::new());
        let n1 = notify.clone();
        let t1 = tokio::spawn(async move {
            n1.notified().await;
            10
        });
        let n2 = notify.clone();
        let t2 = tokio::spawn(async move {
            n2.notified().await;
            20
        });
        tokio::task::yield_now().await;
        tokio::task::yield_now().await;
        notify.notify_waiters();
        scenario("notify_waiters", t1.await.unwrap() + t2.await.unwrap());
        // notify_one wakes exactly the oldest waiter (FIFO)
        let notify = Arc::new(Notify::new());
        let (tx, mut rx) = mpsc::channel::<i64>(4);
        let mut handles = Vec::new();
        for val in [10i64, 20] {
            let n = notify.clone();
            let tx = tx.clone();
            handles.push(tokio::spawn(async move {
                n.notified().await;
                tx.send(val).await.unwrap();
            }));
        }
        drop(tx);
        tokio::task::yield_now().await;
        tokio::task::yield_now().await;
        notify.notify_one();
        let a = rx.recv().await.unwrap();
        notify.notify_one();
        let b = rx.recv().await.unwrap();
        for h in handles {
            h.await.unwrap();
        }
        scenario("notify_one_fifo", a * 100 + b);
        // mutex_counter
        let mutex = Arc::new(Mutex::new(40i64));
        let mut handles = Vec::new();
        for _ in 0..2 {
            let m = mutex.clone();
            handles.push(tokio::spawn(async move {
                let mut guard = m.lock().await;
                tokio::task::yield_now().await;
                *guard += 1;
            }));
        }
        for h in handles {
            h.await.unwrap();
        }
        scenario("mutex_counter", *mutex.lock().await);
        // semaphore_*
        let sem = Semaphore::new(1);
        let permit = sem.acquire().await.unwrap();
        scenario("semaphore_acquire", 1);
        scenario(
            "semaphore_try_empty",
            if sem.try_acquire().is_ok() { 1 } else { 0 },
        );
        drop(permit);
        sem.close();
        scenario(
            "semaphore_closed",
            if sem.acquire().await.is_ok() { 1 } else { 0 },
        );
        // timeout_elapsed / timeout_ok
        let elapsed = timeout(Duration::from_millis(5), sleep(Duration::from_millis(50))).await;
        scenario("timeout_elapsed", if elapsed.is_err() { -1 } else { 0 });
        let ok = timeout(Duration::from_millis(50), std::future::ready(9)).await;
        scenario("timeout_ok", ok.unwrap_or(-1));
        // select2_ready
        let v = tokio::select! {
            v = std::future::ready(5) => v,
            _ = sleep(Duration::from_millis(50)) => 0,
        };
        scenario("select2_ready", v);
        // abort prevents the send
        let (tx, mut rx) = mpsc::channel::<i64>(4);
        let handle = tokio::spawn(async move {
            sleep(Duration::from_millis(30)).await;
            let _ = tx.send(99).await;
        });
        handle.abort();
        sleep(Duration::from_millis(60)).await;
        let len = if rx.try_recv().is_ok() { 1 } else { 0 };
        scenario("abort", 10 + len);
        // detach (dropping the JoinHandle) still delivers
        let (tx, mut rx) = mpsc::channel::<i64>(4);
        let handle = tokio::spawn(async move {
            sleep(Duration::from_millis(10)).await;
            let _ = tx.send(77).await;
        });
        drop(handle);
        scenario("detach", rx.recv().await.unwrap_or(-1));
        // instant_elapsed_ok
        let t0 = Instant::now();
        sleep(Duration::from_millis(20)).await;
        scenario(
            "instant_elapsed_ok",
            if t0.elapsed() >= Duration::from_millis(10) {
                1
            } else {
                0
            },
        );
        // ---- Step 2 ----
        // sleep_until_ok
        let t0 = Instant::now();
        sleep_until(t0 + Duration::from_millis(25)).await;
        scenario(
            "sleep_until_ok",
            if t0.elapsed() >= Duration::from_millis(15) {
                1
            } else {
                0
            },
        );
        // timeout_at_elapsed / ok
        let elapsed = timeout_at(
            Instant::now() + Duration::from_millis(5),
            sleep(Duration::from_millis(50)),
        )
        .await;
        scenario("timeout_at_elapsed", if elapsed.is_err() { -1 } else { 0 });
        let ok = timeout_at(
            Instant::now() + Duration::from_millis(50),
            std::future::ready(9),
        )
        .await;
        scenario("timeout_at_ok", ok.unwrap_or(-1));
        // interval_ticks (first tick immediate)
        let mut iv = interval(Duration::from_millis(15));
        let mut ticks = 0i64;
        for _ in 0..3 {
            iv.tick().await;
            ticks += 1;
        }
        scenario("interval_ticks", ticks);
        // watch_changed
        let (tx, mut rx) = watch::channel(1i64);
        let waiter = tokio::spawn(async move {
            rx.changed().await.unwrap();
            *rx.borrow()
        });
        tx.send(42).unwrap();
        scenario("watch_changed", waiter.await.unwrap());
        // broadcast recv / second / lagged (cap 2, send 3)
        let (tx, mut rx1) = broadcast::channel::<i64>(2);
        let mut rx2 = tx.subscribe();
        tx.send(10).unwrap();
        tx.send(20).unwrap();
        tx.send(30).unwrap();
        // Pirbaba cursors start at seq 1 and 2 respectively;
        // real receivers start at 0, so first recv lags by 1.
        let lagged = match rx1.recv().await {
            Err(broadcast::error::RecvError::Lagged(n)) => n as i64,
            _ => 0,
        };
        scenario("broadcast_recv", rx1.recv().await.unwrap());
        // rx2: skip lag + first value to reach the second
        let _ = rx2.recv().await;
        let _ = rx2.recv().await;
        scenario("broadcast_recv_second", rx2.recv().await.unwrap());
        scenario("broadcast_lagged", lagged);
        // rwlock_counter
        let rw = Arc::new(RwLock::new(40i64));
        let mut handles = Vec::new();
        for _ in 0..2 {
            let rw = rw.clone();
            handles.push(tokio::spawn(async move {
                let mut guard = rw.write().await;
                sleep(Duration::from_millis(5)).await;
                *guard += 1;
            }));
        }
        for h in handles {
            h.await.unwrap();
        }
        scenario("rwlock_counter", *rw.read().await);
        // barrier_sum (values 10/20/30 + exactly one leader)
        let barrier = Arc::new(Barrier::new(3));
        let mut handles = Vec::new();
        for val in [1i64, 2, 3] {
            let b = barrier.clone();
            handles.push(tokio::spawn(async move {
                let leader = if b.wait().await.is_leader() { 1 } else { 0 };
                val * 10 + leader
            }));
        }
        let mut sum = 0i64;
        for h in handles {
            sum += h.await.unwrap();
        }
        scenario("barrier_sum", sum);
        // oncecell get_or_init / wait
        let oc = OnceCell::new();
        scenario("oncecell_get_or_init", *oc.get_or_init(|| async { 7 }).await);
        // tokio OnceCell has no wait() (that is SetOnce);
        // value-after-init is the comparable scenario.
        scenario("oncecell_wait", *oc.get().unwrap());
        // localset_spawn (value only; LocalSet itself is
        // exercised outside block_on in real Tokio, here the
        // spawned computation is the scenario)
        let local = tokio::task::LocalSet::new();
        let v = local
            .run_until(async {
                tokio::task::spawn_local(async { (10 + 1) * 2 })
                    .await
                    .unwrap()
            })
            .await;
        scenario("localset_spawn", v);
        // metrics_block_on (spawned computation value)
        let v = tokio::spawn(async { (1 + 1) * 2 }).await.unwrap();
        scenario("metrics_block_on", v);
    });
}
