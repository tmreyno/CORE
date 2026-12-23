# CORE hash benchmarks

Measured commit `69f9572477af3db8761b771b9ac07bd3b5f690cd`
[Run 51371914722](https://github.com/tmreyno/CORE/actions/runs/51371914722)
· [Main history](https://tmreyno.github.io/CORE/)

Main baseline `2c6eb0704eeb50ff5398921f78afa10c56ef0fe6` from run 51130911673.
Lower times are faster. Slowdowns above 50% trigger a warning.

## ubuntu-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2316 | 1631 | -29.6% |
| hash_1KB/sha1/1024 | 779 | 556 | -28.6% |
| hash_1KB/sha256/1024 | 862 | 599 | -30.5% |
| hash_1KB/blake3/1024 | 1032 | 1342 | +30.0% |
| hash_1KB/xxh3/1024 | 119 | 83 | -30.3% |
| hash_10KB/md5/10240 | 21397 | 14891 | -30.4% |
| hash_10KB/sha1/10240 | 6564 | 4623 | -29.6% |
| hash_10KB/sha256/10240 | 7226 | 4803 | -33.5% |
| hash_10KB/blake3/10240 | 3125 | 2988 | -4.4% |
| hash_10KB/xxh3/10240 | 549 | 336 | -38.8% |
| hash_100KB/md5/102400 | 212353 | 141038 | -33.6% |
| hash_100KB/sha1/102400 | 64442 | 44155 | -31.5% |
| hash_100KB/sha256/102400 | 70634 | 47924 | -32.2% |
| hash_100KB/blake3/102400 | 17609 | 11181 | -36.5% |
| hash_100KB/xxh3/102400 | 4896 | 2827 | -42.3% |
| hash_1MB/md5/1048576 | 2171101 | 1476762 | -32.0% |
| hash_1MB/sha1/1048576 | 658784 | 468641 | -28.9% |
| hash_1MB/sha256/1048576 | 722389 | 496503 | -31.3% |
| hash_1MB/blake3/1048576 | 170151 | 104082 | -38.8% |
| hash_1MB/xxh3/1048576 | 49113 | 28655 | -41.7% |
| hash_10MB/md5/10485760 | 21765428 | 14631775 | -32.8% |
| hash_10MB/sha1/10485760 | 6654597 | 4669451 | -29.8% |
| hash_10MB/sha256/10485760 | 7277398 | 4756943 | -34.6% |
| hash_10MB/blake3/10485760 | 1817799 | 1017178 | -44.0% |
| hash_10MB/xxh3/10485760 | 536826 | 296279 | -44.8% |

## macos-latest — 25 measurements compared, 1 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2005 | 2044 | +1.9% |
| hash_1KB/sha1/1024 | 1836 | 1371 | -25.3% |
| hash_1KB/sha256/1024 | 5278 | 3697 | -30.0% |
| hash_1KB/blake3/1024 | 2359 | 1451 | -38.5% |
| hash_1KB/xxh3/1024 | 142 | 102 | -28.2% |
| hash_10KB/md5/10240 | 22528 | 18530 | -17.7% |
| hash_10KB/sha1/10240 | 13835 | 11839 | -14.4% |
| hash_10KB/sha256/10240 | 35595 | 38935 | +9.4% |
| hash_10KB/blake3/10240 | 9103 | 10368 | +13.9% |
| hash_10KB/xxh3/10240 | 532 | 851 | +60.0% ⚠️ |
| hash_100KB/md5/102400 | 190899 | 219815 | +15.1% |
| hash_100KB/sha1/102400 | 122317 | 149152 | +21.9% |
| hash_100KB/sha256/102400 | 347844 | 313978 | -9.7% |
| hash_100KB/blake3/102400 | 78844 | 68233 | -13.5% |
| hash_100KB/xxh3/102400 | 4981 | 4984 | +0.1% |
| hash_1MB/md5/1048576 | 1939119 | 1778794 | -8.3% |
| hash_1MB/sha1/1048576 | 1421783 | 1182280 | -16.8% |
| hash_1MB/sha256/1048576 | 4308798 | 3255895 | -24.4% |
| hash_1MB/blake3/1048576 | 827517 | 657591 | -20.5% |
| hash_1MB/xxh3/1048576 | 51247 | 45417 | -11.4% |
| hash_10MB/md5/10485760 | 19602590 | 18101472 | -7.7% |
| hash_10MB/sha1/10485760 | 12737145 | 12856558 | +0.9% |
| hash_10MB/sha256/10485760 | 41607916 | 34261614 | -17.7% |
| hash_10MB/blake3/10485760 | 7473720 | 6512989 | -12.9% |
| hash_10MB/xxh3/10485760 | 456169 | 445298 | -2.4% |
