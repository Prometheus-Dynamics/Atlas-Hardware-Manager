//! Orion's `orion` program at the pinned rev, under this crate's name: the comm core the shell
//! proof starts as a child process. Its helpers (the shell's own process) are the same program.

fn main() -> std::process::ExitCode {
    orion_bin::main()
}
