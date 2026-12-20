//! Native tests share one thread: the host serves plugins from the first thread that opened
//! one, and a chain opened on another thread later waits forever.
use std::sync::mpsc;

type Job = (
    Box<dyn FnOnce() + Send>,
    mpsc::Sender<std::thread::Result<()>>,
);

/// Runs `test` on the one thread that runs every native test of the process, after the tests
/// before it.
pub fn native(test: fn()) {
    static JOBS: std::sync::OnceLock<mpsc::Sender<Job>> = std::sync::OnceLock::new();
    let jobs = JOBS.get_or_init(|| {
        let (jobs, received) = mpsc::channel::<Job>();
        std::thread::spawn(move || {
            // Test binaries do not run main(), which loads the embedded host DLL.
            let cache = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/native-test");
            let _library = crate::native_library::load_at(&cache).unwrap();
            for (job, done) in received {
                let _ = done.send(std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)));
            }
        });
        jobs
    });
    let (done, result) = mpsc::channel();
    jobs.send((Box::new(test), done)).unwrap();
    if let Err(panic) = result.recv().expect("the native test thread ended") {
        std::panic::resume_unwind(panic);
    }
}
