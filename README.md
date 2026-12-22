# CORE hash benchmarks

Measured commit `2c6eb0704eeb50ff5398921f78afa10c56ef0fe6`
[Run 51130911673](https://github.com/tmreyno/CORE/actions/runs/51130911673)
· [Main history](https://tmreyno.github.io/CORE/)

Main baseline `a6226950391f6a5066e00c3fef667e022fc3c878` from run 51097359731.
Lower times are faster. Slowdowns above 50% trigger a warning.

## ubuntu-latest — 25 measurements compared, 11 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 1520 | 2316 | +52.4% ⚠️ |
| hash_1KB/sha1/1024 | 524 | 779 | +48.7% |
| hash_1KB/sha256/1024 | 559 | 862 | +54.2% ⚠️ |
| hash_1KB/blake3/1024 | 1260 | 1032 | -18.1% |
| hash_1KB/xxh3/1024 | 81 | 119 | +46.9% |
| hash_10KB/md5/10240 | 14749 | 21397 | +45.1% |
| hash_10KB/sha1/10240 | 4484 | 6564 | +46.4% |
| hash_10KB/sha256/10240 | 4782 | 7226 | +51.1% ⚠️ |
| hash_10KB/blake3/10240 | 2975 | 3125 | +5.0% |
| hash_10KB/xxh3/10240 | 347 | 549 | +58.2% ⚠️ |
| hash_100KB/md5/102400 | 141067 | 212353 | +50.5% ⚠️ |
| hash_100KB/sha1/102400 | 45476 | 64442 | +41.7% |
| hash_100KB/sha256/102400 | 48290 | 70634 | +46.3% |
| hash_100KB/blake3/102400 | 11384 | 17609 | +54.7% ⚠️ |
| hash_100KB/xxh3/102400 | 2973 | 4896 | +64.7% ⚠️ |
| hash_1MB/md5/1048576 | 1508168 | 2171101 | +44.0% |
| hash_1MB/sha1/1048576 | 479174 | 658784 | +37.5% |
| hash_1MB/sha256/1048576 | 491098 | 722389 | +47.1% |
| hash_1MB/blake3/1048576 | 99847 | 170151 | +70.4% ⚠️ |
| hash_1MB/xxh3/1048576 | 28681 | 49113 | +71.2% ⚠️ |
| hash_10MB/md5/10485760 | 15110910 | 21765428 | +44.0% |
| hash_10MB/sha1/10485760 | 4686387 | 6654597 | +42.0% |
| hash_10MB/sha256/10485760 | 4974726 | 7277398 | +46.3% |
| hash_10MB/blake3/10485760 | 1021146 | 1817799 | +78.0% ⚠️ |
| hash_10MB/xxh3/10485760 | 294341 | 536826 | +82.4% ⚠️ |

## macos-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2362 | 2005 | -15.1% |
| hash_1KB/sha1/1024 | 1745 | 1836 | +5.2% |
| hash_1KB/sha256/1024 | 4463 | 5278 | +18.3% |
| hash_1KB/blake3/1024 | 1831 | 2359 | +28.8% |
| hash_1KB/xxh3/1024 | 143 | 142 | -0.7% |
| hash_10KB/md5/10240 | 18990 | 22528 | +18.6% |
| hash_10KB/sha1/10240 | 13044 | 13835 | +6.1% |
| hash_10KB/sha256/10240 | 42178 | 35595 | -15.6% |
| hash_10KB/blake3/10240 | 8640 | 9103 | +5.4% |
| hash_10KB/xxh3/10240 | 557 | 532 | -4.5% |
| hash_100KB/md5/102400 | 186986 | 190899 | +2.1% |
| hash_100KB/sha1/102400 | 123969 | 122317 | -1.3% |
| hash_100KB/sha256/102400 | 350049 | 347844 | -0.6% |
| hash_100KB/blake3/102400 | 67060 | 78844 | +17.6% |
| hash_100KB/xxh3/102400 | 4784 | 4981 | +4.1% |
| hash_1MB/md5/1048576 | 1922636 | 1939119 | +0.9% |
| hash_1MB/sha1/1048576 | 1303628 | 1421783 | +9.1% |
| hash_1MB/sha256/1048576 | 4008299 | 4308798 | +7.5% |
| hash_1MB/blake3/1048576 | 787094 | 827517 | +5.1% |
| hash_1MB/xxh3/1048576 | 48398 | 51247 | +5.9% |
| hash_10MB/md5/10485760 | 19106382 | 19602590 | +2.6% |
| hash_10MB/sha1/10485760 | 12764635 | 12737145 | -0.2% |
| hash_10MB/sha256/10485760 | 40261135 | 41607916 | +3.3% |
| hash_10MB/blake3/10485760 | 6896964 | 7473720 | +8.4% |
| hash_10MB/xxh3/10485760 | 504626 | 456169 | -9.6% |
