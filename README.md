# CORE hash benchmarks

Measured commit `ed8ad403fadc797fdbfc64eddb7af29c852a7846`
[Run 51890016998](https://github.com/tmreyno/CORE/actions/runs/51890016998)
· [Main history](https://tmreyno.github.io/CORE/)

Main baseline `6966d34cad0772901d309c02ec0b84562c18b39c` from run 51850044606.
Lower times are faster. Slowdowns above 50% trigger a warning.

## ubuntu-latest — 25 measurements compared, 4 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 1790 | 2161 | +20.7% |
| hash_1KB/sha1/1024 | 602 | 760 | +26.2% |
| hash_1KB/sha256/1024 | 660 | 815 | +23.5% |
| hash_1KB/blake3/1024 | 803 | 1216 | +51.4% ⚠️ |
| hash_1KB/xxh3/1024 | 86 | 111 | +29.1% |
| hash_10KB/md5/10240 | 16581 | 19790 | +19.4% |
| hash_10KB/sha1/10240 | 5087 | 6182 | +21.5% |
| hash_10KB/sha256/10240 | 5571 | 6594 | +18.4% |
| hash_10KB/blake3/10240 | 2446 | 3384 | +38.3% |
| hash_10KB/xxh3/10240 | 409 | 464 | +13.4% |
| hash_100KB/md5/102400 | 163910 | 196321 | +19.8% |
| hash_100KB/sha1/102400 | 49829 | 60371 | +21.2% |
| hash_100KB/sha256/102400 | 54565 | 64384 | +18.0% |
| hash_100KB/blake3/102400 | 13531 | 24824 | +83.5% ⚠️ |
| hash_100KB/xxh3/102400 | 3701 | 3928 | +6.1% |
| hash_1MB/md5/1048576 | 1677884 | 2009169 | +19.7% |
| hash_1MB/sha1/1048576 | 509195 | 618088 | +21.4% |
| hash_1MB/sha256/1048576 | 557528 | 659201 | +18.2% |
| hash_1MB/blake3/1048576 | 70577 | 115447 | +63.6% ⚠️ |
| hash_1MB/xxh3/1048576 | 37305 | 40410 | +8.3% |
| hash_10MB/md5/10485760 | 16753630 | 20087269 | +19.9% |
| hash_10MB/sha1/10485760 | 5123823 | 6179972 | +20.6% |
| hash_10MB/sha256/10485760 | 5602119 | 6593026 | +17.7% |
| hash_10MB/blake3/10485760 | 700122 | 1086396 | +55.2% ⚠️ |
| hash_10MB/xxh3/10485760 | 474734 | 403246 | -15.1% |

## macos-latest — 25 measurements compared, 1 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2308 | 2274 | -1.5% |
| hash_1KB/sha1/1024 | 1577 | 1847 | +17.1% |
| hash_1KB/sha256/1024 | 4230 | 4436 | +4.9% |
| hash_1KB/blake3/1024 | 1309 | 1515 | +15.7% |
| hash_1KB/xxh3/1024 | 99 | 107 | +8.1% |
| hash_10KB/md5/10240 | 21082 | 18852 | -10.6% |
| hash_10KB/sha1/10240 | 17475 | 13366 | -23.5% |
| hash_10KB/sha256/10240 | 40561 | 35932 | -11.4% |
| hash_10KB/blake3/10240 | 9229 | 8789 | -4.8% |
| hash_10KB/xxh3/10240 | 437 | 499 | +14.2% |
| hash_100KB/md5/102400 | 191266 | 190071 | -0.6% |
| hash_100KB/sha1/102400 | 117637 | 125569 | +6.7% |
| hash_100KB/sha256/102400 | 361089 | 373092 | +3.3% |
| hash_100KB/blake3/102400 | 67214 | 74293 | +10.5% |
| hash_100KB/xxh3/102400 | 3724 | 4838 | +29.9% |
| hash_1MB/md5/1048576 | 1895255 | 2237768 | +18.1% |
| hash_1MB/sha1/1048576 | 1245651 | 1442628 | +15.8% |
| hash_1MB/sha256/1048576 | 3012380 | 3719705 | +23.5% |
| hash_1MB/blake3/1048576 | 224639 | 361612 | +61.0% ⚠️ |
| hash_1MB/xxh3/1048576 | 33126 | 37302 | +12.6% |
| hash_10MB/md5/10485760 | 17427180 | 19728625 | +13.2% |
| hash_10MB/sha1/10485760 | 11489383 | 14166786 | +23.3% |
| hash_10MB/sha256/10485760 | 33481916 | 35991604 | +7.5% |
| hash_10MB/blake3/10485760 | 2337163 | 2912788 | +24.6% |
| hash_10MB/xxh3/10485760 | 351873 | 411709 | +17.0% |
