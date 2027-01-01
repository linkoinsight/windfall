// Changed for Windfall: see ../../README.md.
//! Parallel work, for whoever is inside [`enter`]; one thread otherwise. The model's passes split their bigger steps into independent tasks
//! (`chunks_mut`, `map`); every output value is computed by the same code whichever thread runs it, so the results do not depend on the number of
//! threads. A pass whose flag is set is given up between two layers.

pub use imp::*;

/// Work (multiply-adds, roughly) below which a step stays on one thread (~7 us on one core): handing out tasks to
/// spinning workers costs ~1-2 us, waking sleeping ones 5-20.
pub const MIN_WORK: usize = 1 << 19;

/// Rows per task for `rows` rows: `max` on one thread; with more, about 4 tasks per thread (whole multiples of 8 rows,
/// at least 16) so they balance. How rows are grouped never changes a result.
pub fn block_rows(rows: usize, max: usize) -> usize {
    let t = threads();
    if t < 2 {
        return max;
    }
    rows.div_ceil(4 * t).div_ceil(8).saturating_mul(8).clamp(16, max)
}

mod imp {
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
    use std::sync::{Arc, Condvar, Mutex};

    /// A thread waiting for the next step (or for the others to finish one) spins a while, then sleeps.
    ///
    /// x86-64: as long as waking from sleep takes there, measured as the pool runs (`Shared::wake_ns`): if the step
    /// comes within that, spinning was the cheaper wait; if not, it cost at most one wake-up more than sleeping at once
    /// would have (spin-then-block, 2-competitive). On a desktop CPU (64-core Zen 5, 4 threads) that is the same
    /// speed as a long spin (file pass +2.5%, live latency the same) for a quarter less CPU time.
    ///
    /// The first estimate of the wake-up time (ns), before any is measured.
    const WAKE0: u64 = 20_000;

    /// Spins until done(), for about ns; whether it is done.
    fn spin_for(ns: u64, mut done: impl FnMut() -> bool) -> bool {
        let t = std::time::Instant::now();
        loop {
            for _ in 0..32 {
                if done() {
                    return true;
                }
                core::hint::spin_loop();
            }
            if t.elapsed().as_nanos() as u64 >= ns {
                return done();
            }
        }
    }

    thread_local! {
        /// The threads of the pass running on this thread (none: one thread; also none inside a task, so nested steps run where they are).
        static CUR: RefCell<Option<Arc<Pool>>> = const { RefCell::new(None) };
        /// Set when that pass is no longer wanted.
        static GONE: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
    }

    fn swap(e: Option<Arc<Pool>>) -> Option<Arc<Pool>> {
        CUR.with(|c| c.replace(e))
    }

    /// Puts the previous threads back, also when unwinding.
    struct Restore(Option<Arc<Pool>>);

    impl Drop for Restore {
        fn drop(&mut self) {
            swap(self.0.take());
        }
    }

    /// Runs `body` with the pool's threads, until `gone` is set.
    pub fn enter<R>(pool: &Arc<Pool>, gone: &Arc<AtomicBool>, body: impl FnOnce() -> R) -> R {
        let _r = Restore(swap(Some(pool.clone())));
        GONE.with(|g| g.replace(Some(gone.clone())));
        let r = body();
        GONE.with(|g| g.replace(None));
        r
    }

    /// Whether what is being reckoned here is no longer wanted: whoever sees it hands back what there is, in the right shape.
    pub fn is_given_up() -> bool {
        GONE.with(|g| g.borrow().as_ref().is_some_and(|g| g.load(Ordering::Relaxed)))
    }

    /// Runs `body` on this thread alone (its steps are not split).
    pub fn serial<R>(body: impl FnOnce() -> R) -> R {
        let _r = Restore(swap(None));
        body()
    }

    /// Threads the current step may use.
    pub fn threads() -> usize {
        CUR.with(|c| c.borrow().as_ref().map_or(1, |e| e.threads))
    }

    /// f(i) for every i in 0..n, on the threads of this pass.
    pub fn run(n: usize, f: &(dyn Fn(usize) + Sync)) {
        let ex = if n > 1 { CUR.with(|c| c.borrow().clone()) } else { None };
        let Some(ex) = ex.filter(|e| e.threads > 1) else {
            (0..n).for_each(f);
            return;
        };
        let _r = Restore(swap(None)); // tasks run single-threaded inside
        ex.run(n, f);
    }

    /// f(i, chunk i) for the chunks of `out` (`len` values each, the last one shorter), in parallel when the pass
    /// has threads and the step (`work` in all) is worth it.
    pub fn chunks_mut<T: Send>(out: &mut [T], len: usize, work: usize, f: impl Fn(usize, &mut [T]) + Sync) {
        if work < super::MIN_WORK || out.len() <= len || threads() < 2 {
            out.chunks_mut(len.max(1)).enumerate().for_each(|(i, c)| f(i, c));
            return;
        }
        // one lock per chunk, each taken once: disjoint &mut access, checked by the compiler
        let parts: Vec<Mutex<&mut [T]>> = out.chunks_mut(len.max(1)).map(Mutex::new).collect();
        run(parts.len(), &|i| f(i, &mut parts[i].lock().unwrap_or_else(|e| e.into_inner())));
    }

