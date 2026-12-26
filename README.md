# CORE hash benchmarks

Measured commit `0931e374a8f39861b6a522f20ed45b3225280aaa`
[Run 51996503871](https://github.com/tmreyno/CORE/actions/runs/51996503871)
· [Main history](https://tmreyno.github.io/CORE/)

Main baseline `ea118e76b9f7738876be7c5a0606aaa83aeeab04` from run 51994793667.
Lower times are faster. Slowdowns above 50% trigger a warning.

## ubuntu-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 1706 | 2074 | +21.6% |
| hash_1KB/sha1/1024 | 575 | 718 | +24.9% |
| hash_1KB/sha256/1024 | 629 | 822 | +30.7% |
| hash_1KB/blake3/1024 | 764 | 909 | +19.0% |
| hash_1KB/xxh3/1024 | 78 | 91 | +16.7% |
| hash_10KB/md5/10240 | 15744 | 19175 | +21.8% |
| hash_10KB/sha1/10240 | 4840 | 5938 | +22.7% |
| hash_10KB/sha256/10240 | 5394 | 6506 | +20.6% |
| hash_10KB/blake3/10240 | 2305 | 2853 | +23.8% |
| hash_10KB/xxh3/10240 | 389 | 467 | +20.1% |
| hash_100KB/md5/102400 | 155999 | 187065 | +19.9% |
| hash_100KB/sha1/102400 | 47414 | 57852 | +22.0% |
| hash_100KB/sha256/102400 | 51900 | 62696 | +20.8% |
| hash_100KB/blake3/102400 | 12891 | 15370 | +19.2% |
| hash_100KB/xxh3/102400 | 3526 | 4236 | +20.1% |
| hash_1MB/md5/1048576 | 1596253 | 1913278 | +19.9% |
| hash_1MB/sha1/1048576 | 485244 | 578888 | +19.3% |
| hash_1MB/sha256/1048576 | 531025 | 639567 | +20.4% |
| hash_1MB/blake3/1048576 | 68813 | 82180 | +19.4% |
| hash_1MB/xxh3/1048576 | 35661 | 42372 | +18.8% |
| hash_10MB/md5/10485760 | 16003025 | 19325055 | +20.8% |
| hash_10MB/sha1/10485760 | 5565768 | 5838706 | +4.9% |
| hash_10MB/sha256/10485760 | 5384623 | 6349153 | +17.9% |
| hash_10MB/blake3/10485760 | 678800 | 774231 | +14.1% |
| hash_10MB/xxh3/10485760 | 462148 | 479865 | +3.8% |

## macos-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 1795 | 1817 | +1.2% |
| hash_1KB/sha1/1024 | 1388 | 1298 | -6.5% |
| hash_1KB/sha256/1024 | 3851 | 3479 | -9.7% |
| hash_1KB/blake3/1024 | 1420 | 1426 | +0.4% |
| hash_1KB/xxh3/1024 | 115 | 93 | -19.1% |
| hash_10KB/md5/10240 | 18042 | 18761 | +4.0% |
| hash_10KB/sha1/10240 | 10853 | 13190 | +21.5% |
| hash_10KB/sha256/10240 | 30495 | 35644 | +16.9% |
| hash_10KB/blake3/10240 | 7753 | 7424 | -4.2% |
| hash_10KB/xxh3/10240 | 405 | 359 | -11.4% |
| hash_100KB/md5/102400 | 177368 | 167079 | -5.8% |
| hash_100KB/sha1/102400 | 115894 | 121419 | +4.8% |
| hash_100KB/sha256/102400 | 340559 | 352207 | +3.4% |
| hash_100KB/blake3/102400 | 64654 | 68885 | +6.5% |
| hash_100KB/xxh3/102400 | 3449 | 3655 | +6.0% |
| hash_1MB/md5/1048576 | 1666123 | 1931673 | +15.9% |
| hash_1MB/sha1/1048576 | 1112336 | 1284680 | +15.5% |
| hash_1MB/sha256/1048576 | 3078184 | 3652921 | +18.7% |
| hash_1MB/blake3/1048576 | 225536 | 231717 | +2.7% |
| hash_1MB/xxh3/1048576 | 31159 | 35338 | +13.4% |
| hash_10MB/md5/10485760 | 16805854 | 18679944 | +11.2% |
| hash_10MB/sha1/10485760 | 12289029 | 12253536 | -0.3% |
| hash_10MB/sha256/10485760 | 34564812 | 34551229 | -0.0% |
| hash_10MB/blake3/10485760 | 3067462 | 2196367 | -28.4% |
| hash_10MB/xxh3/10485760 | 360256 | 358995 | -0.4% |
