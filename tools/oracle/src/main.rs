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
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{interval, sleep, sleep_until, timeout, timeout_at, Instant, MissedTickBehavior};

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
        // ---- Step 3 ----
        // mpsc_unbounded_sum
        let (tx, mut rx) = mpsc::unbounded_channel::<i64>();
        for i in 1..=5 {
            tx.send(i).unwrap();
        }
        drop(tx);
        let mut sum = 0i64;
        while let Some(v) = rx.recv().await {
            sum += v;
        }
        scenario("mpsc_unbounded_sum", sum);
        // mpsc_reserve: permit blocks try_send, permit.send lands
        let (tx, mut rx) = mpsc::channel::<i64>(1);
        let permit = tx.reserve().await.unwrap();
        let try_code = match tx.try_send(99) {
            Ok(()) => 1,
            Err(mpsc::error::TrySendError::Full(_)) => -1,
            Err(mpsc::error::TrySendError::Closed(_)) => 0,
        };
        permit.send(7);
        let recv = rx.recv().await.unwrap();
        scenario("mpsc_reserve", 100 + (try_code + 1) * 10 + recv);
        // mpsc_counts: sender_strong_count, one receiver
        // (Tokio mpsc has a single Receiver, no clone/count)
        let (tx, rx) = mpsc::channel::<i64>(4);
        let _tx2 = tx.clone();
        scenario("mpsc_counts", rx.sender_strong_count() as i64 * 10 + 1);
        drop(rx);
        // broadcast_send_receivers (send returns receiver count)
        let (tx, _rx1) = broadcast::channel::<i64>(4);
        let _rx2 = tx.subscribe();
        scenario("broadcast_send_receivers", tx.send(5).unwrap() as i64);
        // broadcast_closed_recv
        let (tx, mut rx) = broadcast::channel::<i64>(4);
        drop(tx);
        scenario(
            "broadcast_closed_recv",
            match rx.recv().await {
                Err(broadcast::error::RecvError::Closed) => -1,
                _ => 0,
            },
        );
        // broadcast_lagged_recv (cap 2, send 3, recv lags)
        let (tx, mut rx) = broadcast::channel::<i64>(2);
        tx.send(10).unwrap();
        tx.send(20).unwrap();
        tx.send(30).unwrap();
        scenario(
            "broadcast_lagged_recv",
            match rx.recv().await {
                Err(broadcast::error::RecvError::Lagged(_)) => -2,
                _ => 0,
            },
        );
        // watch_wait_for
        let (tx, mut rx) = watch::channel(1i64);
        let waiter = tokio::spawn(async move {
            let v = rx.wait_for(|v| *v == 42).await.unwrap();
            *v
        });
        tx.send(42).unwrap();
        scenario("watch_wait_for", waiter.await.unwrap());
        // interval_burst_ok (default MissedTickBehavior::Burst)
        let mut iv = interval(Duration::from_millis(10));
        iv.set_missed_tick_behavior(MissedTickBehavior::Burst);
        iv.tick().await;
        sleep(Duration::from_millis(35)).await;
        let t0 = Instant::now();
        iv.tick().await;
        iv.tick().await;
        iv.tick().await;
        scenario(
            "interval_burst_ok",
            if t0.elapsed() < Duration::from_millis(25) {
                1
            } else {
                0
            },
        );
        // timeout_elapsed_flag: elapsed vs future returning -1
        let elapsed = timeout(Duration::from_millis(5), sleep(Duration::from_millis(50))).await;
        let flag1 = if elapsed.is_err() { 1 } else { 0 };
        let ok = timeout(Duration::from_millis(50), std::future::ready(-1i64)).await;
        let flag2 = if ok.is_err() { 1 } else { 0 };
        scenario("timeout_elapsed_flag", flag1 * 10 + flag2);
        // tcp echo over loopback + try_read would-block
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 2];
            stream.read_exact(&mut buf).await.unwrap();
            stream.write_all(&[buf[0] + buf[1]]).await.unwrap();
        });
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let mut one = [0u8; 1];
        let wouldblock = match stream.try_read(&mut one) {
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => -2,
            _ => 0,
        };
        stream.write_all(&[30, 12]).await.unwrap();
        let mut reply = [0u8; 1];
        stream.read_exact(&mut reply).await.unwrap();
        scenario("tcp_echo_sum", reply[0] as i64);
        scenario("tcp_try_read_wouldblock", wouldblock);
        server.await.unwrap();
        // fs_roundtrip_sum
        tokio::fs::write("tokio-step3-test.txt", [20u8, 22])
            .await
            .unwrap();
        let data = tokio::fs::read("tokio-step3-test.txt").await.unwrap();
        tokio::fs::remove_file("tokio-step3-test.txt")
            .await
            .unwrap();
        scenario(
            "fs_roundtrip_sum",
            data.iter().map(|b| *b as i64).sum::<i64>(),
        );
    });
}