    /// [f(0), .., f(n - 1)], in parallel when the pass has threads and the step (`work` in all) is
    /// worth it.
    pub fn map<T: Send>(n: usize, work: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
        if work < super::MIN_WORK || n < 2 || threads() < 2 {
            return (0..n).map(f).collect();
        }
        let slots: Vec<Mutex<Option<T>>> = (0..n).map(|_| Mutex::new(None)).collect();
        run(n, &|i| *slots[i].lock().unwrap_or_else(|e| e.into_inner()) = Some(f(i)));
        slots.into_iter().map(|s| s.into_inner().unwrap_or_else(|e| e.into_inner()).expect("every task ran")).collect()
    }

    // ------------------------------------------------------------------------------------------ the built-in pool

    /// `threads - 1` workers (the caller is the last thread), started on first use. Workers take task indices from a
    /// shared counter: a slower or busier core just takes fewer.
    pub struct Pool {
        threads: usize,
        sh: Arc<Shared>,
        started: AtomicBool,
        workers: Mutex<Vec<std::thread::JoinHandle<()>>>,
        busy: Mutex<()>,
    }

    struct Shared {
        st: Mutex<State>,
        wake: Condvar,
        done: Condvar,
        // copies of `State::epoch` and `State::active` to spin on (the lock decides)
        epoch: AtomicU64,
        active: AtomicUsize,
        sleeping: AtomicUsize,
        done_waiting: AtomicBool,
        panicked: AtomicBool,
        // when the current job was handed out (ns since t0), and the mean time a sleeping worker took to start on one
        t0: std::time::Instant,
        posted: AtomicU64,
        wake_ns: AtomicU64,
    }

    #[derive(Default)]
    struct State {
        job: Option<Job>,
        epoch: u64,
        active: usize, // workers inside the current job
        quit: bool,
        panicked: bool,
    }

    /// The task of one `run`, lent to the workers: valid while `run` waits for them (see `Pool::run`).
    #[derive(Clone, Copy)]
    struct Job {
        f: *const (dyn Fn(usize) + Sync),
        next: *const std::sync::atomic::AtomicUsize,
        n: usize,
    }

    // SAFETY: the pointees are Sync (a Sync closure, an atomic) and outlive every use (`Pool::run`).
    #[allow(unsafe_code)]
    unsafe impl Send for Job {}

    impl Pool {
        pub fn new(threads: usize) -> Pool {
            Pool {
                threads: threads.max(1),
                sh: Arc::new(Shared {
                    st: Mutex::new(State::default()),
                    wake: Condvar::new(),
                    done: Condvar::new(),
                    epoch: AtomicU64::new(0),
                    active: AtomicUsize::new(0),
                    sleeping: AtomicUsize::new(0),
                    done_waiting: AtomicBool::new(false),
                    panicked: AtomicBool::new(false),
                    t0: std::time::Instant::now(),
                    posted: AtomicU64::new(0),
                    wake_ns: AtomicU64::new(WAKE0),
                }),
                started: AtomicBool::new(false),
                workers: Mutex::new(Vec::new()),
                busy: Mutex::new(()),
            }
        }

        fn lock(&self) -> std::sync::MutexGuard<'_, State> {
            self.sh.st.lock().unwrap_or_else(|e| e.into_inner())
        }

