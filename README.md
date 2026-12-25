# CORE hash benchmarks

Measured commit `6966d34cad0772901d309c02ec0b84562c18b39c`
[Run 51850044606](https://github.com/tmreyno/CORE/actions/runs/51850044606)
· [Main history](https://tmreyno.github.io/CORE/)

Main baseline `ff3024adea5ad94bf428d28ed9389d61fd2f5a0a` from run 51825470936.
Lower times are faster. Slowdowns above 50% trigger a warning.

## ubuntu-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2429 | 1790 | -26.3% |
| hash_1KB/sha1/1024 | 831 | 602 | -27.6% |
| hash_1KB/sha256/1024 | 887 | 660 | -25.6% |
| hash_1KB/blake3/1024 | 1459 | 803 | -45.0% |
| hash_1KB/xxh3/1024 | 144 | 86 | -40.3% |
| hash_10KB/md5/10240 | 22376 | 16581 | -25.9% |
| hash_10KB/sha1/10240 | 6960 | 5087 | -26.9% |
| hash_10KB/sha256/10240 | 7434 | 5571 | -25.1% |
| hash_10KB/blake3/10240 | 4128 | 2446 | -40.7% |
| hash_10KB/xxh3/10240 | 594 | 409 | -31.1% |
| hash_100KB/md5/102400 | 222005 | 163910 | -26.2% |
| hash_100KB/sha1/102400 | 68315 | 49829 | -27.1% |
| hash_100KB/sha256/102400 | 72941 | 54565 | -25.2% |
| hash_100KB/blake3/102400 | 30307 | 13531 | -55.4% |
| hash_100KB/xxh3/102400 | 5123 | 3701 | -27.8% |
| hash_1MB/md5/1048576 | 2271718 | 1677884 | -26.1% |
| hash_1MB/sha1/1048576 | 699327 | 509195 | -27.2% |
| hash_1MB/sha256/1048576 | 746787 | 557528 | -25.3% |
| hash_1MB/blake3/1048576 | 301888 | 70577 | -76.6% |
| hash_1MB/xxh3/1048576 | 51765 | 37305 | -27.9% |
| hash_10MB/md5/10485760 | 22719822 | 16753630 | -26.3% |
| hash_10MB/sha1/10485760 | 6994388 | 5123823 | -26.7% |
| hash_10MB/sha256/10485760 | 7468667 | 5602119 | -25.0% |
| hash_10MB/blake3/10485760 | 3068652 | 700122 | -77.2% |
| hash_10MB/xxh3/10485760 | 519205 | 474734 | -8.6% |

## macos-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2119 | 2308 | +8.9% |
| hash_1KB/sha1/1024 | 1462 | 1577 | +7.9% |
| hash_1KB/sha256/1024 | 4174 | 4230 | +1.3% |
| hash_1KB/blake3/1024 | 1533 | 1309 | -14.6% |
| hash_1KB/xxh3/1024 | 107 | 99 | -7.5% |
| hash_10KB/md5/10240 | 19272 | 21082 | +9.4% |
| hash_10KB/sha1/10240 | 16091 | 17475 | +8.6% |
| hash_10KB/sha256/10240 | 37961 | 40561 | +6.8% |
| hash_10KB/blake3/10240 | 9091 | 9229 | +1.5% |
| hash_10KB/xxh3/10240 | 489 | 437 | -10.6% |
| hash_100KB/md5/102400 | 171553 | 191266 | +11.5% |
| hash_100KB/sha1/102400 | 112302 | 117637 | +4.8% |
| hash_100KB/sha256/102400 | 372917 | 361089 | -3.2% |
| hash_100KB/blake3/102400 | 66009 | 67214 | +1.8% |
| hash_100KB/xxh3/102400 | 4643 | 3724 | -19.8% |
| hash_1MB/md5/1048576 | 1767833 | 1895255 | +7.2% |
| hash_1MB/sha1/1048576 | 1156323 | 1245651 | +7.7% |
| hash_1MB/sha256/1048576 | 3416911 | 3012380 | -11.8% |
| hash_1MB/blake3/1048576 | 637022 | 224639 | -64.7% |
| hash_1MB/xxh3/1048576 | 44304 | 33126 | -25.2% |
| hash_10MB/md5/10485760 | 17575284 | 17427180 | -0.8% |
| hash_10MB/sha1/10485760 | 11618495 | 11489383 | -1.1% |
| hash_10MB/sha256/10485760 | 32227843 | 33481916 | +3.9% |
| hash_10MB/blake3/10485760 | 6290182 | 2337163 | -62.8% |
| hash_10MB/xxh3/10485760 | 443021 | 351873 | -20.6% |
