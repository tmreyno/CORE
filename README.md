# CORE hash benchmarks

Measured commit `c57f22c35191a108825ce83f5aa2b77992690d11`
[Run 51918490068](https://github.com/tmreyno/CORE/actions/runs/51918490068)
· [Main history](https://tmreyno.github.io/CORE/)

Main baseline `217ee3a5a10a175dc25d8e97bb3f882ef6da33da` from run 51906844012.
Lower times are faster. Slowdowns above 50% trigger a warning.

## ubuntu-latest — 25 measurements compared, 11 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 1587 | 2304 | +45.2% |
| hash_1KB/sha1/1024 | 552 | 793 | +43.7% |
| hash_1KB/sha256/1024 | 594 | 914 | +53.9% ⚠️ |
| hash_1KB/blake3/1024 | 1327 | 1023 | -22.9% |
| hash_1KB/xxh3/1024 | 66 | 103 | +56.1% ⚠️ |
| hash_10KB/md5/10240 | 14711 | 21202 | +44.1% |
| hash_10KB/sha1/10240 | 4703 | 6526 | +38.8% |
| hash_10KB/sha256/10240 | 4771 | 7171 | +50.3% ⚠️ |
| hash_10KB/blake3/10240 | 2959 | 3093 | +4.5% |
| hash_10KB/xxh3/10240 | 314 | 520 | +65.6% ⚠️ |
| hash_100KB/md5/102400 | 146146 | 209941 | +43.7% |
| hash_100KB/sha1/102400 | 45222 | 63936 | +41.4% |
| hash_100KB/sha256/102400 | 46710 | 70255 | +50.4% ⚠️ |
| hash_100KB/blake3/102400 | 11053 | 17295 | +56.5% ⚠️ |
| hash_100KB/xxh3/102400 | 2779 | 4736 | +70.4% ⚠️ |
| hash_1MB/md5/1048576 | 1493364 | 2153422 | +44.2% |
| hash_1MB/sha1/1048576 | 473025 | 650814 | +37.6% |
| hash_1MB/sha256/1048576 | 497378 | 713107 | +43.4% |
| hash_1MB/blake3/1048576 | 40349 | 92501 | +129.3% ⚠️ |
| hash_1MB/xxh3/1048576 | 28180 | 48080 | +70.6% ⚠️ |
| hash_10MB/md5/10485760 | 14977583 | 21587667 | +44.1% |
| hash_10MB/sha1/10485760 | 4696133 | 6581997 | +40.2% |
| hash_10MB/sha256/10485760 | 4960888 | 7201942 | +45.2% |
| hash_10MB/blake3/10485760 | 356264 | 867880 | +143.6% ⚠️ |
| hash_10MB/xxh3/10485760 | 283377 | 528232 | +86.4% ⚠️ |

## macos-latest — 25 measurements compared, 1 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2083 | 2384 | +14.5% |
| hash_1KB/sha1/1024 | 2271 | 1595 | -29.8% |
| hash_1KB/sha256/1024 | 4885 | 5437 | +11.3% |
| hash_1KB/blake3/1024 | 1956 | 2302 | +17.7% |
| hash_1KB/xxh3/1024 | 139 | 146 | +5.0% |
| hash_10KB/md5/10240 | 17265 | 20838 | +20.7% |
| hash_10KB/sha1/10240 | 11679 | 13624 | +16.7% |
| hash_10KB/sha256/10240 | 38333 | 42670 | +11.3% |
| hash_10KB/blake3/10240 | 10245 | 9478 | -7.5% |
| hash_10KB/xxh3/10240 | 553 | 452 | -18.3% |
| hash_100KB/md5/102400 | 199637 | 201455 | +0.9% |
| hash_100KB/sha1/102400 | 121832 | 154051 | +26.4% |
| hash_100KB/sha256/102400 | 348423 | 385640 | +10.7% |
| hash_100KB/blake3/102400 | 61339 | 72029 | +17.4% |
| hash_100KB/xxh3/102400 | 3230 | 4980 | +54.2% ⚠️ |
| hash_1MB/md5/1048576 | 1760616 | 2056631 | +16.8% |
| hash_1MB/sha1/1048576 | 1144537 | 1375275 | +20.2% |
| hash_1MB/sha256/1048576 | 3208381 | 3881236 | +21.0% |
| hash_1MB/blake3/1048576 | 292619 | 280366 | -4.2% |
| hash_1MB/xxh3/1048576 | 32521 | 37898 | +16.5% |
| hash_10MB/md5/10485760 | 17390652 | 20768986 | +19.4% |
| hash_10MB/sha1/10485760 | 11581781 | 13918041 | +20.2% |
| hash_10MB/sha256/10485760 | 35944322 | 36623208 | +1.9% |
| hash_10MB/blake3/10485760 | 2673540 | 2873307 | +7.5% |
| hash_10MB/xxh3/10485760 | 378946 | 389902 | +2.9% |
