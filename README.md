# CORE hash benchmarks

Measured commit `04065a31c41b1888f4d5a522ac04306aa15fe19c`
[Run 51713204296](https://github.com/tmreyno/CORE/actions/runs/51713204296)
· [Main history](https://tmreyno.github.io/CORE/)

Main baseline `63a7bc3cd16cc0989938e160ae25197104418f0f` from run 51712045083.
Lower times are faster. Slowdowns above 50% trigger a warning.

## ubuntu-latest — 25 measurements compared, 1 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 1609 | 1904 | +18.3% |
| hash_1KB/sha1/1024 | 556 | 646 | +16.2% |
| hash_1KB/sha256/1024 | 597 | 714 | +19.6% |
| hash_1KB/blake3/1024 | 1353 | 844 | -37.6% |
| hash_1KB/xxh3/1024 | 84 | 107 | +27.4% |
| hash_10KB/md5/10240 | 14942 | 17466 | +16.9% |
| hash_10KB/sha1/10240 | 4706 | 5399 | +14.7% |
| hash_10KB/sha256/10240 | 5030 | 6025 | +19.8% |
| hash_10KB/blake3/10240 | 3122 | 2586 | -17.2% |
| hash_10KB/xxh3/10240 | 353 | 478 | +35.4% |
| hash_100KB/md5/102400 | 149112 | 176664 | +18.5% |
| hash_100KB/sha1/102400 | 46366 | 53762 | +16.0% |
| hash_100KB/sha256/102400 | 48745 | 58546 | +20.1% |
| hash_100KB/blake3/102400 | 11522 | 14699 | +27.6% |
| hash_100KB/xxh3/102400 | 3015 | 4075 | +35.2% |
| hash_1MB/md5/1048576 | 1525671 | 1814543 | +18.9% |
| hash_1MB/sha1/1048576 | 479457 | 551983 | +15.1% |
| hash_1MB/sha256/1048576 | 503011 | 601171 | +19.5% |
| hash_1MB/blake3/1048576 | 103081 | 141868 | +37.6% |
| hash_1MB/xxh3/1048576 | 30333 | 40929 | +34.9% |
| hash_10MB/md5/10485760 | 15237383 | 18191922 | +19.4% |
| hash_10MB/sha1/10485760 | 4746277 | 5564699 | +17.2% |
| hash_10MB/sha256/10485760 | 5052315 | 6085841 | +20.5% |
| hash_10MB/blake3/10485760 | 1075382 | 1540983 | +43.3% |
| hash_10MB/xxh3/10485760 | 305398 | 492334 | +61.2% ⚠️ |

## macos-latest — 25 measurements compared, 1 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2237 | 2186 | -2.3% |
| hash_1KB/sha1/1024 | 1754 | 1556 | -11.3% |
| hash_1KB/sha256/1024 | 3672 | 5434 | +48.0% |
| hash_1KB/blake3/1024 | 1586 | 2131 | +34.4% |
| hash_1KB/xxh3/1024 | 115 | 156 | +35.7% |
| hash_10KB/md5/10240 | 18393 | 22503 | +22.3% |
| hash_10KB/sha1/10240 | 12925 | 14882 | +15.1% |
| hash_10KB/sha256/10240 | 32186 | 47096 | +46.3% |
| hash_10KB/blake3/10240 | 7966 | 11983 | +50.4% ⚠️ |
| hash_10KB/xxh3/10240 | 533 | 690 | +29.5% |
| hash_100KB/md5/102400 | 170015 | 213731 | +25.7% |
| hash_100KB/sha1/102400 | 112589 | 125349 | +11.3% |
| hash_100KB/sha256/102400 | 313409 | 429900 | +37.2% |
| hash_100KB/blake3/102400 | 68369 | 86722 | +26.8% |
| hash_100KB/xxh3/102400 | 4290 | 6286 | +46.5% |
| hash_1MB/md5/1048576 | 1745343 | 2025104 | +16.0% |
| hash_1MB/sha1/1048576 | 1220265 | 1228389 | +0.7% |
| hash_1MB/sha256/1048576 | 3215912 | 3341364 | +3.9% |
| hash_1MB/blake3/1048576 | 733527 | 691303 | -5.8% |
| hash_1MB/xxh3/1048576 | 54111 | 48324 | -10.7% |
| hash_10MB/md5/10485760 | 21244729 | 18459354 | -13.1% |
| hash_10MB/sha1/10485760 | 14207552 | 13321958 | -6.2% |
| hash_10MB/sha256/10485760 | 38908374 | 36387614 | -6.5% |
| hash_10MB/blake3/10485760 | 6514888 | 7027156 | +7.9% |
| hash_10MB/xxh3/10485760 | 534588 | 464802 | -13.1% |
