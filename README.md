# CORE hash benchmarks

Measured commit `e585d01406e8e348ada956b07783d0fc1a73096d`
[Run 51741548349](https://github.com/tmreyno/CORE/actions/runs/51741548349)
· [Main history](https://tmreyno.github.io/CORE/)

Main baseline `3fddd0446d4288a882b946e02dd4ebe7a01224ce` from run 51738689229.
Lower times are faster. Slowdowns above 50% trigger a warning.

## ubuntu-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2249 | 2162 | -3.9% |
| hash_1KB/sha1/1024 | 770 | 766 | -0.5% |
| hash_1KB/sha256/1024 | 846 | 821 | -3.0% |
| hash_1KB/blake3/1024 | 1004 | 1217 | +21.2% |
| hash_1KB/xxh3/1024 | 116 | 132 | +13.8% |
| hash_10KB/md5/10240 | 20799 | 19801 | -4.8% |
| hash_10KB/sha1/10240 | 6399 | 6184 | -3.4% |
| hash_10KB/sha256/10240 | 7030 | 6598 | -6.1% |
| hash_10KB/blake3/10240 | 3077 | 3446 | +12.0% |
| hash_10KB/xxh3/10240 | 533 | 553 | +3.8% |
| hash_100KB/md5/102400 | 206428 | 196182 | -5.0% |
| hash_100KB/sha1/102400 | 62639 | 60375 | -3.6% |
| hash_100KB/sha256/102400 | 68672 | 64403 | -6.2% |
| hash_100KB/blake3/102400 | 17218 | 24938 | +44.8% |
| hash_100KB/xxh3/102400 | 4747 | 4672 | -1.6% |
| hash_1MB/md5/1048576 | 2112154 | 2009138 | -4.9% |
| hash_1MB/sha1/1048576 | 640330 | 618128 | -3.5% |
| hash_1MB/sha256/1048576 | 702045 | 659299 | -6.1% |
| hash_1MB/blake3/1048576 | 166431 | 248088 | +49.1% |
| hash_1MB/xxh3/1048576 | 47684 | 47756 | +0.2% |
| hash_10MB/md5/10485760 | 21122173 | 20089844 | -4.9% |
| hash_10MB/sha1/10485760 | 6416769 | 6181341 | -3.7% |
| hash_10MB/sha256/10485760 | 7033032 | 6590153 | -6.3% |
| hash_10MB/blake3/10485760 | 1778618 | 2502637 | +40.7% |
| hash_10MB/xxh3/10485760 | 522329 | 476479 | -8.8% |

## macos-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2139 | 2098 | -1.9% |
| hash_1KB/sha1/1024 | 1899 | 1995 | +5.1% |
| hash_1KB/sha256/1024 | 5227 | 4822 | -7.7% |
| hash_1KB/blake3/1024 | 2096 | 2013 | -4.0% |
| hash_1KB/xxh3/1024 | 151 | 135 | -10.6% |
| hash_10KB/md5/10240 | 17829 | 20079 | +12.6% |
| hash_10KB/sha1/10240 | 13817 | 14054 | +1.7% |
| hash_10KB/sha256/10240 | 47330 | 40285 | -14.9% |
| hash_10KB/blake3/10240 | 8435 | 9632 | +14.2% |
| hash_10KB/xxh3/10240 | 533 | 533 | +0.0% |
| hash_100KB/md5/102400 | 180810 | 196072 | +8.4% |
| hash_100KB/sha1/102400 | 113925 | 125251 | +9.9% |
| hash_100KB/sha256/102400 | 324030 | 358401 | +10.6% |
| hash_100KB/blake3/102400 | 62354 | 70471 | +13.0% |
| hash_100KB/xxh3/102400 | 4369 | 4806 | +10.0% |
| hash_1MB/md5/1048576 | 1776350 | 1899942 | +7.0% |
| hash_1MB/sha1/1048576 | 1170564 | 1265936 | +8.1% |
| hash_1MB/sha256/1048576 | 3297247 | 3548342 | +7.6% |
| hash_1MB/blake3/1048576 | 632087 | 693913 | +9.8% |
| hash_1MB/xxh3/1048576 | 44242 | 49409 | +11.7% |
| hash_10MB/md5/10485760 | 17631013 | 19097646 | +8.3% |
| hash_10MB/sha1/10485760 | 11428550 | 12721161 | +11.3% |
| hash_10MB/sha256/10485760 | 32097750 | 35399312 | +10.3% |
| hash_10MB/blake3/10485760 | 6220007 | 6949705 | +11.7% |
| hash_10MB/xxh3/10485760 | 477770 | 494317 | +3.5% |
