# CORE hash benchmarks

Measured commit `8fd077eea5c52a7f4a3a49f955ba63f0a6f3469c`
[Run 51745254058](https://github.com/tmreyno/CORE/actions/runs/51745254058)
· [Main history](https://tmreyno.github.io/CORE/)

Main baseline `e585d01406e8e348ada956b07783d0fc1a73096d` from run 51741548349.
Lower times are faster. Slowdowns above 50% trigger a warning.

## ubuntu-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2162 | 1660 | -23.2% |
| hash_1KB/sha1/1024 | 766 | 568 | -25.8% |
| hash_1KB/sha256/1024 | 821 | 597 | -27.3% |
| hash_1KB/blake3/1024 | 1217 | 1362 | +11.9% |
| hash_1KB/xxh3/1024 | 132 | 85 | -35.6% |
| hash_10KB/md5/10240 | 19801 | 15380 | -22.3% |
| hash_10KB/sha1/10240 | 6184 | 4832 | -21.9% |
| hash_10KB/sha256/10240 | 6598 | 5138 | -22.1% |
| hash_10KB/blake3/10240 | 3446 | 3187 | -7.5% |
| hash_10KB/xxh3/10240 | 553 | 360 | -34.9% |
| hash_100KB/md5/102400 | 196182 | 150373 | -23.4% |
| hash_100KB/sha1/102400 | 60375 | 46875 | -22.4% |
| hash_100KB/sha256/102400 | 64403 | 49160 | -23.7% |
| hash_100KB/blake3/102400 | 24938 | 11564 | -53.6% |
| hash_100KB/xxh3/102400 | 4672 | 3031 | -35.1% |
| hash_1MB/md5/1048576 | 2009138 | 1516641 | -24.5% |
| hash_1MB/sha1/1048576 | 618128 | 481818 | -22.1% |
| hash_1MB/sha256/1048576 | 659299 | 503155 | -23.7% |
| hash_1MB/blake3/1048576 | 248088 | 102561 | -58.7% |
| hash_1MB/xxh3/1048576 | 47756 | 30893 | -35.3% |
| hash_10MB/md5/10485760 | 20089844 | 15586867 | -22.4% |
| hash_10MB/sha1/10485760 | 6181341 | 4850863 | -21.5% |
| hash_10MB/sha256/10485760 | 6590153 | 5163319 | -21.7% |
| hash_10MB/blake3/10485760 | 2502637 | 1197579 | -52.1% |
| hash_10MB/xxh3/10485760 | 476479 | 316083 | -33.7% |

## macos-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2098 | 2433 | +16.0% |
| hash_1KB/sha1/1024 | 1995 | 1574 | -21.1% |
| hash_1KB/sha256/1024 | 4822 | 4112 | -14.7% |
| hash_1KB/blake3/1024 | 2013 | 1685 | -16.3% |
| hash_1KB/xxh3/1024 | 135 | 113 | -16.3% |
| hash_10KB/md5/10240 | 20079 | 18252 | -9.1% |
| hash_10KB/sha1/10240 | 14054 | 13457 | -4.2% |
| hash_10KB/sha256/10240 | 40285 | 33990 | -15.6% |
| hash_10KB/blake3/10240 | 9632 | 7790 | -19.1% |
| hash_10KB/xxh3/10240 | 533 | 523 | -1.9% |
| hash_100KB/md5/102400 | 196072 | 187857 | -4.2% |
| hash_100KB/sha1/102400 | 125251 | 122314 | -2.3% |
| hash_100KB/sha256/102400 | 358401 | 388961 | +8.5% |
| hash_100KB/blake3/102400 | 70471 | 73550 | +4.4% |
| hash_100KB/xxh3/102400 | 4806 | 4633 | -3.6% |
| hash_1MB/md5/1048576 | 1899942 | 1798754 | -5.3% |
| hash_1MB/sha1/1048576 | 1265936 | 1124698 | -11.2% |
| hash_1MB/sha256/1048576 | 3548342 | 3542380 | -0.2% |
| hash_1MB/blake3/1048576 | 693913 | 680268 | -2.0% |
| hash_1MB/xxh3/1048576 | 49409 | 46210 | -6.5% |
| hash_10MB/md5/10485760 | 19097646 | 16427632 | -14.0% |
| hash_10MB/sha1/10485760 | 12721161 | 10746187 | -15.5% |
| hash_10MB/sha256/10485760 | 35399312 | 32383510 | -8.5% |
| hash_10MB/blake3/10485760 | 6949705 | 6543901 | -5.8% |
| hash_10MB/xxh3/10485760 | 494317 | 477665 | -3.4% |
