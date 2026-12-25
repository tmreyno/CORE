# CORE hash benchmarks

Measured commit `488fa4cee49df3a5a924b1477ff7633a8a59bcdf`
[Run 51728456407](https://github.com/tmreyno/CORE/actions/runs/51728456407)
· [Main history](https://tmreyno.github.io/CORE/)

Main baseline `e3d74da3dc446ff5d9ab7a1a720469f7c2435ffa` from run 51724680194.
Lower times are faster. Slowdowns above 50% trigger a warning.

## ubuntu-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2167 | 1795 | -17.2% |
| hash_1KB/sha1/1024 | 755 | 607 | -19.6% |
| hash_1KB/sha256/1024 | 825 | 663 | -19.6% |
| hash_1KB/blake3/1024 | 1217 | 799 | -34.3% |
| hash_1KB/xxh3/1024 | 135 | 104 | -23.0% |
| hash_10KB/md5/10240 | 19806 | 16552 | -16.4% |
| hash_10KB/sha1/10240 | 6189 | 5105 | -17.5% |
| hash_10KB/sha256/10240 | 6599 | 5601 | -15.1% |
| hash_10KB/blake3/10240 | 3453 | 2389 | -30.8% |
| hash_10KB/xxh3/10240 | 583 | 434 | -25.6% |
| hash_100KB/md5/102400 | 196100 | 164066 | -16.3% |
| hash_100KB/sha1/102400 | 60373 | 49819 | -17.5% |
| hash_100KB/sha256/102400 | 64392 | 54557 | -15.3% |
| hash_100KB/blake3/102400 | 24923 | 13624 | -45.3% |
| hash_100KB/xxh3/102400 | 4971 | 3810 | -23.4% |
| hash_1MB/md5/1048576 | 2009477 | 1683058 | -16.2% |
| hash_1MB/sha1/1048576 | 618407 | 512048 | -17.2% |
| hash_1MB/sha256/1048576 | 659531 | 559712 | -15.1% |
| hash_1MB/blake3/1048576 | 249871 | 131922 | -47.2% |
| hash_1MB/xxh3/1048576 | 51338 | 38283 | -25.4% |
| hash_10MB/md5/10485760 | 20100405 | 16831659 | -16.3% |
| hash_10MB/sha1/10485760 | 6182830 | 5182349 | -16.2% |
| hash_10MB/sha256/10485760 | 6591780 | 5635106 | -14.5% |
| hash_10MB/blake3/10485760 | 2495436 | 1451104 | -41.8% |
| hash_10MB/xxh3/10485760 | 513454 | 488471 | -4.9% |

## macos-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2309 | 2272 | -1.6% |
| hash_1KB/sha1/1024 | 1723 | 1644 | -4.6% |
| hash_1KB/sha256/1024 | 4440 | 3872 | -12.8% |
| hash_1KB/blake3/1024 | 1528 | 1374 | -10.1% |
| hash_1KB/xxh3/1024 | 124 | 104 | -16.1% |
| hash_10KB/md5/10240 | 17946 | 19990 | +11.4% |
| hash_10KB/sha1/10240 | 13639 | 14162 | +3.8% |
| hash_10KB/sha256/10240 | 41339 | 41647 | +0.7% |
| hash_10KB/blake3/10240 | 12570 | 7940 | -36.8% |
| hash_10KB/xxh3/10240 | 743 | 510 | -31.4% |
| hash_100KB/md5/102400 | 229110 | 173022 | -24.5% |
| hash_100KB/sha1/102400 | 129581 | 115234 | -11.1% |
| hash_100KB/sha256/102400 | 371698 | 378945 | +1.9% |
| hash_100KB/blake3/102400 | 62722 | 86159 | +37.4% |
| hash_100KB/xxh3/102400 | 5095 | 4865 | -4.5% |
| hash_1MB/md5/1048576 | 1889566 | 1781833 | -5.7% |
| hash_1MB/sha1/1048576 | 1354797 | 1162814 | -14.2% |
| hash_1MB/sha256/1048576 | 3781983 | 3334216 | -11.8% |
| hash_1MB/blake3/1048576 | 767623 | 628797 | -18.1% |
| hash_1MB/xxh3/1048576 | 48458 | 44268 | -8.6% |
| hash_10MB/md5/10485760 | 19101430 | 17856270 | -6.5% |
| hash_10MB/sha1/10485760 | 12673776 | 11583887 | -8.6% |
| hash_10MB/sha256/10485760 | 35402635 | 32575291 | -8.0% |
| hash_10MB/blake3/10485760 | 6853724 | 6308036 | -8.0% |
| hash_10MB/xxh3/10485760 | 477748 | 633385 | +32.6% |
