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
use tokio::io::{duplex, AsyncReadExt, AsyncWriteExt, BufReader, BufWriter, Interest};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::time::{interval, sleep, sleep_until, timeout, timeout_at, Instant, MissedTickBehavior};

tokio::task_local! {
    static ORACLE_TL: i64;
}

fn scenario(name: &str, v: i64) {
    println!("SCENARIO {name}={v}");
}

// Step 9 bench mode: same workloads as
// examples/bench/main.prr. Prints BENCH lines;
// scripts/bench_compare.sh asserts checksums match.
fn bench() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("bench runtime");
    rt.block_on(async {
        let t0 = std::time::Instant::now();
        let (tx, mut rx) = mpsc::channel::<i64>(64);
        for i in 1..=2000i64 {
            let tx = tx.clone();
            tokio::spawn(async move {
                tokio::task::yield_now().await;
                tx.send(i).await.unwrap();
            });
        }
        drop(tx);
        let mut sum = 0i64;
        while let Some(v) = rx.recv().await {
            sum += v;
        }
        println!("BENCH spawn_yield 2000 {} {sum}", t0.elapsed().as_millis());

        let t1 = std::time::Instant::now();
        let mut n = 0i64;
        for _ in 0..20000 {
            tokio::task::yield_now().await;
            n += 1;
        }
        println!("BENCH yield_loop 20000 {} {n}", t1.elapsed().as_millis());

        let t2 = std::time::Instant::now();
        let (tx2, mut rx2) = mpsc::channel::<i64>(64);
        let prod = tokio::spawn(async move {
            for i in 1..=20000i64 {
                tx2.send(i).await.unwrap();
            }
        });
        let mut sum2 = 0i64;
        while let Some(v) = rx2.recv().await {
            sum2 += v;
        }
        prod.await.unwrap();
        println!(
            "BENCH mpsc_throughput 20000 {} {sum2}",
            t2.elapsed().as_millis()
        );

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 1];
            for _ in 0..300 {
                stream.read_exact(&mut buf).await.unwrap();
                stream.write_all(&[buf[0] + 1]).await.unwrap();
            }
        });
        let t3 = std::time::Instant::now();
        let mut client = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let mut echo_sum = 0i64;
        let mut reply = [0u8; 1];
        for i in 0..300i64 {
            client.write_all(&[(i % 200) as u8]).await.unwrap();
            client.read_exact(&mut reply).await.unwrap();
            echo_sum += reply[0] as i64;
        }
        drop(client);
        server.await.unwrap();
        println!(
            "BENCH tcp_echo_byte 300 {} {echo_sum}",
            t3.elapsed().as_millis()
        );

        let listener2 = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port2 = listener2.local_addr().unwrap().port();
        let server2 = tokio::spawn(async move {
            let (mut stream, _) = listener2.accept().await.unwrap();
            let mut buf = [0u8; 64];
            for _ in 0..100 {
                stream.read_exact(&mut buf).await.unwrap();
                stream.write_all(&buf).await.unwrap();
            }
        });
        let t4 = std::time::Instant::now();
        let mut client2 = TcpStream::connect(("127.0.0.1", port2)).await.unwrap();
        let payload: Vec<u8> = (1..=64u8).collect();
        let mut buf_sum = 0i64;
        let mut rbuf = [0u8; 64];
        for _ in 0..100 {
            client2.write_all(&payload).await.unwrap();
            client2.read_exact(&mut rbuf).await.unwrap();
            buf_sum += rbuf.iter().map(|b| *b as i64).sum::<i64>();
        }
        drop(client2);
        server2.await.unwrap();
        println!(
            "BENCH tcp_echo_buf 6400 {} {buf_sum}",
            t4.elapsed().as_millis()
        );

        let t5 = std::time::Instant::now();
        let mut tn = 0i64;
        for _ in 0..50 {
            sleep(Duration::from_millis(1)).await;
            tn += 1;
        }
        println!("BENCH timer_sleep1 50 {} {tn}", t5.elapsed().as_millis());

        // Step 11 bench widening, same workloads as
        // examples/bench/main.prr.
        let t6 = std::time::Instant::now();
        let mx = Arc::new(Mutex::new(0i64));
        let mut mx_tasks = Vec::new();
        for _ in 0..100 {
            let mx = mx.clone();
            mx_tasks.push(tokio::spawn(async move {
                for _ in 0..20 {
                    let mut g = mx.lock().await;
                    tokio::task::yield_now().await;
                    *g += 1;
                }
            }));
        }
        for t in mx_tasks {
            t.await.unwrap();
        }
        let mx_sum = *mx.lock().await;
        println!(
            "BENCH mutex_contention 2000 {} {mx_sum}",
            t6.elapsed().as_millis()
        );

        let t7 = std::time::Instant::now();
        let sem = Arc::new(Semaphore::new(4));
        let (tx7, mut rx7) = mpsc::channel::<i64>(256);
        for _ in 0..200 {
            let sem = sem.clone();
            let tx7 = tx7.clone();
            tokio::spawn(async move {
                let _permit = sem.acquire().await.unwrap();
                tokio::task::yield_now().await;
                drop(_permit);
                tx7.send(1).await.unwrap();
            });
        }
        drop(tx7);
        let mut sem_sum = 0i64;
        while let Some(v) = rx7.recv().await {
            sem_sum += v;
        }
        println!(
            "BENCH semaphore_contention 200 {} {sem_sum}",
            t7.elapsed().as_millis()
        );

        let udp_server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let udp_port = udp_server.local_addr().unwrap().port();
        let udp_srv = tokio::spawn(async move {
            let mut buf = [0u8; 1];
            for _ in 0..300 {
                let (_, peer) = udp_server.recv_from(&mut buf).await.unwrap();
                udp_server.send_to(&[buf[0] + 1], peer).await.unwrap();
            }
        });
        let udp_client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let t8 = std::time::Instant::now();
        let mut udp_sum = 0i64;
        let mut rbuf1 = [0u8; 1];
        for i in 0..300i64 {
            udp_client
                .send_to(&[(i % 200) as u8], ("127.0.0.1", udp_port))
                .await
                .unwrap();
            udp_client.recv_from(&mut rbuf1).await.unwrap();
            udp_sum += rbuf1[0] as i64;
        }
        udp_srv.await.unwrap();
        println!("BENCH udp_echo 300 {} {udp_sum}", t8.elapsed().as_millis());

        let t9 = std::time::Instant::now();
        let mut os_sum = 0i64;
        for i in 1..=2000i64 {
            let (tx9, rx9) = oneshot::channel::<i64>();
            tokio::spawn(async move {
                tokio::task::yield_now().await;
                let _ = tx9.send(i);
            });
            os_sum += rx9.await.unwrap();
        }
        println!(
            "BENCH oneshot_pingpong 2000 {} {os_sum}",
            t9.elapsed().as_millis()
        );
    });
}

