//! Check every discovered AFF4 stream against its stored hashes.
//! Usage: cargo run -p ffx-aff4 --example verify_streams -- image.aff4 [...]
use ffx_aff4::Aff4Reader;
use std::path::Path;
use std::process::ExitCode;

fn verify(path: &Path) -> Result<(), String> {
    let mut reader = Aff4Reader::open(path).map_err(|err| err.to_string())?;
    let streams = reader.info().streams;
    if streams.is_empty() {
        return Err("No image streams found".into());
    }
    let mut passed = 0;
    for stream in &streams {
        match reader.verify(&stream.urn, None, None) {
            Ok(result) if result.passed => passed += 1,
            Ok(_) => eprintln!("Hash mismatch for {:?}", stream.urn),
            Err(err) => eprintln!("Could not verify {:?}: {err}", stream.urn),
        }
    }
    println!("{path:?}  {passed}/{} streams passed", streams.len());
    if passed == streams.len() {
        Ok(())
    } else {
        Err("One or more streams failed verification".into())
    }
}

fn main() -> ExitCode {
    let mut paths = std::env::args_os().skip(1).peekable();
    if paths.peek().is_none() {
        eprintln!("Usage: verify_streams image.aff4 [...]");
        return ExitCode::FAILURE;
    }
    let mut status = ExitCode::SUCCESS;
    for path in paths {
        if let Err(err) = verify(Path::new(&path)) {
            eprintln!("{path:?}: {err}");
            status = ExitCode::FAILURE;
        }
    }
    status
}
