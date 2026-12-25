# CORE hash benchmarks

Measured commit `1446e7794d6463034ab09add81a6761745d7d94e`
[Run 51723097380](https://github.com/tmreyno/CORE/actions/runs/51723097380)
· [Main history](https://tmreyno.github.io/CORE/)

Main baseline `04065a31c41b1888f4d5a522ac04306aa15fe19c` from run 51713204296.
Lower times are faster. Slowdowns above 50% trigger a warning.

## ubuntu-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 1904 | 2057 | +8.0% |
| hash_1KB/sha1/1024 | 646 | 769 | +19.0% |
| hash_1KB/sha256/1024 | 714 | 967 | +35.4% |
| hash_1KB/blake3/1024 | 844 | 879 | +4.1% |
| hash_1KB/xxh3/1024 | 107 | 133 | +24.3% |
| hash_10KB/md5/10240 | 17466 | 18675 | +6.9% |
| hash_10KB/sha1/10240 | 5399 | 6327 | +17.2% |
| hash_10KB/sha256/10240 | 6025 | 7832 | +30.0% |
| hash_10KB/blake3/10240 | 2586 | 2740 | +6.0% |
| hash_10KB/xxh3/10240 | 478 | 566 | +18.4% |
| hash_100KB/md5/102400 | 176664 | 184986 | +4.7% |
| hash_100KB/sha1/102400 | 53762 | 61917 | +15.2% |
| hash_100KB/sha256/102400 | 58546 | 76528 | +30.7% |
| hash_100KB/blake3/102400 | 14699 | 15553 | +5.8% |
| hash_100KB/xxh3/102400 | 4075 | 5011 | +23.0% |
| hash_1MB/md5/1048576 | 1814543 | 1892588 | +4.3% |
| hash_1MB/sha1/1048576 | 551983 | 633368 | +14.7% |
| hash_1MB/sha256/1048576 | 601171 | 785518 | +30.7% |
| hash_1MB/blake3/1048576 | 141868 | 151669 | +6.9% |
| hash_1MB/xxh3/1048576 | 40929 | 51637 | +26.2% |
| hash_10MB/md5/10485760 | 18191922 | 18937443 | +4.1% |
| hash_10MB/sha1/10485760 | 5564699 | 6359511 | +14.3% |
| hash_10MB/sha256/10485760 | 6085841 | 7884908 | +29.6% |
| hash_10MB/blake3/10485760 | 1540983 | 1626225 | +5.5% |
| hash_10MB/xxh3/10485760 | 492334 | 571136 | +16.0% |

## macos-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2186 | 2140 | -2.1% |
| hash_1KB/sha1/1024 | 1556 | 1415 | -9.1% |
| hash_1KB/sha256/1024 | 5434 | 3731 | -31.3% |
| hash_1KB/blake3/1024 | 2131 | 1551 | -27.2% |
| hash_1KB/xxh3/1024 | 156 | 114 | -26.9% |
| hash_10KB/md5/10240 | 22503 | 17317 | -23.0% |
| hash_10KB/sha1/10240 | 14882 | 13156 | -11.6% |
| hash_10KB/sha256/10240 | 47096 | 35773 | -24.0% |
| hash_10KB/blake3/10240 | 11983 | 9832 | -18.0% |
| hash_10KB/xxh3/10240 | 690 | 486 | -29.6% |
| hash_100KB/md5/102400 | 213731 | 178360 | -16.5% |
| hash_100KB/sha1/102400 | 125349 | 117515 | -6.2% |
| hash_100KB/sha256/102400 | 429900 | 316223 | -26.4% |
| hash_100KB/blake3/102400 | 86722 | 61846 | -28.7% |
| hash_100KB/xxh3/102400 | 6286 | 4502 | -28.4% |
| hash_1MB/md5/1048576 | 2025104 | 1875140 | -7.4% |
| hash_1MB/sha1/1048576 | 1228389 | 1149457 | -6.4% |
| hash_1MB/sha256/1048576 | 3341364 | 3244519 | -2.9% |
| hash_1MB/blake3/1048576 | 691303 | 630910 | -8.7% |
| hash_1MB/xxh3/1048576 | 48324 | 43880 | -9.2% |
| hash_10MB/md5/10485760 | 18459354 | 17631354 | -4.5% |
| hash_10MB/sha1/10485760 | 13321958 | 12020329 | -9.8% |
| hash_10MB/sha256/10485760 | 36387614 | 32316583 | -11.2% |
| hash_10MB/blake3/10485760 | 7027156 | 6317359 | -10.1% |
| hash_10MB/xxh3/10485760 | 464802 | 454629 | -2.2% |
