# CORE hash benchmarks

Measured commit `e3d74da3dc446ff5d9ab7a1a720469f7c2435ffa`
[Run 51724680194](https://github.com/tmreyno/CORE/actions/runs/51724680194)
· [Main history](https://tmreyno.github.io/CORE/)

Main baseline `1446e7794d6463034ab09add81a6761745d7d94e` from run 51723097380.
Lower times are faster. Slowdowns above 50% trigger a warning.

## ubuntu-latest — 25 measurements compared, 3 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2057 | 2167 | +5.3% |
| hash_1KB/sha1/1024 | 769 | 755 | -1.8% |
| hash_1KB/sha256/1024 | 967 | 825 | -14.7% |
| hash_1KB/blake3/1024 | 879 | 1217 | +38.5% |
| hash_1KB/xxh3/1024 | 133 | 135 | +1.5% |
| hash_10KB/md5/10240 | 18675 | 19806 | +6.1% |
| hash_10KB/sha1/10240 | 6327 | 6189 | -2.2% |
| hash_10KB/sha256/10240 | 7832 | 6599 | -15.7% |
| hash_10KB/blake3/10240 | 2740 | 3453 | +26.0% |
| hash_10KB/xxh3/10240 | 566 | 583 | +3.0% |
| hash_100KB/md5/102400 | 184986 | 196100 | +6.0% |
| hash_100KB/sha1/102400 | 61917 | 60373 | -2.5% |
| hash_100KB/sha256/102400 | 76528 | 64392 | -15.9% |
| hash_100KB/blake3/102400 | 15553 | 24923 | +60.2% ⚠️ |
| hash_100KB/xxh3/102400 | 5011 | 4971 | -0.8% |
| hash_1MB/md5/1048576 | 1892588 | 2009477 | +6.2% |
| hash_1MB/sha1/1048576 | 633368 | 618407 | -2.4% |
| hash_1MB/sha256/1048576 | 785518 | 659531 | -16.0% |
| hash_1MB/blake3/1048576 | 151669 | 249871 | +64.7% ⚠️ |
| hash_1MB/xxh3/1048576 | 51637 | 51338 | -0.6% |
| hash_10MB/md5/10485760 | 18937443 | 20100405 | +6.1% |
| hash_10MB/sha1/10485760 | 6359511 | 6182830 | -2.8% |
| hash_10MB/sha256/10485760 | 7884908 | 6591780 | -16.4% |
| hash_10MB/blake3/10485760 | 1626225 | 2495436 | +53.4% ⚠️ |
| hash_10MB/xxh3/10485760 | 571136 | 513454 | -10.1% |

## macos-latest — 25 measurements compared, 1 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2140 | 2309 | +7.9% |
| hash_1KB/sha1/1024 | 1415 | 1723 | +21.8% |
| hash_1KB/sha256/1024 | 3731 | 4440 | +19.0% |
| hash_1KB/blake3/1024 | 1551 | 1528 | -1.5% |
| hash_1KB/xxh3/1024 | 114 | 124 | +8.8% |
| hash_10KB/md5/10240 | 17317 | 17946 | +3.6% |
| hash_10KB/sha1/10240 | 13156 | 13639 | +3.7% |
| hash_10KB/sha256/10240 | 35773 | 41339 | +15.6% |
| hash_10KB/blake3/10240 | 9832 | 12570 | +27.8% |
| hash_10KB/xxh3/10240 | 486 | 743 | +52.9% ⚠️ |
| hash_100KB/md5/102400 | 178360 | 229110 | +28.5% |
| hash_100KB/sha1/102400 | 117515 | 129581 | +10.3% |
| hash_100KB/sha256/102400 | 316223 | 371698 | +17.5% |
| hash_100KB/blake3/102400 | 61846 | 62722 | +1.4% |
| hash_100KB/xxh3/102400 | 4502 | 5095 | +13.2% |
| hash_1MB/md5/1048576 | 1875140 | 1889566 | +0.8% |
| hash_1MB/sha1/1048576 | 1149457 | 1354797 | +17.9% |
| hash_1MB/sha256/1048576 | 3244519 | 3781983 | +16.6% |
| hash_1MB/blake3/1048576 | 630910 | 767623 | +21.7% |
| hash_1MB/xxh3/1048576 | 43880 | 48458 | +10.4% |
| hash_10MB/md5/10485760 | 17631354 | 19101430 | +8.3% |
| hash_10MB/sha1/10485760 | 12020329 | 12673776 | +5.4% |
| hash_10MB/sha256/10485760 | 32316583 | 35402635 | +9.5% |
| hash_10MB/blake3/10485760 | 6317359 | 6853724 | +8.5% |
| hash_10MB/xxh3/10485760 | 454629 | 477748 | +5.1% |
