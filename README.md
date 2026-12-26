# CORE hash benchmarks

Measured commit `43f07e21096c998a86a0f4245c3bce85aa77751a`
[Run 51967935260](https://github.com/tmreyno/CORE/actions/runs/51967935260)
· [Main history](https://tmreyno.github.io/CORE/)

Main baseline `8157a240198bcae953ec9d48e25c5fd5aed3e126` from run 51926287702.
Lower times are faster. Slowdowns above 50% trigger a warning.

## ubuntu-latest — 25 measurements compared, 3 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 1596 | 1805 | +13.1% |
| hash_1KB/sha1/1024 | 535 | 608 | +13.6% |
| hash_1KB/sha256/1024 | 573 | 666 | +16.2% |
| hash_1KB/blake3/1024 | 1334 | 809 | -39.4% |
| hash_1KB/xxh3/1024 | 69 | 93 | +34.8% |
| hash_10KB/md5/10240 | 14254 | 16671 | +17.0% |
| hash_10KB/sha1/10240 | 4718 | 5139 | +8.9% |
| hash_10KB/sha256/10240 | 4994 | 5592 | +12.0% |
| hash_10KB/blake3/10240 | 3066 | 2459 | -19.8% |
| hash_10KB/xxh3/10240 | 317 | 409 | +29.0% |
| hash_100KB/md5/102400 | 148540 | 164355 | +10.6% |
| hash_100KB/sha1/102400 | 46596 | 49859 | +7.0% |
| hash_100KB/sha256/102400 | 49110 | 54556 | +11.1% |
| hash_100KB/blake3/102400 | 11321 | 13630 | +20.4% |
| hash_100KB/xxh3/102400 | 2785 | 3705 | +33.0% |
| hash_1MB/md5/1048576 | 1449961 | 1688855 | +16.5% |
| hash_1MB/sha1/1048576 | 457565 | 513170 | +12.2% |
| hash_1MB/sha256/1048576 | 481203 | 557945 | +15.9% |
| hash_1MB/blake3/1048576 | 41163 | 70484 | +71.2% ⚠️ |
| hash_1MB/xxh3/1048576 | 28889 | 37374 | +29.4% |
| hash_10MB/md5/10485760 | 14838281 | 16833747 | +13.4% |
| hash_10MB/sha1/10485760 | 4766536 | 5143824 | +7.9% |
| hash_10MB/sha256/10485760 | 4805404 | 5633239 | +17.2% |
| hash_10MB/blake3/10485760 | 364283 | 687995 | +88.9% ⚠️ |
| hash_10MB/xxh3/10485760 | 288865 | 455143 | +57.6% ⚠️ |

## macos-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2475 | 2057 | -16.9% |
| hash_1KB/sha1/1024 | 1501 | 1501 | +0.0% |
| hash_1KB/sha256/1024 | 4325 | 3948 | -8.7% |
| hash_1KB/blake3/1024 | 1533 | 1639 | +6.9% |
| hash_1KB/xxh3/1024 | 105 | 92 | -12.4% |
| hash_10KB/md5/10240 | 21985 | 19272 | -12.3% |
| hash_10KB/sha1/10240 | 13038 | 12907 | -1.0% |
| hash_10KB/sha256/10240 | 32279 | 33157 | +2.7% |
| hash_10KB/blake3/10240 | 9621 | 9173 | -4.7% |
| hash_10KB/xxh3/10240 | 465 | 381 | -18.1% |
| hash_100KB/md5/102400 | 176735 | 166358 | -5.9% |
| hash_100KB/sha1/102400 | 108188 | 109621 | +1.3% |
| hash_100KB/sha256/102400 | 326328 | 306756 | -6.0% |
| hash_100KB/blake3/102400 | 62636 | 63209 | +0.9% |
| hash_100KB/xxh3/102400 | 3155 | 3009 | -4.6% |
| hash_1MB/md5/1048576 | 1723208 | 1675895 | -2.7% |
| hash_1MB/sha1/1048576 | 1241008 | 1188965 | -4.2% |
| hash_1MB/sha256/1048576 | 3346686 | 3678339 | +9.9% |
| hash_1MB/blake3/1048576 | 259372 | 246478 | -5.0% |
| hash_1MB/xxh3/1048576 | 33764 | 35339 | +4.7% |
| hash_10MB/md5/10485760 | 17857791 | 18046486 | +1.1% |
| hash_10MB/sha1/10485760 | 12684137 | 11879854 | -6.3% |
| hash_10MB/sha256/10485760 | 37598072 | 34138062 | -9.2% |
| hash_10MB/blake3/10485760 | 2727894 | 2321799 | -14.9% |
| hash_10MB/xxh3/10485760 | 435686 | 360595 | -17.2% |
