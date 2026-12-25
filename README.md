# CORE hash benchmarks

Measured commit `ff3024adea5ad94bf428d28ed9389d61fd2f5a0a`
[Run 51825470936](https://github.com/tmreyno/CORE/actions/runs/51825470936)
· [Main history](https://tmreyno.github.io/CORE/)

Main baseline `609105d211e0cd51982e795be06ba32d182b446e` from run 51818409332.
Lower times are faster. Slowdowns above 50% trigger a warning.

## ubuntu-latest — 25 measurements compared, 3 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 1884 | 2429 | +28.9% |
| hash_1KB/sha1/1024 | 652 | 831 | +27.5% |
| hash_1KB/sha256/1024 | 699 | 887 | +26.9% |
| hash_1KB/blake3/1024 | 1083 | 1459 | +34.7% |
| hash_1KB/xxh3/1024 | 118 | 144 | +22.0% |
| hash_10KB/md5/10240 | 17361 | 22376 | +28.9% |
| hash_10KB/sha1/10240 | 5430 | 6960 | +28.2% |
| hash_10KB/sha256/10240 | 5805 | 7434 | +28.1% |
| hash_10KB/blake3/10240 | 2822 | 4128 | +46.3% |
| hash_10KB/xxh3/10240 | 462 | 594 | +28.6% |
| hash_100KB/md5/102400 | 172110 | 222005 | +29.0% |
| hash_100KB/sha1/102400 | 53156 | 68315 | +28.5% |
| hash_100KB/sha256/102400 | 56808 | 72941 | +28.4% |
| hash_100KB/blake3/102400 | 16813 | 30307 | +80.3% ⚠️ |
| hash_100KB/xxh3/102400 | 3984 | 5123 | +28.6% |
| hash_1MB/md5/1048576 | 1762232 | 2271718 | +28.9% |
| hash_1MB/sha1/1048576 | 543506 | 699327 | +28.7% |
| hash_1MB/sha256/1048576 | 581429 | 746787 | +28.4% |
| hash_1MB/blake3/1048576 | 161168 | 301888 | +87.3% ⚠️ |
| hash_1MB/xxh3/1048576 | 40361 | 51765 | +28.3% |
| hash_10MB/md5/10485760 | 17625221 | 22719822 | +28.9% |
| hash_10MB/sha1/10485760 | 5445538 | 6994388 | +28.4% |
| hash_10MB/sha256/10485760 | 5823265 | 7468667 | +28.3% |
| hash_10MB/blake3/10485760 | 1767220 | 3068652 | +73.6% ⚠️ |
| hash_10MB/xxh3/10485760 | 402904 | 519205 | +28.9% |

## macos-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 1971 | 2119 | +7.5% |
| hash_1KB/sha1/1024 | 1324 | 1462 | +10.4% |
| hash_1KB/sha256/1024 | 4072 | 4174 | +2.5% |
| hash_1KB/blake3/1024 | 1427 | 1533 | +7.4% |
| hash_1KB/xxh3/1024 | 121 | 107 | -11.6% |
| hash_10KB/md5/10240 | 18442 | 19272 | +4.5% |
| hash_10KB/sha1/10240 | 13923 | 16091 | +15.6% |
| hash_10KB/sha256/10240 | 33152 | 37961 | +14.5% |
| hash_10KB/blake3/10240 | 7851 | 9091 | +15.8% |
| hash_10KB/xxh3/10240 | 550 | 489 | -11.1% |
| hash_100KB/md5/102400 | 159705 | 171553 | +7.4% |
| hash_100KB/sha1/102400 | 104550 | 112302 | +7.4% |
| hash_100KB/sha256/102400 | 293860 | 372917 | +26.9% |
| hash_100KB/blake3/102400 | 56933 | 66009 | +15.9% |
| hash_100KB/xxh3/102400 | 4109 | 4643 | +13.0% |
| hash_1MB/md5/1048576 | 1614649 | 1767833 | +9.5% |
| hash_1MB/sha1/1048576 | 1050123 | 1156323 | +10.1% |
| hash_1MB/sha256/1048576 | 2958308 | 3416911 | +15.5% |
| hash_1MB/blake3/1048576 | 573603 | 637022 | +11.1% |
| hash_1MB/xxh3/1048576 | 39978 | 44304 | +10.8% |
| hash_10MB/md5/10485760 | 16046177 | 17575284 | +9.5% |
| hash_10MB/sha1/10485760 | 10513624 | 11618495 | +10.5% |
| hash_10MB/sha256/10485760 | 31922187 | 32227843 | +1.0% |
| hash_10MB/blake3/10485760 | 6499171 | 6290182 | -3.2% |
| hash_10MB/xxh3/10485760 | 456128 | 443021 | -2.9% |
