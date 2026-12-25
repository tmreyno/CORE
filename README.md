# CORE hash benchmarks

Measured commit `609105d211e0cd51982e795be06ba32d182b446e`
[Run 51818409332](https://github.com/tmreyno/CORE/actions/runs/51818409332)
· [Main history](https://tmreyno.github.io/CORE/)

Main baseline `25757e64f4c871c3556ee1daf443feeac2065b85` from run 51812139475.
Lower times are faster. Slowdowns above 50% trigger a warning.

## ubuntu-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 1784 | 1884 | +5.6% |
| hash_1KB/sha1/1024 | 603 | 652 | +8.1% |
| hash_1KB/sha256/1024 | 659 | 699 | +6.1% |
| hash_1KB/blake3/1024 | 798 | 1083 | +35.7% |
| hash_1KB/xxh3/1024 | 105 | 118 | +12.4% |
| hash_10KB/md5/10240 | 16512 | 17361 | +5.1% |
| hash_10KB/sha1/10240 | 5096 | 5430 | +6.6% |
| hash_10KB/sha256/10240 | 5564 | 5805 | +4.3% |
| hash_10KB/blake3/10240 | 2379 | 2822 | +18.6% |
| hash_10KB/xxh3/10240 | 444 | 462 | +4.1% |
| hash_100KB/md5/102400 | 163294 | 172110 | +5.4% |
| hash_100KB/sha1/102400 | 49659 | 53156 | +7.0% |
| hash_100KB/sha256/102400 | 54333 | 56808 | +4.6% |
| hash_100KB/blake3/102400 | 13537 | 16813 | +24.2% |
| hash_100KB/xxh3/102400 | 3780 | 3984 | +5.4% |
| hash_1MB/md5/1048576 | 1672983 | 1762232 | +5.3% |
| hash_1MB/sha1/1048576 | 507875 | 543506 | +7.0% |
| hash_1MB/sha256/1048576 | 556190 | 581429 | +4.5% |
| hash_1MB/blake3/1048576 | 130426 | 161168 | +23.6% |
| hash_1MB/xxh3/1048576 | 37850 | 40361 | +6.6% |
| hash_10MB/md5/10485760 | 16703367 | 17625221 | +5.5% |
| hash_10MB/sha1/10485760 | 5119112 | 5445538 | +6.4% |
| hash_10MB/sha256/10485760 | 5588662 | 5823265 | +4.2% |
| hash_10MB/blake3/10485760 | 1432648 | 1767220 | +23.4% |
| hash_10MB/xxh3/10485760 | 465292 | 402904 | -13.4% |

## macos-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2540 | 1971 | -22.4% |
| hash_1KB/sha1/1024 | 1905 | 1324 | -30.5% |
| hash_1KB/sha256/1024 | 4305 | 4072 | -5.4% |
| hash_1KB/blake3/1024 | 1650 | 1427 | -13.5% |
| hash_1KB/xxh3/1024 | 122 | 121 | -0.8% |
| hash_10KB/md5/10240 | 21781 | 18442 | -15.3% |
| hash_10KB/sha1/10240 | 13909 | 13923 | +0.1% |
| hash_10KB/sha256/10240 | 47918 | 33152 | -30.8% |
| hash_10KB/blake3/10240 | 10242 | 7851 | -23.3% |
| hash_10KB/xxh3/10240 | 526 | 550 | +4.6% |
| hash_100KB/md5/102400 | 184150 | 159705 | -13.3% |
| hash_100KB/sha1/102400 | 126055 | 104550 | -17.1% |
| hash_100KB/sha256/102400 | 362561 | 293860 | -18.9% |
| hash_100KB/blake3/102400 | 76427 | 56933 | -25.5% |
| hash_100KB/xxh3/102400 | 5701 | 4109 | -27.9% |
| hash_1MB/md5/1048576 | 2026361 | 1614649 | -20.3% |
| hash_1MB/sha1/1048576 | 1348997 | 1050123 | -22.2% |
| hash_1MB/sha256/1048576 | 3562796 | 2958308 | -17.0% |
| hash_1MB/blake3/1048576 | 695936 | 573603 | -17.6% |
| hash_1MB/xxh3/1048576 | 48345 | 39978 | -17.3% |
| hash_10MB/md5/10485760 | 19788770 | 16046177 | -18.9% |
| hash_10MB/sha1/10485760 | 12750255 | 10513624 | -17.5% |
| hash_10MB/sha256/10485760 | 36681250 | 31922187 | -13.0% |
| hash_10MB/blake3/10485760 | 7074484 | 6499171 | -8.1% |
| hash_10MB/xxh3/10485760 | 528102 | 456128 | -13.6% |
