//! Standalone entry point for CORE's read-only NTFS recovery command.
fn main() {
    if let Err(error) = ffx_ewf::recovery::command(&std::env::args().skip(1).collect::<Vec<_>>()) {
        eprintln!("Recovery failed: {error}");
        std::process::exit(1);
    }
}