        #[allow(unsafe_code)]
        fn run(&self, n: usize, f: &(dyn Fn(usize) + Sync)) {
            // one parallel step at a time (several sessions on one Models): the others run where they are
            let Ok(_busy) = self.busy.try_lock() else {
                (0..n).for_each(f);
                return;
            };
            if !self.started.load(Ordering::Acquire) {
                self.start();
            }
            let next = AtomicUsize::new(0);
            // SAFETY: only the lifetime is erased. Workers use `f` and `next` only between taking the job (under the
            // lock, `active += 1`) and reporting back (`active -= 1`); `Finish` (below; it also runs when unwinding)
            // withdraws the job and waits for `active == 0` before this frame - and `f`, `next` - can go.
            let f: &'static (dyn Fn(usize) + Sync) = unsafe { core::mem::transmute(f) };
            let need_wake = {
                let mut st = self.lock();
                st.job = Some(Job { f, next: &next, n });
                self.sh.posted.store(self.sh.t0.elapsed().as_nanos() as u64, Ordering::Relaxed);
                st.epoch += 1;
                st.panicked = false;
                self.sh.panicked.store(false, Ordering::Relaxed);
                self.sh.epoch.store(st.epoch, Ordering::Release);
                self.sh.sleeping.load(Ordering::Acquire) > 0
            };
            if need_wake {
                self.sh.wake.notify_all();
            }
            struct Finish<'a>(&'a Pool);
            impl Drop for Finish<'_> {
                fn drop(&mut self) {
                    let mut st = self.0.lock();
                    st.job = None;
                    if st.active > 0 {
                        drop(st);
                        let sh = &self.0.sh;
                        spin_for(sh.wake_ns.load(Ordering::Relaxed), || sh.active.load(Ordering::Acquire) == 0);
                        st = self.0.lock();
                    }
                    if st.active > 0 {
                        self.0.sh.done_waiting.store(true, Ordering::Release);
                        while st.active > 0 {
                            st = self.0.sh.done.wait(st).unwrap_or_else(|e| e.into_inner());
                        }
                        self.0.sh.done_waiting.store(false, Ordering::Release);
                    }
                }
            }
            let fin = Finish(self);
            loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= n {
                    break;
                }
                f(i);
            }
            drop(fin);
            if self.sh.panicked.load(Ordering::Acquire) {
                panic!("tinyasr: a parallel task panicked");
            }
        }

        fn start(&self) {
            let mut w = self.workers.lock().unwrap_or_else(|e| e.into_inner());
            while w.len() + 1 < self.threads {
                let sh = self.sh.clone();
                match std::thread::Builder::new().name("tinyasr".into()).spawn(move || worker(&sh)) {
                    Ok(h) => w.push(h),
                    Err(_) => break, // fewer threads: the work still all gets done
                }
            }
            self.started.store(true, Ordering::Release);
        }
    }

    #[allow(unsafe_code)]
    fn worker(sh: &Shared) {
        let mut seen = 0;
        loop {
            spin_for(sh.wake_ns.load(Ordering::Relaxed), || sh.epoch.load(Ordering::Acquire) != seen);
            let job = {
                let mut st = sh.st.lock().unwrap_or_else(|e| e.into_inner());
                let mut slept = false;
                loop {
                    if st.quit {
                        return;
                    }
                    if let Some(j) = st.job.filter(|_| st.epoch != seen) {
                        seen = st.epoch;
                        st.active += 1;
                        sh.active.store(st.active, Ordering::Release);
                        if slept {
                            // how long this wake-up took (from the job's hand-out): the mean of the recent ones
                            let ns = (sh.t0.elapsed().as_nanos() as u64).saturating_sub(sh.posted.load(Ordering::Relaxed)).min(1_000_000);
                            let old = sh.wake_ns.load(Ordering::Relaxed);
                            sh.wake_ns.store((7 * old + ns) / 8, Ordering::Relaxed);
                        }
                        break j;
                    }
                    sh.sleeping.fetch_add(1, Ordering::Release);
                    st = sh.wake.wait(st).unwrap_or_else(|e| e.into_inner());
                    sh.sleeping.fetch_sub(1, Ordering::Release);
                    slept = true;
                }
            };
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                // SAFETY: the job is valid until this worker reports back below (`Pool::run`).
                let (f, next) = unsafe { (&*job.f, &*job.next) };
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= job.n {
                        break;
                    }
                    f(i);
                }
            }));
            if r.is_err() {
                sh.panicked.store(true, Ordering::Release);
            }
            let mut st = sh.st.lock().unwrap_or_else(|e| e.into_inner());
            st.panicked |= r.is_err();
            st.active -= 1;
            sh.active.store(st.active, Ordering::Release);
            if st.active == 0 && sh.done_waiting.load(Ordering::Acquire) {
                sh.done.notify_all();
            }
        }
    }

    impl Drop for Pool {
        fn drop(&mut self) {
            self.lock().quit = true;
            self.sh.wake.notify_all();
            for h in self.workers.get_mut().unwrap_or_else(|e| e.into_inner()).drain(..) {
                let _ = h.join();
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn pool_runs_every_task_once() {
            let (ex, on) = (Arc::new(Pool::new(3)), Arc::default());
            enter(&ex, &on, || {
                for n in [0usize, 1, 2, 7, 1000] {
                    let mut v = vec![0u32; n * 3];
                    chunks_mut(&mut v, 3, usize::MAX, |i, c| c.iter_mut().for_each(|x| *x += i as u32 + 1));
                    assert!(v.chunks(3).enumerate().all(|(i, c)| c.iter().all(|&x| x == i as u32 + 1)));
                    assert_eq!(map(n, usize::MAX, |i| i * i), (0..n).map(|i| i * i).collect::<Vec<_>>());
                }
                // nested steps run inside the task
                let r = map(4, usize::MAX, |i| map(3, usize::MAX, |j| i * 10 + j));
                assert_eq!(r[3], vec![30, 31, 32]);
            });
        }

        #[test]
        fn task_panic_reaches_the_caller() {
            let (ex, on) = (Arc::new(Pool::new(2)), Arc::default());
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| enter(&ex, &on, || map(64, usize::MAX, |i| if i == 63 { panic!("boom") } else { i }))));
            assert!(r.is_err());
            // and the pool still works
            assert_eq!(enter(&ex, &on, || map(3, usize::MAX, |i| i)), vec![0, 1, 2]);
        }
    }
}