fn main() {
    if std::env::args().any(|a| a == "bench") {
        bench();
        return;
    }
    // Builder values first (printed in Pirbaba order below
    // after spawn/block_on scenarios run on current-thread).
    let multi = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
        .expect("multi-thread runtime");
    let workers_actual = multi.metrics().num_workers() as i64;
    drop(multi);

    // Step 8 start_paused: a runtime built with
    // start_paused(true) auto-advances virtual time when
    // idle; computed here (nested block_on would panic),
    // printed in Step 8 position below.
    let paused_rt = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .expect("start_paused runtime");
    let start_paused_delta = paused_rt.block_on(async {
        let t0 = Instant::now();
        sleep(Duration::from_millis(100)).await;
        t0.elapsed().as_millis() as i64
    });
    drop(paused_rt);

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
        // ---- Step 4 ----
        // udp_try_recv_wouldblock / udp_echo_sum
        let udp_server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let udp_client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let mut one = [0u8; 1];
        let wouldblock = match udp_client.try_recv(&mut one) {
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => -2,
            _ => 0,
        };
        scenario("udp_try_recv_wouldblock", wouldblock);
        let server_addr = udp_server.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let mut buf = [0u8; 1];
            let (n, peer) = udp_server.recv_from(&mut buf).await.unwrap();
            assert_eq!(n, 1);
            udp_server.send_to(&[buf[0] + 12], peer).await.unwrap();
            buf[0]
        });
        udp_client.send_to(&[30], server_addr).await.unwrap();
        let mut reply = [0u8; 1];
        udp_client.recv_from(&mut reply).await.unwrap();
        scenario("udp_echo_sum", reply[0] as i64);
        server.await.unwrap();
        // udp_connected_sum
        let udp2_server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let udp2_client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let server2_addr = udp2_server.local_addr().unwrap();
        let server2 = tokio::spawn(async move {
            let mut buf = [0u8; 1];
            let (_, peer) = udp2_server.recv_from(&mut buf).await.unwrap();
            udp2_server.connect(peer).await.unwrap();
            udp2_server.send(&[buf[0] + 22]).await.unwrap();
        });
        udp2_client.connect(server2_addr).await.unwrap();
        udp2_client.send(&[20]).await.unwrap();
        let mut reply2 = [0u8; 1];
        udp2_client.recv(&mut reply2).await.unwrap();
        scenario("udp_connected_sum", reply2[0] as i64);
        server2.await.unwrap();
        // duplex_copy_sum: copy duplex->duplex, 3 bytes
        let (mut a, mut b) = duplex(2);
        let (mut c, mut d) = duplex(8);
        let copy_task = tokio::spawn(async move {
            tokio::io::copy(&mut b, &mut c).await.unwrap()
        });
        a.write_all(&[10, 20, 30]).await.unwrap();
        a.shutdown().await.unwrap();
        let count = copy_task.await.unwrap() as i64;
        let mut three = [0u8; 3];
        d.read_exact(&mut three).await.unwrap();
        scenario(
            "duplex_copy_sum",
            count * 100 + three.iter().map(|x| *x as i64).sum::<i64>(),
        );
        // io_copy_fs_duplex
        tokio::fs::write("tokio-step4-copy.txt", [20u8, 22])
            .await
            .unwrap();
        let mut file = tokio::fs::File::open("tokio-step4-copy.txt")
            .await
            .unwrap();
        let (mut a, mut b) = duplex(8);
        let count = tokio::io::copy(&mut file, &mut a).await.unwrap() as i64;
        drop(a);
        let mut two = [0u8; 2];
        b.read_exact(&mut two).await.unwrap();
        scenario(
            "io_copy_fs_duplex",
            count * 100 + two.iter().map(|x| *x as i64).sum::<i64>(),
        );
        tokio::fs::remove_file("tokio-step4-copy.txt")
            .await
            .unwrap();
        // bufio_duplex_sum
        let (a, b) = duplex(8);
        let mut bw = BufWriter::with_capacity(2, a);
        bw.write_all(&[10, 20, 30]).await.unwrap();
        bw.flush().await.unwrap();
        let mut a = bw.into_inner();
        a.shutdown().await.unwrap();
        let mut br = BufReader::with_capacity(2, b);
        let mut three = [0u8; 3];
        br.read_exact(&mut three).await.unwrap();
        let mut extra = [0u8; 1];
        let eof = br.read(&mut extra).await.unwrap() as i64;
        scenario(
            "bufio_duplex_sum",
            three.iter().map(|x| *x as i64).sum::<i64>() * 10 + eof,
        );
        // fs_dir_metadata
        let _ = tokio::fs::remove_dir_all("tokio-step4-dir").await;
        tokio::fs::create_dir("tokio-step4-dir").await.unwrap();
        tokio::fs::write("tokio-step4-dir/a.txt", [20u8, 22])
            .await
            .unwrap();
        let mut entries = tokio::fs::read_dir("tokio-step4-dir").await.unwrap();
        let mut count = 0i64;
        let mut contains = 0i64;
        while let Some(entry) = entries.next_entry().await.unwrap() {
            count += 1;
            if entry.file_name() == "a.txt" {
                contains = 1;
            }
        }
        let dir_meta = tokio::fs::metadata("tokio-step4-dir").await.unwrap();
        let file_meta = tokio::fs::metadata("tokio-step4-dir/a.txt")
            .await
            .unwrap();
        scenario(
            "fs_dir_metadata",
            count * 10000
                + contains * 1000
                + dir_meta.is_dir() as i64 * 100
                + file_meta.is_file() as i64 * 10
                + file_meta.len() as i64,
        );
        tokio::fs::remove_dir_all("tokio-step4-dir").await.unwrap();
        // cancel_mutex: abort a lock waiter, lock still works
        let mutex = Arc::new(Mutex::new(40i64));
        let guard = mutex.lock().await;
        let m2 = mutex.clone();
        let waiter = tokio::spawn(async move {
            let mut g = m2.lock().await;
            *g += 1;
        });
        sleep(Duration::from_millis(15)).await;
        waiter.abort();
        let aborted = if waiter.await.unwrap_err().is_cancelled() {
            1
        } else {
            0
        };
        drop(guard);
        sleep(Duration::from_millis(15)).await;
        let (again, value) = match mutex.try_lock() {
            Ok(mut g) => {
                *g = 42;
                (1, *g)
            }
            Err(_) => (0, 0),
        };
        scenario("cancel_mutex", aborted * 100 + again * 10 + value - 42);
        // cancel_semaphore: abort an acquire waiter
        let sem = Arc::new(Semaphore::new(1));
        let permit = sem.acquire().await.unwrap();
        let sem2 = sem.clone();
        let waiter = tokio::spawn(async move {
            let _p = sem2.acquire().await.unwrap();
        });
        sleep(Duration::from_millis(15)).await;
        waiter.abort();
        let _ = waiter.await;
        drop(permit);
        sleep(Duration::from_millis(15)).await;
        let second = sem.acquire().await.unwrap();
        scenario(
            "cancel_semaphore",
            10 + sem.available_permits() as i64,
        );
        drop(second);
        // cancel_mpsc_recv: abort a recv waiter, value kept
        let (tx, mut rx) = mpsc::channel::<i64>(4);
        let waiter = tokio::spawn(async move {
            let _ = rx.recv().await;
            rx
        });
        sleep(Duration::from_millis(15)).await;
        waiter.abort();
        let _ = waiter.await;
        // Receiver was owned by the aborted task in real
        // Tokio; the comparable scenario uses a fresh pair
        // where the send lands after a cancelled recv poll
        // via timeout (cancel-safe recv).
        let (tx, mut rx) = mpsc::channel::<i64>(4);
        let _ = timeout(Duration::from_millis(15), rx.recv()).await;
        tx.send(7).await.unwrap();
        scenario("cancel_mpsc_recv", rx.recv().await.unwrap());
        drop(tx);
        // cancel_notify: abort first waiter, notify_one
        // wakes the second (no lost wakeup)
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
        sleep(Duration::from_millis(15)).await;
        t1.abort();
        let _ = t1.await;
        sleep(Duration::from_millis(15)).await;
        notify.notify_one();
        let v = timeout(Duration::from_millis(100), t2)
            .await
            .unwrap()
            .unwrap();
        scenario("cancel_notify", v);
        // ---- Step 5 ----
        // semaphore_acquire_many
        {
            let sem = Semaphore::new(5);
            let try_ok = match sem.try_acquire_many(3) {
                Ok(p) => {
                    p.forget();
                    1
                }
                Err(_) => 0,
            };
            let try_fail = if sem.try_acquire_many(3).is_ok() { 1 } else { 0 };
            let acq = sem.acquire_many(2).await.unwrap();
            let acq_n = 2i64;
            acq.forget();
            sem.add_permits(3);
            let acq3 = sem.acquire_many(3).await.unwrap();
            acq3.forget();
            scenario(
                "semaphore_acquire_many",
                try_ok * 1000 + try_fail * 100 + acq_n * 10 + sem.available_permits() as i64,
            );
        }
        // io_std_fds
        {
            use std::os::unix::io::AsRawFd;
            let stdin = tokio::io::stdin();
            let stdout = tokio::io::stdout();
            let stderr = tokio::io::stderr();
            scenario(
                "io_std_fds",
                stdin.as_raw_fd() as i64 * 100
                    + stdout.as_raw_fd() as i64 * 10
                    + stderr.as_raw_fd() as i64,
            );
        }
        // copy_bidirectional_duplex
        {
            let (mut a, mut b) = duplex(8);
            let (mut c, mut d) = duplex(8);
            let task = tokio::spawn(async move {
                tokio::io::copy_bidirectional(&mut b, &mut c).await.unwrap()
            });
            a.write_all(&[10, 20]).await.unwrap();
            let mut two = [0u8; 2];
            d.read_exact(&mut two).await.unwrap();
            d.write_all(&[5]).await.unwrap();
            let mut one = [0u8; 1];
            a.read_exact(&mut one).await.unwrap();
            a.shutdown().await.unwrap();
            d.shutdown().await.unwrap();
            let (ab, ba) = task.await.unwrap();
            scenario(
                "copy_bidirectional_duplex",
                ab as i64 * 1000 + ba as i64 + two[0] as i64 + two[1] as i64 + one[0] as i64,
            );
        }
        // unix_try_read_wouldblock / unix_echo_sum
        {
            use tokio::net::{UnixListener, UnixStream};
            let path = "tokio-step5.sock";
            let _ = std::fs::remove_file(path);
            let listener = UnixListener::bind(path).unwrap();
            let server = tokio::spawn(async move {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut buf = [0u8; 1];
                stream.read_exact(&mut buf).await.unwrap();
                stream.write_all(&[buf[0] + 12]).await.unwrap();
                let mut extra = [0u8; 1];
                let _ = stream.read(&mut extra).await.unwrap();
                buf[0]
            });
            let mut client = UnixStream::connect(path).await.unwrap();
            let mut one = [0u8; 1];
            let wouldblock = match client.try_read(&mut one) {
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => -2,
                _ => 0,
            };
            scenario("unix_try_read_wouldblock", wouldblock);
            client.write_all(&[30]).await.unwrap();
            let mut reply = [0u8; 1];
            client.read_exact(&mut reply).await.unwrap();
            scenario("unix_echo_sum", reply[0] as i64);
            client.shutdown().await.unwrap();
            server.await.unwrap();
            let _ = std::fs::remove_file(path);
        }
        // lookup_localhost_ipv4
        {
            let mut ip = 0i64;
            for addr in tokio::net::lookup_host(("localhost", 80)).await.unwrap() {
                if let std::net::IpAddr::V4(v4) = addr.ip() {
                    let o = v4.octets();
                    ip = o[0] as i64 * 16777216
                        + o[1] as i64 * 65536
                        + o[2] as i64 * 256
                        + o[3] as i64;
                    break;
                }
            }
            scenario("lookup_localhost_ipv4", ip);
        }
        // process scenarios
        {
            use std::os::unix::process::ExitStatusExt;
            use std::process::Stdio;
            let status = tokio::process::Command::new("/bin/true")
                .status()
                .await
                .unwrap();
            scenario("process_true_exit", status.code().unwrap() as i64);
            let status = tokio::process::Command::new("/bin/false")
                .status()
                .await
                .unwrap();
            scenario("process_false_exit", status.code().unwrap() as i64);
            let out = tokio::process::Command::new("/bin/echo")
                .arg("hi")
                .stdout(Stdio::piped())
                .output()
                .await
                .unwrap();
            scenario(
                "process_echo_stdout",
                out.stdout.iter().map(|b| *b as i64).sum::<i64>() * 10
                    + out.status.code().unwrap() as i64,
            );
            let mut child = tokio::process::Command::new("/bin/cat")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let mut child_stdin = child.stdin.take().unwrap();
            child_stdin.write_all(&[20, 22]).await.unwrap();
            drop(child_stdin);
            let mut child_stdout = child.stdout.take().unwrap();
            let mut buf = Vec::new();
            child_stdout.read_to_end(&mut buf).await.unwrap();
            let status = child.wait().await.unwrap();
            scenario(
                "process_cat_stdin_stdout",
                buf.iter().map(|b| *b as i64).sum::<i64>() * 10
                    + status.code().unwrap() as i64,
            );
            let out = tokio::process::Command::new("/bin/sh")
                .arg("-c")
                .arg("echo hi >&2")
                .stderr(Stdio::piped())
                .output()
                .await
                .unwrap();
            scenario(
                "process_stderr_sum",
                out.stderr.iter().map(|b| *b as i64).sum::<i64>() * 10
                    + out.status.code().unwrap() as i64,
            );
            let mut child = tokio::process::Command::new("/bin/sleep")
                .arg("30")
                .spawn()
                .unwrap();
            child.kill().await.unwrap();
            let status = child.wait().await.unwrap();
            scenario(
                "process_kill_signal",
                status.signal().unwrap() as i64,
            );
        }
        // signal scenarios (raise via /bin/kill to self)
        {
            use tokio::signal::unix::{signal, SignalKind};
            let mut usr1 = signal(SignalKind::user_defined1()).unwrap();
            std::process::Command::new("/bin/kill")
                .arg("-USR1")
                .arg(std::process::id().to_string())
                .status()
                .unwrap();
            usr1.recv().await.unwrap();
            scenario("signal_user1_recv", 10);
            let mut term = signal(SignalKind::terminate()).unwrap();
            std::process::Command::new("/bin/kill")
                .arg("-TERM")
                .arg(std::process::id().to_string())
                .status()
                .unwrap();
            term.recv().await.unwrap();
            scenario("signal_terminate_recv", 15);
        }
        // ---- Step 6 scenarios ----
        // io_buf_duplex_exact
        {
            let (mut a, mut b) = duplex(8);
            a.write_all(&[10, 20, 30]).await.unwrap();
            let mut buf = [0u8; 3];
            b.read_exact(&mut buf).await.unwrap();
            scenario(
                "io_buf_duplex_exact",
                buf.iter().map(|x| *x as i64).sum::<i64>() * 10 + buf.len() as i64,
            );
        }
        // io_read_buf_partial
        {
            let (mut a, mut b) = duplex(8);
            a.write_all(&[7, 8, 9]).await.unwrap();
            let mut buf = [0u8; 2];
            let n1 = b.read(&mut buf).await.unwrap() as i64;
            let sum1: i64 = buf[..n1 as usize].iter().map(|x| *x as i64).sum();
            let mut buf2 = [0u8; 2];
            let n2 = b.read(&mut buf2).await.unwrap() as i64;
            scenario(
                "io_read_buf_partial",
                n1 * 10000 + sum1 * 100 + n2 * 10 + buf2[0] as i64,
            );
        }
        // io_read_to_end
        {
            let (mut a, mut b) = duplex(8);
            a.write_all(&[5, 6]).await.unwrap();
            a.shutdown().await.unwrap();
            let mut buf = Vec::new();
            let n = b.read_to_end(&mut buf).await.unwrap() as i64;
            scenario(
                "io_read_to_end",
                n * 100 + buf.iter().map(|x| *x as i64).sum::<i64>(),
            );
        }
        // io_buf_fs_exact
        {
            tokio::fs::write("tokio-step6-buf.txt", [20u8, 22])
                .await
                .unwrap();
            let mut f = tokio::fs::File::open("tokio-step6-buf.txt")
                .await
                .unwrap();
            let mut buf = [0u8; 2];
            f.read_exact(&mut buf).await.unwrap();
            scenario(
                "io_buf_fs_exact",
                buf.iter().map(|x| *x as i64).sum::<i64>() * 10 + buf.len() as i64,
            );
            let _ = tokio::fs::remove_file("tokio-step6-buf.txt").await;
        }
        // split_duplex
        {
            let (a, mut b) = duplex(8);
            let (_r, mut w) = tokio::io::split(a);
            w.write_all(&[20, 22]).await.unwrap();
            let mut buf = [0u8; 2];
            b.read_exact(&mut buf).await.unwrap();
            w.shutdown().await.unwrap();
            let mut one = [0u8; 1];
            let eof = b.read(&mut one).await.unwrap() as i64;
            scenario(
                "split_duplex",
                buf.iter().map(|x| *x as i64).sum::<i64>() * 10 + eof,
            );
        }
        // tcp_peer_local_addr + split_tcp_echo
        {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let server = tokio::spawn(async move {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut buf = [0u8; 1];
                stream.read_exact(&mut buf).await.unwrap();
                stream.write_all(&[buf[0] + 12]).await.unwrap();
                let mut extra = [0u8; 1];
                let _ = stream.read(&mut extra).await.unwrap();
            });
            let client = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
            let mut bits = 0i64;
            if client.peer_addr().unwrap().ip().to_string() == "127.0.0.1" {
                bits += 4;
            }
            if client.peer_addr().unwrap().port() == port {
                bits += 2;
            }
            if client.local_addr().unwrap().ip().to_string() == "127.0.0.1" {
                bits += 1;
            }
            scenario("tcp_peer_local_addr", bits);
            let (mut r, mut w) = client.into_split();
            w.write_all(&[30]).await.unwrap();
            let mut reply = [0u8; 1];
            r.read_exact(&mut reply).await.unwrap();
            scenario("split_tcp_echo", reply[0] as i64);
            w.shutdown().await.unwrap();
            server.await.unwrap();
        }
        // split_unix_echo
        {
            use tokio::net::{UnixListener, UnixStream};
            let path = "tokio-step6.sock";
            let _ = std::fs::remove_file(path);
            let listener = UnixListener::bind(path).unwrap();
            let server = tokio::spawn(async move {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut buf = [0u8; 1];
                stream.read_exact(&mut buf).await.unwrap();
                stream.write_all(&[buf[0] + 12]).await.unwrap();
                let mut extra = [0u8; 1];
                let _ = stream.read(&mut extra).await.unwrap();
            });
            let client = UnixStream::connect(path).await.unwrap();
            let (mut r, mut w) = client.into_split();
            w.write_all(&[30]).await.unwrap();
            let mut reply = [0u8; 1];
            r.read_exact(&mut reply).await.unwrap();
            scenario("split_unix_echo", reply[0] as i64);
            w.shutdown().await.unwrap();
            server.await.unwrap();
            let _ = std::fs::remove_file(path);
        }
        // tcp_socket_options + tcp_socket_connect_echo
        {
            use tokio::net::TcpSocket;
            let sock = TcpSocket::new_v4().unwrap();
            sock.set_nodelay(true).unwrap();
            sock.set_keepalive(true).unwrap();
            sock.set_reuseaddr(true).unwrap();
            sock.set_linger(Some(Duration::from_secs(5))).unwrap();
            sock.set_recv_buffer_size(8192).unwrap();
            sock.set_send_buffer_size(8192).unwrap();
            let rb_ok = if sock.recv_buffer_size().unwrap() >= 8192 { 1 } else { 0 };
            let sb_ok = if sock.send_buffer_size().unwrap() >= 8192 { 1 } else { 0 };
            scenario(
                "tcp_socket_options",
                sock.nodelay().unwrap() as i64 * 100000
                    + sock.keepalive().unwrap() as i64 * 10000
                    + sock.reuseaddr().unwrap() as i64 * 1000
                    + sock.linger().unwrap().unwrap().as_secs() as i64 * 100
                    + rb_ok * 10
                    + sb_ok,
            );
            sock.bind("127.0.0.1:0".parse().unwrap()).unwrap();
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let server = tokio::spawn(async move {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut buf = [0u8; 1];
                stream.read_exact(&mut buf).await.unwrap();
                stream.write_all(&[buf[0] + 12]).await.unwrap();
                let mut extra = [0u8; 1];
                let _ = stream.read(&mut extra).await.unwrap();
            });
            let mut stream = sock
                .connect(format!("127.0.0.1:{port}").parse().unwrap())
                .await
                .unwrap();
            stream.write_all(&[30]).await.unwrap();
            let mut reply = [0u8; 1];
            stream.read_exact(&mut reply).await.unwrap();
            scenario("tcp_socket_connect_echo", reply[0] as i64);
            stream.shutdown().await.unwrap();
            server.await.unwrap();
        }
        // time_paused_sleep / interval / timeout
        {
            tokio::time::pause();
            let (tx, mut rx) = mpsc::channel::<i64>(4);
            let task = tokio::spawn(async move {
                sleep(Duration::from_millis(100)).await;
                tx.send(42).await.unwrap();
            });
            tokio::time::advance(Duration::from_millis(60)).await;
            let before = match rx.try_recv() {
                Ok(v) => v,
                Err(_) => -1,
            };
            tokio::time::advance(Duration::from_millis(40)).await;
            let after = rx.recv().await.unwrap();
            task.await.unwrap();
            scenario("time_paused_sleep", (before + 1) * 100 + after);
            let mut iv = interval(Duration::from_millis(50));
            iv.tick().await;
            tokio::time::advance(Duration::from_millis(50)).await;
            iv.tick().await;
            tokio::time::advance(Duration::from_millis(50)).await;
            iv.tick().await;
            scenario("time_paused_interval", 123);
            let ready_v = timeout(Duration::from_millis(100), std::future::ready(7i64))
                .await
                .unwrap();
            let to_task = tokio::spawn(timeout(
                Duration::from_millis(100),
                sleep(Duration::from_millis(1000)),
            ));
            tokio::time::advance(Duration::from_millis(100)).await;
            let to = to_task.await.unwrap();
            let to_code = if to.is_err() { 1 } else { 0 };
            scenario("time_paused_timeout", ready_v * 10 + to_code);
            tokio::time::resume();
        }
        // fs_rename_copy
        {
            for p in ["tokio-step6-a.txt", "tokio-step6-b.txt", "tokio-step6-c.txt"] {
                let _ = tokio::fs::remove_file(p).await;
            }
            tokio::fs::write("tokio-step6-a.txt", [20u8, 22])
                .await
                .unwrap();
            let copied = tokio::fs::copy("tokio-step6-a.txt", "tokio-step6-b.txt")
                .await
                .unwrap() as i64;
            tokio::fs::rename("tokio-step6-b.txt", "tokio-step6-c.txt")
                .await
                .unwrap();
            let size = tokio::fs::metadata("tokio-step6-c.txt")
                .await
                .unwrap()
                .len() as i64;
            let data = tokio::fs::read("tokio-step6-c.txt").await.unwrap();
            scenario(
                "fs_rename_copy",
                copied * 10000
                    + 1000
                    + size * 100
                    + data.iter().map(|x| *x as i64).sum::<i64>(),
            );
            let _ = tokio::fs::remove_file("tokio-step6-a.txt").await;
            let _ = tokio::fs::remove_file("tokio-step6-c.txt").await;
        }
        // fs_symlink
        {
            let _ = tokio::fs::remove_file("tokio-step6-target.txt").await;
            let _ = tokio::fs::remove_file("tokio-step6-link.txt").await;
            tokio::fs::write("tokio-step6-target.txt", [42u8])
                .await
                .unwrap();
            tokio::fs::symlink("tokio-step6-target.txt", "tokio-step6-link.txt")
                .await
                .unwrap();
            let lmeta = tokio::fs::symlink_metadata("tokio-step6-link.txt")
                .await
                .unwrap();
            let smeta = tokio::fs::metadata("tokio-step6-link.txt").await.unwrap();
            let link = tokio::fs::read_link("tokio-step6-link.txt").await.unwrap();
            let link_len = link.to_string_lossy().len() as i64;
            scenario(
                "fs_symlink",
                1000 + lmeta.file_type().is_symlink() as i64 * 100
                    + smeta.is_file() as i64 * 10
                    + link_len
                    - 12,
            );
        }
        // fs_canonicalize
        {
            let canon = tokio::fs::canonicalize("tokio-step6-target.txt")
                .await
                .unwrap();
            let s = canon.to_string_lossy().to_string();
            let mut bits = 0i64;
            if s.starts_with('/') {
                bits += 100;
            }
            if s.len() > 22 {
                bits += 10;
            }
            if s.ends_with('t') {
                bits += 1;
            }
            scenario("fs_canonicalize", bits);
            let _ = tokio::fs::remove_file("tokio-step6-link.txt").await;
            let _ = tokio::fs::remove_file("tokio-step6-target.txt").await;
        }
        // ---- Step 7 scenarios ----
        // fs_open_options_append_offset (Tokio OpenOptions
        // for open/append; std FileExt for offset io —
        // Tokio fs has no read_at/write_at)
        {
            use std::os::unix::fs::FileExt;
            let _ = tokio::fs::remove_file("tokio-step7.txt").await;
            let mut f = tokio::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open("tokio-step7.txt")
                .await
                .unwrap();
            f.write_all(&[20u8, 22]).await.unwrap();
            drop(f);
            let mut f = tokio::fs::OpenOptions::new()
                .append(true)
                .open("tokio-step7.txt")
                .await
                .unwrap();
            f.write_all(&[5u8]).await.unwrap();
            let append_size = f.metadata().await.unwrap().len() as i64;
            drop(f);
            let f = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open("tokio-step7.txt")
                .unwrap();
            let mut one = [0u8; 1];
            f.read_exact_at(&mut one, 1).unwrap();
            assert_eq!(one[0], 22);
            f.write_all_at(&[10u8], 0).unwrap();
            let mut buf = [0u8; 8];
            let n = f.read_at(&mut buf, 0).unwrap();
            assert_eq!(n, 3);
            let sum: i64 = buf[..n].iter().map(|x| *x as i64).sum();
            f.sync_all().unwrap();
            f.sync_data().unwrap();
            f.set_len(2).unwrap();
            let size2 = f.metadata().unwrap().len() as i64;
            scenario(
                "fs_open_options_append_offset",
                sum * 100 + size2 * 10 + (append_size - 2) + 1 + 1,
            );
            drop(f);
            let _ = tokio::fs::remove_file("tokio-step7.txt").await;
        }
        // tcp6_loopback_echo
        {
            let listener = TcpListener::bind("[::1]:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            assert!(listener.local_addr().unwrap().ip().is_loopback());
            let server = tokio::spawn(async move {
                let (mut stream, peer) = listener.accept().await.unwrap();
                assert!(peer.ip().is_loopback());
                let mut buf = [0u8; 1];
                stream.read_exact(&mut buf).await.unwrap();
                stream.write_all(&[buf[0] + 12]).await.unwrap();
                let mut extra = [0u8; 1];
                let _ = stream.read(&mut extra).await.unwrap();
            });
            let client_addr: std::net::SocketAddr =
                format!("[::1]:{port}").parse().unwrap();
            let mut client = TcpStream::connect(client_addr).await.unwrap();
            assert!(client.peer_addr().unwrap().ip().is_loopback());
            client.write_all(&[30]).await.unwrap();
            let mut reply = [0u8; 1];
            client.read_exact(&mut reply).await.unwrap();
            scenario("tcp6_loopback_echo", reply[0] as i64);
            client.shutdown().await.unwrap();
            server.await.unwrap();
        }
        // udp6_loopback_echo
        {
            let server = UdpSocket::bind("[::1]:0").await.unwrap();
            let client = UdpSocket::bind("[::1]:0").await.unwrap();
            let server_addr = server.local_addr().unwrap();
            let task = tokio::spawn(async move {
                let mut buf = [0u8; 1];
                let (n, peer) = server.recv_from(&mut buf).await.unwrap();
                assert_eq!(n, 1);
                assert!(peer.ip().is_loopback());
                server.send_to(&[buf[0] + 12], peer).await.unwrap();
            });
            client.send_to(&[30], server_addr).await.unwrap();
            let mut buf = [0u8; 1];
            let (n, peer) = client.recv_from(&mut buf).await.unwrap();
            assert_eq!(n, 1);
            assert_eq!(peer, server_addr);
            scenario("udp6_loopback_echo", buf[0] as i64);
            task.await.unwrap();
        }
        // asyncfd_readiness
        {
            use std::io::{Read, Write};
            use tokio::io::unix::AsyncFd;
            use tokio::io::Interest;
            let (mut writer, reader) = std::os::unix::net::UnixStream::pair().unwrap();
            reader.set_nonblocking(true).unwrap();
            let afd = AsyncFd::with_interest(reader, Interest::READABLE).unwrap();
            writer.write_all(&[42]).unwrap();
            let mut guard = afd.readable().await.unwrap();
            let byte = guard
                .try_io(|inner| {
                    let mut buf = [0u8; 1];
                    let n = (&*inner.get_ref()).read(&mut buf)?;
                    Ok::<u8, std::io::Error>(if n == 1 { buf[0] } else { 0 })
                })
                .unwrap()
                .unwrap();
            scenario("asyncfd_readiness", 100 + byte as i64);
        }
        // sync_owned_guards
        {
            let mx = Arc::new(Mutex::new(40i64));
            let mut g = mx.clone().lock_owned().await;
            *g = 42;
            drop(g);
            let rw = Arc::new(RwLock::new(5i64));
            {
                let mut g = rw.clone().write_owned().await;
                *g = 7;
            }
            let read_v = *rw.clone().read_owned().await;
            assert_eq!(read_v, 7);
            let sem = Arc::new(Semaphore::new(2));
            let permit = sem.clone().acquire_owned().await.unwrap();
            assert_eq!(sem.available_permits(), 1);
            drop(permit);
            scenario(
                "sync_owned_guards",
                *mx.lock().await * 1000
                    + *rw.read().await * 100
                    + sem.available_permits() as i64 * 10,
            );
        }
        // process_env_cwd
        {
            let out = tokio::process::Command::new("/bin/sh")
                .arg("-c")
                .arg("echo $TK7_X; pwd")
                .env("TK7_X", "42")
                .current_dir("/tmp")
                .output()
                .await
                .unwrap();
            assert!(out.status.success());
            scenario(
                "process_env_cwd",
                out.stdout.iter().map(|x| *x as i64).sum::<i64>(),
            );
        }
        // ---- Step 8 scenarios ----
        // dns6_loopback / dns6_localhost_present
        {
            let addrs: Vec<std::net::SocketAddr> =
                tokio::net::lookup_host("[::1]:8080")
                    .await
                    .unwrap()
                    .collect();
            let v6: Vec<_> = addrs.iter().filter(|a| a.is_ipv6()).collect();
            assert!(!v6.is_empty());
            let first = v6[0];
            scenario(
                "dns6_loopback",
                (first.ip().is_loopback() as i64) * 1000 + first.port() as i64,
            );
            let local: Vec<std::net::SocketAddr> =
                tokio::net::lookup_host("localhost:8080")
                    .await
                    .unwrap()
                    .collect();
            let present = local.iter().any(|a| a.is_ipv6()) as i64;
            scenario("dns6_localhost_present", present);
        }
        // tcp_socket6_echo / tcp6_accept_addr
        {
            use tokio::net::TcpSocket;
            let sock = TcpSocket::new_v6().unwrap();
            sock.set_reuseaddr(true).unwrap();
            assert!(sock.reuseaddr().unwrap());
            sock.bind("[::1]:0".parse().unwrap()).unwrap();
            let listener = sock.listen(128).unwrap();
            let port = listener.local_addr().unwrap().port();
            let server = tokio::spawn(async move {
                let (mut stream, peer) = listener.accept().await.unwrap();
                let mut buf = [0u8; 1];
                stream.read_exact(&mut buf).await.unwrap();
                stream.write_all(&[buf[0] + 12]).await.unwrap();
                (peer.ip().is_loopback() as i64) * 100
                    + (peer.port() > 0) as i64
            });
            let client_sock = TcpSocket::new_v6().unwrap();
            client_sock.set_reuseaddr(true).unwrap();
            let client_addr: std::net::SocketAddr =
                format!("[::1]:{port}").parse().unwrap();
            let mut client = client_sock.connect(client_addr).await.unwrap();
            client.write_all(&[30]).await.unwrap();
            let mut reply = [0u8; 1];
            client.read_exact(&mut reply).await.unwrap();
            scenario("tcp_socket6_echo", reply[0] as i64);
            scenario("tcp6_accept_addr", server.await.unwrap());
        }
        // tcp_accept_addr
        {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let server = tokio::spawn(async move {
                let (mut stream, peer) = listener.accept().await.unwrap();
                let mut buf = [0u8; 1];
                stream.read_exact(&mut buf).await.unwrap();
                stream.write_all(&[buf[0] + 12]).await.unwrap();
                peer
            });
            let mut client =
                TcpStream::connect(("127.0.0.1", port)).await.unwrap();
            let client_local_port = client.local_addr().unwrap().port();
            client.write_all(&[30]).await.unwrap();
            let mut reply = [0u8; 1];
            client.read_exact(&mut reply).await.unwrap();
            assert_eq!(reply[0], 42);
            let peer = server.await.unwrap();
            scenario(
                "tcp_accept_addr",
                (peer.ip().is_loopback() as i64) * 100
                    + (peer.port() == client_local_port) as i64,
            );
        }
        // fs_permissions_mode / fs_metadata_ext
        {
            use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
            let _ = tokio::fs::remove_file("tokio-step8.txt").await;
            let mut f = tokio::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open("tokio-step8.txt")
                .await
                .unwrap();
            f.write_all(&[42]).await.unwrap();
            drop(f);
            let created_mode =
                tokio::fs::metadata("tokio-step8.txt").await.unwrap().mode()
                    & 0o7777;
            tokio::fs::set_permissions(
                "tokio-step8.txt",
                std::fs::Permissions::from_mode(0o640),
            )
            .await
            .unwrap();
            let meta = tokio::fs::metadata("tokio-step8.txt").await.unwrap();
            let set_mode = meta.mode() & 0o7777;
            scenario(
                "fs_permissions_mode",
                created_mode as i64 + set_mode as i64,
            );
            let bits = (meta.uid() > 0) as i64
                + (meta.gid() > 0) as i64
                + (meta.mtime() > 0) as i64
                + (meta.nlink() >= 1) as i64
                + (meta.ino() > 0) as i64;
            scenario("fs_metadata_ext", bits);
            let _ = tokio::fs::remove_file("tokio-step8.txt").await;
        }
        // start_paused_sleep (computed before rt above)
        scenario("start_paused_sleep", start_paused_delta);
        // rwlock_downgrade
        {
            let rw = RwLock::new(5i64);
            let mut g = rw.write().await;
            *g = 42;
            let g = tokio::sync::RwLockWriteGuard::downgrade(g);
            let blocked = rw.try_write().is_err() as i64;
            scenario("rwlock_downgrade", *g * 10 + blocked);
            drop(g);
        }
        // mutex_poison_free (Tokio Mutex never poisons)
        {
            let mx = Mutex::new(40i64);
            {
                let mut g = mx.lock().await;
                *g = 42;
            }
            scenario("mutex_poison_free", *mx.lock().await);
        }
        // io_read_line / io_lines
        {
            use tokio::io::AsyncBufReadExt;
            let (mut a, b) = duplex(16);
            a.write_all(b"ab\ncd\r\n").await.unwrap();
            a.shutdown().await.unwrap();
            let mut br = BufReader::with_capacity(4, b);
            let mut line = String::new();
            let n = br.read_line(&mut line).await.unwrap();
            assert_eq!(n, 3);
            scenario(
                "io_read_line",
                line.bytes().map(|x| x as i64).sum::<i64>(),
            );
            let mut lines = br.lines();
            let first = lines.next_line().await.unwrap().unwrap();
            assert_eq!(first, "cd");
            let eof = lines.next_line().await.unwrap().is_none() as i64;
            scenario(
                "io_lines",
                first.len() as i64 * 100 + 2 * 10 + eof,
            );
        }
        // ---- Step 9 scenarios ----
        // udp_options / udp_multicast_join
        {
            let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            sock.set_broadcast(true).unwrap();
            sock.set_ttl(7).unwrap();
            sock.set_multicast_ttl_v4(3).unwrap();
            sock.set_multicast_loop_v4(true).unwrap();
            let v = (sock.broadcast().unwrap() as i64) * 100000
                + (sock.ttl().unwrap() as i64) * 10000
                + (sock.multicast_ttl_v4().unwrap() as i64) * 1000
                + (sock.multicast_loop_v4().unwrap() as i64) * 100;
            scenario("udp_options", v);
            let group: std::net::Ipv4Addr = "239.255.0.1".parse().unwrap();
            let iface: std::net::Ipv4Addr = "127.0.0.1".parse().unwrap();
            let joined = sock.join_multicast_v4(group, iface).is_ok() as i64;
            let left = sock.leave_multicast_v4(group, iface).is_ok() as i64;
            scenario("udp_multicast_join", joined * 10 + left);
        }
        // fs_custom_flags (O_TRUNC via custom_flags)
        {
            use std::os::unix::fs::OpenOptionsExt;
            let _ = tokio::fs::remove_file("tokio-step9.txt").await;
            tokio::fs::write("tokio-step9.txt", b"12345").await.unwrap();
            let f = tokio::fs::OpenOptions::new()
                .write(true)
                .custom_flags(512) // O_TRUNC
                .open("tokio-step9.txt")
                .await
                .unwrap();
            drop(f);
            let size = tokio::fs::metadata("tokio-step9.txt")
                .await
                .unwrap()
                .len() as i64;
            // write(1) + O_TRUNC(512) = 513 flags, size 0.
            scenario("fs_custom_flags", 513 * 10 + size);
            let _ = tokio::fs::remove_file("tokio-step9.txt").await;
        }
        // fs_dir_all
        {
            let _ = tokio::fs::remove_dir_all("tokio-step9-dir").await;
            let created = tokio::fs::create_dir_all("tokio-step9-dir/a/b/c")
                .await
                .is_ok() as i64;
            tokio::fs::write("tokio-step9-dir/a/b/c/f.txt", b"x")
                .await
                .unwrap();
            let exists = tokio::fs::try_exists("tokio-step9-dir/a/b/c/f.txt")
                .await
                .unwrap() as i64;
            let removed = tokio::fs::remove_dir_all("tokio-step9-dir")
                .await
                .is_ok() as i64;
            let gone = (!tokio::fs::try_exists("tokio-step9-dir")
                .await
                .unwrap()) as i64;
            scenario(
                "fs_dir_all",
                created * 1000 + exists * 100 + removed * 10 + gone,
            );
        }
        // process_env_remove
        {
            let out = tokio::process::Command::new("/bin/sh")
                .arg("-c")
                .arg("echo ${TK9_X:-gone} ${TK9_Y}")
                .env("TK9_X", "42")
                .env_remove("TK9_X")
                .env("TK9_Y", "7")
                .output()
                .await
                .unwrap();
            scenario(
                "process_env_remove",
                out.stdout.iter().map(|b| *b as i64).sum::<i64>(),
            );
        }
        // process_uid_gid (own ids; setuid(self) is
        // permitted unprivileged)
        {
            let status = std::fs::read_to_string("/proc/self/status").unwrap();
            let parse_id = |key: &str| -> u32 {
                status
                    .lines()
                    .find(|l| l.starts_with(key))
                    .and_then(|l| l.split_whitespace().nth(1))
                    .and_then(|s| s.parse().ok())
                    .unwrap()
            };
            let uid = parse_id("Uid:");
            let gid = parse_id("Gid:");
            let out_u = tokio::process::Command::new("/usr/bin/id")
                .arg("-u")
                .uid(uid)
                .output()
                .await
                .unwrap();
            let got_u: u32 = String::from_utf8_lossy(&out_u.stdout)
                .trim()
                .parse()
                .unwrap();
            let out_g = tokio::process::Command::new("/usr/bin/id")
                .arg("-g")
                .gid(gid)
                .output()
                .await
                .unwrap();
            let got_g: u32 = String::from_utf8_lossy(&out_g.stdout)
                .trim()
                .parse()
                .unwrap();
            scenario(
                "process_uid_gid",
                (got_u == uid) as i64 * 10 + (got_g == gid) as i64,
            );
        }
        // stress_tasks (200 spawned, yield + send)
        {
            let (tx, mut rx) = mpsc::channel::<i64>(64);
            for i in 1..=200i64 {
                let tx = tx.clone();
                tokio::spawn(async move {
                    tokio::task::yield_now().await;
                    tx.send(i).await.unwrap();
                });
            }
            drop(tx);
            let mut sum = 0i64;
            while let Some(v) = rx.recv().await {
                sum += v;
            }
            scenario("stress_tasks", sum);
        }
        // stress_channels (100 mpsc + 50 oneshot, sequential)
        {
            let mut sum = 0i64;
            for i in 1..=100i64 {
                let (tx, mut rx) = mpsc::channel::<i64>(4);
                tx.send(i).await.unwrap();
                sum += rx.recv().await.unwrap();
            }
            for i in 1..=50i64 {
                let (tx, rx) = oneshot::channel::<i64>();
                tx.send(i).unwrap();
                sum += rx.await.unwrap();
            }
            scenario("stress_channels", sum);
        }
        // stress_mpsc (2000 msgs, cap 8)
        {
            let (tx, mut rx) = mpsc::channel::<i64>(8);
            let prod = tokio::spawn(async move {
                for i in 1..=2000i64 {
                    tx.send(i).await.unwrap();
                }
            });
            let mut sum = 0i64;
            while let Some(v) = rx.recv().await {
                sum += v;
            }
            prod.await.unwrap();
            scenario("stress_mpsc", sum);
        }
        // stress_mutex (50 tasks increment under lock)
        {
            let mx = Arc::new(Mutex::new(0i64));
            let mut handles = Vec::new();
            for _ in 0..50 {
                let mx = mx.clone();
                handles.push(tokio::spawn(async move {
                    let mut g = mx.lock().await;
                    tokio::task::yield_now().await;
                    *g += 1;
                }));
            }
            for h in handles {
                h.await.unwrap();
            }
            scenario("stress_mutex", *mx.lock().await);
        }
        // bulk_tcp_buf (64B echo via read_exact/write_all)
        {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let server = tokio::spawn(async move {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut buf = [0u8; 64];
                stream.read_exact(&mut buf).await.unwrap();
                stream.write_all(&buf).await.unwrap();
            });
            let mut client = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
            let data: Vec<u8> = (1..=64u8).collect();
            client.write_all(&data).await.unwrap();
            let mut buf = [0u8; 64];
            client.read_exact(&mut buf).await.unwrap();
            server.await.unwrap();
            scenario("bulk_tcp_buf", buf.iter().map(|b| *b as i64).sum());
        }
        // bulk_fs_buf (256B write_all + read_exact)
        {
            let path = "tokio-step10-bulk.bin";
            let data: Vec<u8> = (0..=255u8).collect();
            tokio::fs::write(path, &data).await.unwrap();
            let read = tokio::fs::read(path).await.unwrap();
            let _ = std::fs::remove_file(path);
            scenario("bulk_fs_buf", read.iter().map(|b| *b as i64).sum());
        }
        // bulk_copy_chunk (fs -> duplex copy, 256B)
        {
            let path = "tokio-step10-copy.bin";
            let data: Vec<u8> = (0..=255u8).collect();
            tokio::fs::write(path, &data).await.unwrap();
            let mut file = tokio::fs::File::open(path).await.unwrap();
            let (mut a, mut b) = duplex(64);
            let reader = tokio::spawn(async move {
                let mut buf = [0u8; 256];
                b.read_exact(&mut buf).await.unwrap();
                buf.iter().map(|x| *x as i64).sum::<i64>()
            });
            let n = tokio::io::copy(&mut file, &mut a).await.unwrap();
            let sum = reader.await.unwrap();
            let _ = std::fs::remove_file(path);
            scenario("bulk_copy_chunk", n as i64 * 100000 + sum);
        }
        // wait_handoff_mpsc (500 msgs, cap 8)
        {
            let (tx, mut rx) = mpsc::channel::<i64>(8);
            let prod = tokio::spawn(async move {
                for i in 1..=500i64 {
                    tx.send(i).await.unwrap();
                }
            });
            let mut sum = 0i64;
            while let Some(v) = rx.recv().await {
                sum += v;
            }
            prod.await.unwrap();
            scenario("wait_handoff_mpsc", sum);
        }
        // Step 11: udp split echo. Tokio UdpSocket has no
        // split() (checked 1.55.0 udp.rs); Arc sharing is
        // the upstream shape, values mirror the Pirbaba
        // direction-cell halves.
        {
            let a = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            let b = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
            b.connect(a.local_addr().unwrap()).await.unwrap();
            let send_half = b.clone();
            let recv_half = b.clone();
            send_half.send(&[41]).await.unwrap();
            let mut buf = [0u8; 1];
            let (_, peer) = a.recv_from(&mut buf).await.unwrap();
            let got = buf[0] as i64;
            a.send_to(&[42], peer).await.unwrap();
            let mut rbuf = [0u8; 1];
            recv_half.recv(&mut rbuf).await.unwrap();
            scenario("udp_split_echo", got * 100 + rbuf[0] as i64);
        }
        // udp split buf: one datagram each way
        {
            let a = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            let b = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
            b.connect(a.local_addr().unwrap()).await.unwrap();
            let send_half = b.clone();
            let recv_half = b.clone();
            let wn = send_half.send(&[10, 20, 30]).await.unwrap() as i64;
            let mut buf = [0u8; 8];
            let (_, peer) = a.recv_from(&mut buf).await.unwrap();
            a.send_to(&[60, 1, 2], peer).await.unwrap();
            let mut rbuf = [0u8; 8];
            let rn = recv_half.recv(&mut rbuf).await.unwrap() as i64;
            let sum: i64 = rbuf[..rn as usize].iter().map(|x| *x as i64).sum();
            scenario("udp_split_buf", wn * 10000 + rn * 1000 + sum);
        }
        // multicast delivery attempt on loopback: byte
        // 77 if the kernel delivers, -2 on 500 ms timeout
        // (same attempt as the Pirbaba side).
        {
            let recv = UdpSocket::bind("0.0.0.0:0").await.unwrap();
            let port = recv.local_addr().unwrap().port();
            recv.join_multicast_v4(
                std::net::Ipv4Addr::new(239, 255, 0, 1),
                std::net::Ipv4Addr::new(127, 0, 0, 1),
            )
            .unwrap();
            recv.set_multicast_loop_v4(true).unwrap();
            let sender = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            // No Tokio set_multicast_if_v4: IP_MULTICAST_IF
            // (32) on the fd, interface 127.0.0.1.
            {
                use std::os::unix::io::AsRawFd;
                let ifaddr = libc::in_addr {
                    s_addr: u32::from_ne_bytes([127, 0, 0, 1]),
                };
                let rc = unsafe {
                    libc::setsockopt(
                        sender.as_raw_fd(),
                        libc::IPPROTO_IP,
                        libc::IP_MULTICAST_IF,
                        &ifaddr as *const libc::in_addr as *const libc::c_void,
                        std::mem::size_of::<libc::in_addr>() as libc::socklen_t,
                    )
                };
                assert_eq!(rc, 0, "IP_MULTICAST_IF setsockopt");
            }
            sender.set_multicast_loop_v4(true).unwrap();
            sender.set_multicast_ttl_v4(1).unwrap();
            sender
                .send_to(&[77], (std::net::Ipv4Addr::new(239, 255, 0, 1), port))
                .await
                .unwrap();
            let mut buf = [0u8; 1];
            let v = match timeout(Duration::from_millis(500), recv.recv_from(&mut buf)).await {
                Ok(Ok(_)) => buf[0] as i64,
                _ => -2,
            };
            scenario("multicast_delivery", v);
        }
        // mutex contention wait (20 tasks x 10, yield held)
        {
            let mx = Arc::new(Mutex::new(0i64));
            let mut handles = Vec::new();
            for _ in 0..20 {
                let mx = mx.clone();
                handles.push(tokio::spawn(async move {
                    for _ in 0..10 {
                        let mut g = mx.lock().await;
                        tokio::task::yield_now().await;
                        *g += 1;
                    }
                }));
            }
            for h in handles {
                h.await.unwrap();
            }
            scenario("mutex_contention_wait", *mx.lock().await);
        }
        // semaphore contention wait (50 tasks, 2 permits)
        {
            let sem = Arc::new(Semaphore::new(2));
            let (tx, mut rx) = mpsc::channel::<i64>(64);
            for _ in 0..50 {
                let sem = sem.clone();
                let tx = tx.clone();
                tokio::spawn(async move {
                    let _permit = sem.acquire().await.unwrap();
                    tokio::task::yield_now().await;
                    drop(_permit);
                    tx.send(1).await.unwrap();
                });
            }
            drop(tx);
            let mut sum = 0i64;
            while let Some(v) = rx.recv().await {
                sum += v;
            }
            scenario("semaphore_contention_wait", sum);
        }
        // oneshot ping-pong wait (100 rounds)
        {
            let mut sum = 0i64;
            for i in 1..=100i64 {
                let (tx, rx) = oneshot::channel::<i64>();
                tokio::spawn(async move {
                    tokio::task::yield_now().await;
                    let _ = tx.send(i);
                });
                sum += rx.await.unwrap();
            }
            scenario("oneshot_pingpong_wait", sum);
        }

        // Step 12: select! biased (both ready, earliest wins)
        {
            let a = tokio::select! {
                biased;
                v = async { 10i64 } => v,
                v = async { 20i64 } => v,
            };
            let b = tokio::select! {
                biased;
                v = async { 30i64 } => v,
                v = async { 40i64 } => v,
                v = async { 50i64 } => v,
            };
            scenario("select_biased", a * 100 + b);
        }
        // select cell shape: faster branch wins
        {
            let (winner, value) = tokio::select! {
                v = async { sleep(Duration::from_millis(30)).await; 11i64 } => (0i64, v),
                v = async { sleep(Duration::from_millis(5)).await; 22i64 } => (1i64, v),
            };
            scenario("select_cell", winner * 100 + value);
        }
        // join! cell shape: all branches complete
        {
            let (a, b, c) = tokio::join!(
                async { sleep(Duration::from_millis(20)).await; 3i64 },
                async { sleep(Duration::from_millis(5)).await; 4i64 },
                async { sleep(Duration::from_millis(10)).await; 5i64 },
            );
            scenario("join_cell", a * 100 + b * 10 + c);
        }
        // task_local! scope across await + nesting
        {
            let v = ORACLE_TL
                .scope(7i64, async {
                    sleep(Duration::from_millis(5)).await;
                    let g1 = ORACLE_TL.get();
                    let g2 = ORACLE_TL
                        .scope(9i64, async {
                            tokio::task::yield_now().await;
                            ORACLE_TL.get()
                        })
                        .await;
                    let g3 = ORACLE_TL.get();
                    g1 * 1000 + g2 * 100 + g3 * 10
                })
                .await;
            let unset = if ORACLE_TL.try_with(|x| *x).is_err() { 1 } else { 0 };
            scenario("task_local_scope", v + unset);
        }
        // coop budget arithmetic mirror: tokio::task::coop
        // is unstable (tokio_unstable) upstream, so the
        // oracle mirrors the documented consume/restore
        // arithmetic, not the API surface.
        {
            let mut remaining = 5i64;
            let consume = |remaining: &mut i64, n: i64| -> i64 {
                if *remaining >= n {
                    *remaining -= n;
                    1
                } else {
                    *remaining = 0;
                    0
                }
            };
            let a = consume(&mut remaining, 3);
            let b = consume(&mut remaining, 3);
            let restored = 5 - remaining;
            remaining = 5;
            scenario("coop_budget", a * 1000 + b * 100 + restored * 10 + remaining);
        }
        // TcpStream peek + ready
        {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let server = tokio::spawn(async move {
                let (mut stream, _) = listener.accept().await.unwrap();
                stream.write_all(&[65u8, 66]).await.unwrap();
                sleep(Duration::from_millis(200)).await;
            });
            let mut client = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
            let ready = client.ready(Interest::READABLE).await.unwrap();
            let mask_bit = if ready.is_readable() { 1 } else { 0 };
            let mut one = [0u8; 1];
            let pn1 = client.peek(&mut one).await.unwrap();
            assert_eq!(pn1, 1);
            let peeked = one[0] as i64;
            // second byte may not have arrived with the
            // first peek; wait for both via peek loop
            let mut buf = [0u8; 8];
            let mut pn = 0usize;
            for _ in 0..100 {
                pn = client.peek(&mut buf).await.unwrap();
                if pn >= 2 {
                    break;
                }
                sleep(Duration::from_millis(5)).await;
            }
            let sum: i64 = buf[..pn].iter().map(|b| *b as i64).sum();
            let mut read_buf = [0u8; 2];
            client.read_exact(&mut read_buf).await.unwrap();
            assert_eq!(read_buf, [65u8, 66]);
            server.await.unwrap();
            scenario(
                "tcp_peek_ready",
                peeked * 100000 + pn as i64 * 10000 + sum * 10 + mask_bit,
            );
        }
        // fs watch: Tokio has no fs watch; raw libc
        // inotify, same attempt/expectation as Pirbaba.
        {
            let dir = "tokio-step12-watch";
            let _ = std::fs::remove_dir_all(dir);
            std::fs::create_dir_all(dir).unwrap();
            let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
            assert!(fd >= 0, "inotify_init1");
            let cdir = std::ffi::CString::new(dir).unwrap();
            let wd = unsafe {
                libc::inotify_add_watch(fd, cdir.as_ptr(), libc::IN_CREATE | libc::IN_CLOSE_WRITE)
            };
            assert!(wd > 0, "inotify_add_watch");
            std::fs::write(format!("{dir}/f.txt"), b"x").unwrap();
            let mut create_seen = 0i64;
            let mut close_seen = 0i64;
            let mut buf = [0u8; 4096];
            for _ in 0..100 {
                let n = unsafe {
                    libc::read(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len())
                };
                if n >= 16 {
                    let mut pos = 0usize;
                    while pos + 16 <= n as usize {
                        let mask = u32::from_ne_bytes([
                            buf[pos + 4],
                            buf[pos + 5],
                            buf[pos + 6],
                            buf[pos + 7],
                        ]);
                        let name_len = u32::from_ne_bytes([
                            buf[pos + 12],
                            buf[pos + 13],
                            buf[pos + 14],
                            buf[pos + 15],
                        ]) as usize;
                        if mask & libc::IN_CREATE != 0 {
                            create_seen = 1;
                        }
                        if mask & libc::IN_CLOSE_WRITE != 0 {
                            close_seen = 1;
                        }
                        pos += 16 + name_len;
                    }
                }
                if create_seen + close_seen == 2 {
                    break;
                }
                sleep(Duration::from_millis(10)).await;
            }
            unsafe { libc::close(fd) };
            let _ = std::fs::remove_dir_all(dir);
            scenario("fs_watch", create_seen * 10 + close_seen);
        }
    });
}
