# CORE hash benchmarks

Measured commit `13e85f4886f23d00b799d1a7a1b66c4de3bf12e0`
[Run 51905386091](https://github.com/tmreyno/CORE/actions/runs/51905386091)
· [Main history](https://tmreyno.github.io/CORE/)

Main baseline `ed8ad403fadc797fdbfc64eddb7af29c852a7846` from run 51890016998.
Lower times are faster. Slowdowns above 50% trigger a warning.

## ubuntu-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2161 | 1804 | -16.5% |
| hash_1KB/sha1/1024 | 760 | 610 | -19.7% |
| hash_1KB/sha256/1024 | 815 | 667 | -18.2% |
| hash_1KB/blake3/1024 | 1216 | 808 | -33.6% |
| hash_1KB/xxh3/1024 | 111 | 86 | -22.5% |
| hash_10KB/md5/10240 | 19790 | 16672 | -15.8% |
| hash_10KB/sha1/10240 | 6182 | 5117 | -17.2% |
| hash_10KB/sha256/10240 | 6594 | 5580 | -15.4% |
| hash_10KB/blake3/10240 | 3384 | 2449 | -27.6% |
| hash_10KB/xxh3/10240 | 464 | 414 | -10.8% |
| hash_100KB/md5/102400 | 196321 | 165099 | -15.9% |
| hash_100KB/sha1/102400 | 60371 | 50079 | -17.0% |
| hash_100KB/sha256/102400 | 64384 | 54864 | -14.8% |
| hash_100KB/blake3/102400 | 24824 | 13497 | -45.6% |
| hash_100KB/xxh3/102400 | 3928 | 3738 | -4.8% |
| hash_1MB/md5/1048576 | 2009169 | 1674779 | -16.6% |
| hash_1MB/sha1/1048576 | 618088 | 511653 | -17.2% |
| hash_1MB/sha256/1048576 | 659201 | 556616 | -15.6% |
| hash_1MB/blake3/1048576 | 115447 | 71711 | -37.9% |
| hash_1MB/xxh3/1048576 | 40410 | 37610 | -6.9% |
| hash_10MB/md5/10485760 | 20087269 | 16815692 | -16.3% |
| hash_10MB/sha1/10485760 | 6179972 | 5191694 | -16.0% |
| hash_10MB/sha256/10485760 | 6593026 | 5657318 | -14.2% |
| hash_10MB/blake3/10485760 | 1086396 | 697077 | -35.8% |
| hash_10MB/xxh3/10485760 | 403246 | 480222 | +19.1% |

## macos-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2274 | 2043 | -10.2% |
| hash_1KB/sha1/1024 | 1847 | 1565 | -15.3% |
| hash_1KB/sha256/1024 | 4436 | 4133 | -6.8% |
| hash_1KB/blake3/1024 | 1515 | 1291 | -14.8% |
| hash_1KB/xxh3/1024 | 107 | 90 | -15.9% |
| hash_10KB/md5/10240 | 18852 | 19615 | +4.0% |
| hash_10KB/sha1/10240 | 13366 | 15973 | +19.5% |
| hash_10KB/sha256/10240 | 35932 | 46027 | +28.1% |
| hash_10KB/blake3/10240 | 8789 | 10232 | +16.4% |
| hash_10KB/xxh3/10240 | 499 | 428 | -14.2% |
| hash_100KB/md5/102400 | 190071 | 214271 | +12.7% |
| hash_100KB/sha1/102400 | 125569 | 142779 | +13.7% |
| hash_100KB/sha256/102400 | 373092 | 316715 | -15.1% |
| hash_100KB/blake3/102400 | 74293 | 65726 | -11.5% |
| hash_100KB/xxh3/102400 | 4838 | 3153 | -34.8% |
| hash_1MB/md5/1048576 | 2237768 | 1731459 | -22.6% |
| hash_1MB/sha1/1048576 | 1442628 | 1187126 | -17.7% |
| hash_1MB/sha256/1048576 | 3719705 | 3366072 | -9.5% |
| hash_1MB/blake3/1048576 | 361612 | 229134 | -36.6% |
| hash_1MB/xxh3/1048576 | 37302 | 34155 | -8.4% |
| hash_10MB/md5/10485760 | 19728625 | 18290048 | -7.3% |
| hash_10MB/sha1/10485760 | 14166786 | 11651429 | -17.8% |
| hash_10MB/sha256/10485760 | 35991604 | 32051344 | -10.9% |
| hash_10MB/blake3/10485760 | 2912788 | 2672053 | -8.3% |
| hash_10MB/xxh3/10485760 | 411709 | 383451 | -6.9% |
