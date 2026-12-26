# CORE hash benchmarks

Measured commit `ea118e76b9f7738876be7c5a0606aaa83aeeab04`
[Run 51994793667](https://github.com/tmreyno/CORE/actions/runs/51994793667)
· [Main history](https://tmreyno.github.io/CORE/)

Main baseline `43f07e21096c998a86a0f4245c3bce85aa77751a` from run 51967935260.
Lower times are faster. Slowdowns above 50% trigger a warning.

## ubuntu-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 1805 | 1706 | -5.5% |
| hash_1KB/sha1/1024 | 608 | 575 | -5.4% |
| hash_1KB/sha256/1024 | 666 | 629 | -5.6% |
| hash_1KB/blake3/1024 | 809 | 764 | -5.6% |
| hash_1KB/xxh3/1024 | 93 | 78 | -16.1% |
| hash_10KB/md5/10240 | 16671 | 15744 | -5.6% |
| hash_10KB/sha1/10240 | 5139 | 4840 | -5.8% |
| hash_10KB/sha256/10240 | 5592 | 5394 | -3.5% |
| hash_10KB/blake3/10240 | 2459 | 2305 | -6.3% |
| hash_10KB/xxh3/10240 | 409 | 389 | -4.9% |
| hash_100KB/md5/102400 | 164355 | 155999 | -5.1% |
| hash_100KB/sha1/102400 | 49859 | 47414 | -4.9% |
| hash_100KB/sha256/102400 | 54556 | 51900 | -4.9% |
| hash_100KB/blake3/102400 | 13630 | 12891 | -5.4% |
| hash_100KB/xxh3/102400 | 3705 | 3526 | -4.8% |
| hash_1MB/md5/1048576 | 1688855 | 1596253 | -5.5% |
| hash_1MB/sha1/1048576 | 513170 | 485244 | -5.4% |
| hash_1MB/sha256/1048576 | 557945 | 531025 | -4.8% |
| hash_1MB/blake3/1048576 | 70484 | 68813 | -2.4% |
| hash_1MB/xxh3/1048576 | 37374 | 35661 | -4.6% |
| hash_10MB/md5/10485760 | 16833747 | 16003025 | -4.9% |
| hash_10MB/sha1/10485760 | 5143824 | 5565768 | +8.2% |
| hash_10MB/sha256/10485760 | 5633239 | 5384623 | -4.4% |
| hash_10MB/blake3/10485760 | 687995 | 678800 | -1.3% |
| hash_10MB/xxh3/10485760 | 455143 | 462148 | +1.5% |

## macos-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2057 | 1795 | -12.7% |
| hash_1KB/sha1/1024 | 1501 | 1388 | -7.5% |
| hash_1KB/sha256/1024 | 3948 | 3851 | -2.5% |
| hash_1KB/blake3/1024 | 1639 | 1420 | -13.4% |
| hash_1KB/xxh3/1024 | 92 | 115 | +25.0% |
| hash_10KB/md5/10240 | 19272 | 18042 | -6.4% |
| hash_10KB/sha1/10240 | 12907 | 10853 | -15.9% |
| hash_10KB/sha256/10240 | 33157 | 30495 | -8.0% |
| hash_10KB/blake3/10240 | 9173 | 7753 | -15.5% |
| hash_10KB/xxh3/10240 | 381 | 405 | +6.3% |
| hash_100KB/md5/102400 | 166358 | 177368 | +6.6% |
| hash_100KB/sha1/102400 | 109621 | 115894 | +5.7% |
| hash_100KB/sha256/102400 | 306756 | 340559 | +11.0% |
| hash_100KB/blake3/102400 | 63209 | 64654 | +2.3% |
| hash_100KB/xxh3/102400 | 3009 | 3449 | +14.6% |
| hash_1MB/md5/1048576 | 1675895 | 1666123 | -0.6% |
| hash_1MB/sha1/1048576 | 1188965 | 1112336 | -6.4% |
| hash_1MB/sha256/1048576 | 3678339 | 3078184 | -16.3% |
| hash_1MB/blake3/1048576 | 246478 | 225536 | -8.5% |
| hash_1MB/xxh3/1048576 | 35339 | 31159 | -11.8% |
| hash_10MB/md5/10485760 | 18046486 | 16805854 | -6.9% |
| hash_10MB/sha1/10485760 | 11879854 | 12289029 | +3.4% |
| hash_10MB/sha256/10485760 | 34138062 | 34564812 | +1.3% |
| hash_10MB/blake3/10485760 | 2321799 | 3067462 | +32.1% |
| hash_10MB/xxh3/10485760 | 360595 | 360256 | -0.1% |
