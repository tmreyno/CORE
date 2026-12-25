# CORE hash benchmarks

Measured commit `3fddd0446d4288a882b946e02dd4ebe7a01224ce`
[Run 51738689229](https://github.com/tmreyno/CORE/actions/runs/51738689229)
· [Main history](https://tmreyno.github.io/CORE/)

Main baseline `488fa4cee49df3a5a924b1477ff7633a8a59bcdf` from run 51728456407.
Lower times are faster. Slowdowns above 50% trigger a warning.

## ubuntu-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 1795 | 2249 | +25.3% |
| hash_1KB/sha1/1024 | 607 | 770 | +26.9% |
| hash_1KB/sha256/1024 | 663 | 846 | +27.6% |
| hash_1KB/blake3/1024 | 799 | 1004 | +25.7% |
| hash_1KB/xxh3/1024 | 104 | 116 | +11.5% |
| hash_10KB/md5/10240 | 16552 | 20799 | +25.7% |
| hash_10KB/sha1/10240 | 5105 | 6399 | +25.3% |
| hash_10KB/sha256/10240 | 5601 | 7030 | +25.5% |
| hash_10KB/blake3/10240 | 2389 | 3077 | +28.8% |
| hash_10KB/xxh3/10240 | 434 | 533 | +22.8% |
| hash_100KB/md5/102400 | 164066 | 206428 | +25.8% |
| hash_100KB/sha1/102400 | 49819 | 62639 | +25.7% |
| hash_100KB/sha256/102400 | 54557 | 68672 | +25.9% |
| hash_100KB/blake3/102400 | 13624 | 17218 | +26.4% |
| hash_100KB/xxh3/102400 | 3810 | 4747 | +24.6% |
| hash_1MB/md5/1048576 | 1683058 | 2112154 | +25.5% |
| hash_1MB/sha1/1048576 | 512048 | 640330 | +25.1% |
| hash_1MB/sha256/1048576 | 559712 | 702045 | +25.4% |
| hash_1MB/blake3/1048576 | 131922 | 166431 | +26.2% |
| hash_1MB/xxh3/1048576 | 38283 | 47684 | +24.6% |
| hash_10MB/md5/10485760 | 16831659 | 21122173 | +25.5% |
| hash_10MB/sha1/10485760 | 5182349 | 6416769 | +23.8% |
| hash_10MB/sha256/10485760 | 5635106 | 7033032 | +24.8% |
| hash_10MB/blake3/10485760 | 1451104 | 1778618 | +22.6% |
| hash_10MB/xxh3/10485760 | 488471 | 522329 | +6.9% |

## macos-latest — 25 measurements compared, 1 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2272 | 2139 | -5.9% |
| hash_1KB/sha1/1024 | 1644 | 1899 | +15.5% |
| hash_1KB/sha256/1024 | 3872 | 5227 | +35.0% |
| hash_1KB/blake3/1024 | 1374 | 2096 | +52.5% ⚠️ |
| hash_1KB/xxh3/1024 | 104 | 151 | +45.2% |
| hash_10KB/md5/10240 | 19990 | 17829 | -10.8% |
| hash_10KB/sha1/10240 | 14162 | 13817 | -2.4% |
| hash_10KB/sha256/10240 | 41647 | 47330 | +13.6% |
| hash_10KB/blake3/10240 | 7940 | 8435 | +6.2% |
| hash_10KB/xxh3/10240 | 510 | 533 | +4.5% |
| hash_100KB/md5/102400 | 173022 | 180810 | +4.5% |
| hash_100KB/sha1/102400 | 115234 | 113925 | -1.1% |
| hash_100KB/sha256/102400 | 378945 | 324030 | -14.5% |
| hash_100KB/blake3/102400 | 86159 | 62354 | -27.6% |
| hash_100KB/xxh3/102400 | 4865 | 4369 | -10.2% |
| hash_1MB/md5/1048576 | 1781833 | 1776350 | -0.3% |
| hash_1MB/sha1/1048576 | 1162814 | 1170564 | +0.7% |
| hash_1MB/sha256/1048576 | 3334216 | 3297247 | -1.1% |
| hash_1MB/blake3/1048576 | 628797 | 632087 | +0.5% |
| hash_1MB/xxh3/1048576 | 44268 | 44242 | -0.1% |
| hash_10MB/md5/10485760 | 17856270 | 17631013 | -1.3% |
| hash_10MB/sha1/10485760 | 11583887 | 11428550 | -1.3% |
| hash_10MB/sha256/10485760 | 32575291 | 32097750 | -1.5% |
| hash_10MB/blake3/10485760 | 6308036 | 6220007 | -1.4% |
| hash_10MB/xxh3/10485760 | 633385 | 477770 | -24.6% |
