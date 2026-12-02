use std::process::ExitCode;

use app::infrastructure::PyroscopeGuard;

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> ExitCode {
    let _profiler = PyroscopeGuard::start_from_env();

    app::configure().run()
}
