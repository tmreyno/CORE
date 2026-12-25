# CORE hash benchmarks

Measured commit `63a7bc3cd16cc0989938e160ae25197104418f0f`
[Run 51712045083](https://github.com/tmreyno/CORE/actions/runs/51712045083)
· [Main history](https://tmreyno.github.io/CORE/)

Main baseline `69f9572477af3db8761b771b9ac07bd3b5f690cd` from run 51371914722.
Lower times are faster. Slowdowns above 50% trigger a warning.

## ubuntu-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 1631 | 1609 | -1.3% |
| hash_1KB/sha1/1024 | 556 | 556 | +0.0% |
| hash_1KB/sha256/1024 | 599 | 597 | -0.3% |
| hash_1KB/blake3/1024 | 1342 | 1353 | +0.8% |
| hash_1KB/xxh3/1024 | 83 | 84 | +1.2% |
| hash_10KB/md5/10240 | 14891 | 14942 | +0.3% |
| hash_10KB/sha1/10240 | 4623 | 4706 | +1.8% |
| hash_10KB/sha256/10240 | 4803 | 5030 | +4.7% |
| hash_10KB/blake3/10240 | 2988 | 3122 | +4.5% |
| hash_10KB/xxh3/10240 | 336 | 353 | +5.1% |
| hash_100KB/md5/102400 | 141038 | 149112 | +5.7% |
| hash_100KB/sha1/102400 | 44155 | 46366 | +5.0% |
| hash_100KB/sha256/102400 | 47924 | 48745 | +1.7% |
| hash_100KB/blake3/102400 | 11181 | 11522 | +3.0% |
| hash_100KB/xxh3/102400 | 2827 | 3015 | +6.7% |
| hash_1MB/md5/1048576 | 1476762 | 1525671 | +3.3% |
| hash_1MB/sha1/1048576 | 468641 | 479457 | +2.3% |
| hash_1MB/sha256/1048576 | 496503 | 503011 | +1.3% |
| hash_1MB/blake3/1048576 | 104082 | 103081 | -1.0% |
| hash_1MB/xxh3/1048576 | 28655 | 30333 | +5.9% |
| hash_10MB/md5/10485760 | 14631775 | 15237383 | +4.1% |
| hash_10MB/sha1/10485760 | 4669451 | 4746277 | +1.6% |
| hash_10MB/sha256/10485760 | 4756943 | 5052315 | +6.2% |
| hash_10MB/blake3/10485760 | 1017178 | 1075382 | +5.7% |
| hash_10MB/xxh3/10485760 | 296279 | 305398 | +3.1% |

## macos-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2044 | 2237 | +9.4% |
| hash_1KB/sha1/1024 | 1371 | 1754 | +27.9% |
| hash_1KB/sha256/1024 | 3697 | 3672 | -0.7% |
| hash_1KB/blake3/1024 | 1451 | 1586 | +9.3% |
| hash_1KB/xxh3/1024 | 102 | 115 | +12.7% |
| hash_10KB/md5/10240 | 18530 | 18393 | -0.7% |
| hash_10KB/sha1/10240 | 11839 | 12925 | +9.2% |
| hash_10KB/sha256/10240 | 38935 | 32186 | -17.3% |
| hash_10KB/blake3/10240 | 10368 | 7966 | -23.2% |
| hash_10KB/xxh3/10240 | 851 | 533 | -37.4% |
| hash_100KB/md5/102400 | 219815 | 170015 | -22.7% |
| hash_100KB/sha1/102400 | 149152 | 112589 | -24.5% |
| hash_100KB/sha256/102400 | 313978 | 313409 | -0.2% |
| hash_100KB/blake3/102400 | 68233 | 68369 | +0.2% |
| hash_100KB/xxh3/102400 | 4984 | 4290 | -13.9% |
| hash_1MB/md5/1048576 | 1778794 | 1745343 | -1.9% |
| hash_1MB/sha1/1048576 | 1182280 | 1220265 | +3.2% |
| hash_1MB/sha256/1048576 | 3255895 | 3215912 | -1.2% |
| hash_1MB/blake3/1048576 | 657591 | 733527 | +11.5% |
| hash_1MB/xxh3/1048576 | 45417 | 54111 | +19.1% |
| hash_10MB/md5/10485760 | 18101472 | 21244729 | +17.4% |
| hash_10MB/sha1/10485760 | 12856558 | 14207552 | +10.5% |
| hash_10MB/sha256/10485760 | 34261614 | 38908374 | +13.6% |
| hash_10MB/blake3/10485760 | 6512989 | 6514888 | +0.0% |
| hash_10MB/xxh3/10485760 | 445298 | 534588 | +20.1% |
