//! Compare both paths in the same process so CPU and runner differences
//! between commits do not obscure the cost of parallel dispatch.
use ffx_common::hash::{compute_hash, HashAlgorithm};
use std::{hint::black_box, time::Instant};

fn serial(input: &[u8]) -> String {
    blake3::Hasher::new()
        .update(input)
        .finalize()
        .to_hex()
        .to_string()
}

fn adaptive(input: &[u8]) -> String {
    compute_hash(input, HashAlgorithm::Blake3)
}

fn measure(input: &[u8], hash: fn(&[u8]) -> String) -> u128 {
    let iterations = (16 * 1024 * 1024 / input.len()).max(4);
    let start = Instant::now();
    for _ in 0..iterations {
        black_box(hash(black_box(input)));
    }
    start.elapsed().as_nanos() / iterations as u128
}

fn main() {
    println!(
        "BLAKE3 comparison on {} with {} Rayon workers",
        std::env::consts::ARCH,
        rayon::current_num_threads()
    );
    for kib in [1, 100, 512, 1024, 10240] {
        let data: Vec<_> = (0..kib * 1024).map(|i| i as u8).collect();
        assert_eq!(serial(&data), adaptive(&data));
        // Alternate order to reduce warm-up and frequency bias.
        let mut before = [0; 9];
        let mut after = [0; 9];
        for i in 0..before.len() {
            if i % 2 == 0 {
                before[i] = measure(&data, serial);
                after[i] = measure(&data, adaptive);
            } else {
                after[i] = measure(&data, adaptive);
                before[i] = measure(&data, serial);
            }
        }
        before.sort_unstable();
        after.sort_unstable();
        println!(
            "BLAKE3 {kib} KiB median ns/iter, serial {}, adaptive {}, speedup {:.2}x",
            before[4],
            after[4],
            before[4] as f64 / after[4] as f64
        );
    }
}
