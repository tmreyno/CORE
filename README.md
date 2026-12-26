# CORE hash benchmarks

Measured commit `217ee3a5a10a175dc25d8e97bb3f882ef6da33da`
[Run 51906844012](https://github.com/tmreyno/CORE/actions/runs/51906844012)
· [Main history](https://tmreyno.github.io/CORE/)

Main baseline `13e85f4886f23d00b799d1a7a1b66c4de3bf12e0` from run 51905386091.
Lower times are faster. Slowdowns above 50% trigger a warning.

## ubuntu-latest — 25 measurements compared, 1 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 1804 | 1587 | -12.0% |
| hash_1KB/sha1/1024 | 610 | 552 | -9.5% |
| hash_1KB/sha256/1024 | 667 | 594 | -10.9% |
| hash_1KB/blake3/1024 | 808 | 1327 | +64.2% ⚠️ |
| hash_1KB/xxh3/1024 | 86 | 66 | -23.3% |
| hash_10KB/md5/10240 | 16672 | 14711 | -11.8% |
| hash_10KB/sha1/10240 | 5117 | 4703 | -8.1% |
| hash_10KB/sha256/10240 | 5580 | 4771 | -14.5% |
| hash_10KB/blake3/10240 | 2449 | 2959 | +20.8% |
| hash_10KB/xxh3/10240 | 414 | 314 | -24.2% |
| hash_100KB/md5/102400 | 165099 | 146146 | -11.5% |
| hash_100KB/sha1/102400 | 50079 | 45222 | -9.7% |
| hash_100KB/sha256/102400 | 54864 | 46710 | -14.9% |
| hash_100KB/blake3/102400 | 13497 | 11053 | -18.1% |
| hash_100KB/xxh3/102400 | 3738 | 2779 | -25.7% |
| hash_1MB/md5/1048576 | 1674779 | 1493364 | -10.8% |
| hash_1MB/sha1/1048576 | 511653 | 473025 | -7.5% |
| hash_1MB/sha256/1048576 | 556616 | 497378 | -10.6% |
| hash_1MB/blake3/1048576 | 71711 | 40349 | -43.7% |
| hash_1MB/xxh3/1048576 | 37610 | 28180 | -25.1% |
| hash_10MB/md5/10485760 | 16815692 | 14977583 | -10.9% |
| hash_10MB/sha1/10485760 | 5191694 | 4696133 | -9.5% |
| hash_10MB/sha256/10485760 | 5657318 | 4960888 | -12.3% |
| hash_10MB/blake3/10485760 | 697077 | 356264 | -48.9% |
| hash_10MB/xxh3/10485760 | 480222 | 283377 | -41.0% |

## macos-latest — 25 measurements compared, 2 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2043 | 2083 | +2.0% |
| hash_1KB/sha1/1024 | 1565 | 2271 | +45.1% |
| hash_1KB/sha256/1024 | 4133 | 4885 | +18.2% |
| hash_1KB/blake3/1024 | 1291 | 1956 | +51.5% ⚠️ |
| hash_1KB/xxh3/1024 | 90 | 139 | +54.4% ⚠️ |
| hash_10KB/md5/10240 | 19615 | 17265 | -12.0% |
| hash_10KB/sha1/10240 | 15973 | 11679 | -26.9% |
| hash_10KB/sha256/10240 | 46027 | 38333 | -16.7% |
| hash_10KB/blake3/10240 | 10232 | 10245 | +0.1% |
| hash_10KB/xxh3/10240 | 428 | 553 | +29.2% |
| hash_100KB/md5/102400 | 214271 | 199637 | -6.8% |
| hash_100KB/sha1/102400 | 142779 | 121832 | -14.7% |
| hash_100KB/sha256/102400 | 316715 | 348423 | +10.0% |
| hash_100KB/blake3/102400 | 65726 | 61339 | -6.7% |
| hash_100KB/xxh3/102400 | 3153 | 3230 | +2.4% |
| hash_1MB/md5/1048576 | 1731459 | 1760616 | +1.7% |
| hash_1MB/sha1/1048576 | 1187126 | 1144537 | -3.6% |
| hash_1MB/sha256/1048576 | 3366072 | 3208381 | -4.7% |
| hash_1MB/blake3/1048576 | 229134 | 292619 | +27.7% |
| hash_1MB/xxh3/1048576 | 34155 | 32521 | -4.8% |
| hash_10MB/md5/10485760 | 18290048 | 17390652 | -4.9% |
| hash_10MB/sha1/10485760 | 11651429 | 11581781 | -0.6% |
| hash_10MB/sha256/10485760 | 32051344 | 35944322 | +12.1% |
| hash_10MB/blake3/10485760 | 2672053 | 2673540 | +0.1% |
| hash_10MB/xxh3/10485760 | 383451 | 378946 | -1.2% |
